//! Test support: build a board, act, and read zones by card name. Card tests
//! go through the public game API (DESIGN.md §5), as in deckgym's convention.

use crate::catalog::{CardIdx, Catalog};
use crate::game::{Action, Game, Opt, Options, Prompt};
use crate::state::{Inst, Player, Slot};
use std::sync::{Arc, OnceLock};

/// The bundled fixture catalog, built once per test binary.
pub fn catalog() -> Arc<Catalog> {
    static CAT: OnceLock<Arc<Catalog>> = OnceLock::new();
    CAT.get_or_init(|| Arc::new(Catalog::fixture())).clone()
}

/// Parse a fixture decklist ("quantity tcg-data-id" lines).
pub fn decklist(cat: &Catalog, src: &str) -> Vec<CardIdx> {
    let mut out = Vec::new();
    for line in src
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let (q, id) = line.split_once(' ').expect("quantity id");
        let i = cat.idx(id).unwrap_or_else(|| panic!("unknown card {id}"));
        for _ in 0..q.parse::<usize>().unwrap() {
            out.push(i);
        }
    }
    out
}

/// A board for player 0's main phase. Cards are named by tcg-data id.
/// `deck` lists the top card first.
pub struct Board {
    cat: Arc<Catalog>,
    cards: Vec<(CardIdx, u8)>,
    me: Player,
    opponent: Player,
    turns_taken: u16,
    first: u8,
    next_slot: u32,
    goldfish: bool,
}

impl Board {
    /// A board on a custom catalog (for definitions that differ from the
    /// bundled ones).
    pub fn with_catalog(cat: Arc<Catalog>) -> Self {
        Board {
            cat,
            ..Default::default()
        }
    }
}

impl Default for Board {
    fn default() -> Self {
        Board {
            cat: catalog(),
            cards: Vec::new(),
            me: Player::default(),
            opponent: Player::default(),
            turns_taken: 2,
            first: 0,
            next_slot: 1,
            goldfish: true,
        }
    }
}

