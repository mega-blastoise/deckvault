//! Simulation runners (DESIGN.md §4.5–4.6): players, goldfish setup
//! simulation, and coverage.

mod scripted;
pub use scripted::{Plan, Scripted};
pub mod cli;
mod versus;
pub use versus::{versus_game, VersusRecord};

use std::collections::HashMap;
use std::sync::Arc;
use tcg_effects::{Continuous, Dest, Stage, Step, TrainerKind, Trigger};
use tcg_rules::catalog::Kind;
use tcg_rules::{
    can_pay, Action, CardIdx, Catalog, Constraint, Coverage, Decision, Event, Game, Inst,
    Observation, Opt, Options, Outcome, Prompt, Slot,
};

/// Anything that answers decisions from an observation (DESIGN.md §4.5).
pub trait Player {
    fn decide(&mut self, obs: &Observation, d: &Decision) -> Vec<usize>;
}

// ───────────────────────────── random player ─────────────────────────────

/// Uniformly random legal answers. Used for fuzzing (DESIGN.md §5).
pub struct RandomPlayer {
    state: u64,
}

impl RandomPlayer {
    pub fn new(seed: u64) -> Self {
        RandomPlayer {
            state: seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407)
                | 1,
        }
    }
    fn next(&mut self, n: usize) -> usize {
        // xorshift64*; good enough for picking options.
        self.state ^= self.state >> 12;
        self.state ^= self.state << 25;
        self.state ^= self.state >> 27;
        (self.state.wrapping_mul(2685821657736338717) >> 33) as usize % n.max(1)
    }
}

impl Player for RandomPlayer {
    fn decide(&mut self, _obs: &Observation, d: &Decision) -> Vec<usize> {
        let k = d.min + self.next(d.max - d.min + 1);
        let mut idx: Vec<usize> = (0..d.options.len()).collect();
        for i in 0..k {
            let j = i + self.next(idx.len() - i);
            idx.swap(i, j);
        }
        idx.truncate(k);
        idx
    }
}

// ───────────────────────────── goldfish player ─────────────────────────────

/// A heuristic player for your own turns with no opponent (tier 0 in
/// DESIGN.md §4.5). It develops the board toward the deck's evolution lines,
/// powers up the Pokémon with the strongest attack, and attacks.
#[derive(Default)]
pub struct Goldfish;

