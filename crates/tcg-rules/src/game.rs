//! The game: setup, turn structure, legal actions, and the effect
//! interpreter (DESIGN.md §4.2).
//!
//! The engine advances until a player must choose, then returns a
//! `Decision` with concrete options. Effects are step lists on a frame stack,
//! so a choice in the middle of an effect parks the stack until answered.
//! There are no callbacks and no coroutines in card code.

use crate::catalog::{CardIdx, CardInfo, Catalog, Kind};
use crate::state::{check_invariants, Conditions, Event, Inst, Player, Rotation, Slot, SlotId};
use rand::seq::SliceRandom;
use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use std::sync::Arc;
use tcg_effects::{
    Amount, Cond, Continuous, Count, CounterTarget, Dest, Distinct, During, EnergyType, Filter,
    LingerOn, Max, Needs, NextTurnEffect, Provides, Rest, SpecialCondition, Stage, Step, Steps,
    Target, TrainerKind, Trigger, Who, Zone,
};

// ───────────────────────────── decisions ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    PlayBasic(Inst),
    Evolve(Inst, SlotId),
    PlayTrainer(Inst),
    AttachTool(Inst, SlotId),
    AttachEnergy(Inst, SlotId),
    UseAbility(SlotId, u8),
    /// Use an Ability of a card in your hand (Excited Dive).
    UseHandAbility(Inst, u8),
    /// The Stadium in play's once-per-turn action (Academy at Night).
    UseStadium,
    Retreat(SlotId),
    Attack(u8),
    /// Use attack `n` of a Benched Pokémon (Mew ex's Memory Helix).
    CopiedAttack(SlotId, u8),
    EndTurn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opt {
    Action(Action),
    Card(Inst),
    Slot(SlotId),
    Mode(u8),
    Yes,
    No,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
    Main,
    SetupActive,
    SetupBench,
    NewActive,
    Search,
    Pick,
    Discard,
    MoveSelection,
    AttachCards,
    AttachTarget,
    SwitchTarget,
    HealTarget,
    EvolveTarget,
    /// Where to put damage counters (one Pokémon, or the next counter).
    CounterTarget,
    /// Which of the opponent's Pokémon an attack damages.
    DamageTarget,
    /// Which of your Pokémon to move damage counters from.
    CounterSource,
    /// How many damage counters to move (`Opt::Mode(n)`).
    CounterCount,
    /// Which of the opponent's Pokémon to discard Energy from.
    EnergyHolder,
    /// Basic Energy to discard from your Pokémon for damage (Bellowing Thunder).
    DiscardForDamage,
    /// Which of your Pokémon to move Energy from.
    EnergySource,
    /// Energy from your other Pokémon to move to this one (Rapid Vernier).
    MoveEnergyCards,
    /// Whether to discard the Stadium in play (Snow Sink).
    DiscardStadium,
    /// Whether to shuffle Energy into the deck for an extra effect.
    ShuffleEnergy,
    Mode,
    /// Which attack of a discarded Pokémon to use (Seek Inspiration).
    CopyAttack,
    /// Transformation Tome: which Basic Pokémon in the discard pile comes in.
    TomeIn,
    /// Transformation Tome: which Basic Pokémon in play it replaces.
    TomeOut,
    UseTriggered,
    RetreatEnergy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constraint {
    None,
    DistinctEnergyType,
}

/// A choice a player must make. The answer is a set of option indices,
/// between `min` and `max` of them.
#[derive(Debug, Clone)]
pub struct Decision {
    pub actor: u8,
    pub prompt: Prompt,
    pub options: Vec<Opt>,
    pub min: usize,
    pub max: usize,
    pub constraint: Constraint,
    /// The card whose effect asks, if any.
    pub source: Option<CardIdx>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Winner(u8),
    /// Goldfish games stop after the configured number of turns.
    Stopped,
    /// The engine hit something it can't run (an unimplemented escape hatch).
    Unsupported(String),
    /// Both players won at the same moment, each in the same number of ways;
    /// the rulebook calls for a tiebreaker game.
    Tie,
}

#[derive(Debug, Clone)]
pub struct Options {
    /// Player 1 has no deck and takes empty turns.
    pub goldfish: bool,
    /// Goldfish: stop after player 0 has taken this many turns.
    pub max_turns: u16,
    /// Check invariants after every answer (DESIGN.md §5).
    pub check_invariants: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            goldfish: true,
            max_turns: 3,
            check_invariants: cfg!(debug_assertions),
        }
    }
}

// ───────────────────────────── internals ─────────────────────────────

#[derive(Debug, Clone)]
enum Phase {
    Setup(u8),
    Main,
}

#[derive(Debug, Clone)]
enum Done {
    Nothing,
    Trainer(Inst),
    Attack {
        slot: SlotId,
        card: CardIdx,
        attack: u8,
    },
}

#[derive(Debug, Clone)]
struct Frame {
    steps: Steps,
    pc: usize,
    ctx: usize,
    /// The root frame of an effect owns its context.
    root: bool,
    done: Done,
}

#[derive(Debug, Clone, Default)]
struct Ctx {
    player: u8,
    this: Option<SlotId>,
    source: Option<CardIdx>,
    is_attack: bool,
    selection: Vec<Inst>,
    last_moved: usize,
    attach_target: Option<SlotId>,
    /// The card in hand whose Ability is being used (Excited Dive).
    hand_card: Option<Inst>,
    damage: u16,
    /// The attack's damage to the Defending Pokémon has been placed.
    damage_done: bool,
    /// The attack ignores Weakness, Resistance and effects on the Defending
    /// Pokémon.
    pierce: bool,
}

#[derive(Debug, Clone, Default)]
struct StepState {
    stage: u8,
    cards: Vec<Inst>,
    picked: Vec<Inst>,
    /// A Pokémon chosen in an earlier stage.
    slot: Option<SlotId>,
    /// A number chosen in an earlier stage.
    n: u8,
}

#[derive(Debug, Clone)]
enum Cont {
    SetupActive(u8),
    SetupBench(u8),
    NewActive(u8),
    Main,
    Step(StepState),
    Triggered {
        slot: SlotId,
        ability: u8,
    },
    Mode {
        inst: Inst,
    },
    RetreatEnergy {
        to: SlotId,
    },
    /// Seek Inspiration: which attack of the discarded card to use.
    SeekInspiration {
        slot: SlotId,
        card: Inst,
    },
}

#[derive(Debug, Clone)]
enum Flow {
    Next,
    Ask(Decision, StepState),
    Push(Steps),
    Fail(String),
}

#[derive(Debug, Clone)]
struct Queued {
    player: u8,
    slot: SlotId,
    ability: u8,
}

/// Energy an attached card provides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prov {
    Type(EnergyType),
    Any,
}

#[derive(Debug, Clone)]
pub struct Game {
    pub cat: Arc<Catalog>,
    /// Per card instance: catalog index and owner.
    pub cards: Vec<(CardIdx, u8)>,
    pub players: [Player; 2],
    /// Global turn number, starting at 1.
    pub turn: u16,
    pub current: u8,
    pub first: u8,
    pub stadium: Option<Inst>,
    pub log: Vec<Event>,
    turn_log_start: usize,
    rng: ChaCha8Rng,
    next_slot: SlotId,
    /// The attack being resolved ignores Weakness, Resistance and effects on
    /// the Defending Pokémon (Demolish). Its damage may be placed after its
    /// steps' context has closed.
    pierce: bool,
    /// Briar: (player, turn) whose Tera Pokémon take 1 more Prize card for
    /// Knocking Out the opponent's Active Pokémon this turn.
    extra_prize_tera: Option<(u8, u16)>,
    phase: Phase,
    frames: Vec<Frame>,
    ctxs: Vec<Ctx>,
    queued: Vec<Queued>,
    pending: Option<(Decision, Cont)>,
    pub outcome: Option<Outcome>,
    pub opts: Options,
    deck_sizes: [usize; 2],
    actions_this_turn: u32,
    /// Attacks made this turn (Festival Lead allows a second).
    attacks_this_turn: u8,
    /// Festival Lead: the current player may attack once more.
    second_attack: bool,
    /// Boomerang Energy discarded by the current attack: (player, slot, card).
    boomerang: Vec<(u8, SlotId, Inst)>,
    decklists: [Vec<CardIdx>; 2],
    /// An attack finished: end the turn once new Active Pokémon are chosen.
    end_turn_pending: bool,
    /// Pokémon Checkup is done: start the next turn once new Active Pokémon
    /// are chosen.
    next_turn_pending: bool,
    /// Players who must choose a new Active Pokémon after a Knock Out.
    replace_active: [bool; 2],
    /// Effects lasting through a coming turn.
    pub lingering: Vec<Lingering>,
}

/// An effect that applies during game turn `turn` ("during your opponent's
/// next turn"), to Pokémon `slot` if set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lingering {
    pub effect: NextTurnEffect,
    pub turn: u16,
    pub slot: Option<SlotId>,
}

const MAX_ACTIONS_PER_TURN: u32 = 400;

/// How many cards a player must choose when an effect says "up to", or
/// names an exact number, given what can be chosen (rulebook p.21).
///
/// - Searching a hidden zone for a kind of card may find nothing.
/// - "Up to" allows 0 in attacks and at least 1 elsewhere.
/// - Otherwise choose as many as named, or all there are.
pub fn choice_min(
    is_attack: bool,
    up_to: bool,
    hidden: bool,
    filter_any: bool,
    max: usize,
    available: usize,
) -> usize {
    if hidden && !filter_any {
        0
    } else if up_to {
        if is_attack {
            0
        } else {
            available.min(1)
        }
    } else {
        max.min(available)
    }
}

impl Game {
    /// A new game. In goldfish mode `decks[1]` should be empty.
    pub fn new(
        cat: Arc<Catalog>,
        decks: [Vec<CardIdx>; 2],
        first: u8,
        seed: u64,
        opts: Options,
    ) -> Game {
        let mut cards = Vec::new();
        let mut players: [Player; 2] = Default::default();
        for (p, deck) in decks.iter().enumerate() {
            for &c in deck {
                players[p].deck.push(cards.len() as Inst);
                cards.push((c, p as u8));
            }
        }
        let deck_sizes = [decks[0].len(), decks[1].len()];
        let mut g = Game {
            cat,
            cards,
            players,
            turn: 0,
            current: first,
            first,
            stadium: None,
            log: Vec::new(),
            turn_log_start: 0,
            rng: ChaCha8Rng::seed_from_u64(seed),
            next_slot: 1,
            pierce: false,
            extra_prize_tera: None,
            phase: Phase::Setup(0),
            frames: Vec::new(),
            ctxs: Vec::new(),
            queued: Vec::new(),
            pending: None,
            outcome: None,
            opts,
            deck_sizes,
            actions_this_turn: 0,
            attacks_this_turn: 0,
            second_attack: false,
            boomerang: Vec::new(),
            decklists: decks,
            end_turn_pending: false,
            next_turn_pending: false,
            replace_active: [false; 2],
            lingering: Vec::new(),
        };
        g.advance();
        g
    }

    /// A game in the main phase of player 0's turn, from explicit zones
    /// (`testing::Board`). `turns_taken` counts player 0's turns including this one.
    pub(crate) fn from_board(
        cat: Arc<Catalog>,
        cards: Vec<(CardIdx, u8)>,
        mut players: [Player; 2],
        turns_taken: u16,
        first: u8,
        opts: Options,
    ) -> Game {
        let deck_sizes = [players[0].card_count(), players[1].card_count()];
        let decklists = [0u8, 1].map(|p| cards.iter().filter(|c| c.1 == p).map(|c| c.0).collect());
        players[0].turns_taken = turns_taken;
        let turn = turns_taken * 2 - if first == 0 { 1 } else { 0 };
        let next_slot = players
            .iter()
            .flat_map(|p| p.slots())
            .map(|s| s.id)
            .max()
            .unwrap_or(0)
            + 1;
        let mut g = Game {
            cat,
            cards,
            players,
            turn,
            current: 0,
            first,
            stadium: None,
            log: vec![Event::TurnStarted { player: 0, turn }],
            turn_log_start: 0,
            rng: ChaCha8Rng::seed_from_u64(7),
            next_slot,
            pierce: false,
            extra_prize_tera: None,
            phase: Phase::Main,
            frames: Vec::new(),
            ctxs: Vec::new(),
            queued: Vec::new(),
            pending: None,
            outcome: None,
            opts,
            deck_sizes,
            actions_this_turn: 0,
            attacks_this_turn: 0,
            second_attack: false,
            boomerang: Vec::new(),
            decklists,
            end_turn_pending: false,
            next_turn_pending: false,
            replace_active: [false; 2],
            lingering: Vec::new(),
        };
        g.advance();
        g
    }

    /// Recompute a pending main-phase decision after a test changed the
    /// state directly.
    pub(crate) fn refresh_main(&mut self) {
        if self
            .pending
            .as_ref()
            .is_some_and(|(d, _)| d.prompt == Prompt::Main)
        {
            self.pending = None;
            self.advance();
        }
    }

    /// Replace the random number generator's seed (tests and fuzzing).
    pub fn reseed(&mut self, seed: u64) {
        self.rng = ChaCha8Rng::seed_from_u64(seed);
    }

    /// The decision waiting for an answer, or `None` when the game is over.
    pub fn decision(&self) -> Option<&Decision> {
        if self.outcome.is_some() {
            return None;
        }
        self.pending.as_ref().map(|(d, _)| d)
    }

    pub fn info(&self, i: Inst) -> &CardInfo {
        self.cat.get(self.cards[i as usize].0)
    }

    pub fn idx(&self, i: Inst) -> CardIdx {
        self.cards[i as usize].0
    }