impl Board {
    fn inst(&mut self, id: &str) -> Inst {
        self.inst_for(0, id)
    }
    fn inst_for(&mut self, owner: u8, id: &str) -> Inst {
        let i = self
            .cat
            .idx(id)
            .unwrap_or_else(|| panic!("card {id} is not in the fixture catalog"));
        self.cards.push((i, owner));
        (self.cards.len() - 1) as Inst
    }
    fn slot(&mut self, id: &str, energy: &[&str]) -> Slot {
        self.slot_for(0, id, energy)
    }
    fn slot_for(&mut self, owner: u8, id: &str, energy: &[&str]) -> Slot {
        let top = self.inst_for(owner, id);
        let energy = energy.iter().map(|e| self.inst_for(owner, e)).collect();
        let s = Slot {
            id: self.next_slot,
            stack: vec![top],
            energy,
            tool: None,
            damage: 0,
            entered_turn: 0,
            evolved_turn: 0,
            abilities_used: 0,
            abilities_turn: 0,
            cond: Default::default(),
        };
        self.next_slot += 1;
        s
    }
    pub fn active(mut self, id: &str, energy: &[&str]) -> Self {
        self.me.active = Some(self.slot(id, energy));
        self
    }
    pub fn bench(mut self, id: &str, energy: &[&str]) -> Self {
        let s = self.slot(id, energy);
        self.me.bench.push(s);
        self
    }
    /// Evolve the last-added Benched Pokémon (or the Active if none) into `id`.
    pub fn evolved(mut self, id: &str) -> Self {
        let c = self.inst(id);
        let s = self
            .me
            .bench
            .last_mut()
            .or(self.me.active.as_mut())
            .unwrap();
        s.stack.push(c);
        self
    }
    /// Put damage on the last-added Benched Pokémon (or the Active if none).
    pub fn damage(mut self, amount: u16) -> Self {
        let s = self
            .me
            .bench
            .last_mut()
            .or(self.me.active.as_mut())
            .unwrap();
        s.damage = amount;
        self
    }
    /// Put a Pokémon on the opponent's Bench.
    pub fn opponent_bench(mut self, id: &str) -> Self {
        let s = self.slot_for(1, id, &[]);
        self.opponent.bench.push(s);
        self
    }
    /// Put the opponent's Active Pokémon in play.
    pub fn opponent_active(mut self, id: &str, energy: &[&str]) -> Self {
        self.opponent.active = Some(self.slot_for(1, id, energy));
        self
    }
    /// Put damage on the opponent's Active Pokémon.
    pub fn opponent_damage(mut self, amount: u16) -> Self {
        self.opponent
            .active
            .as_mut()
            .expect("opponent Active")
            .damage = amount;
        self
    }
    /// Attach a Tool to the opponent's Active Pokémon.
    pub fn opponent_tool(mut self, id: &str) -> Self {
        let c = self.inst_for(1, id);
        self.opponent.active.as_mut().expect("opponent Active").tool = Some(c);
        self
    }
    /// Put cards in the opponent's hand.
    pub fn opponent_hand(mut self, ids: &[&str]) -> Self {
        for id in ids {
            let c = self.inst_for(1, id);
            self.opponent.hand.push(c);
        }
        self
    }
    /// Give the opponent `n` cards in deck, so their next turn can start.
    pub fn opponent_deck(mut self, n: usize) -> Self {
        for _ in 0..n {
            let c = self.inst_for(1, "swsh12pt5-152");
            self.opponent.deck.push(c);
        }
        self
    }
    /// Put a Pokémon with Energy attached on the opponent's Bench.
    pub fn opponent_bench_energy(mut self, id: &str, energy: &[&str]) -> Self {
        let s = self.slot_for(1, id, energy);
        self.opponent.bench.push(s);
        self
    }
    /// Give the opponent `n` Prize cards.
    pub fn opponent_prizes(mut self, n: usize) -> Self {
        for _ in 0..n {
            let c = self.inst_for(1, "swsh12pt5-152");
            self.opponent.prizes.push(c);
        }
        self
    }
    /// A two-player game: opponent-only text stops the game instead of
    /// being skipped.
    pub fn two_player(mut self) -> Self {
        self.goldfish = false;
        self
    }
    pub fn hand(mut self, ids: &[&str]) -> Self {
        for id in ids {
            let c = self.inst(id);
            self.me.hand.push(c);
        }
        self
    }
    pub fn deck(mut self, ids: &[&str]) -> Self {
        let mut v: Vec<Inst> = ids.iter().map(|id| self.inst(id)).collect();
        v.reverse();
        v.extend(std::mem::take(&mut self.me.deck));
        self.me.deck = v;
        self
    }
    pub fn discard(mut self, ids: &[&str]) -> Self {
        for id in ids {
            let c = self.inst(id);
            self.me.discard.push(c);
        }
        self
    }
    pub fn prizes(mut self, n: usize) -> Self {
        for _ in 0..n {
            let c = self.inst("swsh12pt5-152");
            self.me.prizes.push(c);
        }
        self
    }
    /// Which of player 0's turns this is (1 = their first).
    pub fn turn(mut self, n: u16) -> Self {
        self.turns_taken = n;
        self
    }
    pub fn going_second(mut self) -> Self {
        self.first = 1;
        self
    }
    pub fn build(self) -> Game {
        let opts = Options {
            goldfish: self.goldfish,
            max_turns: 0,
            check_invariants: true,
        };
        Game::from_board(
            self.cat,
            self.cards,
            [self.me, self.opponent],
            self.turns_taken,
            self.first,
            opts,
        )
    }
}

pub fn names(g: &Game, cards: &[Inst]) -> Vec<String> {
    let mut v: Vec<String> = cards.iter().map(|&c| g.info(c).name.clone()).collect();
    v.sort();
    v
}

pub fn hand(g: &Game) -> Vec<String> {
    names(g, &g.players[0].hand)
}
pub fn discard(g: &Game) -> Vec<String> {
    names(g, &g.players[0].discard)
}
pub fn bench(g: &Game) -> Vec<String> {
    let mut v: Vec<String> = g.players[0]
        .bench
        .iter()
        .map(|s| g.info(s.top()).name.clone())
        .collect();
    v.sort();
    v
}
pub fn active(g: &Game) -> String {
    g.players[0]
        .active
        .as_ref()
        .map(|s| g.info(s.top()).name.clone())
        .unwrap_or_default()
}
pub fn deck_len(g: &Game) -> usize {
    g.players[0].deck.len()
}

pub fn sorted(v: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = v.iter().map(|s| s.to_string()).collect();
    v.sort();
    v
}

/// Put a Special Condition ("asleep", "burned", "confused", "paralyzed",
/// "poisoned") on player `p`'s Active Pokémon, as if inflicted this turn.
pub fn inflict(g: &mut Game, p: u8, cond: &str) {
    use crate::state::Rotation;
    let turn = g.turn;
    let c = &mut g.players[p as usize]
        .active
        .as_mut()
        .expect("an Active Pokémon")
        .cond;
    match cond {
        "asleep" => c.rotation = Rotation::Asleep,
        "confused" => c.rotation = Rotation::Confused,
        "paralyzed" => {
            c.rotation = Rotation::Paralyzed;
            c.paralyzed_turn = turn;
        }
        "poisoned" => c.poisoned = true,
        "burned" => c.burned = true,
        _ => panic!("unknown Special Condition {cond}"),
    }
}