impl Goldfish {
    fn names_in_play<'a>(obs: &Observation<'a>) -> Vec<&'a str> {
        obs.active(obs.me)
            .into_iter()
            .chain(obs.bench(obs.me))
            .map(|s| obs.info(s.top()).name.as_str())
            .collect()
    }

    /// How much the player wants a card in hand right now.
    fn want(obs: &Observation, c: Inst) -> i32 {
        let info = obs.info(c);
        let cat = obs.catalog();
        let in_play = Self::names_in_play(obs);
        let in_hand = |n: &str| {
            obs.hand()
                .iter()
                .filter(|&&h| obs.info(h).name == n)
                .count() as i32
        };
        let deck: Vec<&tcg_rules::catalog::CardInfo> =
            obs.my_decklist().iter().map(|&i| cat.get(i)).collect();
        match info.kind {
            Kind::Pokemon {
                stage: Stage::Basic,
            } => {
                let starts_line = deck
                    .iter()
                    .any(|d| d.evolves_from.as_deref() == Some(info.name.as_str()));
                let have = in_play.iter().filter(|n| **n == info.name).count() as i32
                    + in_hand(&info.name);
                // A Pokémon whose attacks Night Joker borrows (N's Zekrom).
                let lender = !info.attacks.is_empty()
                    && deck.iter().any(|d| {
                        d.def.as_ref().is_some_and(|def| {
                            def.attacks.iter().any(|a| {
                                matches!(a.steps.first(), Some(Step::CopyBenchedAttack { filter })
                                    if cat.matches(obs.idx(c), filter))
                            })
                        })
                    })
                    && info.attacks.iter().map(|a| a.base).max().unwrap_or(0) >= 60;
                // With Transformation Tome, the Basic it brings back (N's
                // Darumaka) is played from the discard pile: discard one.
                let tome_fodder = starts_line
                    && deck.iter().any(|d| {
                        d.def
                            .as_ref()
                            .and_then(|x| x.play.as_ref())
                            .is_some_and(|p| p.steps.iter().any(|st| matches!(st, Step::TomeSwap)))
                    })
                    && !obs
                        .discard(obs.me)
                        .iter()
                        .any(|&x| obs.info(x).name == info.name)
                    && !in_play.contains(&info.name.as_str());
                let base = if tome_fodder {
                    -10
                } else if starts_line {
                    45
                } else if lender {
                    50
                } else if !info.abilities.is_empty() {
                    30
                } else {
                    12
                };
                // Never one Knock Out from losing: with an opponent, keep
                // backups on the Bench (or Basics in hand to bench).
                let backups = obs.bench(obs.me).len() as i32
                    + obs
                        .hand()
                        .iter()
                        .filter(|&&h| h != c && obs.info(h).is_basic_pokemon())
                        .count() as i32;
                let thin = if !Self::has_opponent(obs) {
                    0
                } else {
                    match backups {
                        0 => 70,
                        1 => 30,
                        _ => 0,
                    }
                };
                base - 15 * have + thin
            }
            Kind::Pokemon { stage } => {
                let from = info.evolves_from.as_deref().unwrap_or("");
                let ready = in_play.contains(&from) || in_hand(from) > 0;
                let candy_ready = stage == Stage::Stage2
                    && cat
                        .evolves_from
                        .get(from)
                        .is_some_and(|b| in_play.contains(&b.as_str()));
                (if ready || candy_ready { 55 } else { 25 }) - 20 * in_hand(&info.name)
            }
            Kind::Trainer(TrainerKind::Supporter)
                if !obs.supporter_played() && Self::gusts(obs, c) && Self::gust_ready(obs) =>
            {
                70
            }
            Kind::Trainer(TrainerKind::Supporter)
                if Self::accelerates(obs, c) && Self::attacker_short(obs) =>
            {
                50
            }
            Kind::Trainer(TrainerKind::Supporter) => {
                if obs
                    .hand()
                    .iter()
                    .any(|&h| obs.info(h).kind == Kind::Trainer(TrainerKind::Supporter))
                {
                    5
                } else {
                    40
                }
            }
            Kind::Trainer(TrainerKind::Item)
                if Self::accelerates(obs, c) && Self::attacker_short(obs) =>
            {
                38
            }
            Kind::Trainer(TrainerKind::Item) => 20,
            // Festival Grounds while a Festival Lead Pokémon is in play and
            // it isn't: it doubles the attacks.
            Kind::Trainer(TrainerKind::Stadium)
                if info.name == "Festival Grounds"
                    && obs
                        .stadium()
                        .is_none_or(|st| obs.info(st).name != info.name)
                    && in_hand(&info.name) == 0
                    && Self::festival_lead_in_play(obs) =>
            {
                90
            }
            Kind::Trainer(TrainerKind::Stadium) if Self::stadium_value(obs, c) > 0 => {
                25 + Self::stadium_value(obs, c) / 4 - 20 * (in_hand(&info.name) - 1).max(0)
            }
            Kind::Trainer(TrainerKind::Tool)
                if info.def.as_ref().is_some_and(|d| {
                    d.continuous
                        .iter()
                        .any(|k| matches!(k, Continuous::AttackBonus { .. }))
                }) =>
            {
                25
            }
            Kind::Trainer(_) => 5,
            Kind::Energy { .. } => {
                if obs
                    .hand()
                    .iter()
                    .any(|&h| matches!(obs.info(h).kind, Kind::Energy { .. }))
                {
                    5
                } else {
                    32
                }
            }
        }
    }

    fn damage(obs: &Observation, s: &Slot, moved: bool) -> u16 {
        obs.best_damage(s, moved)
    }

    /// The best attack the slot could reach if it had one more Energy `e`.
    pub(crate) fn gains_attack(obs: &Observation, s: &Slot, e: Inst) -> bool {
        let info = obs.info(s.top());
        let mut prov = obs.provided(s);
        let before = info
            .attacks
            .iter()
            .filter(|a| can_pay(&a.cost, &prov))
            .count();
        prov.push(obs.provides(e));
        info.attacks
            .iter()
            .filter(|a| can_pay(&a.cost, &prov))
            .count()
            > before
    }

    /// How many more Energy of any type paying `cost` needs with `prov`
    /// attached.
    fn energy_short(cost: &[tcg_effects::EnergyType], prov: &[tcg_rules::Prov]) -> usize {
        let mut p = prov.to_vec();
        (0..=cost.len())
            .find(|_| {
                let ok = can_pay(cost, &p);
                p.push(tcg_rules::Prov::Any);
                ok
            })
            .unwrap_or(cost.len())
    }

    /// Attaching `e` to `s` brings at least one of its attacks closer to
    /// being paid for (two Fire don't help a Fire and Psychic attack).
    fn energy_helps(obs: &Observation, s: &Slot, e: Inst) -> bool {
        let prov = obs.provided(s);
        let mut with = prov.clone();
        with.push(obs.provides(e));
        obs.info(s.top())
            .attacks
            .iter()
            .any(|a| Self::energy_short(&a.cost, &with) < Self::energy_short(&a.cost, &prov))
    }

    fn top_attack(obs: &Observation, s: &Slot) -> u16 {
        let top = s.top();
        obs.info(top)
            .attacks
            .iter()
            .enumerate()
            .map(|(n, a)| {
                if obs.copies_benched(top, n) {
                    // Night Joker: the best printed attack it could borrow.
                    obs.bench(obs.me)
                        .iter()
                        .filter(|b| b.id != s.id && obs.info(b.top()).name.starts_with("N's "))
                        .flat_map(|b| obs.info(b.top()).attacks.iter().map(|x| x.base))
                        .max()
                        .unwrap_or(0)
                } else {
                    a.base
                }
            })
            .max()
            .unwrap_or(0)
            + if obs.info(s.top()).stage() != Some(Stage::Basic) {
                30
            } else {
                0
            }
    }

    fn best_benched_damage(obs: &Observation) -> u16 {
        obs.bench(obs.me)
            .iter()
            .map(|s| Self::damage(obs, s, true))
            .max()
            .unwrap_or(0)
    }

    fn score(obs: &Observation, a: Action) -> Option<i32> {
        let me = obs.me;
        let active = obs.active(me);
        let active_dmg = active.map_or(0, |s| Self::damage(obs, s, false));
        Some(match a {
            Action::Evolve(..) => 90,
            Action::UseAbility(slot, n) => {
                // Never shuffle away your last Pokémon in play.
                let s = obs.slot(me, slot)?;
                let leaves = obs
                    .info(s.top())
                    .def
                    .as_ref()
                    .and_then(|d| d.abilities.get(n as usize))
                    .is_some_and(|ab| {
                        let mut all = Vec::new();
                        tcg_effects::Step::walk(&ab.steps, &mut all);
                        all.iter()
                            .any(|st| matches!(st, tcg_effects::Step::ShuffleSelfIntoDeck))
                    });
                if leaves && obs.bench(me).is_empty() {
                    return None;
                }
                let draws = obs
                    .info(s.top())
                    .def
                    .as_ref()
                    .and_then(|d| d.abilities.get(n as usize))
                    .is_some_and(|ab| Self::draws(&ab.steps));
                if draws && Self::low_deck(obs) {
                    return None;
                }
                let ab = obs
                    .info(s.top())
                    .def
                    .as_ref()
                    .and_then(|d| d.abilities.get(n as usize));
                // Discard-to-draw (Trade): only with a thin hand and a deck
                // that can afford it.
                if draws && ab.is_some_and(|a| !a.cost.is_empty()) {
                    let name = &obs.info(s.top()).name;
                    let used = obs
                        .active(me)
                        .into_iter()
                        .chain(obs.bench(me))
                        .filter(|x| {
                            &obs.info(x.top()).name == name
                                && x.abilities_turn == obs.turn()
                                && x.abilities_used != 0
                        })
                        .count();
                    let cap = if obs.deck_len(me) > 28 { 2 } else { 1 };
                    if used >= cap
                        || obs.hand().len() > 5
                        || (Self::has_opponent(obs) && obs.deck_len(me) <= 14)
                    {
                        return None;
                    }
                    return Some(84);
                }
                // Subjugating Chains: only to bring up an attacker that does
                // more than the Active.
                if ab.is_some_and(|a| {
                    matches!(
                        a.steps.first(),
                        Some(Step::Switch {
                            who: tcg_effects::Who::You,
                            ..
                        })
                    )
                }) {
                    let Some(Step::Switch { filter, .. }) = ab.and_then(|a| a.steps.first()) else {
                        unreachable!()
                    };
                    let defending = obs.active(1 - me);
                    let better = obs.bench(me).iter().any(|b| {
                        let mut poisoned = b.clone();
                        poisoned.cond.poisoned = true;
                        let bonus = defending.map_or(0, |d| Self::tool_bonus(obs, &poisoned, d));
                        let d = Self::damage(obs, b, true) + bonus;
                        obs.catalog().matches(obs.idx(b.top()), filter)
                            && d > active_dmg
                            && d >= 100
                    });
                    if !better {
                        return None;
                    }
                    return Some(86);
                }
                85
            }
            Action::PlayTrainer(c) => {
                if !Self::does_something(obs, c) {
                    return None;
                }
                let info = obs.info(c);
                match (info.kind, info.name.as_str()) {
                    (_, "Switch") => {
                        if Self::best_benched_damage(obs) > active_dmg {
                            75
                        } else {
                            return None;
                        }
                    }
                    (_, "Rare Candy") => 88,
                    (_, "Transformation Tome") => {
                        // Only to bring in a Basic whose evolution is in hand.
                        let ready = obs.discard(me).iter().any(|&c| {
                            let ci = obs.info(c);
                            ci.is_basic_pokemon()
                                && obs.hand().iter().any(|&h| {
                                    obs.info(h).evolves_from.as_deref() == Some(ci.name.as_str())
                                })
                        });
                        let spent = obs
                            .active(me)
                            .into_iter()
                            .chain(obs.bench(me))
                            .any(|s| Self::spent(obs, s));
                        if ready && spent {
                            89
                        } else {
                            return None;
                        }
                    }
                    (_, "Ultra Ball") => {
                        if obs.hand().len() >= 5
                            || (obs.hand().len() >= 3 && Self::missing_evolution(obs))
                        {
                            60
                        } else {
                            return None;
                        }
                    }
                    (Kind::Trainer(TrainerKind::Stadium), "Festival Grounds")
                        if Self::festival_lead_in_play(obs) =>
                    {
                        80
                    }
                    (Kind::Trainer(TrainerKind::Stadium), _)
                        if Self::stadium_value(obs, c) != 0
                            || obs
                                .stadium()
                                .is_some_and(|st| Self::stadium_value(obs, st) != 0) =>
                    {
                        let mine = obs.stadium_owner() == Some(me);
                        let current = obs.stadium().map_or(0, |st| {
                            let v = Self::stadium_value(obs, st);
                            if mine {
                                v
                            } else {
                                v.min(0)
                            }
                        });
                        let v = Self::stadium_value(obs, c);
                        if v > 0 && v > current {
                            55 + v / 10
                        } else {
                            return None;
                        }
                    }
                    (Kind::Trainer(TrainerKind::Supporter), _)
                        if Self::finisher(obs, c).is_some() =>
                    {
                        if Self::finisher(obs, c) == Some(true) {
                            78
                        } else {
                            return None;
                        }
                    }
                    (Kind::Trainer(TrainerKind::Item), _) => 70,
                    (Kind::Trainer(TrainerKind::Supporter), _)
                        if Self::accelerates(obs, c) && Self::attacker_short(obs) =>
                    {
                        62
                    }
                    (Kind::Trainer(TrainerKind::Supporter), _) => 45,
                    _ => 30,
                }
            }
            Action::PlayBasic(c) => 40 + Self::want(obs, c).max(0) / 2,
            // Excited Dive and the like: a free Pokémon onto the Bench.
            Action::UseHandAbility(c, _) => 45 + Self::want(obs, c).max(0) / 2,
            Action::AttachEnergy(e, slot) => {
                let s = obs.slot(me, slot)?;
                let gain = if Self::gains_attack(obs, s, e) { 25 } else { 0 };
                if !Self::energy_helps(obs, s, e) {
                    return Some(1);
                }
                40 + gain + (Self::top_attack(obs, s) / 20) as i32
            }
            Action::AttachTool(t, slot) => {
                let s = obs.slot(me, slot)?;
                let is_active = active.is_some_and(|a| a.id == slot);
                let tinfo = obs.info(s.top());
                let effects = obs
                    .info(t)
                    .def
                    .as_ref()
                    .map(|d| d.continuous.clone())
                    .unwrap_or_default();
                let mut score = 20;
                for c in effects.iter() {
                    match c {
                        // Damage Tools on a Pokémon that attacks, the Active
                        // first (Brave Bangle on Dipplin, not Thwackey).
                        Continuous::AttackBonus { no_rule_box, .. } => {
                            if *no_rule_box && tinfo.rule_box {
                                return None;
                            }
                            // Held until the Active attacks now and is the
                            // best damage dealer in play.
                            let now = Self::damage(obs, s, false);
                            if !is_active || now == 0 || now < Self::best_benched_damage(obs) {
                                return None;
                            }
                            score = 50;
                        }
                        Continuous::RetreatCost { .. } => {
                            score = if is_active && obs.retreat_cost(s) > 0 {
                                40
                            } else {
                                10
                            };
                        }
                        Continuous::Hp { .. } => {
                            score = if is_active { 35 } else { 20 };
                        }
                        _ => {}
                    }
                }
                score
            }
            Action::Retreat(to) => {
                let s = obs.slot(me, to)?;
                if Self::damage(obs, s, true) > active_dmg
                    && obs.retreat_cost(active?) <= active?.energy.len()
                {
                    72
                } else if active_dmg == 0
                    && Self::best_benched_damage(obs) == 0
                    && obs.retreat_cost(active?) == 0
                    && Self::active_only_ability(obs, s)
                    && !Self::active_only_ability(obs, active?)
                {
                    // A free pivot into an Ability usable only from the
                    // Active Spot (Run Errand) when the Active can't attack.
                    // Before other abilities, Items and Supporters, so its
                    // draw comes first.
                    95
                } else {
                    return None;
                }
            }
            Action::Attack(n) => {
                let s = active?;
                // Prefer the attack with the most damage now, with its
                // conditional bonuses; avoid attacks whose text isn't implemented.
                if obs.info(s.top()).coverage == Coverage::Partial {
                    return None;
                }
                if Self::seeks(obs, s.top(), n as usize) {
                    obs.attack_damage(s, s.top(), n as usize, false)?;
                    return Some(10 + Self::seek_value(obs, s, obs.known_top()) / 10);
                }
                10 + (obs.attack_damage(s, s.top(), n as usize, false)? / 10) as i32
            }
            Action::CopiedAttack(from, n) => {
                let s = active?;
                let card = obs.slot(me, from)?.top();
                if obs.info(card).coverage == Coverage::Partial {
                    return None;
                }
                // Night Joker pays its own cost; Memory Helix pays the copy's.
                let joker =
                    (0..obs.info(s.top()).attacks.len()).any(|k| obs.copies_benched(s.top(), k));
                if joker {
                    10 + Self::attack_value(obs, s, card, n as usize) / 10
                } else {
                    10 + (obs.attack_damage(s, card, n as usize, false)? / 10) as i32
                }
            }
            // Used just before a Seek Inspiration attack (see stack_first).
            Action::UseStadium => return None,
            Action::EndTurn => 1,
        })
    }

    /// Attack `n` of `card` is Seek Inspiration.
    pub(crate) fn seeks(obs: &Observation, card: Inst, n: usize) -> bool {
        let info = obs.info(card);
        let Some(a) = info.attacks.get(n) else {
            return false;
        };
        info.def.as_ref().is_some_and(|d| {
            d.attacks
                .iter()
                .any(|x| x.name == a.name && matches!(x.steps.first(), Some(Step::SeekInspiration)))
        })
    }

    /// Damage attack `n` of `card` would do if used by `s` (cost ignored),
    /// counting spread damage to the opponent's other Pokémon.
    fn attack_value(obs: &Observation, s: &Slot, card: Inst, n: usize) -> i32 {
        let info = obs.info(card);
        let Some(a) = info.attacks.get(n) else {
            return 0;
        };
        let mut v = i32::from(obs.attack_damage_free(s, card, n).unwrap_or(0));
        let opp = 1 - obs.me;
        let steps = info
            .def
            .as_ref()
            .and_then(|d| d.attacks.iter().find(|x| x.name == a.name))
            .map(|x| x.steps.clone());
        for st in steps.iter().flat_map(|x| x.iter()) {
            match st {
                Step::DamageOpponentPokemon {
                    amount,
                    count,
                    benched,
                    filter,
                } => {
                    let targets = obs
                        .active(opp)
                        .into_iter()
                        .filter(|_| !*benched)
                        .chain(obs.bench(opp))
                        .filter(|t| obs.catalog().matches(obs.idx(t.top()), filter))
                        .count();
                    v += i32::from(*amount) * targets.min(usize::from(*count)) as i32;
                }
                Step::PlaceCounters { n, .. } => v += 10 * i32::from(*n),
                Step::DamageThis { amount } => v -= i32::from(*amount) / 2,
                _ => {}
            }
        }
        v
    }

    /// The best attack a discarded `card` lends to Seek Inspiration from `s`.
    fn copy_value(obs: &Observation, s: &Slot, card: Inst) -> i32 {
        let info = obs.info(card);
        if !matches!(info.kind, Kind::Pokemon { .. }) || info.rule_box {
            return 0;
        }
        (0..info.attacks.len())
            .map(|n| Self::attack_value(obs, s, card, n))
            .max()
            .unwrap_or(0)
    }

    /// Expected damage of Seek Inspiration from `s`: the known top card's
    /// attack, else the average over the cards not yet seen.
    fn seek_value(obs: &Observation, s: &Slot, top: Option<Inst>) -> i32 {
        if let Some(c) = top {
            return Self::copy_value(obs, s, c);
        }
        let mut unseen: Vec<CardIdx> = obs.my_decklist().to_vec();
        let me = obs.me;
        let seen = obs.hand().iter().chain(obs.discard(me)).copied().chain(
            obs.active(me)
                .into_iter()
                .chain(obs.bench(me))
                .flat_map(|t| t.cards()),
        );
        for c in seen {
            if let Some(i) = unseen.iter().position(|&x| x == obs.idx(c)) {
                unseen.swap_remove(i);
            }
        }
        if unseen.is_empty() {
            return 0;
        }
        let total: i32 = unseen
            .iter()
            .map(|&ci| {
                let info = obs.catalog().get(ci);
                if !matches!(info.kind, Kind::Pokemon { .. }) || info.rule_box {
                    return 0;
                }
                obs.hand()
                    .iter()
                    .chain(obs.discard(me))
                    .find(|&&c| obs.idx(c) == ci)
                    .map_or(
                        info.attacks
                            .iter()
                            .map(|a| i32::from(a.base))
                            .max()
                            .unwrap_or(0),
                        |&c| Self::copy_value(obs, s, c),
                    )
            })
            .sum();
        total / unseen.len() as i32
    }

    /// A Trainer that attaches Energy (Janine's Secret Art, N's PP Up).
    pub(crate) fn accelerates(obs: &Observation, c: Inst) -> bool {
        obs.info(c)
            .def
            .as_ref()
            .and_then(|d| d.play.as_ref())
            .is_some_and(|p| {
                let mut all = Vec::new();
                Step::walk(&p.steps, &mut all);
                all.iter().any(|st| matches!(st, Step::Attach { .. }))
            })
    }

    /// An evolved Pokémon or Pokémon ex in play can't pay for any attack.
    pub(crate) fn attacker_short(obs: &Observation) -> bool {
        obs.active(obs.me)
            .into_iter()
            .chain(obs.bench(obs.me))
            .filter(|s| {
                let i = obs.info(s.top());
                i.ex || i.stage() != Some(Stage::Basic)
            })
            .any(|s| {
                let prov = obs.provided(s);
                !obs.info(s.top())
                    .attacks
                    .iter()
                    .any(|a| can_pay(&a.cost, &prov))
            })
    }

    /// How much a Stadium helps you now (negative: it helps the opponent).
    /// Covers Gravity Mountain, N's Castle and Team Rocket's Watchtower.
    pub(crate) fn stadium_value(obs: &Observation, st: Inst) -> i32 {
        let Some(def) = obs.info(st).def.as_ref() else {
            return 0;
        };
        let me = obs.me;
        let side =
            |p: u8| -> Vec<&Slot> { obs.active(p).into_iter().chain(obs.bench(p)).collect() };
        let mut v = 0;
        for c in def.continuous.iter() {
            match c {
                Continuous::HpForStage { stage, .. } => {
                    let n = |p: u8| {
                        side(p)
                            .iter()
                            .filter(|s| obs.info(s.top()).stage() == Some(*stage))
                            .map(|s| if obs.info(s.top()).ex { 2 } else { 1 })
                            .sum::<i32>()
                    };
                    v += 40 * (n(1 - me) - n(me));
                }
                Continuous::NoAbilitiesFor { filter } => {
                    let n = |p: u8| {
                        side(p)
                            .iter()
                            .filter(|s| {
                                !obs.info(s.top()).abilities.is_empty()
                                    && obs.catalog().matches(obs.idx(s.top()), filter)
                            })
                            .count() as i32
                    };
                    v += 30 * (n(1 - me) - n(me));
                }
                Continuous::NoRetreatFor { filter } => {
                    let n = |p: u8| {
                        side(p)
                            .iter()
                            .filter(|s| obs.catalog().matches(obs.idx(s.top()), filter))
                            .count() as i32
                    };
                    v += 8 * (n(me) - n(1 - me));
                }
                _ => {}
            }
        }
        v
    }

    /// A Supporter whose only effect is more damage this turn (Black Belt's
    /// Training). `Some(true)`: it turns this turn's attack into a Knock Out;
    /// `Some(false)`: hold it; `None`: not such a card.
    pub(crate) fn finisher(obs: &Observation, c: Inst) -> Option<bool> {
        let steps = obs.info(c).def.as_ref()?.play.as_ref()?.steps.clone();
        let (amount, defender_ex) = match steps.first()? {
            Step::NextTurn {
                effect:
                    tcg_effects::NextTurnEffect::AttacksDoMore {
                        amount,
                        defender_ex,
                        ..
                    },
                during: tcg_effects::During::ThisTurn,
                ..
            } if steps.len() == 1 => (*amount, *defender_ex),
            _ => return None,
        };
        let me = obs.me;
        let (Some(a), Some(d)) = (obs.active(me), obs.active(1 - me)) else {
            return Some(false);
        };
        if defender_ex && !obs.info(d.top()).ex {
            return Some(false);
        }
        let left = obs.max_hp(d).saturating_sub(d.damage);
        let dmg = Self::damage_this_turn(obs, a) + Self::tool_bonus(obs, a, d);
        Some(dmg > 0 && dmg < left && dmg + amount >= left)
    }

    /// Damage the attacker's Tool adds against the Defending Pokémon
    /// (Binding Mochi while Poisoned, Brave Bangle against an ex).
    pub(crate) fn tool_bonus(obs: &Observation, a: &Slot, d: &Slot) -> u16 {
        let Some(t) = a.tool else { return 0 };
        let ai = obs.info(a.top());
        let di = obs.info(d.top());
        obs.info(t).def.as_ref().map_or(0, |def| {
            def.continuous
                .iter()
                .map(|c| match c {
                    Continuous::AttackBonus {
                        amount,
                        defender_ex,
                        no_rule_box,
                        holder_poisoned,
                        holder,
                        ..
                    } if (!defender_ex || di.ex)
                        && (!no_rule_box || !ai.rule_box)
                        && (!holder_poisoned || a.cond.poisoned)
                        && holder.as_ref().is_none_or(|h| *h == ai.name) =>
                    {
                        *amount
                    }
                    _ => 0,
                })
                .sum()
        })
    }

    /// A Basic whose only Abilities fire when it's played onto the Bench and
    /// have been used (Meowth ex after Last-Ditch Catch).
    pub(crate) fn spent(obs: &Observation, s: &Slot) -> bool {
        let info = obs.info(s.top());
        info.is_basic_pokemon()
            && s.energy.is_empty()
            && info.def.as_ref().is_some_and(|d| {
                !d.abilities.is_empty()
                    && d.abilities
                        .iter()
                        .all(|a| a.trigger == tcg_effects::Trigger::OnPlayToBench)
            })
    }

    /// Transformation Tome: bring in the Basic whose evolution is in hand
    /// (N's Darumaka with N's Darmanitan), else the one we want most.
    pub(crate) fn tome_in(obs: &Observation, d: &Decision) -> usize {
        (0..d.options.len())
            .max_by_key(|&i| match d.options[i] {
                Opt::Card(c) => {
                    let name = &obs.info(c).name;
                    let evo = obs
                        .hand()
                        .iter()
                        .any(|&h| obs.info(h).evolves_from.as_deref() == Some(name.as_str()));
                    // A line not yet in play first (Darumaka over a 4th Zorua).
                    let fresh = !obs
                        .active(obs.me)
                        .into_iter()
                        .chain(obs.bench(obs.me))
                        .any(|s| obs.info(s.stack[0]).name == *name);
                    (evo as i32) * 1000 + (fresh as i32) * 500 + Self::want(obs, c)
                }
                _ => i32::MIN,
            })
            .unwrap_or(0)
    }

    /// Transformation Tome: swap out a spent Pokémon that has done its job
    /// (Meowth ex after Last-Ditch Catch): a Basic with no attack worth
    /// using and no Energy, from the Bench before the Active.
    pub(crate) fn tome_out(obs: &Observation, d: &Decision) -> usize {
        let active = obs.active(obs.me).map(|a| a.id);
        (0..d.options.len())
            .min_by_key(|&i| match d.options[i] {
                Opt::Slot(id) => obs.slot(obs.me, id).map_or(i32::MAX, |s| {
                    let info = obs.info(s.top());
                    (if Self::spent(obs, s) { -1000 } else { 0 })
                        + 100 * s.energy.len() as i32
                        + i32::from(Self::top_attack(obs, s)) / 10
                        + if Some(id) == active { 50 } else { 0 }
                        + if info.ex { 0 } else { 20 }
                }),
                _ => i32::MAX,
            })
            .unwrap_or(0)
    }

    /// The copied attack that does the most (Seek Inspiration).
    pub(crate) fn copy_attack_choice(obs: &Observation, d: &Decision) -> usize {
        let (Some(s), Some(ci)) = (obs.active(obs.me), d.source) else {
            return 0;
        };
        let card = obs
            .discard(obs.me)
            .iter()
            .rev()
            .copied()
            .find(|&c| obs.idx(c) == ci);
        let Some(card) = card else { return 0 };
        (0..d.options.len())
            .max_by_key(|&i| match d.options[i] {
                Opt::Mode(n) => Self::attack_value(obs, s, card, n as usize),
                _ => i32::MIN,
            })
            .unwrap_or(0)
    }

    /// Before a Seek Inspiration attack, use a Stadium that puts the best
    /// lender from hand on top of the deck (Academy at Night).
    pub(crate) fn stack_first(obs: &Observation, d: &Decision, chosen: usize) -> usize {
        // A lender put on top of the deck this turn: attack before a draw or
        // shuffle takes it away.
        if let (Some(s), Some(top)) = (obs.active(obs.me), obs.known_top()) {
            let seek = d.options.iter().position(|o| {
                matches!(o, Opt::Action(Action::Attack(n)) if Self::seeks(obs, s.top(), *n as usize))
            });
            if let Some(i) = seek {
                let lent = Self::copy_value(obs, s, top);
                let best_other = (0..obs.info(s.top()).attacks.len())
                    .filter(|&n| !Self::seeks(obs, s.top(), n))
                    .filter_map(|n| obs.attack_damage(s, s.top(), n, false))
                    .max()
                    .unwrap_or(0);
                if lent > i32::from(best_other) {
                    return i;
                }
            }
        }
        let Some(Opt::Action(Action::Attack(n))) = d.options.get(chosen) else {
            return chosen;
        };
        let Some(s) = obs.active(obs.me) else {
            return chosen;
        };
        if !Self::seeks(obs, s.top(), *n as usize) {
            return chosen;
        }
        let Some(i) = d
            .options
            .iter()
            .position(|o| matches!(o, Opt::Action(Action::UseStadium)))
        else {
            return chosen;
        };
        let now = Self::seek_value(obs, s, obs.known_top());
        let best_in_hand = obs
            .hand()
            .iter()
            .map(|&c| Self::copy_value(obs, s, c))
            .max()
            .unwrap_or(0);
        if best_in_hand > now && Self::stadium_stacks(obs) {
            i
        } else {
            chosen
        }
    }

    fn stadium_stacks(obs: &Observation) -> bool {
        obs.stadium().is_some_and(|st| {
            obs.info(st).def.as_ref().is_some_and(|d| {
                d.abilities
                    .iter()
                    .any(|a| a.steps.iter().any(Self::to_deck_top))
            })
        })
    }

    fn to_deck_top(st: &Step) -> bool {
        matches!(
            st,
            Step::Search {
                to: Dest::DeckTop,
                ..
            } | Step::MoveSelection {
                to: Dest::DeckTop,
                ..
            }
        )
    }

    /// Cards chosen to go on top of the deck while a Pokémon with Seek
    /// Inspiration is in play: the best lenders first (the first chosen is
    /// the top card).
    pub(crate) fn stack_choice(obs: &Observation, d: &Decision) -> Option<Vec<usize>> {
        if !matches!(
            d.prompt,
            Prompt::Search | Prompt::Pick | Prompt::MoveSelection
        ) {
            return None;
        }
        let src = obs.catalog().get(d.source?).def.as_ref()?;
        let stacks = src
            .play
            .iter()
            .flat_map(|p| p.steps.iter())
            .chain(src.abilities.iter().flat_map(|a| a.steps.iter()))
            .any(Self::to_deck_top);
        if !stacks {
            return None;
        }
        let me = obs.me;
        let seeker =
            obs.active(me).into_iter().chain(obs.bench(me)).find(|t| {
                (0..obs.info(t.top()).attacks.len()).any(|n| Self::seeks(obs, t.top(), n))
            })?;
        let k = d.max.max(d.min).min(d.options.len());
        Some(Self::top_k_by(obs, d, k, true, &|c| {
            Self::copy_value(obs, seeker, c) * 10 + Self::want(obs, c).clamp(-9, 9)
        }))
    }

    /// The Active Pokémon's best damage this turn, counting the Energy
    /// still to be attached from hand (Boss's Orders comes before the
    /// attachment).
    fn damage_this_turn(obs: &Observation, s: &Slot) -> u16 {
        let now = Self::damage(obs, s, false);
        if obs.energy_attached() {
            return now;
        }
        obs.hand()
            .iter()
            .filter(|&&e| matches!(obs.info(e).kind, Kind::Energy { .. }))
            .map(|&e| {
                let mut t = s.clone();
                t.energy.push(e);
                obs.best_damage(&t, false)
            })
            .max()
            .unwrap_or(0)
            .max(now)
    }

    /// One of your Pokémon in play has Festival Lead.
    fn festival_lead_in_play(obs: &Observation) -> bool {
        obs.active(obs.me)
            .into_iter()
            .chain(obs.bench(obs.me))
            .any(|s| {
                obs.info(s.top()).def.as_ref().is_some_and(|d| {
                    d.continuous
                        .iter()
                        .any(|c| matches!(c, Continuous::FestivalLead))
                })
            })
    }

    /// A Pokémon in play could evolve into a card in your deck list that
    /// isn't in your hand (the Stage 1 a lone Applin or Chikorita needs).
    fn missing_evolution(obs: &Observation) -> bool {
        let cat = obs.catalog();
        let in_play = Self::names_in_play(obs);
        obs.my_decklist().iter().any(|&i| {
            let d = cat.get(i);
            d.evolves_from
                .as_deref()
                .is_some_and(|f| in_play.contains(&f))
                && !obs.hand().iter().any(|&h| obs.info(h).name == d.name)
        })
    }

    /// Whether playing a Trainer can change a goldfish game. Cards whose
    /// effects only act on the opponent (Boss's Orders, Special Red Card,
    /// Battle Cage) don't, and healing does nothing with no damage in play.
    fn does_something(obs: &Observation, c: Inst) -> bool {
        let Some(def) = &obs.info(c).def else {
            return true;
        };
        let Some(play) = &def.play else { return true };
        if !play.modes.is_empty() {
            return true;
        }
        // Energy Switch: only when moving 1 Basic Energy from the Bench lets
        // the Active Pokémon attack this turn.
        if play
            .steps
            .iter()
            .any(|s| matches!(s, Step::MoveEnergy { to_this: false, .. }))
        {
            return Self::energy_switch_enables_attack(obs);
        }
        if Self::draws(&play.steps) && Self::low_deck(obs) {
            return false;
        }
        if Self::has_opponent(obs) {
            // Gust only to Knock Out a Benched Pokémon this turn.
            let gusts = play.steps.iter().any(|s| {
                matches!(
                    s,
                    Step::Switch {
                        who: tcg_effects::Who::Opponent,
                        ..
                    }
                )
            });
            if gusts {
                return Self::gust_target(obs).is_some();
            }
            if play.steps.iter().all(Step::opponent_only) {
                return true;
            }
        }
        // Effects on the opponent (Battle Cage's shield against Phantom
        // Dive) matter when there is one.
        let continuous_matters = def
            .continuous
            .iter()
            .any(|k| Self::has_opponent(obs) || !k.opponent_only());
        // Never replace your own Stadium.
        if obs.info(c).kind == Kind::Trainer(TrainerKind::Stadium)
            && obs.stadium().is_some()
            && obs.stadium_owner() == Some(obs.me)
        {
            return false;
        }
        // A Stadium also matters if one of your attacks needs a Stadium in play.
        let enables_attack = obs.info(c).kind == Kind::Trainer(TrainerKind::Stadium)
            && obs.stadium().is_none()
            && obs
                .my_decklist()
                .iter()
                .any(|&i| obs.catalog().get(i).def.as_ref().is_some_and(needs_stadium));
        if play.steps.iter().all(Step::opponent_only) && !continuous_matters && !enables_attack {
            return false;
        }
        if let Some(Step::Heal { filter, .. }) = play.steps.first() {
            let cat = obs.catalog();
            return obs
                .active(obs.me)
                .into_iter()
                .chain(obs.bench(obs.me))
                .any(|s| s.damage > 0 && cat.matches(obs.idx(s.top()), filter));
        }
        true
    }

    /// Moving one Basic Energy from a Benched Pokémon to the Active lets an
    /// attack be paid for that can't be now.
    fn energy_switch_enables_attack(obs: &Observation) -> bool {
        let Some(a) = obs.active(obs.me) else {
            return false;
        };
        let info = obs.info(a.top());
        let prov = obs.provided(a);
        if info.attacks.iter().any(|x| can_pay(&x.cost, &prov)) {
            return false;
        }
        obs.bench(obs.me)
            .iter()
            .flat_map(|s| s.energy.iter())
            .any(|&e| {
                obs.info(e).basic_energy() && {
                    let mut with = prov.clone();
                    with.push(obs.provides(e));
                    info.attacks.iter().any(|x| can_pay(&x.cost, &with))
                }
            })
    }

    /// The Pokémon has an activated Ability that needs it in the Active Spot.
    fn active_only_ability(obs: &Observation, s: &Slot) -> bool {
        obs.info(s.top()).def.as_ref().is_some_and(|d| {
            d.abilities.iter().any(|ab| {
                ab.trigger == Trigger::Activated
                    && ab
                        .requires
                        .iter()
                        .any(|c| matches!(c, tcg_effects::Cond::ThisIsActive))
            })
        })
    }

    /// Steps that draw cards without first shuffling the hand back.
    fn draws(steps: &[Step]) -> bool {
        let mut all = Vec::new();
        Step::walk(steps, &mut all);
        all.iter().any(|s| {
            matches!(
                s,
                Step::Draw {
                    who: tcg_effects::Who::You,
                    ..
                } | Step::DrawUntil { .. }
            )
        }) && !all
            .iter()
            .any(|s| matches!(s, Step::ShuffleHandIntoDeck { .. }))
    }

    /// In a two-player game, few enough cards left that optional draws risk
    /// decking out. Goldfish games are too short to deck out.
    fn low_deck(obs: &Observation) -> bool {
        Self::has_opponent(obs) && obs.deck_len(obs.me) <= 6
    }

    /// A Trainer that switches in one of the opponent's Benched Pokémon.
    pub(crate) fn gusts(obs: &Observation, c: Inst) -> bool {
        obs.info(c)
            .def
            .as_ref()
            .and_then(|d| d.play.as_ref())
            .is_some_and(|p| {
                p.steps.iter().any(|s| {
                    matches!(
                        s,
                        Step::Switch {
                            who: tcg_effects::Who::Opponent,
                            ..
                        }
                    )
                })
            })
    }

    /// A two-player game: the opponent has a Pokémon in play.
    pub(crate) fn has_opponent(obs: &Observation) -> bool {
        obs.active(1 - obs.me).is_some()
    }

    /// The opponent's Benched Pokémon worth bringing up: one your Active
    /// can Knock Out this turn, most Prize cards first.
    /// Not worth it when the Defending Pokémon is a Knock Out for as many
    /// Prize cards. Among equals, the one with the most Energy, then the
    /// strongest attacker (a Dragapult ex over a Meowth ex).
    /// A gust now would set up a Knock Out of a Benched Pokémon.
    pub(crate) fn gust_ready(obs: &Observation) -> bool {
        Self::has_opponent(obs) && Self::gust_target(obs).is_some()
    }

    fn gust_target(obs: &Observation) -> Option<tcg_rules::SlotId> {
        let dmg = Self::damage_this_turn(obs, obs.active(obs.me)?);
        let ko = |s: &Slot| obs.max_hp(s).saturating_sub(s.damage) <= dmg;
        let active_prizes = obs
            .active(1 - obs.me)
            .filter(|s| ko(s))
            .map_or(0, |s| obs.info(s.top()).prize_value);
        obs.bench(1 - obs.me)
            .iter()
            .filter(|s| ko(s) && obs.info(s.top()).prize_value > active_prizes)
            .max_by_key(|s| {
                (
                    obs.info(s.top()).prize_value,
                    s.energy.len(),
                    Self::top_attack(obs, s),
                    s.damage,
                )
            })
            .map(|s| s.id)
    }

    fn top_k(obs: &Observation, d: &Decision, k: usize, best: bool) -> Vec<usize> {
        Self::top_k_by(obs, d, k, best, &|c| Self::want(obs, c))
    }

    /// The `k` best (or worst) card options by `want`.
    fn top_k_by(
        obs: &Observation,
        d: &Decision,
        k: usize,
        best: bool,
        want: &dyn Fn(Inst) -> i32,
    ) -> Vec<usize> {
        let mut idx: Vec<(i32, usize)> = d
            .options
            .iter()
            .enumerate()
            .map(|(i, o)| (if let Opt::Card(c) = o { want(*c) } else { 0 }, i))
            .collect();
        idx.sort_by_key(|&(w, i)| if best { (-w, i) } else { (w, i) });
        if d.constraint == Constraint::DistinctEnergyType {
            let mut out = Vec::new();
            let mut types = Vec::new();
            for (_, i) in idx {
                if let Opt::Card(c) = d.options[i] {
                    let t = obs.info(c).energy_type;
                    if !types.contains(&t) && out.len() < k {
                        types.push(t);
                        out.push(i);
                    }
                }
            }
            return out;
        }
        idx.into_iter().take(k).map(|(_, i)| i).collect()
    }

    fn best_slot(obs: &Observation, d: &Decision, f: impl Fn(&Slot) -> i32) -> Vec<usize> {
        let best = d
            .options
            .iter()
            .enumerate()
            .filter_map(|(i, o)| {
                if let Opt::Slot(id) = o {
                    obs.slot(obs.me, *id).map(|s| (f(s), i))
                } else {
                    None
                }
            })
            .max_by_key(|&(v, i)| (v, std::cmp::Reverse(i)))
            .map(|(_, i)| i)
            .unwrap_or(0);
        vec![best]
    }
}