    pub fn observe(&self, me: u8) -> Observation<'_> {
        Observation { g: self, me }
    }

    /// Answer the pending decision with option indices.
    pub fn answer(&mut self, picks: &[usize]) -> Result<(), String> {
        let (d, cont) = self.pending.take().ok_or("no decision pending")?;
        if let Err(e) = validate(&d, picks, self) {
            self.pending = Some((d, cont));
            return Err(e);
        }
        let chosen: Vec<Opt> = picks.iter().map(|&i| d.options[i]).collect();
        self.dispatch(cont, chosen);
        self.advance();
        if self.opts.check_invariants {
            let stadium = self.stadium.map(|s| self.cards[s as usize].1);
            check_invariants(
                &self.players,
                self.deck_sizes,
                stadium,
                [self.bench_limit(0), self.bench_limit(1)],
            )
            .map_err(|e| format!("invariant: {e}"))?;
        }
        Ok(())
    }

    // ─────────────────────── the main loop ───────────────────────

    fn advance(&mut self) {
        while self.outcome.is_none() && self.pending.is_none() {
            if !self.frames.is_empty() {
                self.run_frames();
                continue;
            }
            // Between effects: replace a missing Active, offer triggers, then
            // end the turn if an attack finished.
            if let Phase::Main = self.phase {
                let p = self.current;
                self.replace_active[p as usize] = false;
                if self.lost_active(p) {
                    continue;
                }
                if self.replace_active[1 - p as usize] {
                    self.replace_active[1 - p as usize] = false;
                    if self.lost_active(1 - p) {
                        continue;
                    }
                }
                if let Some(q) = self.queued.pop() {
                    self.offer_trigger(q);
                    continue;
                }
                if self.end_turn_pending {
                    self.end_turn_pending = false;
                    self.end_turn();
                    continue;
                }
                if self.next_turn_pending {
                    self.next_turn_pending = false;
                    self.start_turn(1 - p);
                    continue;
                }
            }
            match self.phase.clone() {
                Phase::Setup(p) => self.setup(p),
                Phase::Main => {
                    self.cleanse();
                    let p = self.current;
                    let options: Vec<Opt> =
                        self.legal_actions(p).into_iter().map(Opt::Action).collect();
                    self.ask(
                        Decision {
                            actor: p,
                            prompt: Prompt::Main,
                            options,
                            min: 1,
                            max: 1,
                            constraint: Constraint::None,
                            source: None,
                        },
                        Cont::Main,
                    );
                }
            }
        }
    }

    fn ask(&mut self, d: Decision, cont: Cont) {
        self.pending = Some((d, cont));
    }

    /// If player `p` has no Active Pokémon, ask for a new one or end the game.
    fn lost_active(&mut self, p: u8) -> bool {
        let pl = &self.players[p as usize];
        // The goldfish opponent never has Pokémon in play.
        if pl.active.is_some() || self.deck_sizes[p as usize] == 0 || (self.opts.goldfish && p == 1)
        {
            return false;
        }
        if pl.bench.is_empty() {
            self.outcome = Some(Outcome::Winner(1 - p));
            return true;
        }
        let options = pl.bench.iter().map(|s| Opt::Slot(s.id)).collect();
        self.ask(
            Decision {
                actor: p,
                prompt: Prompt::NewActive,
                options,
                min: 1,
                max: 1,
                constraint: Constraint::None,
                source: None,
            },
            Cont::NewActive(p),
        );
        true
    }

    // ─────────────────────── setup (rulebook p.8, p.18) ───────────────────────

    fn setup(&mut self, p: u8) {
        if self.deck_sizes[p as usize] == 0 {
            return self.after_setup(p);
        }
        let mut rng = self.rng.clone();
        let cat = self.cat.clone();
        let cards = &self.cards;
        let pl = &mut self.players[p as usize];
        loop {
            pl.deck.shuffle(&mut rng);
            for _ in 0..7 {
                if let Some(c) = pl.deck.pop() {
                    pl.hand.push(c);
                }
            }
            if pl
                .hand
                .iter()
                .any(|&c| cat.get(cards[c as usize].0).is_basic_pokemon())
            {
                break;
            }
            pl.mulligans += 1;
            pl.deck.append(&mut pl.hand);
        }
        self.rng = rng;
        let options = self.basics_in_hand(p).into_iter().map(Opt::Card).collect();
        self.ask(
            Decision {
                actor: p,
                prompt: Prompt::SetupActive,
                options,
                min: 1,
                max: 1,
                constraint: Constraint::None,
                source: None,
            },
            Cont::SetupActive(p),
        );
    }

    fn basics_in_hand(&self, p: u8) -> Vec<Inst> {
        self.players[p as usize]
            .hand
            .iter()
            .copied()
            .filter(|&c| self.info(c).is_basic_pokemon())
            .collect()
    }

    fn after_setup(&mut self, p: u8) {
        if p == 0 {
            self.phase = Phase::Setup(1);
            return;
        }
        for pl in self.players.iter_mut() {
            for _ in 0..6 {
                if let Some(c) = pl.deck.pop() {
                    pl.prizes.push(c);
                }
            }
        }
        self.phase = Phase::Main;
        self.start_turn(self.first);
    }

    // ─────────────────────── turns (rulebook p.9–14) ───────────────────────

    fn start_turn(&mut self, p: u8) {
        self.turn += 1;
        let turn = self.turn;
        self.lingering.retain(|l| l.turn >= turn);
        self.current = p;
        self.actions_this_turn = 0;
        self.attacks_this_turn = 0;
        self.second_attack = false;
        self.turn_log_start = self.log.len();
        let pl = &mut self.players[p as usize];
        pl.turns_taken += 1;
        pl.supporter_played = false;
        pl.stadium_played = false;
        pl.stadium_used = false;
        pl.energy_attached = false;
        pl.retreated = false;
        pl.groups_used.clear();
        self.log.push(Event::TurnStarted {
            player: p,
            turn: self.turn,
        });
        if self.deck_sizes[p as usize] == 0 && self.opts.goldfish {
            return self.end_turn();
        }
        if self.players[p as usize].deck.is_empty() {
            self.outcome = Some(Outcome::Winner(1 - p));
            return;
        }
        self.draw(p, 1);
    }

    fn end_turn(&mut self) {
        let p = self.current;
        if self.opts.goldfish
            && p == 0
            && self.opts.max_turns > 0
            && self.players[0].turns_taken >= self.opts.max_turns
        {
            self.outcome = Some(Outcome::Stopped);
            return;
        }
        self.powerglass(p);
        self.checkup();
        if self.outcome.is_none() {
            self.next_turn_pending = true;
        }
    }

    /// Powerglass: at the end of your turn, the Active Pokémon holding it
    /// takes a Basic Energy card from the discard pile (always worth it).
    fn powerglass(&mut self, p: u8) {
        let Some(a) = self.players[p as usize].active.as_ref() else {
            return;
        };
        if !self.has_continuous(a, |c| matches!(c, Continuous::EndOfTurnAttachFromDiscard)) {
            return;
        }
        let id = a.id;
        let pick = self.players[p as usize]
            .discard
            .iter()
            .copied()
            .find(|&e| matches!(self.info(e).kind, Kind::Energy { basic: true }));
        if let Some(e) = pick {
            let pl = &mut self.players[p as usize];
            pl.discard.retain(|&x| x != e);
            pl.slot_mut(id).unwrap().energy.push(e);
        }
    }

    /// Pokémon Checkup between turns (rulebook p.14–15): Poisoned, Burned,
    /// Asleep, Paralyzed, for both players; then Knock Outs.
    fn checkup(&mut self) {
        self.cleanse();
        let cur = self.current;
        for q in [cur, 1 - cur] {
            let Some(a) = self.players[q as usize].active.as_ref() else {
                continue;
            };
            let (c, id) = (a.cond, a.id);
            let mut c2 = c;
            if c.poisoned {
                self.place_damage(q, id, 10);
            }
            if c.burned {
                self.place_damage(q, id, 20);
                if self.flip(q) {
                    c2.burned = false;
                }
            }
            if c.rotation == Rotation::Asleep && self.flip(q) {
                c2.rotation = Rotation::Upright;
            }
            if c.rotation == Rotation::Paralyzed && q == cur && c.paralyzed_turn < self.turn {
                c2.rotation = Rotation::Upright;
            }
            if let Some(a) = self.players[q as usize].active.as_mut() {
                a.cond = c2;
            }
        }
        self.check_knockouts();
    }

    /// Flip a coin for player `p`.
    fn flip(&mut self, p: u8) -> bool {
        let heads = self.rng.random_bool(0.5);
        self.log.push(Event::CoinFlip { player: p, heads });
        heads
    }

    /// Put `amount` damage on player `p`'s Pokémon `id`, with no Weakness or
    /// Resistance (Confusion, Checkup).
    fn place_damage(&mut self, p: u8, id: SlotId, amount: u16) {
        if let Some(s) = self.players[p as usize].slot_mut(id) {
            s.damage += amount;
            self.log.push(Event::Damaged {
                player: p,
                slot: id,
                amount,
                turn: self.turn,
            });
        }
    }

    fn is_first_turn_of_first_player(&self, p: u8) -> bool {
        p == self.first && self.players[p as usize].turns_taken == 1
    }

    /// Every legal main-phase action. Identical cards in hand give one action.
    pub fn legal_actions(&self, p: u8) -> Vec<Action> {
        if self.second_attack {
            let mut out = Vec::new();
            if let Some(a) = &self.players[p as usize].active {
                let prov = self.provided(a);
                if !self.lingers(NextTurnEffect::ThisCantAttack, Some(a.id)) && !a.cond.immobile() {
                    for (n, atk) in self.info(a.top()).attacks.iter().enumerate() {
                        if can_pay(&atk.cost, &prov) {
                            out.push(Action::Attack(n as u8));
                        }
                    }
                }
            }
            out.push(Action::EndTurn);
            return out;
        }
        let pl = &self.players[p as usize];
        let mut out = Vec::new();
        let mut seen: Vec<CardIdx> = Vec::new();
        let slots: Vec<&Slot> = pl.slots().collect();
        for &c in &pl.hand {
            let ci = self.idx(c);
            if seen.contains(&ci) {
                continue;
            }
            seen.push(ci);
            let info = self.info(c);
            if info.ace_spec && self.ace_locked(p) {
                continue;
            }
            match info.kind {
                Kind::Pokemon {
                    stage: Stage::Basic,
                } => {
                    if pl.bench.len() < self.bench_limit(p) {
                        out.push(Action::PlayBasic(c));
                    }
                }
                Kind::Pokemon { .. } => {
                    if pl.turns_taken > 1 {
                        for s in &slots {
                            if self.can_evolve_onto(c, s) {
                                out.push(Action::Evolve(c, s.id));
                            }
                        }
                    }
                }
                Kind::Trainer(TrainerKind::Tool) => {
                    if info.def.is_some() {
                        for s in &slots {
                            if s.tool.is_none() {
                                out.push(Action::AttachTool(c, s.id));
                            }
                        }
                    }
                }
                Kind::Trainer(k) => {
                    let allowed = match k {
                        TrainerKind::Supporter => {
                            !pl.supporter_played && !self.is_first_turn_of_first_player(p)
                        }
                        TrainerKind::Stadium => {
                            !pl.stadium_played
                                && self.stadium.is_none_or(|s| self.info(s).name != info.name)
                        }
                        _ => true,
                    };
                    if allowed && self.trainer_playable(p, c) {
                        out.push(Action::PlayTrainer(c));
                    }
                }
                Kind::Energy { .. } => {
                    if !pl.energy_attached {
                        for s in &slots {
                            out.push(Action::AttachEnergy(c, s.id));
                        }
                    }
                }
            }
        }
        for s in &slots {
            if self.no_abilities(s) {
                continue;
            }
            let top = self.idx(s.top());
            if let Some(def) = &self.cat.get(top).def {
                for (n, a) in def.abilities.iter().enumerate() {
                    if a.trigger != Trigger::Activated {
                        continue;
                    }
                    if a.once_per_turn
                        && s.abilities_turn == self.turn
                        && s.abilities_used & (1 << n) != 0
                    {
                        continue;
                    }
                    if self.damp_in_play()
                        && a.steps.iter().any(|x| matches!(x, Step::KnockOutThis))
                    {
                        continue;
                    }
                    if a.limit_group
                        .as_ref()
                        .is_some_and(|g| pl.groups_used.contains(g))
                    {
                        continue;
                    }
                    let ctx = Ctx {
                        player: p,
                        this: Some(s.id),
                        source: Some(top),
                        ..Default::default()
                    };
                    if a.requires.iter().all(|c| self.eval(&ctx, c))
                        && self.cost_payable(&ctx, &a.cost)
                    {
                        out.push(Action::UseAbility(s.id, n as u8));
                    }
                }
            }
        }
        if let Some(st) = self.stadium {
            if !pl.stadium_used {
                if let Some(a) = self
                    .info(st)
                    .def
                    .as_ref()
                    .and_then(|d| d.abilities.iter().find(|a| a.trigger == Trigger::Activated))
                {
                    let ctx = Ctx {
                        player: p,
                        source: Some(self.idx(st)),
                        ..Default::default()
                    };
                    if a.requires.iter().all(|c| self.eval(&ctx, c))
                        && self.first_step_possible(p, &a.steps)
                    {
                        out.push(Action::UseStadium);
                    }
                }
            }
        }
        let mut seen_hand: Vec<CardIdx> = Vec::new();
        for &c in &pl.hand {
            let ci = self.idx(c);
            if seen_hand.contains(&ci) {
                continue;
            }
            seen_hand.push(ci);
            let Some(def) = &self.cat.get(ci).def else {
                continue;
            };
            for (n, a) in def.abilities.iter().enumerate() {
                if a.trigger != Trigger::FromHand || pl.bench.len() >= self.bench_limit(p) {
                    continue;
                }
                let ctx = Ctx {
                    player: p,
                    source: Some(ci),
                    ..Default::default()
                };
                if a.requires.iter().all(|r| self.eval(&ctx, r)) {
                    out.push(Action::UseHandAbility(c, n as u8));
                }
            }
        }
        if let Some(a) = &pl.active {
            if !pl.retreated
                && !a.cond.immobile()
                && !self.lingers(NextTurnEffect::CantRetreat, Some(a.id))
                && a.energy.len() >= self.retreat_cost(a)
            {
                for b in &pl.bench {
                    out.push(Action::Retreat(b.id));
                }
            }
            if !self.is_first_turn_of_first_player(p) && !a.cond.immobile() {
                let prov = self.provided(a);
                let locked = self.lingers(NextTurnEffect::ThisCantAttack, Some(a.id));
                for (n, atk) in self.info(a.top()).attacks.iter().enumerate() {
                    if locked || !can_pay(&atk.cost, &prov) {
                        continue;
                    }
                    if let Some(filter) = self.copies_benched(a.top(), n) {
                        // Night Joker: each Benched attack it can use is an action.
                        for b in &pl.bench {
                            if !self.cat.matches(self.idx(b.top()), filter) {
                                continue;
                            }
                            for m in 0..self.info(b.top()).attacks.len() {
                                if self.copies_benched(b.top(), m).is_none() {
                                    out.push(Action::CopiedAttack(b.id, m as u8));
                                }
                            }
                        }
                    } else {
                        out.push(Action::Attack(n as u8));
                    }
                }
                if !locked && self.has_continuous(a, |c| matches!(c, Continuous::UseBenchedAttacks))
                {
                    for b in &pl.bench {
                        for (n, atk) in self.info(b.top()).attacks.iter().enumerate() {
                            if can_pay(&atk.cost, &prov) {
                                out.push(Action::CopiedAttack(b.id, n as u8));
                            }
                        }
                    }
                }
            }
        }
        out.push(Action::EndTurn);
        out
    }

    fn can_evolve_onto(&self, card: Inst, s: &Slot) -> bool {
        let info = self.info(card);
        info.evolves_from.as_deref() == Some(self.info(s.top()).name.as_str())
            && ((s.entered_turn < self.turn && s.evolved_turn != self.turn)
                // Forest of Vitality: a Pokémon played this turn, from the
                // Bench or by evolving, can evolve (Chikorita → Bayleef →
                // Meganium in one turn).
                || self.evolves_same_turn(card, s))
    }

    /// Forest of Vitality: a Pokémon of the Stadium's type played this turn
    /// can evolve into one of that type, except on its owner's first turn.
    fn evolves_same_turn(&self, card: Inst, s: &Slot) -> bool {
        let Some(t) = self.stadium.and_then(|st| {
            self.info(st).def.as_ref().and_then(|d| {
                d.continuous.iter().find_map(|c| match c {
                    Continuous::EvolveSameTurn { pokemon_type } => Some(*pokemon_type),
                    _ => None,
                })
            })
        }) else {
            return false;
        };
        let p = self.current as usize;
        self.players[p].turns_taken > 1
            && self.info(card).ptype == Some(t)
            && self.info(s.top()).ptype == Some(t)
    }

    fn trainer_playable(&self, p: u8, c: Inst) -> bool {
        let Some(def) = &self.info(c).def else {
            return false;
        };
        let Some(play) = &def.play else { return false };
        if self.info(c).kind == Kind::Trainer(TrainerKind::Item)
            && self.lingers(NextTurnEffect::OpponentCantPlayItems, None)
        {
            return false;
        }
        let ctx = Ctx {
            player: p,
            source: Some(self.idx(c)),
            ..Default::default()
        };
        if !play.requires.iter().all(|r| self.eval(&ctx, r)) {
            return false;
        }
        // Costs exclude the card being played.
        let mut pl = self.players[p as usize].clone();
        pl.hand.retain(|&x| x != c);
        if !self.cost_payable_for(&pl, &ctx, &play.cost) {
            return false;
        }
        if !play.modes.is_empty() {
            return play.modes.iter().any(|m| {
                m.requires.iter().all(|r| self.eval(&ctx, r))
                    && self.first_step_possible(p, &m.steps)
            });
        }
        self.first_step_possible(p, &play.steps)
    }

    /// A card whose only effect can't happen can't be played (Switch with no
    /// Bench, Rare Candy with no valid target).
    fn first_step_possible(&self, p: u8, steps: &Steps) -> bool {
        match steps.first() {
            Some(Step::Switch {
                who: Who::You,
                may: false,
                ..
            }) => !self.players[p as usize].bench.is_empty(),
            Some(Step::Switch {
                who: Who::Opponent, ..
            }) if !self.opts.goldfish => !self.players[1 - p as usize].bench.is_empty(),
            Some(Step::MoveCounters { .. }) => {
                self.players[p as usize].slots().any(|s| s.damage > 0)
                    && self.players[1 - p as usize].active.is_some()
            }
            Some(Step::Heal { filter, .. }) => self.players[p as usize]
                .slots()
                .any(|s| self.cat.matches(self.idx(s.top()), filter)),
            Some(Step::EvolveFromHand { skip_stage_1 }) => {
                !self.evolve_from_hand_options(p, *skip_stage_1).is_empty()
            }
            _ => true,
        }
    }

    fn cost_payable(&self, ctx: &Ctx, cost: &Steps) -> bool {
        self.cost_payable_for(&self.players[ctx.player as usize], ctx, cost)
    }

    fn cost_payable_for(&self, pl: &Player, _ctx: &Ctx, cost: &Steps) -> bool {
        cost.iter().all(|s| match s {
            Step::Discard {
                from: Zone::Hand,
                filter,
                max,
                ..
            } => {
                pl.hand
                    .iter()
                    .filter(|&&c| self.cat.matches(self.idx(c), filter))
                    .count()
                    >= max.limit()
            }
            _ => true,
        })
    }

    pub fn provided(&self, s: &Slot) -> Vec<Prov> {
        let basic = self.info(s.top()).is_basic_pokemon();
        // Wild Growth on any of the owner's Pokémon.
        let doubled: Option<EnergyType> = self
            .players
            .iter()
            .find(|pl| pl.slots().any(|x| x.id == s.id))
            .and_then(|pl| {
                pl.slots()
                    .flat_map(|x| self.continuous(x))
                    .find_map(|c| match c {
                        Continuous::BasicEnergyProvidesTwo { energy_type } => Some(*energy_type),
                        _ => None,
                    })
            });
        s.energy
            .iter()
            .flat_map(|&e| {
                let twice = doubled.is_some_and(|t| {
                    self.info(e).basic_energy() && self.info(e).energy_type == Some(t)
                });
                std::iter::repeat_n(e, if twice { 2 } else { 1 })
            })
            .map(|e| {
                let on_basic = self
                    .info(e)
                    .def
                    .as_ref()
                    .and_then(|d| d.energy.as_ref())
                    .and_then(|d| d.on_basic);
                match on_basic {
                    Some(p) if basic => prov_of(p),
                    _ => self.provides(e),
                }
            })
            .collect()
    }

    /// Continuous effects acting on a Pokémon: its own (from Abilities) and
    /// those of its Tool.
    fn continuous<'a>(&'a self, s: &'a Slot) -> impl Iterator<Item = &'a Continuous> + 'a {
        [Some(s.top()).filter(|_| !self.no_abilities(s)), s.tool]
            .into_iter()
            .flatten()
            .chain(s.energy.iter().copied())
            .filter_map(|c| self.info(c).def.as_ref())
            .flat_map(|d| d.continuous.iter())
    }

    fn has_continuous(&self, s: &Slot, f: impl Fn(&Continuous) -> bool) -> bool {
        self.continuous(s).any(f)
    }

    /// Attack `n` of `card` is Night Joker; returns which Benched Pokémon it
    /// can borrow from.
    pub fn copies_benched(&self, card: Inst, n: usize) -> Option<&Filter> {
        let info = self.info(card);
        let a = info.attacks.get(n)?;
        info.def
            .as_ref()?
            .attacks
            .iter()
            .find(|x| x.name == a.name)
            .and_then(|x| match x.steps.first() {
                Some(Step::CopyBenchedAttack { filter }) => Some(filter),
                _ => None,
            })
    }

    /// Retreat Cost after effects, in Energy.
    pub fn retreat_cost(&self, s: &Slot) -> usize {
        let delta: i32 = self
            .continuous(s)
            .map(|c| match c {
                Continuous::RetreatCost { amount } => *amount as i32,
                _ => 0,
            })
            .sum();
        let skyliner = self.info(s.top()).is_basic_pokemon()
            && self.players.iter().any(|pl| {
                pl.slots().any(|x| x.id == s.id)
                    && pl.slots().any(|x| {
                        self.has_continuous(x, |k| matches!(k, Continuous::NoRetreatForYourBasics))
                    })
            });
        let ci = self.idx(s.top());
        let castle = self.stadium_continuous().any(
            |c| matches!(c, Continuous::NoRetreatFor { filter } if self.cat.matches(ci, filter)),
        );
        if skyliner || castle {
            return 0;
        }
        (self.info(s.top()).retreat as i32 + delta).max(0) as usize
    }

    /// The Stadium in play's always-on effects.
    fn stadium_continuous(&self) -> impl Iterator<Item = &Continuous> + '_ {
        self.stadium
            .and_then(|st| self.info(st).def.as_ref())
            .into_iter()
            .flat_map(|d| d.continuous.iter())
    }

    /// HP after effects.
    pub fn max_hp(&self, s: &Slot) -> u16 {
        let stage = self.info(s.top()).stage();
        let stadium: i32 = self
            .stadium_continuous()
            .map(|c| match c {
                Continuous::HpForStage { amount, stage: st } if stage == Some(*st) => {
                    *amount as i32
                }
                _ => 0,
            })
            .sum();
        let delta: i32 = stadium
            + self
                .continuous(s)
                .map(|c| match c {
                    Continuous::Hp {
                        amount,
                        pokemon_type,
                    } if pokemon_type.is_none_or(|t| self.info(s.top()).ptype == Some(t)) => {
                        *amount as i32
                    }
                    _ => 0,
                })
                .sum::<i32>();
        (self.info(s.top()).hp as i32 + delta).max(0) as u16
    }

    pub fn provides(&self, e: Inst) -> Prov {
        let info = self.info(e);
        if let Some(t) = info.energy_type {
            return Prov::Type(t);
        }
        match info
            .def
            .as_ref()
            .and_then(|d| d.energy.as_ref())
            .map(|e| e.provides)
        {
            Some(p) => prov_of(p),
            // An unimplemented Special Energy counts as Colorless (flagged in coverage).
            None => Prov::Type(EnergyType::Colorless),
        }
    }

    // ─────────────────────── answering ───────────────────────

    fn dispatch(&mut self, cont: Cont, chosen: Vec<Opt>) {
        match cont {
            Cont::SetupActive(p) => {
                let Opt::Card(c) = chosen[0] else {
                    unreachable!()
                };
                let pl = &mut self.players[p as usize];
                pl.hand.retain(|&x| x != c);
                let slot = self.new_slot(c, 0);
                self.log.push(Event::PutInPlay {
                    player: p,
                    slot: slot.id,
                    card: self.idx(c),
                });
                self.players[p as usize].active = Some(slot);
                let options: Vec<Opt> = self.basics_in_hand(p).into_iter().map(Opt::Card).collect();
                if options.is_empty() {
                    return self.after_setup(p);
                }
                let max = options.len().min(5);
                self.ask(
                    Decision {
                        actor: p,
                        prompt: Prompt::SetupBench,
                        options,
                        min: 0,
                        max,
                        constraint: Constraint::None,
                        source: None,
                    },
                    Cont::SetupBench(p),
                );
            }
            Cont::SetupBench(p) => {
                for o in chosen {
                    let Opt::Card(c) = o else { unreachable!() };
                    self.players[p as usize].hand.retain(|&x| x != c);
                    let slot = self.new_slot(c, 0);
                    self.log.push(Event::PutInPlay {
                        player: p,
                        slot: slot.id,
                        card: self.idx(c),
                    });
                    self.players[p as usize].bench.push(slot);
                }
                self.after_setup(p);
            }
            Cont::NewActive(p) => {
                let Opt::Slot(id) = chosen[0] else {
                    unreachable!()
                };
                self.promote(p, id);
            }
            Cont::Main => {
                let Opt::Action(a) = chosen[0] else {
                    unreachable!()
                };
                self.actions_this_turn += 1;
                if self.actions_this_turn > MAX_ACTIONS_PER_TURN {
                    self.outcome = Some(Outcome::Unsupported("action limit per turn".into()));
                    return;
                }
                self.act(a);
            }
            Cont::Step(st) => {
                let f = self.frames.last().expect("a step is waiting");
                let (steps, pc, ctx) = (f.steps.clone(), f.pc, f.ctx);
                let flow = self.resume(&steps[pc], ctx, st, chosen);
                self.apply_flow(flow);
            }
            Cont::Triggered { slot, ability } => {
                if chosen[0] == Opt::Yes {
                    let p = self.current;
                    self.use_ability(p, slot, ability);
                }
            }
            Cont::SeekInspiration { slot, card } => {
                let Opt::Mode(m) = chosen[0] else {
                    unreachable!()
                };
                let p = self.current;
                self.start_attack(p, slot, card, m);
            }
            Cont::Mode { inst } => {
                let Opt::Mode(m) = chosen[0] else {
                    unreachable!()
                };
                let def = self.info(inst).def.clone().unwrap();
                let steps = def.play.as_ref().unwrap().modes[m as usize].steps.clone();
                let p = self.current;
                self.push_effect(
                    steps,
                    Ctx {
                        player: p,
                        source: Some(self.idx(inst)),
                        ..Default::default()
                    },
                    Done::Trainer(inst),
                );
            }
            Cont::RetreatEnergy { to } => {
                let p = self.current;
                let pl = &mut self.players[p as usize];
                let a = pl.active.as_mut().unwrap();
                for o in chosen {
                    let Opt::Card(e) = o else { unreachable!() };
                    a.energy.retain(|&x| x != e);
                    pl.discard.push(e);
                }
                self.finish_retreat(p, to);
            }
        }
    }

    fn act(&mut self, a: Action) {
        let p = self.current;
        match a {
            Action::PlayBasic(c) => {
                self.players[p as usize].hand.retain(|&x| x != c);
                let slot = self.new_slot(c, self.turn);
                let id = slot.id;
                self.players[p as usize].bench.push(slot);
                self.benched_during_turn(p, id);
                self.log.push(Event::PutInPlay {
                    player: p,
                    slot: id,
                    card: self.idx(c),
                });
                self.queue_trigger(p, id, c, Trigger::OnPlayToBench);
            }
            Action::Evolve(c, slot) => self.evolve(p, c, slot),
            Action::PlayTrainer(c) => self.play_trainer(p, c),
            Action::AttachTool(c, slot) => {
                self.players[p as usize].hand.retain(|&x| x != c);
                self.players[p as usize].slot_mut(slot).unwrap().tool = Some(c);
                self.log.push(Event::PlayedTrainer {
                    player: p,
                    card: self.idx(c),
                });
            }
            Action::AttachEnergy(c, slot) => {
                let pl = &mut self.players[p as usize];
                pl.hand.retain(|&x| x != c);
                pl.energy_attached = true;
                pl.slot_mut(slot).unwrap().energy.push(c);
                self.log.push(Event::AttachedEnergy {
                    player: p,
                    slot,
                    card: self.idx(c),
                    from_hand: true,
                });
                let trig = self
                    .info(c)
                    .def
                    .as_ref()
                    .and_then(|d| d.energy.as_ref())
                    .and_then(|e| e.on_attach_from_hand.clone());
                if let Some(t) = trig {
                    let ctx = Ctx {
                        player: p,
                        source: Some(self.idx(c)),
                        attach_target: Some(slot),
                        ..Default::default()
                    };
                    if t.requires.iter().all(|r| self.eval(&ctx, r)) {
                        self.push_effect(t.steps, ctx, Done::Nothing);
                    }
                }
            }
            Action::UseAbility(slot, n) => self.use_ability(p, slot, n),
            Action::UseStadium => {
                let st = self.stadium.expect("stadium in play");
                let a = self
                    .info(st)
                    .def
                    .as_ref()
                    .and_then(|d| d.abilities.iter().find(|a| a.trigger == Trigger::Activated))
                    .expect("stadium action")
                    .clone();
                self.players[p as usize].stadium_used = true;
                let ctx = Ctx {
                    player: p,
                    source: Some(self.idx(st)),
                    ..Default::default()
                };
                self.push_effect(a.steps.clone(), ctx, Done::Nothing);
            }
            Action::UseHandAbility(card, n) => {
                let a = self
                    .cat
                    .ability(self.idx(card), n as usize)
                    .unwrap()
                    .clone();
                let c = self.ctxs.len();
                self.ctxs.push(Ctx {
                    player: p,
                    source: Some(self.idx(card)),
                    hand_card: Some(card),
                    ..Default::default()
                });
                self.frames.push(Frame {
                    steps: a.steps.clone(),
                    pc: 0,
                    ctx: c,
                    root: true,
                    done: Done::Nothing,
                });
            }
            Action::Retreat(to) => {
                self.players[p as usize].retreated = true;
                let a = self.players[p as usize].active.as_ref().unwrap();
                let cost = self.retreat_cost(a);
                if cost == 0 {
                    return self.finish_retreat(p, to);
                }
                if a.energy.len() == cost {
                    let pl = &mut self.players[p as usize];
                    let e: Vec<Inst> = pl.active.as_mut().unwrap().energy.drain(..).collect();
                    pl.discard.extend(e);
                    return self.finish_retreat(p, to);
                }
                let options = a.energy.iter().map(|&e| Opt::Card(e)).collect();
                self.ask(
                    Decision {
                        actor: p,
                        prompt: Prompt::RetreatEnergy,
                        options,
                        min: cost,
                        max: cost,
                        constraint: Constraint::None,
                        source: None,
                    },
                    Cont::RetreatEnergy { to },
                );
            }
            Action::Attack(_) | Action::CopiedAttack(..) if self.confused_attack_fails(p) => {}
            Action::Attack(n) => {
                let a = self.players[p as usize].active.as_ref().unwrap();
                let (slot, top) = (a.id, a.top());
                self.start_attack(p, slot, top, n);
            }
            Action::CopiedAttack(from, n) => {
                let pl = &self.players[p as usize];
                let slot = pl.active.as_ref().unwrap().id;
                let top = pl.slot(from).unwrap().top();
                self.start_attack(p, slot, top, n);
            }
            Action::EndTurn => self.end_turn(),
        }
    }

    /// A Confused Active Pokémon flips before attacking. On tails the attack
    /// doesn't happen, it takes 30 damage, and the turn ends.
    fn confused_attack_fails(&mut self, p: u8) -> bool {
        let a = self.players[p as usize].active.as_ref().unwrap();
        if a.cond.rotation != Rotation::Confused {
            return false;
        }
        let id = a.id;
        if self.flip(p) {
            return false;
        }
        self.log.push(Event::ConfusedAttackFailed {
            player: p,
            slot: id,
        });
        self.place_damage(p, id, 30);
        self.check_knockouts();
        if self.outcome.is_none() {
            self.end_turn_pending = true;
        }
        true
    }

    /// Attack `n` of card `top`, used by Pokémon `slot`.
    fn start_attack(&mut self, p: u8, slot: SlotId, top: Inst, n: u8) {
        if self.seek_inspiration(p, slot, top, n) {
            return;
        }
        {
            {
                let info = self.info(top);
                let atk = &info.attacks[n as usize];
                let steps = info
                    .def
                    .as_ref()
                    .and_then(|d| d.attacks.iter().find(|x| x.name == atk.name))
                    .map(|x| x.steps.clone())
                    .unwrap_or_else(|| Arc::from(Vec::new()));
                let ctx = Ctx {
                    player: p,
                    this: Some(slot),
                    source: Some(self.idx(top)),
                    is_attack: true,
                    damage: atk.base,
                    ..Default::default()
                };
                let card = self.idx(top);
                self.push_effect(
                    steps,
                    ctx,
                    Done::Attack {
                        slot,
                        card,
                        attack: n,
                    },
                );
            }
        }
    }

    /// Seek Inspiration (rulebook: "use it as this attack"): discard the top
    /// card of the deck; a Pokémon without a Rule Box lends 1 of its attacks,
    /// cost ignored. Returns false when attack `n` isn't Seek Inspiration.
    fn seek_inspiration(&mut self, p: u8, slot: SlotId, top: Inst, n: u8) -> bool {
        let info = self.info(top);
        let atk = &info.attacks[n as usize];
        let seeks = info.def.as_ref().is_some_and(|d| {
            d.attacks.iter().any(|x| {
                x.name == atk.name && matches!(x.steps.first(), Some(Step::SeekInspiration))
            })
        });
        if !seeks {
            return false;
        }
        let card = self.idx(top);
        let Some(c) = self.players[p as usize].deck.pop() else {
            self.push_effect(
                Arc::from(Vec::new()),
                Ctx {
                    player: p,
                    this: Some(slot),
                    is_attack: true,
                    ..Default::default()
                },
                Done::Attack {
                    slot,
                    card,
                    attack: n,
                },
            );
            return true;
        };
        self.players[p as usize].discard.push(c);
        self.log.push(Event::DiscardedTop {
            player: p,
            card: self.idx(c),
        });
        let ci = self.info(c);
        let lends =
            matches!(ci.kind, Kind::Pokemon { .. }) && !ci.rule_box && !ci.attacks.is_empty();
        if !lends {
            self.push_effect(
                Arc::from(Vec::new()),
                Ctx {
                    player: p,
                    this: Some(slot),
                    is_attack: true,
                    ..Default::default()
                },
                Done::Attack {
                    slot,
                    card,
                    attack: n,
                },
            );
            return true;
        }
        if ci.attacks.len() == 1 {
            self.start_attack(p, slot, c, 0);
            return true;
        }
        let options = (0..ci.attacks.len()).map(|i| Opt::Mode(i as u8)).collect();
        self.ask(
            Decision {
                actor: p,
                prompt: Prompt::CopyAttack,
                options,
                min: 1,
                max: 1,
                constraint: Constraint::None,
                source: Some(self.idx(c)),
            },
            Cont::SeekInspiration { slot, card: c },
        );
        true
    }

    fn finish_retreat(&mut self, p: u8, to: SlotId) {
        self.swap_active(p, to);
    }

    /// Switch the Active Pokémon with Benched Pokémon `to`.
    fn swap_active(&mut self, p: u8, to: SlotId) {
        let pl = &mut self.players[p as usize];
        let i = pl
            .bench
            .iter()
            .position(|s| s.id == to)
            .expect("bench slot");
        let mut old = pl.active.take().unwrap();
        // Going to the Bench removes Special Conditions and effects of attacks.
        old.cond = Conditions::default();
        let old_id = old.id;
        self.lingering.retain(|l| l.slot != Some(old_id));
        let pl = &mut self.players[p as usize];
        let new = std::mem::replace(&mut pl.bench[i], old);
        pl.active = Some(new);
        self.log.push(Event::BecameActive {
            player: p,
            slot: to,
            turn: self.turn,
        });
    }

    fn promote(&mut self, p: u8, id: SlotId) {
        let pl = &mut self.players[p as usize];
        let i = pl
            .bench
            .iter()
            .position(|s| s.id == id)
            .expect("bench slot");
        pl.active = Some(pl.bench.remove(i));
        self.log.push(Event::BecameActive {
            player: p,
            slot: id,
            turn: self.turn,
        });
    }

    fn evolve(&mut self, p: u8, c: Inst, slot: SlotId) {
        let turn = self.turn;
        let pl = &mut self.players[p as usize];
        pl.hand.retain(|&x| x != c);
        let s = pl.slot_mut(slot).unwrap();
        s.stack.push(c);
        s.evolved_turn = turn;
        // Evolving removes Special Conditions and effects of attacks.
        s.cond = Conditions::default();
        self.lingering.retain(|l| l.slot != Some(slot));
        self.log.push(Event::Evolved {
            player: p,
            slot,
            card: self.idx(c),
        });
        self.queue_trigger(p, slot, c, Trigger::OnEvolveFromHand);
    }

    fn queue_trigger(&mut self, p: u8, slot: SlotId, c: Inst, t: Trigger) {
        if let Some(n) = self.cat.triggered(self.idx(c), t) {
            self.queued.push(Queued {
                player: p,
                slot,
                ability: n as u8,
            });
        }
    }

    fn offer_trigger(&mut self, q: Queued) {
        let pl = &self.players[q.player as usize];
        let Some(s) = pl.slot(q.slot) else { return };
        let top = self.idx(s.top());
        let a = self.cat.ability(top, q.ability as usize).unwrap();
        let used = a.once_per_turn
            && s.abilities_turn == self.turn
            && s.abilities_used & (1 << q.ability) != 0;
        let blocked = self.no_abilities(s)
            || a.limit_group
                .as_ref()
                .is_some_and(|g| pl.groups_used.contains(g));
        let ctx = Ctx {
            player: q.player,
            this: Some(q.slot),
            source: Some(top),
            ..Default::default()
        };
        if used
            || blocked
            || !a.requires.iter().all(|r| self.eval(&ctx, r))
            || !self.cost_payable(&ctx, &a.cost)
        {
            return;
        }
        self.ask(
            Decision {
                actor: q.player,
                prompt: Prompt::UseTriggered,
                options: vec![Opt::Yes, Opt::No],
                min: 1,
                max: 1,
                constraint: Constraint::None,
                source: Some(top),
            },
            Cont::Triggered {
                slot: q.slot,
                ability: q.ability,
            },
        );
    }

    fn use_ability(&mut self, p: u8, slot: SlotId, n: u8) {
        let turn = self.turn;
        let top = {
            let s = self.players[p as usize].slot_mut(slot).unwrap();
            if s.abilities_turn != turn {
                s.abilities_turn = turn;
                s.abilities_used = 0;
            }
            s.abilities_used |= 1 << n;
            s.top()
        };
        let a = self.cat.ability(self.idx(top), n as usize).unwrap().clone();
        if let Some(g) = &a.limit_group {
            self.players[p as usize].groups_used.push(g.clone());
        }
        self.log.push(Event::UsedAbility {
            player: p,
            slot,
            card: self.idx(top),
            ability: n,
        });
        let ctx = Ctx {
            player: p,
            this: Some(slot),
            source: Some(self.idx(top)),
            ..Default::default()
        };
        let c = self.ctxs.len();
        self.ctxs.push(ctx);
        self.frames.push(Frame {
            steps: a.steps.clone(),
            pc: 0,
            ctx: c,
            root: true,
            done: Done::Nothing,
        });
        if !a.cost.is_empty() {
            self.frames.push(Frame {
                steps: a.cost.clone(),
                pc: 0,
                ctx: c,
                root: false,
                done: Done::Nothing,
            });
        }
    }

    fn play_trainer(&mut self, p: u8, c: Inst) {
        let pl = &mut self.players[p as usize];
        pl.hand.retain(|&x| x != c);
        pl.limbo.push(c);
        let kind = self.info(c).kind;
        if kind == Kind::Trainer(TrainerKind::Supporter) {
            self.players[p as usize].supporter_played = true;
        }
        if kind == Kind::Trainer(TrainerKind::Stadium) {
            self.players[p as usize].stadium_played = true;
        }
        self.log.push(Event::PlayedTrainer {
            player: p,
            card: self.idx(c),
        });
        let play = self.info(c).def.as_ref().unwrap().play.clone().unwrap();
        let ctx = Ctx {
            player: p,
            source: Some(self.idx(c)),
            ..Default::default()
        };
        if !play.modes.is_empty() {
            let options = play
                .modes
                .iter()
                .enumerate()
                .filter(|(_, m)| {
                    m.requires.iter().all(|r| self.eval(&ctx, r))
                        && self.first_step_possible(p, &m.steps)
                })
                .map(|(i, _)| Opt::Mode(i as u8))
                .collect();
            return self.ask(
                Decision {
                    actor: p,
                    prompt: Prompt::Mode,
                    options,
                    min: 1,
                    max: 1,
                    constraint: Constraint::None,
                    source: Some(self.idx(c)),
                },
                Cont::Mode { inst: c },
            );
        }
        let cid = self.ctxs.len();
        self.ctxs.push(ctx);
        self.frames.push(Frame {
            steps: play.steps.clone(),
            pc: 0,
            ctx: cid,
            root: true,
            done: Done::Trainer(c),
        });
        if !play.cost.is_empty() {
            self.frames.push(Frame {
                steps: play.cost.clone(),
                pc: 0,
                ctx: cid,
                root: false,
                done: Done::Nothing,
            });
        }
    }

    fn push_effect(&mut self, steps: Steps, ctx: Ctx, done: Done) {
        let c = self.ctxs.len();
        self.ctxs.push(ctx);
        self.frames.push(Frame {
            steps,
            pc: 0,
            ctx: c,
            root: true,
            done,
        });
    }

    fn new_slot(&mut self, c: Inst, turn: u16) -> Slot {
        let id = self.next_slot;
        self.next_slot += 1;
        Slot {
            id,
            stack: vec![c],
            energy: vec![],
            tool: None,
            damage: 0,
            entered_turn: turn,
            evolved_turn: 0,
            abilities_used: 0,
            abilities_turn: 0,
            cond: Conditions::default(),
        }
    }

    fn draw(&mut self, p: u8, n: usize) -> usize {
        let pl = &mut self.players[p as usize];
        let k = n.min(pl.deck.len());
        for _ in 0..k {
            let c = pl.deck.pop().unwrap();
            pl.hand.push(c);
        }
        if k > 0 {
            self.log.push(Event::Drew {
                player: p,
                n: k as u8,
            });
        }
        k
    }

    fn shuffle(&mut self, p: u8) {
        let mut rng = self.rng.clone();
        self.players[p as usize].deck.shuffle(&mut rng);
        self.rng = rng;
    }

    // ─────────────────────── the interpreter ───────────────────────

    fn run_frames(&mut self) {
        while self.pending.is_none() && self.outcome.is_none() {
            let Some(f) = self.frames.last() else { return };
            if f.pc >= f.steps.len() {
                let f = self.frames.pop().unwrap();
                if f.root {
                    let ctx = self.ctxs.pop().unwrap();
                    self.finish(f.done, ctx);
                }
                continue;
            }
            let (steps, pc, ctx) = (f.steps.clone(), f.pc, f.ctx);
            let flow = self.begin(&steps[pc], ctx);
            self.apply_flow(flow);
        }
    }

    fn apply_flow(&mut self, flow: Flow) {
        match flow {
            Flow::Next => self.frames.last_mut().unwrap().pc += 1,
            Flow::Ask(d, st) => self.ask(d, Cont::Step(st)),
            Flow::Push(steps) => {
                let f = self.frames.last_mut().unwrap();
                f.pc += 1;
                let ctx = f.ctx;
                self.frames.push(Frame {
                    steps,
                    pc: 0,
                    ctx,
                    root: false,
                    done: Done::Nothing,
                });
            }
            Flow::Fail(e) => self.outcome = Some(Outcome::Unsupported(e)),
        }
    }

    fn finish(&mut self, done: Done, ctx: Ctx) {
        let p = ctx.player as usize;
        // An Ability or Trainer can place damage counters; attacks check
        // their own Knock Outs before the turn ends.
        let attack = matches!(done, Done::Attack { .. });
        // Anything still held goes to the discard pile.
        for c in ctx.selection {
            self.players[p].limbo.retain(|&x| x != c);
            self.players[p].discard.push(c);
        }
        match done {
            Done::Nothing => {}
            Done::Trainer(c) => {
                let pl = &mut self.players[p];
                pl.limbo.retain(|&x| x != c);
                if self.info(c).kind == Kind::Trainer(TrainerKind::Stadium) {
                    if let Some(old) = self.stadium.replace(c) {
                        let owner = self.cards[old as usize].1 as usize;
                        self.players[owner].discard.push(old);
                    }
                } else {
                    self.players[p].discard.push(c);
                }
            }
            Done::Attack { slot, card, attack } => {
                for (q, s, e) in std::mem::take(&mut self.boomerang) {
                    let pl = &mut self.players[q as usize];
                    if pl.slot(s).is_some() && pl.discard.contains(&e) {
                        pl.discard.retain(|&x| x != e);
                        pl.slot_mut(s).unwrap().energy.push(e);
                    }
                }
                self.log.push(Event::Attacked {
                    player: ctx.player,
                    slot,
                    card,
                    attack,
                    damage: ctx.damage,
                    turn: self.turn,
                });
                if !ctx.damage_done {
                    self.damage_defender(ctx.player, slot, ctx.damage);
                }
                self.pierce = false;
                self.check_knockouts();
                self.attacks_this_turn += 1;
                if self.outcome.is_none() {
                    if self.attacks_this_turn == 1 && self.festival_lead(ctx.player, slot) {
                        self.second_attack = true;
                    } else {
                        self.end_turn_pending = true;
                    }
                }
            }
        }
        if !attack && self.outcome.is_none() {
            self.check_knockouts();
        }
    }

    // ─────────────────────── damage and Knock Outs (rulebook p.13, p.20) ───────────────────────

    /// Put an attack's damage on the opponent's Active Pokémon: apply
    /// Weakness (×2), then Resistance, and place nothing if 0 or less.
    /// `damage` already includes the attacker's own modifiers (steps 1–2).
    /// Place attack context `c`'s damage on the Defending Pokémon, once.
    fn place_attack_damage(&mut self, c: usize) {
        self.ctxs[c].damage_done = true;
        let ctx = &self.ctxs[c];
        let (p, attacker, damage) = (ctx.player, ctx.this.unwrap_or_default(), ctx.damage);
        self.damage_defender(p, attacker, damage);
    }

    fn damage_defender(&mut self, p: u8, attacker: SlotId, damage: u16) {
        if let Some(def) = &self.players[1 - p as usize].active {
            let target = def.id;
            self.attack_damage(p, attacker, target, damage);
        }
    }

    /// Attack damage from player `p`'s Pokémon `attacker` to the opponent's
    /// Pokémon `target`. Weakness and Resistance apply only to the Active
    /// Pokémon; Benched Pokémon may be protected (Tera, Flower Curtain).
    fn attack_damage(&mut self, p: u8, attacker: SlotId, target: SlotId, damage: u16) {
        if damage == 0 {
            return;
        }
        let o = 1 - p as usize;
        let active = self.players[o]
            .active
            .as_ref()
            .is_some_and(|a| a.id == target);
        let Some(def) = self.players[o].slots().find(|s| s.id == target) else {
            return;
        };
        let dinfo = self.info(def.top());
        // Demolish: no Weakness, Resistance or effects on the Defending Pokémon.
        let pierce =
            active && (self.pierce || self.ctxs.last().is_some_and(|c| c.is_attack && c.pierce));
        if !pierce && self.lingers(NextTurnEffect::ThisPreventAttacks, Some(target)) {
            return;
        }
        let atk_slot = self.players[p as usize].slots().find(|s| s.id == attacker);
        let ainfo = atk_slot.map(|s| self.info(s.top()));
        let attacker_ex = ainfo.is_some_and(|i| i.ex);
        let attacker_ability = ainfo.is_some_and(|i| !i.abilities.is_empty());
        if !pierce
            && ((attacker_ex
                && self.has_continuous(def, |c| matches!(c, Continuous::PreventDamageFromEx)))
                || (attacker_ability
                    && self.has_continuous(def, |c| {
                        matches!(c, Continuous::PreventDamageFromAbilityPokemon)
                    })))
        {
            return;
        }
        let full_hp = def.damage == 0;
        let survives = self.has_continuous(def, |c| matches!(c, Continuous::SurviveAtFullHp));
        let durable = self.has_continuous(def, |c| matches!(c, Continuous::SurviveOnHeads));
        let def_left = i32::from(self.max_hp(def)) - i32::from(def.damage);
        let def_hp = self.max_hp(def);
        // Step 2: effects on the attacking Pokémon that add damage to the
        // opponent's Active Pokémon.
        let bonus: i32 = match (active, atk_slot) {
            (true, Some(s)) => self
                .continuous(s)
                .map(|c| match c {
                    Continuous::AttackBonus {
                        amount,
                        holder,
                        attacker_type,
                        defender_ex,
                        defender_has_ability,
                        no_rule_box,
                        holder_poisoned,
                    } => {
                        let i = self.info(s.top());
                        let ok = holder.as_ref().is_none_or(|h| *h == i.name)
                            && (!no_rule_box || !i.rule_box)
                            && (!holder_poisoned || s.cond.poisoned)
                            && attacker_type.is_none_or(|t| i.ptype == Some(t))
                            && (!defender_ex || dinfo.ex)
                            && (!defender_has_ability || !dinfo.abilities.is_empty());
                        if ok {
                            i32::from(*amount)
                        } else {
                            0
                        }
                    }
                    _ => 0,
                })
                .sum(),
            _ => 0,
        };
        let this_turn: i32 = match (active, atk_slot) {
            (true, Some(s)) => {
                let ainfo = self.info(s.top());
                self.lingering
                    .iter()
                    .filter(|l| l.turn == self.turn && l.slot.is_none())
                    .map(|l| match l.effect {
                        NextTurnEffect::AttacksDoMore {
                            amount,
                            defender_ex,
                            no_rule_box,
                        } if (!defender_ex || dinfo.ex) && (!no_rule_box || !ainfo.rule_box) => {
                            i32::from(amount)
                        }
                        _ => 0,
                    })
                    .sum()
            }
            _ => 0,
        };
        let bonus = bonus + this_turn;
        if !active && self.bench_shielded(o as u8, target) {
            return;
        }
        let less = self
            .lingering
            .iter()
            .filter(|l| l.turn == self.turn && l.slot == Some(target))
            .map(|l| match l.effect {
                NextTurnEffect::ThisTakesLess { amount } => i32::from(amount),
                NextTurnEffect::TakesMore { amount } => -i32::from(amount),
                _ => 0,
            })
            .sum::<i32>();
        // Growl: the attacker's attacks do less (before Weakness).
        let deals_less: i32 = self
            .lingering
            .iter()
            .filter(|l| l.turn == self.turn && l.slot == Some(attacker))
            .map(|l| match l.effect {
                NextTurnEffect::DealsLess { amount } => i32::from(amount),
                _ => 0,
            })
            .sum();
        let mut d = (i32::from(damage) + bonus - deals_less).max(0);
        if active && !pierce {
            let atype = self.players[p as usize]
                .slots()
                .find(|s| s.id == attacker)
                .and_then(|s| self.info(s.top()).ptype);
            // Fairy Zone and similar effects replace the printed Weakness.
            let weakness = self.players[p as usize]
                .slots()
                .flat_map(|s| self.continuous(s))
                .find_map(|c| match c {
                    Continuous::OpponentWeakness { of, becomes } if dinfo.ptype == Some(*of) => {
                        Some(*becomes)
                    }
                    _ => None,
                })
                .or(dinfo.weakness);
            if atype.is_some() && weakness == atype {
                d *= 2;
            }
            if let Some((t, amount)) = dinfo.resistance {
                if Some(t) == atype {
                    d -= i32::from(amount);
                }
            }
        } else if !active {
            // Benched only: a piercing attack on the Active Pokémon skips
            // Weakness, not this.
            let curtain = !dinfo.rule_box
                && self.players[o].slots().any(|s| {
                    self.has_continuous(s, |c| {
                        matches!(c, Continuous::ProtectBenchedWithoutRuleBox)
                    })
                });
            if dinfo.tera || curtain {
                return;
            }
        }
        // Step 5: effects on the Defending Pokémon.
        if !pierce {
            d -= less;
        }
        if d <= 0 {
            return;
        }
        // Resolute Heart: survive at 10 HP from full HP.
        if survives && full_hp && d >= i32::from(def_hp) {
            d = i32::from(def_hp) - 10;
        }
        if durable && d >= def_left && def_left > 10 && self.flip(o as u8) {
            d = def_left - 10;
        }
        self.place_damage(o as u8, target, d as u16);
    }

    /// Whether Battle Cage stops damage counters from the opponent's
    /// effects landing on player `q`'s Pokémon `id`.
    fn counters_blocked(&self, q: u8, id: SlotId) -> bool {
        self.battle_cage() && self.players[q as usize].bench.iter().any(|s| s.id == id)
    }

    /// A Stadium that keeps the opponent's damage counters off Benched
    /// Pokémon is in play.
    fn battle_cage(&self) -> bool {
        self.stadium.is_some_and(|st| {
            self.info(st).def.as_ref().is_some_and(|d| {
                d.continuous
                    .iter()
                    .any(|c| matches!(c, Continuous::PreventBenchCounters))
            })
        })
    }

    /// Put damage counters from player `p`'s effect on the opponent's Pokémon.
    fn opponent_counters(&mut self, p: u8, id: SlotId, amount: u16) {
        let o = 1 - p;
        let attack = self.ctxs.last().is_some_and(|c| c.is_attack);
        if self.counters_blocked(o, id)
            || (attack && (self.attack_effects_blocked(id) || self.bench_shielded(o, id)))
        {
            return;
        }
        self.place_damage(o, id, amount);
    }

    /// An effect of `effect` is active this turn (for Pokémon `slot`, if given).
    fn lingers(&self, effect: NextTurnEffect, slot: Option<SlotId>) -> bool {
        self.lingering.iter().any(|l| {
            l.turn == self.turn && l.effect == effect && (slot.is_none() || l.slot == slot)
        })
    }

    /// Effects of attacks done to Pokémon `id` are prevented.
    fn attack_effects_blocked(&self, id: SlotId) -> bool {
        self.lingers(NextTurnEffect::ThisPreventAttacks, Some(id))
            || self
                .players
                .iter()
                .flat_map(|pl| pl.slots())
                .find(|s| s.id == id)
                .is_some_and(|s| {
                    self.has_continuous(s, |c| matches!(c, Continuous::PreventAttackEffects))
                })
    }

    /// Player `p` can't play ACE SPEC cards from their hand: the opponent
    /// has a Pokémon with ACE Nullifier and a Tool attached.
    fn ace_locked(&self, p: u8) -> bool {
        self.players[1 - p as usize].slots().any(|s| {
            s.tool.is_some()
                && self.has_continuous(s, |c| matches!(c, Continuous::OpponentNoAceSpecWithTool))
        })
    }

    /// The Pokémon has no Abilities: Legendary Pyroduct for Evolution
    /// Pokémon, an opponent's or your own Active Initialization for Pokémon
    /// with a Rule Box (except Future Pokémon).
    pub fn no_abilities(&self, s: &Slot) -> bool {
        let info = self.info(s.top());
        let has = |c: Inst, f: fn(&Continuous) -> bool| {
            self.info(c)
                .def
                .as_ref()
                .is_some_and(|d| d.continuous.iter().any(f))
        };
        let ci = self.idx(s.top());
        if self.stadium_continuous().any(
            |c| matches!(c, Continuous::NoAbilitiesFor { filter } if self.cat.matches(ci, filter)),
        ) {
            return true;
        }
        let evolution = matches!(info.stage(), Some(Stage::Stage1 | Stage::Stage2));
        if evolution
            && self
                .stadium
                .is_some_and(|st| has(st, |c| matches!(c, Continuous::NoAbilitiesForEvolution)))
        {
            return true;
        }
        info.rule_box
            && !info.future
            && self
                .players
                .iter()
                .filter_map(|pl| pl.active.as_ref())
                .any(|a| {
                    has(a.top(), |c| {
                        matches!(c, Continuous::NoRuleBoxAbilitiesWhileActive)
                    })
                })
    }

    /// Blowtorch: the Pokémon Tools and Special Energy attached to player
    /// `q`'s Pokémon.
    fn blowtorch_targets(&self, q: u8) -> Vec<Inst> {
        self.players[q as usize]
            .slots()
            .flat_map(|s| s.tool.into_iter().chain(s.energy.iter().copied()))
            .filter(|&x| {
                let i = self.info(x);
                i.kind == Kind::Trainer(TrainerKind::Tool) || !i.basic_energy()
            })
            .collect()
    }

    /// Festival Lead: Pokémon `slot` is still player `p`'s Active, has the
    /// Ability, and Festival Grounds is in play.
    fn festival_lead(&self, p: u8, slot: SlotId) -> bool {
        let grounds = self
            .stadium
            .is_some_and(|st| self.info(st).name == "Festival Grounds");
        grounds
            && self.players[p as usize].active.as_ref().is_some_and(|a| {
                a.id == slot && self.has_continuous(a, |c| matches!(c, Continuous::FestivalLead))
            })
    }

    /// Festival Grounds: Pokémon with Energy attached have no Special
    /// Conditions.
    fn conditions_blocked(&self, s: &Slot) -> bool {
        !s.energy.is_empty()
            && self.stadium.is_some_and(|st| {
                self.info(st).def.as_ref().is_some_and(|d| {
                    d.continuous
                        .iter()
                        .any(|c| matches!(c, Continuous::NoConditionsWithEnergy))
                })
            })
    }

    /// Clear Special Conditions that Festival Grounds prevents.
    fn cleanse(&mut self) {
        for q in 0..2 {
            let clear = self.players[q]
                .active
                .as_ref()
                .is_some_and(|a| self.conditions_blocked(a));
            if clear {
                if let Some(a) = self.players[q].active.as_mut() {
                    a.cond = Default::default();
                }
            }
        }
    }

    /// Spherical Shield on player `q`'s side protects Benched Pokémon `id`
    /// from the opponent's attacks.
    fn bench_shielded(&self, q: u8, id: SlotId) -> bool {
        let pl = &self.players[q as usize];
        pl.bench.iter().any(|s| s.id == id)
            && pl
                .slots()
                .any(|s| self.has_continuous(s, |c| matches!(c, Continuous::ProtectBenched)))
    }

    /// A Pokémon in play has Damp.
    fn damp_in_play(&self) -> bool {
        self.players
            .iter()
            .flat_map(|pl| pl.slots())
            .any(|s| self.has_continuous(s, |c| matches!(c, Continuous::Damp)))
    }

    /// Risky Ruins: a Basic Pokémon put onto its owner's Bench during their
    /// turn may take damage counters.
    fn benched_during_turn(&mut self, p: u8, id: SlotId) {
        if !matches!(self.phase, Phase::Main) || self.current != p {
            return;
        }
        let Some(st) = self.stadium else { return };
        let Some(def) = self.info(st).def.clone() else {
            return;
        };
        for c in def.continuous.iter() {
            if let Continuous::CountersOnBenchedBasics { n, except } = c {
                let Some(s) = self.players[p as usize].slot(id) else {
                    return;
                };
                let info = self.info(s.top());
                if info.is_basic_pokemon() && (except.is_none() || info.ptype != *except) {
                    self.place_damage(p, id, u16::from(*n) * 10);
                    self.check_knockouts();
                }
            }
        }
    }

    fn opponent_slots(&self, p: u8, benched_only: bool) -> Vec<SlotId> {
        let o = &self.players[1 - p as usize];
        o.active
            .iter()
            .filter(|_| !benched_only)
            .chain(o.bench.iter())
            .map(|s| s.id)
            .collect()
    }

    /// Knock Out every Pokémon whose damage reaches its HP, give Prize cards,
    /// and decide the game if someone won (rulebook: "What if both players
    /// win at the same time?").
    fn check_knockouts(&mut self) {
        let mut took = [false; 2];
        let mut lost_active = [false; 2];
        for q in [self.current, 1 - self.current] {
            let out: Vec<SlotId> = self.players[q as usize]
                .slots()
                .filter(|s| s.damage > 0 && s.damage >= self.max_hp(s))
                .map(|s| s.id)
                .collect();
            for id in out {
                let pl = &mut self.players[q as usize];
                let slot = if pl.active.as_ref().is_some_and(|a| a.id == id) {
                    lost_active[q as usize] = true;
                    pl.active.take().unwrap()
                } else {
                    let i = pl.bench.iter().position(|s| s.id == id).unwrap();
                    pl.bench.remove(i)
                };
                let top = self.idx(slot.top());
                let mut value = self.info(slot.top()).prize_value as usize;
                // Briar: the attacker is the current player's Tera Pokémon.
                if lost_active[q as usize]
                    && q != self.current
                    && self.extra_prize_tera == Some((self.current, self.turn))
                    && self.players[self.current as usize]
                        .active
                        .as_ref()
                        .is_some_and(|a| self.info(a.top()).tera)
                {
                    value += 1;
                }
                self.players[q as usize].discard.extend(slot.cards());
                self.log.push(Event::KnockedOut {
                    player: q,
                    slot: id,
                    card: top,
                    turn: self.turn,
                });
                let w = 1 - q as usize;
                let taker = &mut self.players[w];
                let n = value.min(taker.prizes.len());
                if n > 0 {
                    let at = taker.prizes.len() - n;
                    let taken: Vec<Inst> = taker.prizes.drain(at..).collect();
                    taker.hand.extend(taken);
                    took[w] = true;
                    self.log.push(Event::TookPrizes {
                        player: w as u8,
                        n: n as u8,
                        turn: self.turn,
                    });
                }
            }
        }
        self.trim_benches();
        let mut wins = [0u8; 2];
        for w in 0..2 {
            let o = 1 - w;
            if took[w] && self.players[w].prizes.is_empty() {
                wins[w] += 1;
            }
            let other = &self.players[o];
            if lost_active[o] && other.active.is_none() && other.bench.is_empty() {
                wins[w] += 1;
            }
        }
        self.outcome = match wins[0].cmp(&wins[1]) {
            std::cmp::Ordering::Greater => Some(Outcome::Winner(0)),
            std::cmp::Ordering::Less => Some(Outcome::Winner(1)),
            std::cmp::Ordering::Equal if wins[0] > 0 => Some(Outcome::Tie),
            std::cmp::Ordering::Equal => None,
        };
        for (r, lost) in self.replace_active.iter_mut().zip(lost_active) {
            *r |= lost;
        }
    }

    fn who(&self, c: usize, w: Who) -> Vec<u8> {
        self.who_of(self.ctxs[c].player, w)
    }

    fn who_of(&self, p: u8, w: Who) -> Vec<u8> {
        match w {
            Who::You => vec![p],
            Who::Opponent => vec![1 - p],
            Who::Each => vec![p, 1 - p],
        }
    }

    fn zone(&self, p: u8, z: Zone) -> &Vec<Inst> {
        let pl = &self.players[p as usize];
        match z {
            Zone::Deck => &pl.deck,
            Zone::Hand => &pl.hand,
            Zone::Discard => &pl.discard,
        }
    }

    fn matching(&self, cards: &[Inst], f: &Filter) -> Vec<Inst> {
        let mut v: Vec<Inst> = cards
            .iter()
            .copied()
            .filter(|&c| self.cat.matches(self.idx(c), f))
            .collect();
        // Present choices in a stable order that doesn't reveal deck order.
        v.sort_unstable_by_key(|&c| (self.idx(c), c));
        v
    }

    fn card_decision(
        &self,
        c: usize,
        prompt: Prompt,
        cards: &[Inst],
        min: usize,
        max: usize,
    ) -> Decision {
        let ctx = &self.ctxs[c];
        Decision {
            actor: ctx.player,
            prompt,
            options: cards.iter().map(|&x| Opt::Card(x)).collect(),
            min,
            max,
            constraint: Constraint::None,
            source: ctx.source,
        }
    }

    /// Remove `cards` from wherever they are in player `p`'s zones.
    fn take(&mut self, p: u8, cards: &[Inst]) {
        let pl = &mut self.players[p as usize];
        for v in [&mut pl.deck, &mut pl.hand, &mut pl.discard, &mut pl.limbo] {
            v.retain(|x| !cards.contains(x));
        }
    }

    fn put(&mut self, c: usize, cards: &[Inst], to: Dest) {
        let p = self.ctxs[c].player;
        self.take(p, cards);
        match to {
            Dest::Hand => self.players[p as usize].hand.extend_from_slice(cards),
            Dest::Discard => self.players[p as usize].discard.extend_from_slice(cards),
            Dest::DeckBottom => {
                for &x in cards {
                    self.players[p as usize].deck.insert(0, x);
                }
            }
            Dest::Bench => {
                for &x in cards {
                    let slot = self.new_slot(x, self.turn);
                    let id = slot.id;
                    self.players[p as usize].bench.push(slot);
                    self.benched_during_turn(p, id);
                    self.log.push(Event::PutInPlay {
                        player: p,
                        slot: id,
                        card: self.idx(x),
                    });
                }
            }
            Dest::Selection => {
                self.players[p as usize].limbo.extend_from_slice(cards);
                self.ctxs[c].selection.extend_from_slice(cards);
            }
            // The deck's top is its end: the first card chosen goes on top.
            Dest::DeckTop => {
                let pl = &mut self.players[p as usize];
                pl.deck.extend(cards.iter().rev());
                pl.stacked_top = cards.first().copied();
            }
        }
        self.ctxs[c].last_moved = cards.len();
    }

    /// Which of player `p`'s Pokémon has Energy card `e` attached.
    fn holder_of(&self, p: u8, e: Inst) -> Option<SlotId> {
        self.players[p as usize]
            .slots()
            .find(|s| s.energy.contains(&e))
            .map(|s| s.id)
    }

    /// Discard Energy cards attached to player `p`'s Pokémon `id`.
    /// Boomerang Energy among `energy`, discarded from the attacking
    /// Pokémon by its own attack, comes back after the attack.
    fn note_boomerang(&mut self, p: u8, id: SlotId, energy: &[Inst], is_attack: bool) {
        if !is_attack {
            return;
        }
        for &e in energy {
            let returns = self.info(e).def.as_ref().is_some_and(|d| {
                d.continuous
                    .iter()
                    .any(|c| matches!(c, Continuous::ReturnAfterAttack))
            });
            if returns {
                self.boomerang.push((p, id, e));
            }
        }
    }

    fn discard_attached(&mut self, p: u8, id: SlotId, energy: &[Inst]) {
        let pl = &mut self.players[p as usize];
        if let Some(s) = pl.slot_mut(id) {
            s.energy.retain(|e| !energy.contains(e));
        }
        pl.discard.extend_from_slice(energy);
    }

    /// Move cards just discarded by player `p` into their hand.
    fn return_discarded_to_hand(&mut self, p: u8, cards: &[Inst]) {
        let pl = &mut self.players[p as usize];
        pl.discard.retain(|x| !cards.contains(x));
        pl.hand.extend_from_slice(cards);
    }

    /// Move Energy card `e` from one of player `p`'s Pokémon to another.
    fn move_energy(&mut self, p: u8, from: SlotId, to: SlotId, e: Inst) {
        let pl = &mut self.players[p as usize];
        if let Some(s) = pl.slot_mut(from) {
            s.energy.retain(|&x| x != e);
        }
        if let Some(s) = pl.slot_mut(to) {
            s.energy.push(e);
        }
    }

    /// Ask the acting player yes or no for context `c`'s current step.
    fn ask_yes_no(&self, c: usize, prompt: Prompt) -> Flow {
        let ctx = &self.ctxs[c];
        Flow::Ask(
            Decision {
                actor: ctx.player,
                prompt,
                options: vec![Opt::Yes, Opt::No],
                min: 1,
                max: 1,
                constraint: Constraint::None,
                source: ctx.source,
            },
            StepState::default(),
        )
    }

    fn bench_space(&self, p: u8) -> usize {
        self.bench_limit(p)
            .saturating_sub(self.players[p as usize].bench.len())
    }

    /// Up to 8 Benched Pokémon with Area Zero Underdepths in play and a Tera
    /// Pokémon of your own in play; otherwise 5.
    pub fn bench_limit(&self, p: u8) -> usize {
        let n = self.stadium.and_then(|st| {
            self.info(st).def.as_ref().and_then(|d| {
                d.continuous.iter().find_map(|c| match c {
                    Continuous::BenchSizeWithTera { n } => Some(*n as usize),
                    _ => None,
                })
            })
        });
        match n {
            Some(n)
                if self.players[p as usize]
                    .slots()
                    .any(|s| self.info(s.top()).tera) =>
            {
                n
            }
            _ => 5,
        }
    }

    /// Discard Benched Pokémon over the limit (Area Zero Underdepths left
    /// play, or the last Tera Pokémon did). The rules let the player choose;
    /// this keeps the Pokémon with the most cards attached.
    fn trim_benches(&mut self) {
        for q in 0..2u8 {
            let limit = self.bench_limit(q);
            let pl = &mut self.players[q as usize];
            if pl.bench.len() <= limit {
                continue;
            }
            pl.bench.sort_by_key(|s| {
                std::cmp::Reverse(s.energy.len() + s.stack.len() + s.tool.is_some() as usize)
            });
            let extra: Vec<Slot> = pl.bench.drain(limit..).collect();
            for s in extra {
                self.log.push(Event::LeftPlay {
                    player: q,
                    slot: s.id,
                });
                self.players[q as usize].discard.extend(s.cards());
            }
        }
    }

    fn count(&self, c: usize, n: &Count) -> usize {
        self.count_for(self.ctxs[c].player, self.ctxs[c].this, n)
    }

    fn count_for(&self, p: u8, this: Option<SlotId>, n: &Count) -> usize {
        match n {
            Count::CountersOnThis => this
                .and_then(|id| self.players[p as usize].slot(id))
                .map_or(0, |s| usize::from(s.damage / 10)),
            Count::PrizesTaken { who } => self
                .who_of(p, *who)
                .into_iter()
                .map(|q| 6usize.saturating_sub(self.players[q as usize].prizes.len()))
                .sum(),
            Count::BasicEnergyInDiscard { who } => self
                .who_of(p, *who)
                .into_iter()
                .flat_map(|q| self.players[q as usize].discard.iter())
                .filter(|&&c| matches!(self.info(c).kind, Kind::Energy { basic: true }))
                .count(),
            Count::Benched { who } => self
                .who_of(p, *who)
                .into_iter()
                .map(|q| self.players[q as usize].bench.len())
                .sum(),
            Count::EnergyInPlay { energy_type } => self.players[p as usize]
                .slots()
                .flat_map(|s| self.provided(s))
                .filter(|pr| *pr == Prov::Type(*energy_type))
                .count(),
            Count::EnergyOnOpponentActive => self.players[1 - p as usize]
                .active
                .as_ref()
                .map_or(0, |s| s.energy.len()),
            Count::EnergyOnActives => self
                .players
                .iter()
                .filter_map(|pl| pl.active.as_ref())
                .map(|s| s.energy.len())
                .sum(),
            Count::InPlay { who, filter } => self
                .who_of(p, *who)
                .into_iter()
                .flat_map(|q| self.players[q as usize].slots())
                .filter(|s| self.cat.matches(self.idx(s.top()), filter))
                .count(),
        }
    }

    /// Apply a `heal` step to `slot`, making it the target of later steps.
    fn heal(&mut self, c: usize, step: &Step, slot: SlotId) {
        let Step::Heal { amount, .. } = step else {
            unreachable!()
        };
        let p = self.ctxs[c].player;
        let s = self.players[p as usize].slot_mut(slot).unwrap();
        let before = s.damage;
        s.damage = match amount {
            Max::Any(_) => 0,
            Max::N(n) => before.saturating_sub(*n as u16),
        };
        let healed = before - s.damage;
        self.ctxs[c].attach_target = Some(slot);
        self.ctxs[c].last_moved = usize::from(healed > 0);
    }

    fn amount(&self, c: usize, a: &Amount) -> usize {
        match a {
            Amount::Fixed(n) => *n as usize,
            Amount::Cond {
                cond,
                then,
                otherwise,
            } => {
                if self.eval(&self.ctxs[c], cond) {
                    *then as usize
                } else {
                    *otherwise as usize
                }
            }
        }
    }

    fn eval(&self, ctx: &Ctx, cond: &Cond) -> bool {
        let p = ctx.player as usize;
        match cond {
            Cond::LastCardInHand => self.players[p].hand.len() <= 1,
            // Checked while the card is still in hand (2 copies) and while it
            // is being played (1 in limbo, 1 in hand).
            Cond::CopyInHand => ctx.source.is_some_and(|ci| {
                let pl = &self.players[p];
                pl.hand
                    .iter()
                    .chain(pl.limbo.iter())
                    .filter(|&&c| self.idx(c) == ci)
                    .count()
                    >= 2
            }),
            Cond::BasicInDiscardAndPlay => {
                let pl = &self.players[p];
                pl.discard.iter().any(|&c| self.info(c).is_basic_pokemon())
                    && pl.slots().any(|s| self.info(s.top()).is_basic_pokemon())
            }
            Cond::InPlay { filter } => self.players[p]
                .slots()
                .any(|s| self.cat.matches(self.idx(s.top()), filter)),
            Cond::SharesTypeWithOpponent => {
                let types = |q: usize| -> Vec<EnergyType> {
                    self.players[q]
                        .slots()
                        .filter_map(|s| self.info(s.top()).ptype)
                        .collect()
                };
                let theirs = types(1 - p);
                types(p).iter().any(|t| theirs.contains(t))
            }
            Cond::ToolSpecialEnergyOrStadium => {
                self.stadium.is_some() || !self.blowtorch_targets(1 - ctx.player).is_empty()
            }
            Cond::PrizesRemaining { who, eq, at_most } => {
                let q = if *who == Who::Opponent { 1 - p } else { p };
                let n = self.players[q].prizes.len() as u8;
                eq.is_none_or(|e| n == e) && at_most.is_none_or(|m| n <= m)
            }
            Cond::YourFirstTurn => self.players[p].turns_taken == 1,
            Cond::ThisMovedToActiveThisTurn => ctx.this.is_some_and(|id| {
                self.log[self.turn_log_start..]
                    .iter()
                    .any(|e| matches!(e, Event::BecameActive { slot, .. } if *slot == id))
            }),
            Cond::ThisIsActive => {
                ctx.this.is_some() && self.players[p].active.as_ref().map(|a| a.id) == ctx.this
            }
            Cond::PreviousStepMovedAny => ctx.last_moved > 0,
            Cond::AttachedToActive => {
                ctx.attach_target.is_some()
                    && self.players[p].active.as_ref().map(|a| a.id) == ctx.attach_target
            }
            Cond::AttachTargetIs { filter } => ctx
                .attach_target
                .and_then(|id| self.players[p].slot(id))
                .is_some_and(|s| self.cat.matches(self.idx(s.top()), filter)),
            Cond::ActiveHasAbility { name } => self.players[p]
                .active
                .as_ref()
                .is_some_and(|a| self.info(a.top()).abilities.iter().any(|n| n == name)),
            Cond::DeckNotEmpty => !self.players[p].deck.is_empty(),
            Cond::Has {
                zone,
                filter,
                at_least,
            } => {
                self.zone(p as u8, *zone)
                    .iter()
                    .filter(|&&c| self.cat.matches(self.idx(c), filter))
                    .count()
                    >= *at_least as usize
            }
            Cond::StadiumInPlay => self.stadium.is_some(),
            Cond::ThisHasEnergyType { energy_type } => ctx
                .this
                .and_then(|id| self.players[p].slot(id))
                .is_some_and(|s| {
                    self.provided(s)
                        .iter()
                        .any(|&v| v == Prov::Type(*energy_type) || v == Prov::Any)
                }),
            Cond::MorePrizesThanOpponent => {
                self.players[p].prizes.len() > self.players[1 - p].prizes.len()
            }
            Cond::KnockedOutLastTurn => self.log.iter().rev().any(|e| {
                matches!(e, Event::KnockedOut { player, turn, .. }
                    if *player as usize == p && *turn + 1 == self.turn)
            }),
            Cond::HasPokemonWithRemainingHp { max_remaining } => self.players[p]
                .slots()
                .any(|s| self.max_hp(s).saturating_sub(s.damage) <= *max_remaining),
            Cond::CanMoveBasicEnergy => {
                self.players[p].slots().count() >= 2
                    && self.players[p]
                        .slots()
                        .any(|s| s.energy.iter().any(|&e| self.info(e).basic_energy()))
            }
            Cond::Not(c) => !self.eval(ctx, c),
        }
    }

    fn evolve_from_hand_options(&self, p: u8, skip_stage_1: bool) -> Vec<Opt> {
        let pl = &self.players[p as usize];
        let mut out = Vec::new();
        for &c in &pl.hand {
            let info = self.info(c);
            if info.stage()
                != Some(if skip_stage_1 {
                    Stage::Stage2
                } else {
                    Stage::Stage1
                })
            {
                continue;
            }
            for s in pl.slots() {
                let base = &self.info(s.top()).name;
                let ok = if skip_stage_1 {
                    self.info(s.top()).is_basic_pokemon()
                        && info
                            .evolves_from
                            .as_ref()
                            .and_then(|s1| self.cat.evolves_from.get(s1))
                            == Some(base)
                } else {
                    info.evolves_from.as_ref() == Some(base)
                };
                if ok && s.entered_turn < self.turn && s.evolved_turn != self.turn {
                    out.push(Opt::Action(Action::Evolve(c, s.id)));
                }
            }
        }
        out
    }

    fn slot_options(&self, p: u8, t: Target, this: Option<SlotId>) -> Vec<SlotId> {
        let pl = &self.players[p as usize];
        match t {
            Target::This => this.into_iter().collect(),
            Target::YourPokemon => pl.slots().map(|s| s.id).collect(),
            Target::YourBenched => pl.bench.iter().map(|s| s.id).collect(),
            Target::YourActive => pl.active.iter().map(|s| s.id).collect(),
            Target::YourStage2 => pl
                .slots()
                .filter(|s| self.info(s.top()).stage() == Some(Stage::Stage2))
                .map(|s| s.id)
                .collect(),
            Target::YourBenchedPsychic => pl
                .bench
                .iter()
                .filter(|s| self.info(s.top()).ptype == Some(EnergyType::Psychic))
                .map(|s| s.id)
                .collect(),
            Target::YourBenchedColorless => pl
                .bench
                .iter()
                .filter(|s| self.info(s.top()).ptype == Some(EnergyType::Colorless))
                .map(|s| s.id)
                .collect(),
            Target::YourBenchedNs => pl
                .bench
                .iter()
                .filter(|s| self.info(s.top()).name.starts_with("N's "))
                .map(|s| s.id)
                .collect(),
            Target::YourDarkness => pl
                .slots()
                .filter(|s| self.info(s.top()).ptype == Some(EnergyType::Darkness))
                .map(|s| s.id)
                .collect(),
            Target::YourBenchedEthans => pl
                .bench
                .iter()
                .filter(|s| self.info(s.top()).name.starts_with("Ethan's "))
                .map(|s| s.id)
                .collect(),
        }
    }

    fn attach(&mut self, c: usize, cards: &[Inst], slot: SlotId) {
        let p = self.ctxs[c].player;
        self.take(p, cards);
        self.ctxs[c].selection.retain(|x| !cards.contains(x));
        for &e in cards {
            self.players[p as usize]
                .slot_mut(slot)
                .unwrap()
                .energy
                .push(e);
            self.log.push(Event::AttachedEnergy {
                player: p,
                slot,
                card: self.idx(e),
                from_hand: false,
            });
        }
        self.ctxs[c].last_moved = cards.len();
        // "that Pokémon" in a later step (Ripening Charge).
        self.ctxs[c].attach_target = Some(slot);
    }

    fn ask_slot(&self, c: usize, prompt: Prompt, slots: &[SlotId], st: StepState) -> Flow {
        let ctx = &self.ctxs[c];
        Flow::Ask(
            Decision {
                actor: ctx.player,
                prompt,
                options: slots.iter().map(|&s| Opt::Slot(s)).collect(),
                min: 1,
                max: 1,
                constraint: Constraint::None,
                source: ctx.source,
            },
            st,
        )
    }

    /// Start a step. Returns `Next` when it completed without a choice.
    fn begin(&mut self, step: &Step, c: usize) -> Flow {
        // Rulebook p.20 (F): effects before damage, then damage, then all
        // other effects. Steps that compute damage come first in a
        // definition; the first other step places the damage.
        let modifier = is_damage_modifier(step);
        if !modifier && self.ctxs[c].is_attack && !self.ctxs[c].damage_done {
            self.place_attack_damage(c);
        }
        let ctx = self.ctxs[c].clone();
        let p = ctx.player;
        match step {
            Step::Draw { n, who } => {
                let n = self.amount(c, n);
                let mut moved = 0;
                for q in self.who(c, *who) {
                    moved += self.draw(q, n);
                }
                self.ctxs[c].last_moved = moved;
                Flow::Next
            }
            Step::DrawUntil { hand } => {
                let n = (*hand as usize).saturating_sub(self.players[p as usize].hand.len());
                self.ctxs[c].last_moved = self.draw(p, n);
                Flow::Next
            }
            Step::ShuffleHandIntoDeck { who } => {
                for q in self.who(c, *who) {
                    let pl = &mut self.players[q as usize];
                    let h: Vec<Inst> = pl.hand.drain(..).collect();
                    pl.deck.extend(h);
                    self.shuffle(q);
                }
                Flow::Next
            }
            Step::ShuffleDeck => {
                self.shuffle(p);
                Flow::Next
            }
            Step::Search {
                from,
                filter,
                max,
                up_to,
                to,
                distinct,
                ..
            } => {
                let cands = self.matching(self.zone(p, *from), filter);
                let mut maxx = max.limit().min(cands.len());
                if *to == Dest::Bench {
                    maxx = maxx.min(self.bench_space(p));
                }
                let min = choice_min(
                    ctx.is_attack,
                    *up_to,
                    *from == Zone::Deck,
                    filter.is_any(),
                    max.limit(),
                    cands.len(),
                )
                .min(maxx);
                if maxx == 0 {
                    self.ctxs[c].last_moved = 0;
                    return Flow::Next;
                }
                if min == cands.len() && distinct.is_none() {
                    self.put(c, &cands, *to);
                    return Flow::Next;
                }
                let mut d = self.card_decision(c, Prompt::Search, &cands, min, maxx);
                if *distinct == Some(Distinct::EnergyType) {
                    d.constraint = Constraint::DistinctEnergyType;
                }
                Flow::Ask(d, StepState::default())
            }
            Step::SearchEach { .. } => self.search_each(step, c, StepState::default()),
            Step::LookTop { n, pick, .. } => {
                let pl = &mut self.players[p as usize];
                let k = (*n as usize).min(pl.deck.len());
                let looked: Vec<Inst> = pl.deck.split_off(pl.deck.len() - k);
                pl.limbo.extend_from_slice(&looked);
                let cands = self.matching(&looked, &pick.filter);
                let maxx = pick.max.limit().min(cands.len());
                let min = choice_min(
                    ctx.is_attack,
                    pick.up_to,
                    !pick.filter.is_any(),
                    pick.filter.is_any(),
                    pick.max.limit(),
                    cands.len(),
                )
                .min(maxx);
                let st = StepState {
                    cards: looked,
                    ..Default::default()
                };
                if maxx == 0 || (min == cands.len() && min == maxx) {
                    return self.resume(
                        step,
                        c,
                        st,
                        cands.into_iter().take(maxx).map(Opt::Card).collect(),
                    );
                }
                Flow::Ask(self.card_decision(c, Prompt::Pick, &cands, min, maxx), st)
            }
            Step::Discard {
                from,
                filter,
                max,
                up_to,
                any_number,
            } => {
                let cands = self.matching(self.zone(p, *from), filter);
                let maxx = max.limit().min(cands.len());
                let min = if *any_number {
                    0
                } else {
                    choice_min(
                        ctx.is_attack,
                        *up_to,
                        false,
                        filter.is_any(),
                        max.limit(),
                        cands.len(),
                    )
                }
                .min(maxx);
                if maxx == 0 {
                    self.ctxs[c].last_moved = 0;
                    return Flow::Next;
                }
                if min == cands.len() {
                    self.put(c, &cands, Dest::Discard);
                    return Flow::Next;
                }
                Flow::Ask(
                    self.card_decision(c, Prompt::Discard, &cands, min, maxx),
                    StepState::default(),
                )
            }
            Step::MoveSelection { count, to } => {
                let sel = ctx.selection.clone();
                let k = (*count as usize).min(sel.len());
                if k == sel.len() {
                    self.put(c, &sel, *to);
                    self.ctxs[c].selection.clear();
                    return Flow::Next;
                }
                Flow::Ask(
                    self.card_decision(c, Prompt::MoveSelection, &sel, k, k),
                    StepState::default(),
                )
            }
            Step::AttachSelection { to } => {
                if ctx.selection.is_empty() {
                    return Flow::Next;
                }
                let slots = self.slot_options(p, *to, ctx.this);
                match slots.len() {
                    0 => Flow::Next,
                    1 => {
                        self.attach(c, &ctx.selection, slots[0]);
                        Flow::Next
                    }
                    _ => self.ask_slot(c, Prompt::AttachTarget, &slots, StepState::default()),
                }
            }
            Step::Attach {
                from,
                filter,
                max,
                up_to,
                to,
            } => {
                let cands = self.matching(self.zone(p, *from), filter);
                let maxx = max.limit().min(cands.len());
                let min = choice_min(
                    ctx.is_attack,
                    *up_to,
                    *from == Zone::Deck,
                    filter.is_any(),
                    max.limit(),
                    cands.len(),
                )
                .min(maxx);
                if maxx == 0 || self.slot_options(p, *to, ctx.this).is_empty() {
                    self.ctxs[c].last_moved = 0;
                    return Flow::Next;
                }
                if min == cands.len() {
                    return self.resume(
                        step,
                        c,
                        StepState::default(),
                        cands.into_iter().map(Opt::Card).collect(),
                    );
                }
                Flow::Ask(
                    self.card_decision(c, Prompt::AttachCards, &cands, min, maxx),
                    StepState::default(),
                )
            }
            Step::Switch {
                who,
                may,
                they_choose,
                filter,
            } => {
                if *who == Who::Opponent {
                    // You choose 1 of the opponent's Benched Pokémon to switch
                    // in, or they do (Push Down).
                    let slots = self.opponent_slots(p, true);
                    return match slots.len() {
                        0 => Flow::Next,
                        1 => {
                            self.swap_active(1 - p, slots[0]);
                            Flow::Next
                        }
                        _ => {
                            let Flow::Ask(mut d, st) = self.ask_slot(
                                c,
                                Prompt::SwitchTarget,
                                &slots,
                                StepState::default(),
                            ) else {
                                unreachable!()
                            };
                            if *they_choose {
                                d.actor = 1 - p;
                            }
                            Flow::Ask(d, st)
                        }
                    };
                }
                if *who != Who::You {
                    return Flow::Fail("switch: each".into());
                }
                let slots: Vec<SlotId> = self.players[p as usize]
                    .bench
                    .iter()
                    .filter(|s| self.cat.matches(self.idx(s.top()), filter))
                    .map(|s| s.id)
                    .collect();
                match slots.len() {
                    0 => Flow::Next,
                    1 if !may => {
                        self.swap_active(p, slots[0]);
                        Flow::Next
                    }
                    _ => {
                        let Flow::Ask(mut d, st) =
                            self.ask_slot(c, Prompt::SwitchTarget, &slots, StepState::default())
                        else {
                            unreachable!()
                        };
                        if *may {
                            d.min = 0;
                        }
                        Flow::Ask(d, st)
                    }
                }
            }
            Step::DamagePer { amount, count, add } => {
                let n = self.count(c, count) as u16;
                let d = &mut self.ctxs[c].damage;
                *d = if *add { *d + amount * n } else { amount * n };
                Flow::Next
            }
            Step::Heal {
                that_pokemon: true, ..
            } => {
                if let Some(t) = ctx.attach_target {
                    self.heal(c, step, t);
                } else {
                    self.ctxs[c].last_moved = 0;
                }
                Flow::Next
            }
            Step::DamageThis { amount } => {
                if let Some(id) = ctx.this {
                    if let Some(s) = self.players[p as usize].slot_mut(id) {
                        s.damage += *amount;
                    }
                }
                Flow::Next
            }
            Step::ExtraPrizeForTeraKo => {
                self.extra_prize_tera = Some((p, self.turn));
                Flow::Next
            }
            Step::Heal { filter, .. } => {
                let slots: Vec<SlotId> = self.players[p as usize]
                    .slots()
                    .filter(|s| self.cat.matches(self.idx(s.top()), filter))
                    .map(|s| s.id)
                    .collect();
                match slots.len() {
                    0 => {
                        self.ctxs[c].last_moved = 0;
                        Flow::Next
                    }
                    1 => {
                        self.heal(c, step, slots[0]);
                        Flow::Next
                    }
                    _ => self.ask_slot(c, Prompt::HealTarget, &slots, StepState::default()),
                }
            }
            Step::ReturnAttachedEnergy { to } => {
                let Some(target) = ctx.attach_target else {
                    return Flow::Fail("return_attached_energy without a target".into());
                };
                let pl = &mut self.players[p as usize];
                let energy: Vec<Inst> = pl.slot_mut(target).unwrap().energy.drain(..).collect();
                self.ctxs[c].last_moved = energy.len();
                match to {
                    Dest::Hand => pl.hand.extend(energy),
                    Dest::Discard => pl.discard.extend(energy),
                    Dest::DeckBottom => {
                        for e in energy {
                            pl.deck.insert(0, e);
                        }
                    }
                    other => return Flow::Fail(format!("return_attached_energy to {other:?}")),
                }
                Flow::Next
            }
            Step::EvolveFromHand { skip_stage_1 } => {
                let options = self.evolve_from_hand_options(p, *skip_stage_1);
                if options.is_empty() {
                    return Flow::Next;
                }
                Flow::Ask(
                    Decision {
                        actor: p,
                        prompt: Prompt::EvolveTarget,
                        options,
                        min: 1,
                        max: 1,
                        constraint: Constraint::None,
                        source: ctx.source,
                    },
                    StepState::default(),
                )
            }
            Step::ShuffleSelfIntoDeck => {
                let Some(id) = ctx.this else {
                    return Flow::Fail("shuffle_self_into_deck without a Pokémon".into());
                };
                let pl = &mut self.players[p as usize];
                let slot = if pl.active.as_ref().is_some_and(|a| a.id == id) {
                    pl.active.take().unwrap()
                } else {
                    let i = pl.bench.iter().position(|s| s.id == id).unwrap();
                    pl.bench.remove(i)
                };
                pl.deck.extend(slot.cards());
                self.log.push(Event::LeftPlay {
                    player: p,
                    slot: id,
                });
                self.shuffle(p);
                Flow::Next
            }
            Step::AddDamage { amount, cond } => {
                if cond.as_ref().is_none_or(|k| self.eval(&ctx, k)) {
                    self.ctxs[c].damage += amount;
                }
                Flow::Next
            }
            Step::SetDamage { amount, cond } => {
                if cond.as_ref().is_none_or(|k| self.eval(&ctx, k)) {
                    self.ctxs[c].damage = *amount;
                }
                Flow::Next
            }
            Step::PlaceCounters { n, on } => {
                let amount = u16::from(*n) * 10;
                let slots = match on {
                    CounterTarget::OpponentActive => self.players[1 - p as usize]
                        .active
                        .iter()
                        .map(|s| s.id)
                        .collect(),
                    CounterTarget::OpponentPokemon => self.opponent_slots(p, false),
                    // Every target is Benched: nothing to choose under Battle Cage.
                    CounterTarget::OpponentBenched if self.battle_cage() => Vec::new(),
                    CounterTarget::OpponentBenched => self.opponent_slots(p, true),
                };
                match (on, slots.len()) {
                    (_, 0) => Flow::Next,
                    (CounterTarget::OpponentActive, _) | (_, 1) => {
                        self.opponent_counters(p, slots[0], amount);
                        Flow::Next
                    }
                    _ => self.ask_slot(c, Prompt::CounterTarget, &slots, StepState::default()),
                }
            }
            Step::DamageOpponentPokemon {
                amount,
                count,
                benched,
                filter,
            } => {
                let slots: Vec<SlotId> = self
                    .opponent_slots(p, *benched)
                    .into_iter()
                    .filter(|&id| {
                        let s = self.players[1 - p as usize]
                            .slots()
                            .find(|s| s.id == id)
                            .unwrap();
                        self.cat.matches(self.idx(s.top()), filter)
                    })
                    .collect();
                let attacker = ctx.this.unwrap_or_default();
                if slots.len() <= usize::from(*count) {
                    for id in slots {
                        self.attack_damage(p, attacker, id, *amount);
                    }
                    return Flow::Next;
                }
                Flow::Ask(
                    Decision {
                        actor: p,
                        prompt: Prompt::DamageTarget,
                        options: slots.iter().map(|&s| Opt::Slot(s)).collect(),
                        min: usize::from(*count),
                        max: usize::from(*count),
                        constraint: Constraint::None,
                        source: ctx.source,
                    },
                    StepState::default(),
                )
            }
            Step::MoveCounters { .. } => {
                let from: Vec<SlotId> = self.players[p as usize]
                    .slots()
                    .filter(|s| s.damage > 0)
                    .map(|s| s.id)
                    .collect();
                if from.is_empty() || self.opponent_slots(p, false).is_empty() {
                    return Flow::Next;
                }
                self.ask_slot(c, Prompt::CounterSource, &from, StepState::default())
            }
            Step::Flip { heads, tails } => {
                let h = self.flip(p);
                Flow::Push(if h { heads.clone() } else { tails.clone() })
            }
            Step::DiscardOpponentEnergy { .. } => {
                let o = 1 - p as usize;
                let slots: Vec<SlotId> = self.players[o]
                    .slots()
                    .filter(|s| !s.energy.is_empty())
                    .filter(|s| !(ctx.is_attack && self.attack_effects_blocked(s.id)))
                    .map(|s| s.id)
                    .collect();
                match slots.len() {
                    0 => Flow::Next,
                    _ => self.ask_slot(c, Prompt::EnergyHolder, &slots, StepState::default()),
                }
            }
            Step::NextTurn { effect, on, during } => {
                let slot = match (effect, on) {
                    (NextTurnEffect::OpponentCantPlayItems, _) => None,
                    (_, LingerOn::This) => ctx.this,
                    (_, LingerOn::Defending) => {
                        let Some(d) = self.players[1 - p as usize].active.as_ref() else {
                            return Flow::Next;
                        };
                        if ctx.is_attack && self.attack_effects_blocked(d.id) {
                            return Flow::Next;
                        }
                        Some(d.id)
                    }
                };
                let turn = match during {
                    During::OpponentsNextTurn => self.turn + 1,
                    During::YourNextTurn => self.turn + 2,
                    During::ThisTurn => self.turn,
                };
                self.lingering.push(Lingering {
                    effect: *effect,
                    turn,
                    slot,
                });
                Flow::Next
            }
            Step::HandToDeckBottom { who } => {
                let mut moved = 0;
                for q in self.who_of(p, *who) {
                    let mut hand = std::mem::take(&mut self.players[q as usize].hand);
                    hand.shuffle(&mut self.rng);
                    moved += hand.len();
                    let deck = &mut self.players[q as usize].deck;
                    // The deck's top is its end, so the bottom is the front.
                    deck.splice(0..0, hand);
                }
                self.ctxs[c].last_moved = moved;
                Flow::Next
            }
            Step::DiscardFromOpponentHand { max, filter } => {
                let hand = self.players[1 - p as usize].hand.clone();
                let cands = self.matching(&hand, filter);
                if cands.is_empty() {
                    return Flow::Next;
                }
                let k = usize::from(*max).min(cands.len());
                Flow::Ask(
                    self.card_decision(c, Prompt::Discard, &cands, 0, k),
                    StepState::default(),
                )
            }
            // Resolved when the attack starts (see seek_inspiration).
            Step::SeekInspiration => Flow::Next,
            // Resolved as a CopiedAttack action (see legal_actions).
            Step::CopyBenchedAttack { .. } => Flow::Next,
            Step::TomeSwap => {
                // The second copy is played along with this one.
                let src = ctx.source;
                let pl = &self.players[p as usize];
                if let Some(&other) = pl.hand.iter().find(|&&x| Some(self.idx(x)) == src) {
                    self.take(p, &[other]);
                    self.players[p as usize].discard.push(other);
                }
                let ins: Vec<Opt> = self.players[p as usize]
                    .discard
                    .iter()
                    .filter(|&&x| self.info(x).is_basic_pokemon())
                    .map(|&x| Opt::Card(x))
                    .collect();
                let outs = self.players[p as usize]
                    .slots()
                    .any(|s| self.info(s.top()).is_basic_pokemon());
                if ins.is_empty() || !outs {
                    return Flow::Next;
                }
                Flow::Ask(
                    Decision {
                        actor: p,
                        prompt: Prompt::TomeIn,
                        options: ins,
                        min: 1,
                        max: 1,
                        constraint: Constraint::None,
                        source: ctx.source,
                    },
                    StepState::default(),
                )
            }
            Step::KnockOutThis => {
                if let Some(id) = ctx.this {
                    let hp = self.players[p as usize].slot(id).map(|s| self.max_hp(s));
                    if let (Some(hp), Some(s)) = (hp, self.players[p as usize].slot_mut(id)) {
                        s.damage = s.damage.max(hp);
                    }
                }
                Flow::Next
            }
            Step::PutThisIntoHand => {
                let Some(id) = ctx.this else {
                    return Flow::Fail("put_this_into_hand without a Pokémon".into());
                };
                let pl = &mut self.players[p as usize];
                let slot = if pl.active.as_ref().is_some_and(|a| a.id == id) {
                    pl.active.take().unwrap()
                } else {
                    let i = pl.bench.iter().position(|s| s.id == id).unwrap();
                    pl.bench.remove(i)
                };
                pl.hand.extend(slot.cards());
                self.log.push(Event::LeftPlay {
                    player: p,
                    slot: id,
                });
                Flow::Next
            }
            Step::Inflict { condition, who } => {
                for q in self.who_of(p, *who) {
                    let turn = self.turn;
                    let blocked = (ctx.is_attack
                        && q != p
                        && self.players[q as usize]
                            .active
                            .as_ref()
                            .is_some_and(|a| self.attack_effects_blocked(a.id)))
                        || self.players[q as usize]
                            .active
                            .as_ref()
                            .is_some_and(|a| self.conditions_blocked(a));
                    if blocked {
                        continue;
                    }
                    let Some(a) = self.players[q as usize].active.as_mut() else {
                        continue;
                    };
                    match condition {
                        SpecialCondition::Asleep => a.cond.rotation = Rotation::Asleep,
                        SpecialCondition::Confused => a.cond.rotation = Rotation::Confused,
                        SpecialCondition::Paralyzed => {
                            a.cond.rotation = Rotation::Paralyzed;
                            a.cond.paralyzed_turn = turn;
                        }
                        SpecialCondition::Poisoned => a.cond.poisoned = true,
                        SpecialCondition::Burned => a.cond.burned = true,
                    }
                    let slot = a.id;
                    self.log.push(Event::Conditioned {
                        player: q,
                        slot,
                        condition: *condition,
                    });
                }
                Flow::Next
            }
            Step::Recover => {
                let Some(target) = ctx.attach_target else {
                    return Flow::Fail("recover without a target".into());
                };
                if let Some(s) = self.players[p as usize].slot_mut(target) {
                    s.cond = Conditions::default();
                }
                Flow::Next
            }
            Step::Todo { note, needs } => {
                if *needs == Needs::Opponent && self.opts.goldfish {
                    Flow::Next
                } else {
                    Flow::Fail(format!("not implemented: {note}"))
                }
            }
            Step::If {
                cond,
                then,
                otherwise,
            } => Flow::Push(if self.eval(&ctx, cond) {
                then.clone()
            } else {
                otherwise.clone()
            }),
            Step::IgnoreDefenderEffects => {
                self.ctxs[c].pierce = true;
                self.pierce = true;
                Flow::Next
            }
            Step::FlipUntilTails { per } => {
                let mut heads = 0u16;
                while heads < 100 && self.flip(p) {
                    heads += 1;
                }
                self.ctxs[c].damage += per * heads;
                Flow::Next
            }
            Step::DiscardEnergyForDamage { .. } => {
                let cands: Vec<Inst> = self.players[p as usize]
                    .slots()
                    .flat_map(|s| s.energy.iter().copied())
                    .filter(|&e| self.info(e).basic_energy())
                    .collect();
                if cands.is_empty() {
                    self.ctxs[c].damage = 0;
                    return Flow::Next;
                }
                let n = cands.len();
                Flow::Ask(
                    self.card_decision(c, Prompt::DiscardForDamage, &cands, 0, n),
                    StepState::default(),
                )
            }
            Step::SwitchThisToActive => {
                let Some(id) = ctx.this else {
                    return Flow::Next;
                };
                let benched = self.players[p as usize].bench.iter().any(|s| s.id == id);
                if benched && self.players[p as usize].active.is_some() {
                    self.swap_active(p, id);
                    self.ctxs[c].last_moved = 1;
                }
                Flow::Next
            }
            Step::DiscardThisEnergy { n, to_hand } => {
                let Some(id) = ctx.this else {
                    return Flow::Next;
                };
                let energy = self.players[p as usize]
                    .slot(id)
                    .map(|s| s.energy.clone())
                    .unwrap_or_default();
                let k = usize::from(*n).min(energy.len());
                if k == energy.len() {
                    self.note_boomerang(p, id, &energy, ctx.is_attack);
                    self.discard_attached(p, id, &energy);
                    if *to_hand {
                        self.return_discarded_to_hand(p, &energy);
                    }
                    return Flow::Next;
                }
                Flow::Ask(
                    self.card_decision(c, Prompt::Discard, &energy, k, k),
                    StepState::default(),
                )
            }
            Step::ShuffleThisEnergyIntoDeck { n } => {
                self.ctxs[c].last_moved = 0;
                let Some(id) = ctx.this else {
                    return Flow::Next;
                };
                let have = self.players[p as usize]
                    .slot(id)
                    .map_or(0, |s| s.energy.len());
                if have < usize::from(*n) {
                    return Flow::Next;
                }
                self.ask_yes_no(c, Prompt::ShuffleEnergy)
            }
            Step::MoveEnergy {
                from_this: true, ..
            } => {
                let Some(from) = ctx.this else {
                    return Flow::Next;
                };
                let pl = &self.players[p as usize];
                let energy = pl.slot(from).map(|s| s.energy.clone()).unwrap_or_default();
                if energy.is_empty() || pl.bench.is_empty() {
                    return Flow::Next;
                }
                let st = StepState {
                    slot: Some(from),
                    stage: 1,
                    ..Default::default()
                };
                Flow::Ask(self.card_decision(c, Prompt::Pick, &energy, 1, 1), st)
            }
            Step::MoveEnergy { basic, to_this, .. } => {
                let ok = |g: &Self, e: Inst| !*basic || g.info(e).basic_energy();
                if *to_this {
                    let Some(id) = ctx.this else {
                        return Flow::Next;
                    };
                    let cands: Vec<Inst> = self.players[p as usize]
                        .slots()
                        .filter(|s| s.id != id)
                        .flat_map(|s| s.energy.iter().copied())
                        .filter(|&e| ok(self, e))
                        .collect();
                    if cands.is_empty() {
                        return Flow::Next;
                    }
                    let n = cands.len();
                    return Flow::Ask(
                        self.card_decision(c, Prompt::MoveEnergyCards, &cands, 0, n),
                        StepState::default(),
                    );
                }
                let sources: Vec<SlotId> = self.players[p as usize]
                    .slots()
                    .filter(|s| s.energy.iter().any(|&e| ok(self, e)))
                    .map(|s| s.id)
                    .collect();
                if sources.is_empty() || self.players[p as usize].slots().count() < 2 {
                    return Flow::Next;
                }
                self.ask_slot(c, Prompt::EnergySource, &sources, StepState::default())
            }
            Step::BenchThisFromHand => {
                let Some(card) = ctx.hand_card else {
                    return Flow::Next;
                };
                let pl = &self.players[p as usize];
                if !pl.hand.contains(&card) || pl.bench.len() >= self.bench_limit(p) {
                    return Flow::Next;
                }
                self.players[p as usize].hand.retain(|&x| x != card);
                let slot = self.new_slot(card, self.turn);
                let id = slot.id;
                self.players[p as usize].bench.push(slot);
                self.benched_during_turn(p, id);
                self.log.push(Event::PutInPlay {
                    player: p,
                    slot: id,
                    card: self.idx(card),
                });
                Flow::Next
            }
            Step::HealEach { amount } => {
                let pl = &mut self.players[p as usize];
                for s in pl.active.iter_mut().chain(pl.bench.iter_mut()) {
                    s.damage = s.damage.saturating_sub(*amount);
                }
                Flow::Next
            }
            Step::DiscardOpponentToolEnergyOrStadium => {
                let mut cands = self.blowtorch_targets(1 - p);
                cands.extend(self.stadium);
                if cands.is_empty() {
                    return Flow::Next;
                }
                Flow::Ask(
                    self.card_decision(c, Prompt::Pick, &cands, 1, 1),
                    StepState::default(),
                )
            }
            Step::HealAllLowHp { max_remaining } => {
                let slots: Vec<SlotId> = self.players[p as usize]
                    .slots()
                    .filter(|s| {
                        s.damage > 0 && self.max_hp(s).saturating_sub(s.damage) <= *max_remaining
                    })
                    .map(|s| s.id)
                    .collect();
                match slots.len() {
                    0 => Flow::Next,
                    1 => {
                        if let Some(s) = self.players[p as usize].slot_mut(slots[0]) {
                            s.damage = 0;
                        }
                        Flow::Next
                    }
                    _ => self.ask_slot(c, Prompt::HealTarget, &slots, StepState::default()),
                }
            }
            Step::DiscardHand => {
                let pl = &mut self.players[p as usize];
                let h: Vec<Inst> = pl.hand.drain(..).collect();
                self.ctxs[c].last_moved = h.len();
                pl.discard.extend(h);
                Flow::Next
            }
            Step::DiscardStadium => {
                if self.stadium.is_none() {
                    return Flow::Next;
                }
                self.ask_yes_no(c, Prompt::DiscardStadium)
            }
            Step::Escape { id } => Flow::Fail(format!("escape hatch {id} is not implemented")),
        }
    }

    fn search_each(&mut self, step: &Step, c: usize, mut st: StepState) -> Flow {
        let Step::SearchEach {
            from, slots, to, ..
        } = step
        else {
            unreachable!()
        };
        let p = self.ctxs[c].player;
        while (st.stage as usize) < slots.len() {
            let f = &slots[st.stage as usize];
            let rest: Vec<Inst> = self
                .zone(p, *from)
                .iter()
                .copied()
                .filter(|x| !st.picked.contains(x))
                .collect();
            let cands = self.matching(&rest, f);
            if !cands.is_empty() {
                let min = choice_min(
                    self.ctxs[c].is_attack,
                    false,
                    *from == Zone::Deck,
                    f.is_any(),
                    1,
                    cands.len(),
                );
                return Flow::Ask(self.card_decision(c, Prompt::Search, &cands, min, 1), st);
            }
            st.stage += 1;
        }
        let picked = std::mem::take(&mut st.picked);
        self.put(c, &picked, *to);
        Flow::Next
    }

    /// Finish a step with the player's choice.
    fn resume(&mut self, step: &Step, c: usize, mut st: StepState, chosen: Vec<Opt>) -> Flow {
        let cards: Vec<Inst> = chosen
            .iter()
            .filter_map(|o| if let Opt::Card(x) = o { Some(*x) } else { None })
            .collect();
        let p = self.ctxs[c].player;
        match step {
            Step::Search { to, .. } => {
                self.put(c, &cards, *to);
                Flow::Next
            }
            Step::Discard { .. } => {
                self.put(c, &cards, Dest::Discard);
                Flow::Next
            }
            Step::SearchEach { .. } => {
                st.picked.extend(cards);
                st.stage += 1;
                self.search_each(step, c, st)
            }
            Step::LookTop { pick, rest, .. } => {
                let others: Vec<Inst> = st
                    .cards
                    .iter()
                    .copied()
                    .filter(|x| !cards.contains(x))
                    .collect();
                self.put(c, &cards, pick.to);
                let moved = cards.len();
                self.take(p, &others);
                match rest {
                    Rest::ShuffleIntoDeck => {
                        self.players[p as usize].deck.extend_from_slice(&others);
                        self.shuffle(p);
                    }
                    Rest::DeckBottom => {
                        for &x in &others {
                            self.players[p as usize].deck.insert(0, x);
                        }
                    }
                    Rest::Discard => self.players[p as usize].discard.extend_from_slice(&others),
                }
                self.ctxs[c].last_moved = moved;
                Flow::Next
            }
            Step::MoveSelection { to, .. } => {
                self.put(c, &cards, *to);
                self.ctxs[c].selection.retain(|x| !cards.contains(x));
                Flow::Next
            }
            Step::AttachSelection { .. } => {
                let Opt::Slot(slot) = chosen[0] else {
                    unreachable!()
                };
                let sel = self.ctxs[c].selection.clone();
                self.attach(c, &sel, slot);
                Flow::Next
            }
            Step::Attach { to, .. } => {
                if st.stage == 0 {
                    let slots = self.slot_options(p, *to, self.ctxs[c].this);
                    if slots.len() == 1 || cards.is_empty() {
                        if let Some(&s) = slots.first() {
                            self.attach(c, &cards, s);
                        }
                        return Flow::Next;
                    }
                    let st = StepState {
                        stage: 1,
                        picked: cards,
                        ..Default::default()
                    };
                    return self.ask_slot(c, Prompt::AttachTarget, &slots, st);
                }
                let Opt::Slot(slot) = chosen[0] else {
                    unreachable!()
                };
                self.attach(c, &st.picked, slot);
                Flow::Next
            }
            Step::Switch { .. } => {
                if let Some(Opt::Slot(slot)) = chosen.first() {
                    let owner = if self.players[p as usize].slot(*slot).is_some() {
                        p
                    } else {
                        1 - p
                    };
                    self.swap_active(owner, *slot);
                }
                Flow::Next
            }
            Step::DiscardFromOpponentHand { .. } => {
                let o = 1 - p as usize;
                self.players[o].hand.retain(|x| !cards.contains(x));
                self.players[o].discard.extend(cards);
                Flow::Next
            }
            Step::DiscardOpponentEnergy { n } => {
                if st.stage == 0 {
                    let Opt::Slot(id) = chosen[0] else {
                        unreachable!()
                    };
                    let energy = self.players[1 - p as usize]
                        .slot(id)
                        .unwrap()
                        .energy
                        .clone();
                    let k = usize::from(*n).min(energy.len());
                    st.slot = Some(id);
                    st.stage = 1;
                    return Flow::Ask(self.card_decision(c, Prompt::Discard, &energy, k, k), st);
                }
                let o = 1 - p as usize;
                let id = st.slot.unwrap();
                if let Some(s) = self.players[o].slot_mut(id) {
                    s.energy.retain(|e| !cards.contains(e));
                }
                self.players[o].discard.extend(cards);
                Flow::Next
            }
            Step::Heal { .. } => {
                let Opt::Slot(slot) = chosen[0] else {
                    unreachable!()
                };
                self.heal(c, step, slot);
                Flow::Next
            }
            Step::HealAllLowHp { .. } => {
                if let Opt::Slot(slot) = chosen[0] {
                    if let Some(s) = self.players[p as usize].slot_mut(slot) {
                        s.damage = 0;
                    }
                }
                Flow::Next
            }
            Step::DiscardEnergyForDamage { per } => {
                for &e in &cards {
                    if let Some(id) = self.holder_of(p, e) {
                        self.discard_attached(p, id, &[e]);
                    }
                }
                self.ctxs[c].damage = per * cards.len() as u16;
                Flow::Next
            }
            Step::DiscardThisEnergy { to_hand, .. } => {
                if let Some(id) = self.ctxs[c].this {
                    let is_attack = self.ctxs[c].is_attack;
                    self.note_boomerang(p, id, &cards, is_attack);
                    self.discard_attached(p, id, &cards);
                    if *to_hand {
                        self.return_discarded_to_hand(p, &cards);
                    }
                }
                Flow::Next
            }
            Step::ShuffleThisEnergyIntoDeck { n } => {
                if chosen[0] != Opt::Yes {
                    return Flow::Next;
                }
                let Some(id) = self.ctxs[c].this else {
                    return Flow::Next;
                };
                let pl = &mut self.players[p as usize];
                let s = pl.slot_mut(id).unwrap();
                let k = usize::from(*n).min(s.energy.len());
                let moved: Vec<Inst> = s.energy.drain(..k).collect();
                pl.deck.extend(moved);
                self.shuffle(p);
                self.ctxs[c].last_moved = k;
                Flow::Next
            }
            Step::MoveEnergy { to_this: true, .. } => {
                let Some(to) = self.ctxs[c].this else {
                    return Flow::Next;
                };
                for &e in &cards {
                    if let Some(from) = self.holder_of(p, e) {
                        self.move_energy(p, from, to, e);
                    }
                }
                self.ctxs[c].last_moved = cards.len();
                Flow::Next
            }
            Step::MoveEnergy { basic, .. } => match st.stage {
                0 => {
                    let Opt::Slot(from) = chosen[0] else {
                        unreachable!()
                    };
                    let energy: Vec<Inst> = self.players[p as usize]
                        .slot(from)
                        .map(|s| s.energy.clone())
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|&e| !*basic || self.info(e).basic_energy())
                        .collect();
                    st.slot = Some(from);
                    st.stage = 1;
                    Flow::Ask(self.card_decision(c, Prompt::Pick, &energy, 1, 1), st)
                }
                1 => {
                    st.cards = cards;
                    st.stage = 2;
                    let from = st.slot.unwrap();
                    let targets: Vec<SlotId> = self.players[p as usize]
                        .slots()
                        .filter(|s| s.id != from)
                        .map(|s| s.id)
                        .collect();
                    self.ask_slot(c, Prompt::AttachTarget, &targets, st)
                }
                _ => {
                    let Opt::Slot(to) = chosen[0] else {
                        unreachable!()
                    };
                    let (from, e) = (st.slot.unwrap(), st.cards[0]);
                    self.move_energy(p, from, to, e);
                    self.ctxs[c].last_moved = 1;
                    Flow::Next
                }
            },
            Step::DiscardOpponentToolEnergyOrStadium => {
                let Some(&x) = cards.first() else {
                    return Flow::Next;
                };
                if self.stadium == Some(x) {
                    self.stadium = None;
                    let owner = self.cards[x as usize].1 as usize;
                    self.players[owner].discard.push(x);
                    self.trim_benches();
                    return Flow::Next;
                }
                let q = 1 - p as usize;
                let ids: Vec<SlotId> = self.players[q].slots().map(|s| s.id).collect();
                for id in ids {
                    let s = self.players[q].slot_mut(id).unwrap();
                    if s.tool == Some(x) {
                        s.tool = None;
                    } else if let Some(i) = s.energy.iter().position(|&e| e == x) {
                        s.energy.remove(i);
                    } else {
                        continue;
                    }
                    self.players[q].discard.push(x);
                    break;
                }
                Flow::Next
            }
            Step::DiscardStadium => {
                if chosen[0] == Opt::Yes {
                    if let Some(st) = self.stadium.take() {
                        let owner = self.cards[st as usize].1 as usize;
                        self.players[owner].discard.push(st);
                        self.trim_benches();
                    }
                }
                Flow::Next
            }
            Step::PlaceCounters { n, on } => {
                let Opt::Slot(slot) = chosen[0] else {
                    unreachable!()
                };
                if *on != CounterTarget::OpponentBenched {
                    self.opponent_counters(p, slot, u16::from(*n) * 10);
                    return Flow::Next;
                }
                // One counter per choice, "in any way you like".
                self.opponent_counters(p, slot, 10);
                st.stage += 1;
                if st.stage >= *n {
                    return Flow::Next;
                }
                let slots = self.opponent_slots(p, true);
                self.ask_slot(c, Prompt::CounterTarget, &slots, st)
            }
            Step::DamageOpponentPokemon { amount, .. } => {
                let attacker = self.ctxs[c].this.unwrap_or_default();
                for o in chosen {
                    if let Opt::Slot(id) = o {
                        self.attack_damage(p, attacker, id, *amount);
                    }
                }
                Flow::Next
            }
            Step::MoveCounters { max } => match st.stage {
                0 => {
                    let Opt::Slot(from) = chosen[0] else {
                        unreachable!()
                    };
                    let have = self.players[p as usize]
                        .slot(from)
                        .map_or(0, |s| s.damage / 10);
                    let k = u16::from(*max).min(have) as u8;
                    st.slot = Some(from);
                    st.stage = 1;
                    Flow::Ask(
                        Decision {
                            actor: p,
                            prompt: Prompt::CounterCount,
                            options: (1..=k).map(Opt::Mode).collect(),
                            min: 1,
                            max: 1,
                            constraint: Constraint::None,
                            source: self.ctxs[c].source,
                        },
                        st,
                    )
                }
                1 => {
                    let Opt::Mode(k) = chosen[0] else {
                        unreachable!()
                    };
                    st.n = k;
                    st.stage = 2;
                    let to = self.opponent_slots(p, false);
                    self.ask_slot(c, Prompt::CounterTarget, &to, st)
                }
                _ => {
                    let Opt::Slot(to) = chosen[0] else {
                        unreachable!()
                    };
                    let amount = u16::from(st.n) * 10;
                    if let Some(s) = self.players[p as usize].slot_mut(st.slot.unwrap()) {
                        s.damage = s.damage.saturating_sub(amount);
                    }
                    // Under Battle Cage the counters still leave, and vanish
                    // (Rules Team, 2026-01-22).
                    self.opponent_counters(p, to, amount);
                    Flow::Next
                }
            },
            Step::EvolveFromHand { .. } => {
                let Opt::Action(Action::Evolve(card, slot)) = chosen[0] else {
                    unreachable!()
                };
                self.evolve(p, card, slot);
                Flow::Next
            }
            Step::TomeSwap if st.stage == 0 => {
                let Opt::Card(new) = chosen[0] else {
                    unreachable!()
                };
                st.cards = vec![new];
                st.stage = 1;
                let outs: Vec<SlotId> = self.players[p as usize]
                    .slots()
                    .filter(|s| self.info(s.top()).is_basic_pokemon())
                    .map(|s| s.id)
                    .collect();
                let Flow::Ask(mut d, st) = self.ask_slot(c, Prompt::SwitchTarget, &outs, st) else {
                    unreachable!()
                };
                d.prompt = Prompt::TomeOut;
                Flow::Ask(d, st)
            }
            Step::TomeSwap => {
                let Opt::Slot(slot) = chosen[0] else {
                    unreachable!()
                };
                let new = st.cards[0];
                self.take(p, &[new]);
                let pl = &mut self.players[p as usize];
                let s = pl.slot_mut(slot).unwrap();
                let old: Vec<Inst> = std::mem::replace(&mut s.stack, vec![new]);
                // A Basic swapped in keeps its turns in play; it hasn't evolved.
                s.evolved_turn = 0;
                s.abilities_used = 0;
                pl.discard.extend(old);
                Flow::Next
            }
            _ => Flow::Fail(format!("step {step:?} took no choice")),
        }
    }
}

