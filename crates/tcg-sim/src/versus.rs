//! Two-player games (Phase 2): two decklists, two players, played to a
//! result, with an optional trace of every decision.

use std::sync::Arc;
use tcg_rules::{Action, CardIdx, Catalog, Event, Game, Opt, Options, Outcome, Slot};

use crate::Player;

/// What happened in one two-player game. Player 0 is deck A.
#[derive(Debug, Clone, Default)]
pub struct VersusRecord {
    /// `None` if the game hit the turn cap first.
    pub outcome: Option<Outcome>,
    /// Turns played, both players counted.
    pub turns: u16,
    /// Prize cards taken by each player.
    pub prizes_taken: [u8; 2],
    /// Pokémon each player Knocked Out.
    pub knockouts: [u8; 2],
}

/// Play deck A (player 0) against deck B (player 1). `a_first` picks who
/// goes first; the game stops unfinished after `max_turns` turns in all.
#[allow(clippy::too_many_arguments)]
pub fn versus_game(
    cat: &Arc<Catalog>,
    decks: [&[CardIdx]; 2],
    a_first: bool,
    seed: u64,
    max_turns: u16,
    players: [&mut dyn Player; 2],
    check: bool,
    mut trace: Option<&mut Vec<String>>,
) -> Result<VersusRecord, String> {
    let opts = Options {
        goldfish: false,
        max_turns: 0,
        check_invariants: check,
    };
    let mut g = Game::new(
        cat.clone(),
        [decks[0].to_vec(), decks[1].to_vec()],
        if a_first { 0 } else { 1 },
        seed,
        opts,
    );
    let mut logged = 0;
    while let Some(d) = g.decision() {
        if g.turn > max_turns {
            break;
        }
        let d = d.clone();
        let picks = players[d.actor as usize].decide(&g.observe(d.actor), &d);
        if let Some(t) = trace.as_deref_mut() {
            events(&g, &mut logged, t);
            let who = ["A", "B"][d.actor as usize];
            let mut hand: Vec<String> = g.players[d.actor as usize]
                .hand
                .iter()
                .map(|&c| g.info(c).name.clone())
                .collect();
            hand.sort();
            let chose: Vec<String> = picks
                .iter()
                .map(|&i| describe(&g, d.actor, &d.options[i]))
                .collect();
            let stadium = g
                .stadium
                .map_or(String::new(), |c| format!(" | Stadium {}", g.info(c).name));
            t.push(format!(
                "T{} {who} {:?} | A {} | B {}{stadium} | {who} hand: {} | chose: {}",
                g.turn,
                d.prompt,
                side(&g, 0),
                side(&g, 1),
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
            g.answer(&(0..d.min).collect::<Vec<_>>())
                .map_err(|e2| format!("{e}; fallback: {e2}"))?;
        }
    }
    if let Some(t) = trace {
        events(&g, &mut logged, t);
    }
    let mut rec = VersusRecord {
        outcome: g.outcome.clone(),
        turns: g.turn,
        ..Default::default()
    };
    for e in &g.log {
        match *e {
            Event::TookPrizes { player, n, .. } => rec.prizes_taken[player as usize] += n,
            Event::KnockedOut { player, .. } => rec.knockouts[1 - player as usize] += 1,
            _ => {}
        }
    }
    Ok(rec)
}

/// One side: prizes left, then the Active first and the Bench.
fn side(g: &Game, p: u8) -> String {
    let pl = &g.players[p as usize];
    let slots: Vec<String> = pl.slots().map(|s| slot_name(g, s)).collect();
    format!(
        "[{} prizes, {} deck] {}",
        pl.prizes.len(),
        pl.deck.len(),
        if slots.is_empty() {
            "-".into()
        } else {
            slots.join(", ")
        }
    )
}

fn slot_name(g: &Game, s: &Slot) -> String {
    let mut n = g.info(s.top()).name.clone();
    if s.damage > 0 {
        n += &format!(" {}/{}", s.damage, g.max_hp(s));
    }
    if !s.energy.is_empty() {
        n += &format!(" ({}E)", s.energy.len());
    }
    if let Some(t) = s.tool {
        n += &format!(" [{}]", g.info(t).name);
    }
    n
}

/// Attacks, damage, Knock Outs and Prizes since the last call.
fn events(g: &Game, logged: &mut usize, t: &mut Vec<String>) {
    let who = |p: u8| ["A", "B"][p as usize];
    let name = |c: CardIdx| g.cat.get(c).name.clone();
    for e in &g.log[*logged..] {
        let line = match *e {
            Event::Attacked {
                player,
                card,
                attack,
                damage,
                ..
            } => Some(format!(
                "{} attacks with {}'s {} ({damage})",
                who(player),
                name(card),
                g.cat
                    .get(card)
                    .attacks
                    .get(attack as usize)
                    .map_or("?", |a| a.name.as_str())
            )),
            Event::Damaged { player, amount, .. } => {
                Some(format!("{}'s Pokémon takes {amount}", who(player)))
            }
            Event::KnockedOut { player, card, .. } => {
                Some(format!("{}'s {} is Knocked Out", who(player), name(card)))
            }
            Event::TookPrizes { player, n, .. } => {
                Some(format!("{} takes {n} Prize card(s)", who(player)))
            }
            _ => None,
        };
        if let Some(l) = line {
            t.push(format!("    · {l}"));
        }
    }
    *logged = g.log.len();
}

fn describe(g: &Game, actor: u8, o: &Opt) -> String {
    let card = |c| g.info(c).name.clone();
    let slot = |id| {
        g.players
            .iter()
            .flat_map(|p| p.slots())
            .find(|s| s.id == id)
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
            Action::AttachTool(c, s) | Action::AttachEnergy(c, s) => {
                format!("attach {} to {}", card(c), slot(s))
            }
            Action::UseStadium => format!(
                "use {}",
                g.stadium.map_or("?".into(), |st| g.info(st).name.clone())
            ),
            Action::UseHandAbility(c, n) => {
                let ab = g
                    .info(c)
                    .def
                    .as_ref()
                    .and_then(|d| d.abilities.get(n as usize))
                    .map_or_else(|| format!("ability {n}"), |a| a.name.clone());
                format!("use {ab} ({} in hand)", card(c))
            }
            Action::UseAbility(s, n) => {
                let top = g.players[actor as usize].slot(s).map(|x| x.top());
                let ab = top.and_then(|c| {
                    g.info(c)
                        .def
                        .as_ref()
                        .and_then(|d| d.abilities.get(n as usize))
                        .map(|a| a.name.clone())
                });
                format!(
                    "use {} ({})",
                    ab.unwrap_or_else(|| format!("ability {n}")),
                    slot(s)
                )
            }
            Action::Retreat(s) => format!("retreat into {}", slot(s)),
            Action::Attack(n) => {
                let a = g.players[actor as usize].active.as_ref().map(|s| s.top());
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