impl Player for Goldfish {
    fn decide(&mut self, obs: &Observation, d: &Decision) -> Vec<usize> {
        if let Some(v) = Self::stack_choice(obs, d) {
            return v;
        }
        match d.prompt {
            Prompt::Main => {
                let mut best = (i32::MIN, 0);
                for (i, o) in d.options.iter().enumerate() {
                    if let Opt::Action(a) = o {
                        if let Some(s) = Self::score(obs, *a) {
                            if s > best.0 {
                                best = (s, i);
                            }
                        }
                    }
                }
                vec![Self::stack_first(obs, d, best.1)]
            }
            Prompt::CopyAttack => vec![Self::copy_attack_choice(obs, d)],
            Prompt::TomeIn => vec![Self::tome_in(obs, d)],
            Prompt::TomeOut => vec![Self::tome_out(obs, d)],
            Prompt::SetupActive => {
                // Start with the Basic we least want on the Bench: no line, no Ability, cheap retreat.
                let mut idx: Vec<(i32, usize)> = d
                    .options
                    .iter()
                    .enumerate()
                    .map(|(i, o)| {
                        let Opt::Card(c) = o else { return (0, i) };
                        let info = obs.info(*c);
                        (
                            Self::want(obs, *c)
                                + 5 * info.retreat as i32
                                + if info.ex { 20 } else { 0 },
                            i,
                        )
                    })
                    .collect();
                idx.sort();
                vec![idx[0].1]
            }
            Prompt::SetupBench => (0..d.max).collect(),
            Prompt::Search | Prompt::Pick | Prompt::AttachCards => {
                let positive = d
                    .options
                    .iter()
                    .filter(|o| matches!(o, Opt::Card(c) if Self::want(obs, *c) > 0))
                    .count();
                Self::top_k(obs, d, positive.clamp(d.min, d.max).max(d.min), true)
            }
            Prompt::Discard => Self::top_k(obs, d, d.min, false),
            Prompt::MoveSelection => Self::top_k(obs, d, d.min, true),
            Prompt::SwitchTarget
                if d.options
                    .iter()
                    .any(|o| matches!(o, Opt::Slot(id) if obs.slot(1 - obs.me, *id).is_some())) =>
            {
                // Gust: the Knock Out target, else the most damaged.
                let opp = 1 - obs.me;
                let want = Self::gust_target(obs);
                let best = d
                    .options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, o)| match o {
                        Opt::Slot(id) => obs
                            .slot(opp, *id)
                            .map(|s| ((Some(s.id) == want, s.damage), i)),
                        _ => None,
                    })
                    .max_by_key(|&(k, i)| (k, std::cmp::Reverse(i)))
                    .map_or(0, |x| x.1);
                vec![best]
            }
            Prompt::NewActive | Prompt::SwitchTarget => {
                // Most damage now; when nothing can attack, the one closest
                // to its strongest attack.
                Self::best_slot(obs, d, |s| {
                    let prov = obs.provided(s);
                    let short = obs
                        .info(s.top())
                        .attacks
                        .iter()
                        .map(|a| Self::energy_short(&a.cost, &prov))
                        .min()
                        .unwrap_or(9) as i32;
                    Self::damage(obs, s, true) as i32 * 1000
                        + (9 - short.min(9)) * 50
                        + (Self::top_attack(obs, s) / 10) as i32
                })
            }
            Prompt::AttachTarget => {
                // One Energy short of an attack first (the Active Pokémon,
                // which can use it this turn, before the Bench), then the
                // strongest attacker.
                // Only for the strongest attackers on offer, so a Dreepy
                // isn't fed for a 10-damage attack.
                let active = obs.active(obs.me).map(|a| a.id);
                let strongest = d
                    .options
                    .iter()
                    .filter_map(|o| match o {
                        Opt::Slot(id) => obs.slot(obs.me, *id).map(|s| Self::top_attack(obs, s)),
                        _ => None,
                    })
                    .max()
                    .unwrap_or(0);
                Self::best_slot(obs, d, |s| {
                    let prov = obs.provided(s);
                    let one_short = Self::top_attack(obs, s) >= strongest
                        && obs
                            .info(s.top())
                            .attacks
                            .iter()
                            .any(|a| Self::energy_short(&a.cost, &prov) == 1);
                    let bonus = match (one_short, Some(s.id) == active) {
                        (true, true) => 2000,
                        (true, false) => 1000,
                        _ => 0,
                    };
                    bonus + Self::top_attack(obs, s) as i32
                })
            }
            Prompt::HealTarget => Self::best_slot(obs, d, |s| s.damage as i32),
            Prompt::EvolveTarget | Prompt::Mode | Prompt::RetreatEnergy => {
                (0..d.min.max(1)).collect()
            }
            Prompt::UseTriggered => vec![0],
            Prompt::CounterTarget | Prompt::DamageTarget => {
                // The opponent's Pokémon closest to being Knocked Out, among
                // those counters can land on (not Benched under Battle Cage).
                let opp = 1 - obs.me;
                let blocked = |id: tcg_rules::SlotId| {
                    d.prompt == Prompt::CounterTarget && obs.counters_blocked(opp, id)
                };
                let mut v: Vec<(bool, i32, usize)> = d
                    .options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, o)| match o {
                        Opt::Slot(id) => obs
                            .slot(opp, *id)
                            .map(|s| (blocked(*id), obs.max_hp(s) as i32 - s.damage as i32, i)),
                        _ => None,
                    })
                    .collect();
                v.sort();
                v.iter().take(d.min.max(1)).map(|x| x.2).collect()
            }
            Prompt::CounterSource => Self::best_slot(obs, d, |s| s.damage as i32),
            Prompt::DiscardForDamage => {
                // Enough Energy to Knock Out the Defending Pokémon, else all.
                let per = d
                    .source
                    .and_then(|src| obs.catalog().get(src).def.clone())
                    .and_then(|def| {
                        def.attacks
                            .iter()
                            .flat_map(|a| a.steps.iter())
                            .find_map(|s| match s {
                                tcg_effects::Step::DiscardEnergyForDamage { per } => Some(*per),
                                _ => None,
                            })
                    })
                    .unwrap_or(70)
                    .max(1);
                let need = obs
                    .active(1 - obs.me)
                    .map_or(u16::MAX, |s| obs.max_hp(s).saturating_sub(s.damage));
                let k = (need.div_ceil(per) as usize).clamp(1, d.max);
                // Discard from the Bench first, keeping the attacker's Energy.
                let active = obs
                    .active(obs.me)
                    .map(|s| s.energy.clone())
                    .unwrap_or_default();
                let mut idx: Vec<usize> = (0..d.options.len()).collect();
                idx.sort_by_key(|&i| matches!(d.options[i], Opt::Card(c) if active.contains(&c)));
                idx.truncate(k);
                idx
            }
            Prompt::EnergySource => {
                // From the Benched Pokémon whose attacks matter least; never
                // from the Active Pokémon (it's the one Energy moves to).
                let active = obs.active(obs.me).map(|a| a.id);
                let worst = d
                    .options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, o)| match o {
                        Opt::Slot(id) => obs
                            .slot(obs.me, *id)
                            .map(|s| ((Some(s.id) == active, Self::top_attack(obs, s)), i)),
                        _ => None,
                    })
                    .min()
                    .map_or(0, |x| x.1);
                vec![worst]
            }
            Prompt::MoveEnergyCards => (0..d.max).collect(),
            Prompt::DiscardStadium => {
                // Only the opponent's Stadium.
                let yes = obs.stadium_owner().is_some_and(|o| o != obs.me);
                vec![usize::from(!yes)]
            }
            Prompt::ShuffleEnergy => vec![0],
            Prompt::CounterCount => vec![d.options.len() - 1],
            Prompt::EnergyHolder => {
                // The opponent's Pokémon with the most Energy.
                let opp = 1 - obs.me;
                let best = d
                    .options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, o)| match o {
                        Opt::Slot(id) => obs.slot(opp, *id).map(|s| (s.energy.len(), i)),
                        _ => None,
                    })
                    .max_by_key(|&(n, i)| (n, std::cmp::Reverse(i)))
                    .map_or(0, |x| x.1);
                vec![best]
            }
        }
    }
}

