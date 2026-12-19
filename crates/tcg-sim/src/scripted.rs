//! The scripted player (tier 1 in DESIGN.md §4.5): follows a deck plan
//! written by the player, and falls back to the goldfish heuristics wherever
//! the plan says nothing.

use super::{Goldfish, Player};
use serde::Deserialize;
use tcg_effects::TrainerKind;
use tcg_rules::catalog::Kind;
use tcg_rules::{Action, CardIdx, Catalog, Decision, Inst, Observation, Opt, Prompt, Slot};

/// A deck plan. Names are card names as printed; every name must be in the
/// deck. Lists are in priority order, best first.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub name: String,
    /// Basics to start in the Active Spot.
    #[serde(default)]
    pub start: Vec<String>,
    /// Basics never to start in the Active Spot unless there is no other.
    #[serde(default)]
    pub avoid_start: Vec<String>,
    /// Pokémon to have in play, and how many. A Pokémon counts toward its
    /// own name and every name below it in its evolution stack, so an
    /// evolved Dunsparce still counts as a Dunsparce. Unlisted Pokémon are
    /// never put on the Bench.
    #[serde(default)]
    pub bench: Vec<Want>,
    /// Evolutions to make. Unlisted evolutions are never made.
    #[serde(default)]
    pub evolve: Vec<String>,
    /// Pokémon that get Energy. A name also covers the Pokémon it evolves
    /// from, so "Mega Lopunny ex" covers Buneary. Unlisted Pokémon get
    /// Energy only to pay a retreat into a ready attacker.
    #[serde(default)]
    pub energy_to: Vec<String>,
    /// Energy cards that may only go on certain Pokémon.
    #[serde(default)]
    pub reserve: Vec<Reserve>,
    /// Which Pokémon each Tool goes on. Unlisted Tools are never attached.
    /// In `on`, the name `pivot` means the Active Pokémon when it has a
    /// Retreat Cost and isn't the main attacker (first in `energy_to`).
    #[serde(default)]
    pub tools: Vec<ToolPlan>,
    /// An attack on your first turn going second, made only when the
    /// conditions hold (see [`FirstTurnAttack`]).
    #[serde(default)]
    pub first_turn_attack: Option<FirstTurnAttack>,
    /// Supporters to play. Unlisted Supporters are never played. Between a
    /// Supporter that searches and one that shuffles your hand and draws:
    /// going second on turn 1, draw; otherwise search when a planned
    /// evolution or a usable Energy is missing and no Item in hand can find
    /// it; otherwise draw. Ties follow this list's order.
    #[serde(default)]
    pub supporters: Vec<String>,
    /// Pokémon kept in hand and Benched only when you have no Supporter in
    /// hand and haven't played one this turn: their on-Bench Ability finds
    /// one (Meowth ex's Last-Ditch Catch).
    #[serde(default)]
    pub hold: Vec<String>,
    /// Cards never to play or search for.
    #[serde(default)]
    pub never: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Want {
    pub name: String,
    pub count: u8,
}

/// On your first turn going second, put that turn's Energy on `pokemon` (if
/// it's Active) and attack with it, but only if a Stadium is in play or in
/// hand when its attack needs one, every card in `needs_in_hand` is in hand,
/// and at least `energy_in_hand` Energy that isn't reserved are in hand.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirstTurnAttack {
    pub pokemon: String,
    #[serde(default)]
    pub needs_in_hand: Vec<String>,
    #[serde(default = "one")]
    pub energy_in_hand: u8,
}

fn one() -> u8 {
    1
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reserve {
    pub card: String,
    pub only_on: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolPlan {
    pub card: String,
    pub on: Vec<String>,
}

impl Plan {
    pub fn parse(src: &str) -> Result<Plan, String> {
        toml::from_str(src).map_err(|e| e.to_string())
    }

    /// Every name in the plan must be a card in the deck (catches typos).
    pub fn check(&self, cat: &Catalog, deck: &[CardIdx]) -> Result<(), String> {
        let names: Vec<&str> = deck.iter().map(|&c| cat.get(c).name.as_str()).collect();
        let mut used: Vec<&str> = Vec::new();
        used.extend(self.start.iter().map(String::as_str));
        used.extend(self.avoid_start.iter().map(String::as_str));
        used.extend(self.bench.iter().map(|w| w.name.as_str()));
        used.extend(self.evolve.iter().map(String::as_str));
        used.extend(self.energy_to.iter().map(String::as_str));
        for r in &self.reserve {
            used.push(&r.card);
            used.extend(r.only_on.iter().map(String::as_str));
        }
        for t in &self.tools {
            used.push(&t.card);
            used.extend(t.on.iter().map(String::as_str).filter(|n| *n != "pivot"));
        }
        if let Some(f) = &self.first_turn_attack {
            used.push(&f.pokemon);
            used.extend(f.needs_in_hand.iter().map(String::as_str));
        }
        used.extend(self.supporters.iter().map(String::as_str));
        used.extend(self.never.iter().map(String::as_str));
        used.extend(self.hold.iter().map(String::as_str));
        let missing: Vec<&str> = used.into_iter().filter(|n| !names.contains(n)).collect();
        if missing.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "plan names cards not in the deck: {}",
                missing.join(", ")
            ))
        }
    }
}