fn prov_of(p: Provides) -> Prov {
    match p {
        Provides::AnyType => Prov::Any,
        p => Prov::Type(provides_type(p)),
    }
}

/// Steps that compute an attack's damage rather than act after it. A coin
/// flip counts when both outcomes only change the damage ("Flip a coin. If
/// heads, this attack does 20 more damage").
fn is_damage_modifier(step: &Step) -> bool {
    match step {
        Step::AddDamage { .. }
        | Step::SetDamage { .. }
        | Step::DamagePer { .. }
        | Step::If { .. }
        | Step::IgnoreDefenderEffects
        | Step::FlipUntilTails { .. }
        | Step::DiscardEnergyForDamage { .. } => true,
        Step::Flip { heads, tails } => heads
            .iter()
            .chain(tails.iter())
            .all(|s| matches!(s, Step::AddDamage { .. } | Step::SetDamage { .. })),
        _ => false,
    }
}

fn provides_type(p: Provides) -> EnergyType {
    match p {
        Provides::Colorless => EnergyType::Colorless,
        Provides::Grass => EnergyType::Grass,
        Provides::Fire => EnergyType::Fire,
        Provides::Water => EnergyType::Water,
        Provides::Lightning => EnergyType::Lightning,
        Provides::Psychic => EnergyType::Psychic,
        Provides::Fighting => EnergyType::Fighting,
        Provides::Darkness => EnergyType::Darkness,
        Provides::Metal => EnergyType::Metal,
        Provides::Dragon => EnergyType::Dragon,
        Provides::AnyType => EnergyType::Colorless,
    }
}