/// Whether a card's attacks depend on a Stadium being in play.
fn needs_stadium(def: &std::sync::Arc<tcg_effects::CardDef>) -> bool {
    use tcg_effects::{Cond, Step};
    fn mentions(c: &Cond) -> bool {
        match c {
            Cond::StadiumInPlay => true,
            Cond::Not(c) => mentions(c),
            _ => false,
        }
    }
    let mut all = Vec::new();
    for a in &def.attacks {
        Step::walk(&a.steps, &mut all);
    }
    all.iter().any(|s| match s {
        Step::AddDamage { cond: Some(c), .. } | Step::SetDamage { cond: Some(c), .. } => {
            mentions(c)
        }
        Step::If { cond, .. } => mentions(cond),
        _ => false,
    })
}

// ───────────────────────────── running games ─────────────────────────────

/// One of your Pokémon in a board snapshot.
#[derive(Debug, Clone, Default)]
pub struct BoardSlot {
    /// The Pokémon and what it evolved from, bottom first.
    pub stack: Vec<CardIdx>,
    pub energy: u8,
    pub tool: Option<CardIdx>,
}

/// What happened in one goldfish game, by your own turn number (1-based).
#[derive(Debug, Clone, Default)]
pub struct GameRecord {
    pub mulligans: u8,
    pub opening_hand: Vec<CardIdx>,
    pub prized: Vec<CardIdx>,
    /// Card name → your first turn it was in play.
    pub in_play_by: HashMap<String, u16>,
    /// Ability name → your first turn it was used.
    pub ability_by: HashMap<String, u16>,
    /// Your turn → damage of the attack made that turn.
    pub attacks: Vec<(u16, u16)>,
    /// Your board at the last main-phase decision of each of your turns
    /// (index 0 is your first turn).
    pub boards: Vec<Vec<BoardSlot>>,
    pub outcome: Option<Outcome>,
}