/// Plays your turns by a [`Plan`].
pub struct Scripted {
    pub plan: Plan,
}

fn rank(list: &[String], name: &str) -> Option<i32> {
    list.iter().position(|n| n == name).map(|i| i as i32)
}

impl Scripted {
    pub fn new(plan: Plan) -> Self {
        Scripted { plan }
    }

    fn never(&self, name: &str) -> bool {
        self.plan.never.iter().any(|n| n == name)
    }

    fn slots<'a>(obs: &Observation<'a>) -> Vec<&'a Slot> {
        obs.active(obs.me)
            .into_iter()
            .chain(obs.bench(obs.me))
            .collect()
    }

    /// Pokémon in play whose evolution stack includes `name`.
    fn in_play(obs: &Observation, name: &str) -> usize {
        Self::slots(obs)
            .iter()
            .filter(|s| s.stack.iter().any(|&c| obs.info(c).name == name))
            .count()
    }

    fn in_hand(obs: &Observation, name: &str) -> usize {
        obs.hand()
            .iter()
            .filter(|&&c| obs.info(c).name == name)
            .count()
    }

    /// Rank of the first bench entry for `name` still short of its count.
    fn bench_need(&self, obs: &Observation, name: &str, extra: usize) -> Option<i32> {
        self.plan
            .bench
            .iter()
            .position(|w| w.name == name && Self::in_play(obs, name) + extra < w.count as usize)
            .map(|i| i as i32)
    }

    /// Whether `target` is `name` or evolves (directly or not) from it.
    fn grows_from(cat: &Catalog, target: &str, name: &str) -> bool {
        let mut cur = target;
        for _ in 0..3 {
            if cur == name {
                return true;
            }
            match cat.evolves_from.get(cur) {
                Some(f) => cur = f,
                None => return false,
            }
        }
        false
    }

    /// Rank of a Pokémon in `energy_to`, counting what it will evolve into.
    fn energy_rank(&self, obs: &Observation, s: &Slot) -> Option<i32> {
        let top = &obs.info(s.top()).name;
        self.plan
            .energy_to
            .iter()
            .position(|t| Self::grows_from(obs.catalog(), t, top))
            .map(|i| i as i32)
    }

    /// Whether the plan's first-turn attack is on for Active Pokémon `s`.
    fn first_turn_attack(&self, obs: &Observation, s: &Slot) -> bool {
        let Some(f) = &self.plan.first_turn_attack else {
            return false;
        };
        if obs.going_first() || obs.turns_taken() != 1 {
            return false;
        }
        if obs.active(obs.me).is_none_or(|a| a.id != s.id) || obs.info(s.top()).name != f.pokemon {
            return false;
        }
        let hand = obs.hand();
        let has = |n: &str| hand.iter().any(|&c| obs.info(c).name == n);
        if !f.needs_in_hand.iter().all(|n| has(n)) {
            return false;
        }
        let energy = hand
            .iter()
            .filter(|&&c| matches!(obs.info(c).kind, Kind::Energy { .. }))
            .filter(|&&c| !self.plan.reserve.iter().any(|r| r.card == obs.info(c).name))
            .count();
        if energy < f.energy_in_hand as usize {
            return false;
        }
        let needs_stadium = obs
            .info(s.top())
            .def
            .as_ref()
            .is_some_and(super::needs_stadium);
        let stadium = obs.stadium().is_some()
            || hand
                .iter()
                .any(|&c| obs.info(c).kind == Kind::Trainer(TrainerKind::Stadium));
        !needs_stadium || stadium
    }

    /// Planned evolutions whose earlier stage is in play but which aren't in
    /// hand, in plan order.
    fn missing_evolutions<'a>(&'a self, obs: &Observation) -> Vec<&'a str> {
        let cat = obs.catalog();
        self.plan
            .evolve
            .iter()
            .filter(|e| {
                cat.evolves_from
                    .get(e.as_str())
                    .is_some_and(|from| Self::in_play(obs, from) > 0)
                    && Self::in_hand(obs, e) == 0
            })
            .map(String::as_str)
            .collect()
    }

    /// Missing evolutions that a search Item in hand will find: each Item
    /// takes the first one it can (Poké Pad can't find a Pokémon ex; Ultra
    /// Ball can find any Pokémon).
    fn covered_by_items<'a>(&'a self, obs: &Observation) -> Vec<&'a str> {
        let cat = obs.catalog();
        let missing = self.missing_evolutions(obs);
        let mut covered: Vec<&str> = Vec::new();
        for &c in obs.hand() {
            let info = obs.info(c);
            if info.kind != Kind::Trainer(TrainerKind::Item) || self.never(&info.name) {
                continue;
            }
            let Some(play) = info.def.as_ref().and_then(|d| d.play.as_ref()) else {
                continue;
            };
            let Some(tcg_effects::Step::Search { filter, .. }) = play.steps.first() else {
                continue;
            };
            let target = missing.iter().find(|m| {
                !covered.contains(m)
                    && obs
                        .my_decklist()
                        .iter()
                        .any(|&i| cat.get(i).name == **m && cat.matches(i, filter))
            });
            if let Some(m) = target {
                covered.push(m);
            }
        }
        covered
    }

    /// The first `energy_to` Pokémon in play needs 1 or 2 more Energy for
    /// its strongest attack.
    fn attack_one_or_two_short(&self, obs: &Observation) -> bool {
        let Some(main) = self.plan.energy_to.first() else {
            return false;
        };
        let slots = obs.active(obs.me).into_iter().chain(obs.bench(obs.me));
        slots.filter(|s| &obs.info(s.top()).name == main).any(|s| {
            let cost = obs
                .info(s.top())
                .attacks
                .iter()
                .map(|a| a.cost.len())
                .max()
                .unwrap_or(0);
            let short = cost.saturating_sub(s.energy.len());
            (1..=2).contains(&short)
        })
    }

    fn usable_energy_in_hand(&self, obs: &Observation) -> usize {
        obs.hand()
            .iter()
            .filter(|&&c| matches!(obs.info(c).kind, Kind::Energy { .. }))
            .filter(|&&c| !self.plan.reserve.iter().any(|r| r.card == obs.info(c).name))
            .count()
    }

    /// Score for a Supporter in the plan, by whether it searches or draws.
    fn supporter_score(&self, obs: &Observation, c: Inst, r: i32) -> i32 {
        use tcg_effects::Step;
        let Some(play) = obs.info(c).def.as_ref().and_then(|d| d.play.as_ref()) else {
            return 40 - r;
        };
        // A Supporter that attaches Energy (Crispin) comes first when it
        // gives the plan's main attacker in play the Energy for its attack
        // this turn, counting the turn's own attachment.
        let attaches = play
            .steps
            .iter()
            .any(|s| matches!(s, Step::AttachSelection { .. } | Step::Attach { .. }));
        if attaches && self.attack_one_or_two_short(obs) {
            return 52 - r;
        }
        let draws = play
            .steps
            .iter()
            .any(|s| matches!(s, Step::ShuffleHandIntoDeck { .. }));
        let searches = play
            .steps
            .iter()
            .any(|s| matches!(s, Step::Search { .. } | Step::SearchEach { .. }));
        let first_turn_second = !obs.going_first() && obs.turns_taken() == 1;
        let covered = self.covered_by_items(obs);
        let need_search = self
            .missing_evolutions(obs)
            .iter()
            .any(|m| !covered.contains(m))
            || self.usable_energy_in_hand(obs) == 0;
        let prefer_search = !first_turn_second && need_search;
        // Below Items, Pokémon and Tools, so the hand is used first.
        match (draws, searches) {
            (true, _) => (if prefer_search { 46 } else { 49 }) - r,
            (false, true) => (if prefer_search { 49 } else { 46 }) - r,
            _ => 44 - r,
        }
    }

    /// How much the plan wants a card in hand (searches, discards).
    fn want(&self, obs: &Observation, c: Inst) -> i32 {
        self.want_after(obs, c, &[])
    }

    /// A reserved Energy in hand is still needed: the copies in hand don't
    /// exceed the Pokémon it's kept for, in play without one or in hand.
    fn reserve_needed(&self, obs: &Observation, r: &Reserve) -> bool {
        let me = obs.me;
        let in_play = obs
            .active(me)
            .into_iter()
            .chain(obs.bench(me))
            .filter(|s| {
                r.only_on.iter().any(|n| n == &obs.info(s.top()).name)
                    && !s.energy.iter().any(|&x| obs.info(x).name == r.card)
            })
            .count();
        let in_hand = obs
            .hand()
            .iter()
            .filter(|&&h| {
                let n = &obs.info(h).name;
                r.only_on.iter().any(|o| o == n) && !self.never(n)
            })
            .count();
        let copies = obs
            .hand()
            .iter()
            .filter(|&&h| obs.info(h).name == r.card)
            .count();
        copies <= in_play + in_hand
    }

    /// [`Self::want`], counting `picked` as already in hand.
    fn want_after(&self, obs: &Observation, c: Inst, picked: &[Inst]) -> i32 {
        let info = obs.info(c);
        let in_hand = |n: &str| {
            Self::in_hand(obs, n) + picked.iter().filter(|&&p| obs.info(p).name == n).count()
        };
        if self.never(&info.name) {
            return -50;
        }
        match info.kind {
            Kind::Pokemon { .. } if info.is_basic_pokemon() => {
                let held = in_hand(&info.name);
                match self.bench_need(obs, &info.name, held) {
                    Some(r) => 100 - 5 * r,
                    None if self.plan.bench.iter().any(|w| w.name == info.name) => 1,
                    None => -5,
                }
            }
            Kind::Pokemon { .. } => match rank(&self.plan.evolve, &info.name) {
                // An Item in hand will find it, so take something else.
                Some(_)
                    if picked.is_empty()
                        && self.covered_by_items(obs).contains(&info.name.as_str()) =>
                {
                    10
                }
                Some(r) => {
                    let from = info.evolves_from.as_deref().unwrap_or("");
                    let in_play = Self::in_play(obs, from) > 0;
                    let ready = in_play || in_hand(from) > 0;
                    let held = in_hand(&info.name) as i32;
                    // The main attacker, evolvable now: ahead of filling the
                    // Bench (turn 3 Ultra Ball takes Mega Lopunny ex, not
                    // Genesect).
                    if r == 0 && in_play && held == 0 && obs.turns_taken() >= 2 {
                        return 105;
                    }
                    (if ready { 80 } else { 30 }) - 5 * r - 40 * held
                }
                None => -20,
            },
            // A gust that sets up a Knock Out this turn, listed or not.
            Kind::Trainer(TrainerKind::Supporter)
                if !obs.supporter_played()
                    && Goldfish::gusts(obs, c)
                    && Goldfish::gust_ready(obs) =>
            {
                70
            }
            Kind::Trainer(TrainerKind::Supporter) => {
                match rank(&self.plan.supporters, &info.name) {
                    Some(r) => {
                        // Excess only behind a better (or equal, earlier)
                        // plan Supporter in hand: discarding keeps the best.
                        let have = obs.hand().iter().chain(picked).any(|&h| {
                            h != c
                                && rank(&self.plan.supporters, &obs.info(h).name)
                                    .is_some_and(|q| q < r || (q == r && h < c))
                        });
                        if have {
                            5
                        } else {
                            50 - 5 * r
                        }
                    }
                    None => -10,
                }
            }
            _ => Goldfish::want(obs, c),
        }
    }

    /// The plan's score for an action: `Some(None)` means never, `None` means
    /// the plan has no opinion.
    fn score(&self, obs: &Observation, a: Action) -> Option<Option<i32>> {
        let me = obs.me;
        Some(match a {
            Action::PlayBasic(c) => {
                let name = &obs.info(c).name;
                if self.never(name) {
                    None
                } else if self.plan.hold.iter().any(|n| n == name) {
                    let supporter_in_hand = obs
                        .hand()
                        .iter()
                        .any(|&h| obs.info(h).kind == Kind::Trainer(TrainerKind::Supporter));
                    if obs.supporter_played() || supporter_in_hand {
                        None
                    } else {
                        Some(55)
                    }
                } else {
                    self.bench_need(obs, name, 0).map(|r| 60 - r)
                }
            }
            Action::Evolve(c, _) => {
                let name = &obs.info(c).name;
                if self.never(name) {
                    None
                } else {
                    rank(&self.plan.evolve, name).map(|r| 90 - r)
                }
            }
            Action::AttachEnergy(e, slot) => {
                let s = obs.slot(me, slot)?;
                let card = &obs.info(e).name;
                let top = &obs.info(s.top()).name;
                if let Some(r) = self
                    .plan
                    .reserve
                    .iter()
                    .find(|r| &r.card == card && self.reserve_needed(obs, r))
                {
                    if r.only_on.iter().any(|n| n == top)
                        && !s.energy.iter().any(|&x| &obs.info(x).name == card)
                    {
                        // The Pokémon it's kept for.
                        return Some(Some(50));
                    }
                    // A reserved Energy still goes on the plan's main
                    // attacker, Active, when it's the only usable Energy and
                    // lets it attack this turn (after Crushing Hammer, say).
                    // Two-player games only: setup follows the plan.
                    let rescue = Goldfish::has_opponent(obs)
                        && self.plan.energy_to.first().is_some_and(|m| m == top)
                        && obs.active(me).is_some_and(|a| a.id == s.id)
                        && self.usable_energy_in_hand(obs) == 0
                        && Goldfish::gains_attack(obs, s, e)
                        && !obs
                            .info(s.top())
                            .attacks
                            .iter()
                            .any(|x| tcg_rules::can_pay(&x.cost, &obs.provided(s)));
                    if rescue {
                        return Some(Some(65));
                    }
                    if !r.only_on.iter().any(|n| n == top) {
                        return Some(None);
                    }
                }
                // The plan's first-turn attack: Energy on the attacker.
                let active = obs.active(me)?;
                if self.first_turn_attack(obs, active) {
                    return Some((active.id == slot).then_some(60));
                }
                // Energy on the Active to pay a retreat into a ready attacker.
                if active.id == slot
                    && obs.retreat_cost(active) == active.energy.len() + 1
                    && Goldfish::best_benched_damage(obs) > obs.best_damage(active, false)
                {
                    return Some(Some(70));
                }
                match self.energy_rank(obs, s) {
                    Some(r) => {
                        let gain = if Goldfish::gains_attack(obs, s, e) {
                            3
                        } else {
                            0
                        };
                        // After evolving, Items and Supporters (so it lands on
                        // the right Pokémon), before attacking.
                        Some(44 - r + gain)
                    }
                    None => None,
                }
            }
            Action::AttachTool(t, slot) => {
                let card = &obs.info(t).name;
                let s = obs.slot(me, slot)?;
                let top = &obs.info(s.top()).name;
                let pivot = obs.active(me).is_some_and(|a| a.id == slot)
                    && obs.retreat_cost(s) > 0
                    && self.energy_rank(obs, s) != Some(0);
                match self.plan.tools.iter().find(|p| &p.card == card) {
                    Some(p) => {
                        p.on.iter()
                            .position(|n| n == top || (n == "pivot" && pivot))
                            .map(|r| 54 - r as i32)
                    }
                    None => None,
                }
            }
            Action::PlayTrainer(c) => {
                let info = obs.info(c);
                if self.never(&info.name) {
                    None
                } else if info.kind == Kind::Trainer(TrainerKind::Supporter) {
                    if !Goldfish::does_something(obs, c) {
                        return Some(None);
                    }
                    // A gust that sets up a Knock Out, listed or not
                    // (does_something checked the target), before Items.
                    if Goldfish::gusts(obs, c) {
                        return Some(Some(80));
                    }
                    // Below Items and Pokémon, so the hand is used before a
                    // Supporter that shuffles it away.
                    rank(&self.plan.supporters, &info.name).map(|r| self.supporter_score(obs, c, r))
                } else if info.kind == Kind::Trainer(TrainerKind::Stadium)
                    && obs.stadium().is_none()
                    && obs
                        .active(me)
                        .is_some_and(|a| self.first_turn_attack(obs, a))
                {
                    // Before any Supporter that might shuffle it away.
                    Some(55)
                } else {
                    return None;
                }
            }
            _ => return None,
        })
    }
}

