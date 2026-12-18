//! Goldfish setup simulation (DESIGN.md §4.6, `simulate_setup`).
//!
//! goldfish --deck <file> [--plan <file>] [--db <tcg-data sqlite>] [--n 10000]
//!          [--turns 3] [--seed 1] [--goal ...]...
//!
//! The deck file has "quantity tcg-data-id" lines. Without --db, cards come
//! from the bundled fixtures. With --plan, a scripted player follows the deck
//! plan (see `Plan`); without it, the generic goldfish player plays.
//!
//! Goals, each reported by turn:
//! - `in_play:NAME`: NAME was in play at some point.
//! - `damage:N`: an attack did at least N damage.
//! - `ability:NAME`: you used the Ability NAME.
//! - `prized:NAME>=N`: at least N copies of NAME are among your Prize cards
//!   (the same on every turn; `>=N` defaults to 1).
//! - `board:REQ & REQ ...`: at your last decision of the turn, the board met
//!   every requirement. A requirement is `NAME`, optionally `>=COUNT`
//!   (default 1), optionally `with N energy`. A Pokémon counts for NAME if
//!   NAME is anywhere in its evolution stack, so `Dunsparce>=2` counts
//!   evolved Dunsparce too.
use std::sync::Arc;
use std::time::Instant;
use tcg_rules::{Catalog, Coverage};
use tcg_sim::{
    coverage, goldfish_game, goldfish_trace, GameRecord, Goldfish, Plan, Player, Scripted,
};

/// One `board:` requirement.
struct Req {
    name: String,
    count: usize,
    energy: u8,
}

fn parse_board(spec: &str) -> Vec<Req> {
    spec.split('&')
        .map(|r| {
            let r = r.trim();
            let (r, energy) = match r.split_once(" with ") {
                Some((a, b)) => (
                    a.trim(),
                    b.trim_end_matches("energy")
                        .trim()
                        .parse()
                        .expect("`with N energy`"),
                ),
                None => (r, 0),
            };
            let (name, count) = match r.split_once(">=") {
                Some((a, b)) => (a.trim(), b.trim().parse().expect(">=COUNT")),
                None => (r, 1),
            };
            Req {
                name: name.to_string(),
                count,
                energy,
            }
        })
        .collect()
}

fn board_met(cat: &Catalog, board: &[(Vec<tcg_rules::CardIdx>, u8)], reqs: &[Req]) -> bool {
    reqs.iter().all(|q| {
        board
            .iter()
            .filter(|(stack, e)| *e >= q.energy && stack.iter().any(|&c| cat.get(c).name == q.name))
            .count()
            >= q.count
    })
}

fn arg(args: &[String], k: &str) -> Option<String> {
    args.iter()
        .position(|a| a == k)
        .and_then(|i| args.get(i + 1).cloned())
}

