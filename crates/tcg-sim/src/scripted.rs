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
    #[serde(default)]
    pub tools: Vec<ToolPlan>,
    /// Supporters to play. Unlisted Supporters are never played.
    #[serde(default)]
    pub supporters: Vec<String>,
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
        used.extend(self.bench.iter().map(|w| w.name.as_str()));
        used.extend(self.evolve.iter().map(String::as_str));
        used.extend(self.energy_to.iter().map(String::as_str));
        for r in &self.reserve {
            used.push(&r.card);
            used.extend(r.only_on.iter().map(String::as_str));
        }
        for t in &self.tools {
            used.push(&t.card);
            used.extend(t.on.iter().map(String::as_str));
        }
        used.extend(self.supporters.iter().map(String::as_str));
        used.extend(self.never.iter().map(String::as_str));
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

    /// How much the plan wants a card in hand (searches, discards).
    fn want(&self, obs: &Observation, c: Inst) -> i32 {
        self.want_after(obs, c, &[])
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
                Some(r) => {
                    let from = info.evolves_from.as_deref().unwrap_or("");
                    let ready = Self::in_play(obs, from) > 0 || in_hand(from) > 0;
                    let held = in_hand(&info.name) as i32;
                    (if ready { 80 } else { 30 }) - 5 * r - 40 * held
                }
                None => -20,
            },
            Kind::Trainer(TrainerKind::Supporter) => {
                match rank(&self.plan.supporters, &info.name) {
                    Some(r) => {
                        let have = obs
                            .hand()
                            .iter()
                            .any(|&h| obs.info(h).kind == Kind::Trainer(TrainerKind::Supporter));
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
                if let Some(r) = self.plan.reserve.iter().find(|r| &r.card == card) {
                    if !r.only_on.iter().any(|n| n == top) {
                        return Some(None);
                    }
                }
                // Energy on the Active to pay a retreat into a ready attacker.
                let active = obs.active(me)?;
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
                let top = &obs.info(obs.slot(me, slot)?.top()).name;
                match self.plan.tools.iter().find(|p| &p.card == card) {
                    Some(p) => rank(&p.on, top).map(|r| 50 - r),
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
                    // Below Items and Pokémon, so the hand is used before a
                    // Supporter that shuffles it away.
                    rank(&self.plan.supporters, &info.name).map(|r| 50 - r)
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
                vec![best.1]
            }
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
                            let ok = if listed {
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
            Prompt::MoveSelection => Goldfish::top_k_by(obs, d, d.min, true, &want),
            _ => Goldfish.decide(obs, d),
        }
    }
}