impl Player for Scripted {
    fn decide(&mut self, obs: &Observation, d: &Decision) -> Vec<usize> {
        if let Some(v) = Goldfish::stack_choice(obs, d) {
            return v;
        }
        let want = |c: Inst| self.want(obs, c);
        match d.prompt {
            Prompt::Main => {
                let mut best = (i32::MIN, 0);
                for (i, o) in d.options.iter().enumerate() {
                    let Opt::Action(a) = o else { continue };
                    let s = match self.score(obs, *a) {
                        Some(s) => s,
                        None => Goldfish::score(obs, *a),
                    };
                    if let Some(s) = s {
                        if s > best.0 {
                            best = (s, i);
                        }
                    }
                }
                vec![Goldfish::stack_first(obs, d, best.1)]
            }
            Prompt::CopyAttack => vec![Goldfish::copy_attack_choice(obs, d)],
            Prompt::SetupActive => {
                let pick = self.plan.start.iter().find_map(|n| {
                    d.options
                        .iter()
                        .position(|o| matches!(o, Opt::Card(c) if &obs.info(*c).name == n))
                });
                // Otherwise a Pokémon from the plan's bench list with the
                // lowest Retreat Cost, then anything not on the never list.
                let fallback = |listed: bool| {
                    d.options
                        .iter()
                        .enumerate()
                        .filter_map(|(i, o)| {
                            let Opt::Card(c) = o else { return None };
                            let info = obs.info(*c);
                            let avoid = self.plan.avoid_start.contains(&info.name);
                            let ok = !avoid
                                && if listed {
                                    self.plan.bench.iter().any(|w| w.name == info.name)
                                } else {
                                    !self.never(&info.name)
                                };
                            ok.then_some((info.retreat, i))
                        })
                        .min()
                        .map(|(_, i)| i)
                };
                match pick.or_else(|| fallback(true)).or_else(|| fallback(false)) {
                    Some(i) => vec![i],
                    None => Goldfish.decide(obs, d),
                }
            }
            Prompt::SetupBench => {
                let mut taken: Vec<&str> = Vec::new();
                let mut out = Vec::new();
                for w in &self.plan.bench {
                    for (i, o) in d.options.iter().enumerate() {
                        let Opt::Card(c) = o else { continue };
                        let name = obs.info(*c).name.as_str();
                        let have =
                            Self::in_play(obs, name) + taken.iter().filter(|n| **n == name).count();
                        if name == w.name
                            && have < w.count as usize
                            && !out.contains(&i)
                            && out.len() < d.max
                        {
                            taken.push(name);
                            out.push(i);
                        }
                    }
                }
                out
            }
            Prompt::Search | Prompt::Pick if d.constraint == tcg_rules::Constraint::None => {
                // Pick one at a time, counting earlier picks as in hand, so a
                // search for 3 takes only as many copies as the plan needs.
                let mut out: Vec<usize> = Vec::new();
                let mut picked: Vec<Inst> = Vec::new();
                while out.len() < d.max {
                    let best = d
                        .options
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| !out.contains(i))
                        .filter_map(|(i, o)| match o {
                            Opt::Card(c) => Some((self.want_after(obs, *c, &picked), i, *c)),
                            _ => None,
                        })
                        .max_by_key(|&(w, i, _)| (w, std::cmp::Reverse(i)));
                    match best {
                        Some((w, i, c)) if w > 0 || out.len() < d.min => {
                            out.push(i);
                            picked.push(c);
                        }
                        _ => break,
                    }
                }
                out
            }
            Prompt::Search | Prompt::Pick | Prompt::AttachCards => {
                let positive = d
                    .options
                    .iter()
                    .filter(|o| matches!(o, Opt::Card(c) if want(*c) > 0))
                    .count();
                Goldfish::top_k_by(obs, d, positive.clamp(d.min, d.max), true, &want)
            }
            Prompt::Discard => Goldfish::top_k_by(obs, d, d.min, false, &want),
            // Energy goes to the plan's attackers first, in order.
            Prompt::AttachTarget
                if d.options.iter().any(|o| {
                    matches!(o, Opt::Slot(id) if obs.slot(obs.me, *id).is_some_and(|s| self.energy_rank(obs, s).is_some()))
                }) =>
            {
                let active = obs.active(obs.me).map(|a| a.id);
                let best = d
                    .options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, o)| match o {
                        Opt::Slot(id) => obs.slot(obs.me, *id).and_then(|s| {
                            self.energy_rank(obs, s)
                                .map(|r| (-r, Some(s.id) == active, std::cmp::Reverse(i)))
                        }),
                        _ => None,
                    })
                    .max()
                    .map(|(_, _, std::cmp::Reverse(i))| i)
                    .unwrap_or(0);
                vec![best]
            }
            Prompt::MoveSelection => Goldfish::top_k_by(obs, d, d.min, true, &want),
            _ => Goldfish.decide(obs, d),
        }
    }
}