/// Record that one of player `p`'s Pokémon was Knocked Out last turn.
pub fn knocked_out_last_turn(g: &mut Game, p: u8) {
    let turn = g.turn - 1;
    g.log.push(crate::state::Event::KnockedOut {
        player: p,
        slot: 0,
        card: 0,
        turn,
    });
    g.refresh_main();
}

/// The pending decision's prompt.
pub fn prompt(g: &Game) -> Option<Prompt> {
    g.decision().map(|d| d.prompt)
}

/// Take the first main action matching `f`.
pub fn act(g: &mut Game, f: impl Fn(&Game, Action) -> bool) {
    let d = g.decision().expect("a decision").clone();
    assert_eq!(
        d.prompt,
        Prompt::Main,
        "expected the main phase, got {:?}",
        d.prompt
    );
    let i = d
        .options
        .iter()
        .position(|o| matches!(o, Opt::Action(a) if f(g, *a)))
        .unwrap_or_else(|| panic!("no matching action in {:?}", d.options));
    g.answer(&[i]).unwrap();
}

/// Play the Trainer named `name` from hand.
pub fn play(g: &mut Game, name: &str) {
    act(
        g,
        |g, a| matches!(a, Action::PlayTrainer(c) if g.info(c).name == name),
    );
}

/// Whether a Trainer named `name` can be played now.
pub fn can_play(g: &Game, name: &str) -> bool {
    g.decision().is_some_and(|d| {
        d.options
            .iter()
            .any(|o| matches!(o, Opt::Action(Action::PlayTrainer(c)) if g.info(*c).name == name))
    })
}

/// Use the first Activated Ability of the Pokémon named `name`.
pub fn use_ability(g: &mut Game, name: &str) {
    act(
        g,
        |g, a| matches!(a, Action::UseAbility(s, _) if g.players[0].slot(s).is_some_and(|s| g.info(s.top()).name == name)),
    );
}

pub fn can_use_ability(g: &Game, name: &str) -> bool {
    g.decision().is_some_and(|d| {
        d.options.iter().any(|o| matches!(o, Opt::Action(Action::UseAbility(s, _)) if g.players[0].slot(*s).is_some_and(|s| g.info(s.top()).name == name)))
    })
}

/// Answer a card choice by naming cards (each name once per card wanted).
pub fn choose(g: &mut Game, wanted: &[&str]) {
    let d = g.decision().expect("a decision").clone();
    let mut picks = Vec::new();
    for w in wanted {
        let i = d
            .options
            .iter()
            .enumerate()
            .position(|(i, o)| {
                !picks.contains(&i) && matches!(o, Opt::Card(c) if g.info(*c).name == *w)
            })
            .unwrap_or_else(|| panic!("{w} is not an option in {:?}", d.prompt));
        picks.push(i);
    }
    g.answer(&picks).unwrap();
}

/// Card names offered by the pending decision.
pub fn offered(g: &Game) -> Vec<String> {
    let d = g.decision().expect("a decision");
    let mut v: Vec<String> = d
        .options
        .iter()
        .filter_map(|o| {
            if let Opt::Card(c) = o {
                Some(g.info(*c).name.clone())
            } else {
                None
            }
        })
        .collect();
    v.sort();
    v
}

/// Answer a slot choice with the Pokémon named `name`.
/// Choose the opponent's Pokémon named `name` (the first, if several).
pub fn choose_opponent_slot(g: &mut Game, name: &str) {
    let d = g.decision().expect("a decision").clone();
    let i = d
        .options
        .iter()
        .position(|o| matches!(o, Opt::Slot(s) if g.players[1].slot(*s).is_some_and(|s| g.info(s.top()).name == name)))
        .unwrap_or_else(|| panic!("opponent's {name} is not a slot option"));
    g.answer(&[i]).unwrap();
}

pub fn choose_slot(g: &mut Game, name: &str) {
    let d = g.decision().expect("a decision").clone();
    let i = d
        .options
        .iter()
        .position(|o| matches!(o, Opt::Slot(s) if g.players[0].slot(*s).is_some_and(|s| g.info(s.top()).name == name)))
        .unwrap_or_else(|| panic!("{name} is not a slot option"));
    g.answer(&[i]).unwrap();
}

pub fn yes(g: &mut Game) {
    assert_eq!(prompt(g), Some(Prompt::UseTriggered));
    g.answer(&[0]).unwrap();
}

/// The pending decision's (min, max).
pub fn bounds(g: &Game) -> (usize, usize) {
    let d = g.decision().expect("a decision");
    (d.min, d.max)
}