/// Whether attached Energy pays an attack cost. Each card provides one Energy.
pub fn can_pay(cost: &[EnergyType], provided: &[Prov]) -> bool {
    if provided.len() < cost.len() {
        return false;
    }
    let mut pool = provided.to_vec();
    // Typed costs first, from exact matches, then from any-type Energy.
    for t in cost.iter().filter(|t| **t != EnergyType::Colorless) {
        if let Some(i) = pool.iter().position(|p| *p == Prov::Type(*t)) {
            pool.swap_remove(i);
        } else if let Some(i) = pool.iter().position(|p| *p == Prov::Any) {
            pool.swap_remove(i);
        } else {
            return false;
        }
    }
    pool.len() >= cost.iter().filter(|t| **t == EnergyType::Colorless).count()
}

fn validate(d: &Decision, picks: &[usize], g: &Game) -> Result<(), String> {
    if picks.len() < d.min || picks.len() > d.max {
        return Err(format!(
            "{:?}: chose {}, need {}..={}",
            d.prompt,
            picks.len(),
            d.min,
            d.max
        ));
    }
    let mut s = picks.to_vec();
    s.sort_unstable();
    if s.windows(2).any(|w| w[0] == w[1]) || s.last().is_some_and(|&i| i >= d.options.len()) {
        return Err(format!("{:?}: bad option indices {picks:?}", d.prompt));
    }
    if d.constraint == Constraint::DistinctEnergyType {
        let mut types: Vec<_> = picks
            .iter()
            .filter_map(|&i| {
                if let Opt::Card(c) = d.options[i] {
                    g.info(c).energy_type
                } else {
                    None
                }
            })
            .collect();
        let n = types.len();
        types.sort_by_key(|t| *t as u8);
        types.dedup();
        if types.len() != n {
            return Err("cards must be different types of Energy".into());
        }
    }
    Ok(())
}