/// Play one goldfish game: `deck` against no opponent, for `turns` of your turns.
pub fn goldfish_game(
    cat: &Arc<Catalog>,
    deck: &[CardIdx],
    going_first: bool,
    seed: u64,
    turns: u16,
    player: &mut dyn Player,
    check: bool,
) -> Result<GameRecord, String> {
    run_game(cat, deck, going_first, seed, turns, player, check, None)
}

/// [`goldfish_game`], also returning one line per decision: the turn, the
/// prompt, your board and hand, and what the player chose.
pub fn goldfish_trace(
    cat: &Arc<Catalog>,
    deck: &[CardIdx],
    going_first: bool,
    seed: u64,
    turns: u16,
    player: &mut dyn Player,
) -> Result<(GameRecord, Vec<String>), String> {
    let mut lines = Vec::new();
    let rec = run_game(
        cat,
        deck,
        going_first,
        seed,
        turns,
        player,
        true,
        Some(&mut lines),
    )?;
    Ok((rec, lines))
}

fn slot_name(g: &Game, s: &Slot) -> String {
    let mut n = g.info(s.top()).name.clone();
    if !s.energy.is_empty() {
        n += &format!(" ({}E)", s.energy.len());
    }
    if let Some(t) = s.tool {
        n += &format!(" [{}]", g.info(t).name);
    }
    n
}