/// Wilson 95% interval.
fn wilson(k: usize, n: usize) -> (f64, f64) {
    let (k, n, z) = (k as f64, n as f64, 1.96f64);
    let p = k / n;
    let d = 1.0 + z * z / n;
    let c = (p + z * z / (2.0 * n)) / d;
    let h = z * ((p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt()) / d;
    (c - h, c + h)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let deck_path = arg(&args, "--deck").expect("--deck <file>");
    let n: usize = arg(&args, "--n").map_or(10_000, |s| s.parse().unwrap());
    let turns: u16 = arg(&args, "--turns").map_or(3, |s| s.parse().unwrap());
    let seed: u64 = arg(&args, "--seed").map_or(1, |s| s.parse().unwrap());
    let goals: Vec<String> = args
        .windows(2)
        .filter(|w| w[0] == "--goal")
        .map(|w| w[1].clone())
        .collect();

    let src = std::fs::read_to_string(&deck_path).expect("deck file");
    let lines: Vec<(usize, String)> = src
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let (q, id) = l.split_once(' ').expect("quantity id");
            (q.parse().unwrap(), id.trim().to_string())
        })
        .collect();
    let defs: Vec<_> = tcg_cards::definitions()
        .unwrap()
        .into_iter()
        .map(|(_, d)| d)
        .collect();
    let records = match arg(&args, "--db") {
        Some(db) => Catalog::records_from_sqlite(
            &db,
            &lines.iter().map(|(_, id)| id.clone()).collect::<Vec<_>>(),
        )
        .unwrap(),
        None => Catalog::records_from_json(tcg_cards::fixtures::CARDS_JSON).unwrap(),
    };
    let cat = Arc::new(Catalog::new(&records, &defs).unwrap());
    let deck: Vec<_> = lines
        .iter()
        .flat_map(|(q, id)| {
            std::iter::repeat_n(cat.idx(id).unwrap_or_else(|| panic!("unknown {id}")), *q)
        })
        .collect();
    assert_eq!(deck.len(), 60, "deck has {} cards", deck.len());

    let plan = arg(&args, "--plan").map(|p| {
        let plan = Plan::parse(&std::fs::read_to_string(&p).expect("plan file")).expect("plan");
        plan.check(&cat, &deck).expect("plan");
        plan
    });
    match &plan {
        Some(p) => println!("Player: scripted, plan \"{}\"\n", p.name),
        None => println!("Player: generic goldfish heuristic (no --plan)\n"),
    }

    // --trace N: print every decision of game N going first, then exit.
    if let Some(i) = arg(&args, "--trace") {
        let i: u64 = i.parse().expect("--trace N");
        let mut player: Box<dyn Player> = match &plan {
            Some(p) => Box::new(Scripted::new(p.clone())),
            None => Box::new(Goldfish),
        };
        let first = arg(&args, "--second").is_none() && !args.iter().any(|a| a == "--second");
        let (rec, lines) = goldfish_trace(
            &cat,
            &deck,
            first,
            seed.wrapping_mul(1_000_003).wrapping_add(i),
            turns,
            player.as_mut(),
        )
        .unwrap();
        for l in lines {
            println!("{l}");
        }
        println!("attacks (turn, damage): {:?}", rec.attacks);
        return;
    }

    let cov = coverage(&cat, &deck);
    println!("Coverage ({} distinct):", cov.len());
    for (name, level, q) in &cov {
        if *level != Coverage::Vanilla {
            let pending = deck
                .iter()
                .any(|&c| cat.get(c).name == *name && cat.get(c).opponent_pending);
            let note = if pending {
                "\t(opponent-only text not yet implemented; complete for goldfish)"
            } else {
                ""
            };
            println!("  {level:?}\t{q} {name}{note}");
        }
    }
    let missing = cov
        .iter()
        .filter(|c| matches!(c.1, Coverage::Missing | Coverage::Partial))
        .map(|c| c.2)
        .sum::<usize>();
    println!("  {missing} of 60 cards missing or partial.");
    if missing > 0 {
        println!("  Trainers without a definition are never played; Pokémon without one are played without");
        println!("  their Ability and attack effects. Results may understate the deck.");
    }
    if plan.is_none() {
        println!("  The goldfish player's sequencing is a generic heuristic, not your deck plan.");
    }
    println!();

    for first in [true, false] {
        let t0 = Instant::now();
        let mut recs: Vec<GameRecord> = Vec::with_capacity(n);
        let mut player: Box<dyn Player> = match &plan {
            Some(p) => Box::new(Scripted::new(p.clone())),
            None => Box::new(Goldfish),
        };
        for i in 0..n {
            recs.push(
                goldfish_game(
                    &cat,
                    &deck,
                    first,
                    seed.wrapping_mul(1_000_003).wrapping_add(i as u64),
                    turns,
                    player.as_mut(),
                    false,
                )
                .unwrap(),
            );
        }
        let secs = t0.elapsed().as_secs_f64();
        let unsupported = recs
            .iter()
            .filter(|r| matches!(r.outcome, Some(tcg_rules::Outcome::Unsupported(_))))
            .count();
        let mull = recs.iter().filter(|r| r.mulligans > 0).count();
        println!(
            "Going {}: {n} games in {secs:.2}s ({:.0} games/s); mulligan {:.1}%; stopped early (unsupported) {unsupported}",
            if first { "first" } else { "second" },
            n as f64 / secs,
            100.0 * mull as f64 / n as f64
        );
        for goal in &goals {
            let (kind, val) = goal.split_once(':').expect("goal kind:value");
            let mut row = format!("  {goal:<32}");
            for t in 1..=turns {
                let k = recs
                    .iter()
                    .filter(|r| match kind {
                        "in_play" => r.in_play_by.get(val).is_some_and(|&x| x <= t),
                        "damage" => r
                            .attacks
                            .iter()
                            .any(|&(at, d)| at <= t && d >= val.parse::<u16>().unwrap()),
                        "ability" => r.ability_by.get(val).is_some_and(|&x| x <= t),
                        "prized" => {
                            let (name, n) = val.split_once(">=").unwrap_or((val, "1"));
                            r.prized
                                .iter()
                                .filter(|&&c| cat.get(c).name == name.trim())
                                .count()
                                >= n.trim().parse::<usize>().expect("prized:NAME>=N")
                        }
                        "board" => r
                            .boards
                            .get(t as usize - 1)
                            .is_some_and(|b| board_met(&cat, b, &parse_board(val))),
                        _ => panic!("unknown goal {kind}"),
                    })
                    .count();
                let (lo, hi) = wilson(k, n);
                row += &format!(
                    "  T{t} {:5.1}% [{:.1}–{:.1}]",
                    100.0 * k as f64 / n as f64,
                    100.0 * lo,
                    100.0 * hi
                );
            }
            println!("{row}");
        }
    }
}