// ─────────────────────── observation (DESIGN.md §6) ───────────────────────

/// What one player may see. Players get this, never the `Game`.
pub struct Observation<'a> {
    g: &'a Game,
    pub me: u8,
}

impl<'a> Observation<'a> {
    pub fn info(&self, c: Inst) -> &'a CardInfo {
        self.g.info(c)
    }
    pub fn idx(&self, c: Inst) -> CardIdx {
        self.g.idx(c)
    }
    /// The Stadium in play, if any.
    pub fn stadium(&self) -> Option<Inst> {
        self.g.stadium
    }
    pub fn catalog(&self) -> &'a Catalog {
        &self.g.cat
    }
    pub fn hand(&self) -> &'a [Inst] {
        &self.g.players[self.me as usize].hand
    }
    pub fn deck_len(&self, p: u8) -> usize {
        self.g.players[p as usize].deck.len()
    }
    pub fn discard(&self, p: u8) -> &'a [Inst] {
        &self.g.players[p as usize].discard
    }
    pub fn active(&self, p: u8) -> Option<&'a Slot> {
        self.g.players[p as usize].active.as_ref()
    }
    pub fn bench(&self, p: u8) -> &'a [Slot] {
        &self.g.players[p as usize].bench
    }
    pub fn slot(&self, p: u8, id: SlotId) -> Option<&'a Slot> {
        self.g.players[p as usize].slot(id)
    }
    pub fn prizes_left(&self, p: u8) -> usize {
        self.g.players[p as usize].prizes.len()
    }
    pub fn turn(&self) -> u16 {
        self.g.turn
    }
    /// Whether you went first.
    pub fn going_first(&self) -> bool {
        self.g.first == self.me
    }
    pub fn turns_taken(&self) -> u16 {
        self.g.players[self.me as usize].turns_taken
    }
    /// You attached an Energy from hand this turn.
    pub fn energy_attached(&self) -> bool {
        self.g.players[self.me as usize].energy_attached
    }

    pub fn supporter_played(&self) -> bool {
        self.g.players[self.me as usize].supporter_played
    }
    /// Your own decklist, which you know.
    pub fn my_decklist(&self) -> &'a [CardIdx] {
        &self.g.decklists[self.me as usize]
    }
    pub fn provided(&self, s: &Slot) -> Vec<Prov> {
        self.g.provided(s)
    }
    /// What an Energy card would provide once attached.
    pub fn provides(&self, c: Inst) -> Prov {
        self.g.provides(c)
    }
    /// Retreat Cost after effects, in Energy.
    pub fn retreat_cost(&self, s: &Slot) -> usize {
        self.g.retreat_cost(s)
    }
    /// HP after effects.
    /// Damage counters can't be put on player `p`'s Pokémon `id` by the
    /// other player's effects (Battle Cage on a Benched Pokémon).
    /// Who played the Stadium in play.
    pub fn stadium_owner(&self) -> Option<u8> {
        self.g.stadium.map(|s| self.g.cards[s as usize].1)
    }
    pub fn counters_blocked(&self, p: u8, id: SlotId) -> bool {
        self.g.counters_blocked(p, id)
    }
    pub fn max_hp(&self, s: &Slot) -> u16 {
        self.g.max_hp(s)
    }
    /// Best damage this Pokémon could do now with its own attacks or ones it
    /// can copy, optionally as if it had just moved to the Active Spot.
    pub fn best_damage(&self, s: &Slot, assume_moved_to_active: bool) -> u16 {
        let mut best = 0;
        if self.g.lingers(NextTurnEffect::ThisCantAttack, Some(s.id)) {
            return 0;
        }
        for (n, atk) in self.g.info(s.top()).attacks.iter().enumerate() {
            if let Some(filter) = self.g.copies_benched(s.top(), n) {
                if !can_pay(&atk.cost, &self.g.provided(s)) {
                    continue;
                }
                for b in self.bench(self.me) {
                    if b.id == s.id || !self.g.cat.matches(self.g.idx(b.top()), filter) {
                        continue;
                    }
                    for m in 0..self.g.info(b.top()).attacks.len() {
                        if self.g.copies_benched(b.top(), m).is_none() {
                            best = best.max(self.attack_damage_free(s, b.top(), m).unwrap_or(0));
                        }
                    }
                }
                continue;
            }
            best = best.max(
                self.attack_damage(s, s.top(), n, assume_moved_to_active)
                    .unwrap_or(0),
            );
        }
        if self
            .g
            .has_continuous(s, |c| matches!(c, Continuous::UseBenchedAttacks))
        {
            for b in self.bench(self.me) {
                for (n, _) in self.g.info(b.top()).attacks.iter().enumerate() {
                    best = best.max(
                        self.attack_damage(s, b.top(), n, assume_moved_to_active)
                            .unwrap_or(0),
                    );
                }
            }
        }
        best
    }
    /// Damage of attack `n` of `card` used by Pokémon `s` (base plus
    /// conditional bonuses), or `None` if `s` can't pay for it.
    pub fn attack_damage(
        &self,
        s: &Slot,
        card: Inst,
        n: usize,
        assume_moved_to_active: bool,
    ) -> Option<u16> {
        self.attack_damage_inner(s, card, n, assume_moved_to_active, true)
    }

    /// Like `attack_damage`, ignoring the attack's cost (an attack used as
    /// another attack, such as by Seek Inspiration).
    pub fn attack_damage_free(&self, s: &Slot, card: Inst, n: usize) -> Option<u16> {
        self.attack_damage_inner(s, card, n, false, false)
    }

    /// Attack `n` of `card` is Night Joker (uses a Benched Pokémon's attack).
    pub fn copies_benched(&self, card: Inst, n: usize) -> bool {
        self.g.copies_benched(card, n).is_some()
    }

    /// The top card of your deck, if you put it there yourself.
    pub fn known_top(&self) -> Option<Inst> {
        let pl = &self.g.players[self.me as usize];
        pl.stacked_top.filter(|&c| pl.deck.last() == Some(&c))
    }

    fn attack_damage_inner(
        &self,
        s: &Slot,
        card: Inst,
        n: usize,
        assume_moved_to_active: bool,
        check_cost: bool,
    ) -> Option<u16> {
        let info = self.g.info(card);
        let a = info.attacks.get(n)?;
        if check_cost && !can_pay(&a.cost, &self.g.provided(s)) {
            return None;
        }
        let mut dmg = a.base;
        let Some(d) = info
            .def
            .as_ref()
            .and_then(|d| d.attacks.iter().find(|x| x.name == a.name))
        else {
            return Some(dmg);
        };
        let ctx = Ctx {
            player: self.me,
            this: Some(s.id),
            is_attack: true,
            ..Default::default()
        };
        for st in d.steps.iter() {
            match st {
                Step::AddDamage { amount, cond } => {
                    let ok = match cond {
                        None => true,
                        Some(k @ Cond::ThisMovedToActiveThisTurn) => {
                            assume_moved_to_active || self.g.eval(&ctx, k)
                        }
                        Some(k) => self.g.eval(&ctx, k),
                    };
                    if ok {
                        dmg += amount;
                    }
                }
                Step::DamagePer { amount, count, add } => {
                    let k = self.g.count_for(self.me, Some(s.id), count) as u16;
                    dmg = if *add { dmg + amount * k } else { amount * k };
                }
                // Expected heads before the first tails: 1.
                Step::FlipUntilTails { per } => dmg += per,
                Step::DiscardEnergyForDamage { per } => {
                    let k = self.g.players[self.me as usize]
                        .slots()
                        .flat_map(|x| x.energy.iter())
                        .filter(|&&e| self.g.info(e).basic_energy())
                        .count() as u16;
                    dmg = per * k;
                }
                _ => {}
            }
        }
        Some(dmg)
    }
}