fn describe(g: &Game, o: &Opt) -> String {
    let card = |c: Inst| g.info(c).name.clone();
    let slot = |id| {
        g.players[0]
            .slot(id)
            .map_or_else(|| format!("slot {id}"), |s| g.info(s.top()).name.clone())
    };
    match o {
        Opt::Card(c) => card(*c),
        Opt::Slot(id) => slot(*id),
        Opt::Mode(m) => format!("mode {m}"),
        Opt::Yes => "yes".into(),
        Opt::No => "no".into(),
        Opt::Action(a) => match *a {
            Action::PlayBasic(c) => format!("bench {}", card(c)),
            Action::Evolve(c, s) => format!("evolve {} into {}", slot(s), card(c)),
            Action::PlayTrainer(c) => format!("play {}", card(c)),
            Action::AttachTool(c, s) => format!("attach {} to {}", card(c), slot(s)),
            Action::AttachEnergy(c, s) => format!("attach {} to {}", card(c), slot(s)),
            Action::UseAbility(s, n) => format!("use ability {n} of {}", slot(s)),
            Action::UseHandAbility(c, n) => format!("use ability {n} of {} in hand", card(c)),
            Action::UseStadium => "use the Stadium".into(),
            Action::Retreat(s) => format!("retreat into {}", slot(s)),
            Action::Attack(n) => {
                let a = g.players[0].active.as_ref().map(|s| s.top());
                format!(
                    "attack: {}",
                    a.and_then(|c| g.info(c).attacks.get(n as usize))
                        .map_or("?".into(), |x| x.name.clone())
                )
            }
            Action::CopiedAttack(s, n) => format!("copy attack {n} of {}", slot(s)),
            Action::EndTurn => "end turn".into(),
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn run_game(
    cat: &Arc<Catalog>,
    deck: &[CardIdx],
    going_first: bool,
    seed: u64,
    turns: u16,
    player: &mut dyn Player,
    check: bool,
    mut trace: Option<&mut Vec<String>>,
) -> Result<GameRecord, String> {
    let opts = Options {
        goldfish: true,
        max_turns: turns,
        check_invariants: check,
    };
    let mut g = Game::new(
        cat.clone(),
        [deck.to_vec(), Vec::new()],
        if going_first { 0 } else { 1 },
        seed,
        opts,
    );
    let mut rec = GameRecord::default();
    while let Some(d) = g.decision() {
        if d.prompt == Prompt::SetupActive {
            rec.opening_hand = g.players[0].hand.iter().map(|&c| g.idx(c)).collect();
            rec.mulligans = g.players[0].mulligans;
        }
        let d = d.clone();
        if d.prompt == Prompt::Main && d.actor == 0 {
            let t = g.players[0].turns_taken as usize;
            if t > 0 {
                rec.boards.resize(t, Vec::new());
                rec.boards[t - 1] = g.players[0]
                    .slots()
                    .map(|s| BoardSlot {
                        stack: s.stack.iter().map(|&c| g.idx(c)).collect(),
                        energy: s.energy.len() as u8,
                        tool: s.tool.map(|t| g.idx(t)),
                    })
                    .collect();
            }
        }
        let picks = player.decide(&g.observe(d.actor), &d);
        if let Some(t) = trace.as_deref_mut() {
            let me = &g.players[0];
            let board: Vec<String> = me.slots().map(|s| slot_name(&g, s)).collect();
            let mut hand: Vec<String> = me.hand.iter().map(|&c| g.info(c).name.clone()).collect();
            hand.sort();
            let chose: Vec<String> = picks.iter().map(|&i| describe(&g, &d.options[i])).collect();
            t.push(format!(
                "T{} {:?} | board: {} | hand: {} | chose: {}",
                me.turns_taken,
                d.prompt,
                board.join(", "),
                hand.join(", "),
                if chose.is_empty() {
                    "nothing".into()
                } else {
                    chose.join(", ")
                }
            ));
        }
        if let Err(e) = g.answer(&picks) {
            if e.starts_with("invariant") {
                return Err(e);
            }
            // A player broke a constraint: fall back to the first valid-looking answer.
            g.answer(&(0..d.min).collect::<Vec<_>>())
                .map_err(|e2| format!("{e}; fallback: {e2}"))?;
        }
    }
    rec.prized = g.players[0].prizes.iter().map(|&c| g.idx(c)).collect();
    let mut my_turn = 0u16;
    for e in &g.log {
        match e {
            Event::TurnStarted { player: 0, .. } => my_turn += 1,
            Event::PutInPlay {
                player: 0, card, ..
            }
            | Event::Evolved {
                player: 0, card, ..
            } => {
                rec.in_play_by
                    .entry(cat.get(*card).name.clone())
                    .or_insert(my_turn.max(1));
            }
            Event::Attacked {
                player: 0, damage, ..
            } => rec.attacks.push((my_turn, *damage)),
            Event::UsedAbility {
                player: 0,
                card,
                ability,
                ..
            } => {
                if let Some(a) = cat.ability(*card, *ability as usize) {
                    rec.ability_by
                        .entry(a.name.clone())
                        .or_insert(my_turn.max(1));
                }
            }
            _ => {}
        }
    }
    // Pokémon placed during setup count as in play from turn 1.
    rec.outcome = g.outcome.clone();
    Ok(rec)
}

/// Coverage of a decklist (DESIGN.md §4.4): card name and level, per distinct card.
pub fn coverage(cat: &Catalog, deck: &[CardIdx]) -> Vec<(String, Coverage, usize)> {
    let mut out: Vec<(String, Coverage, usize)> = Vec::new();
    for &c in deck {
        let info = cat.get(c);
        match out.iter_mut().find(|(n, ..)| *n == info.name) {
            Some(e) => e.2 += 1,
            None => out.push((info.name.clone(), info.coverage, 1)),
        }
    }
    out.sort_by_key(|(n, c, _)| (*c as u8, n.clone()));
    out
}

/// Whether a card's Abilities include a trigger (for reports).
pub fn has_trigger(cat: &Catalog, c: CardIdx, t: Trigger) -> bool {
    cat.triggered(c, t).is_some()
}
