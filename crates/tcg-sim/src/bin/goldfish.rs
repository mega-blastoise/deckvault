//! Goldfish setup simulation (DESIGN.md §4.6, `simulate_setup`).
//!
//! goldfish --deck <file> [--plan <file>] [--db <tcg-data sqlite>] [--n 10000]
//!          [--turns 3] [--seed 1] [--goal ...]...
//!
//! The deck file has "quantity tcg-data-id" lines. Without --db, cards come
//! from the bundled fixtures. With --plan, a scripted player follows the deck
//! plan (see `Plan`); without it, the generic goldfish player plays.
//!
//! With `--compare <file>` (another list) and/or `--compare-plan <file>`
//! (another plan), A and B play the same seeds (paired games), and each goal
//! reports B's rate minus A's with a 95% interval. Lists are aligned card by
//! card, so only swapped cards move. `--compare-plan` needs `--plan`.
//!
//! Goals, each reported by turn:
//! - `in_play:NAME`: NAME was in play at some point.
//! - `damage:N`: an attack did at least N damage.
//! - `ability:NAME`: you used the Ability NAME.
//! - `prized:NAME>=N`: at least N copies of NAME are among your Prize cards
//!   (the same on every turn; `>=N` defaults to 1).
//! - `board:REQ & REQ ...`: at your last decision of the turn, the board met
//!   every requirement. A requirement is `NAME`, optionally `>=COUNT`
//!   (default 1), optionally `with N energy`, `with tool`, or
//!   `with N energy and tool`. A Pokémon counts for NAME if
//!   NAME is anywhere in its evolution stack, so `Dunsparce>=2` counts
//!   evolved Dunsparce too.
use std::sync::Arc;
use std::time::Instant;
use tcg_rules::{CardIdx, Catalog, Coverage};
use tcg_sim::{
    coverage, goldfish_game, goldfish_trace, BoardSlot, GameRecord, Goldfish, Plan, Player,
    Scripted,
};

/// One `board:` requirement.
struct Req {
    name: String,
    count: usize,
    energy: u8,
    tool: bool,
}

fn parse_board(spec: &str) -> Vec<Req> {
    spec.split('&')
        .map(|r| {
            let r = r.trim();
            // `with N energy`, `with tool`, or both joined by `and`.
            let (r, mut energy, mut tool) = (r, 0u8, false);
            let r = match r.split_once(" with ") {
                Some((a, b)) => {
                    for part in b.split(" and ").map(str::trim) {
                        if part == "tool" {
                            tool = true;
                        } else {
                            energy = part
                                .trim_end_matches("energy")
                                .trim()
                                .parse()
                                .expect("`with N energy` or `with tool`");
                        }
                    }
                    a.trim()
                }
                None => r,
            };
            let (name, count) = match r.split_once(">=") {
                Some((a, b)) => (a.trim(), b.trim().parse().expect(">=COUNT")),
                None => (r, 1),
            };
            Req {
                name: name.to_string(),
                count,
                energy,
                tool,
            }
        })
        .collect()
}

fn board_met(cat: &Catalog, board: &[BoardSlot], reqs: &[Req]) -> bool {
    reqs.iter().all(|q| {
        board
            .iter()
            .filter(|s| {
                s.energy >= q.energy
                    && (!q.tool || s.tool.is_some())
                    && s.stack.iter().any(|&c| cat.get(c).name == q.name)
            })
            .count()
            >= q.count
    })
}

/// Whether game record `r` met `goal` by your turn `t`.
fn goal_hit(cat: &Catalog, r: &GameRecord, goal: &str, t: u16) -> bool {
    let (kind, val) = goal.split_once(':').expect("goal kind:value");
    match kind {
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
            .is_some_and(|b| board_met(cat, b, &parse_board(val))),
        _ => panic!("unknown goal {kind}"),
    }
}

/// Lines of a deck file: (quantity, tcg-data id).
fn read_list(path: &str) -> Vec<(usize, String)> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let (q, id) = l.split_once(' ').expect("quantity id");
            (q.parse().unwrap(), id.trim().to_string())
        })
        .collect()
}

fn expand(cat: &Catalog, lines: &[(usize, String)]) -> Vec<CardIdx> {
    let deck: Vec<CardIdx> = lines
        .iter()
        .flat_map(|(q, id)| {
            std::iter::repeat_n(cat.idx(id).unwrap_or_else(|| panic!("unknown {id}")), *q)
        })
        .collect();
    assert_eq!(deck.len(), 60, "deck has {} cards", deck.len());
    deck
}

/// Deck `b` reordered to match `a` card by card: cards in both keep `a`'s
/// positions, and `b`'s extra cards take the positions of `a`'s extra cards.
/// Returns the aligned deck and the swap, as (removed, added).
fn align(a: &[CardIdx], b: &[CardIdx]) -> (Vec<CardIdx>, Vec<CardIdx>, Vec<CardIdx>) {
    let mut left: Vec<CardIdx> = b.to_vec();
    let mut out: Vec<Option<CardIdx>> = Vec::with_capacity(a.len());
    let mut removed = Vec::new();
    for &c in a {
        match left.iter().position(|&x| x == c) {
            Some(i) => {
                left.swap_remove(i);
                out.push(Some(c));
            }
            None => {
                removed.push(c);
                out.push(None);
            }
        }
    }
    let added = left.clone();
    let mut extra = left.into_iter();
    let out = out
        .into_iter()
        .map(|c| c.unwrap_or_else(|| extra.next().unwrap()))
        .collect();
    (out, removed, added)
}

fn describe_swap(cat: &Catalog, cards: &[CardIdx], sign: char) -> Vec<String> {
    let mut names: Vec<String> = cards.iter().map(|&c| cat.get(c).name.clone()).collect();
    names.sort();
    names.dedup();
    names
        .iter()
        .map(|n| {
            let q = cards.iter().filter(|&&c| cat.get(c).name == *n).count();
            format!("{sign}{q} {n}")
        })
        .collect()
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

    let lines = read_list(&deck_path);
    let compare_lines = arg(&args, "--compare").map(|p| read_list(&p));
    let defs: Vec<_> = tcg_cards::definitions()
        .unwrap()
        .into_iter()
        .map(|(_, d)| d)
        .collect();
    let records = match arg(&args, "--db") {
        Some(db) => Catalog::records_from_sqlite(
            &db,
            &lines
                .iter()
                .chain(compare_lines.iter().flatten())
                .map(|(_, id)| id.clone())
                .collect::<Vec<_>>(),
        )
        .unwrap(),
        None => Catalog::records_from_json(tcg_cards::fixtures::CARDS_JSON).unwrap(),
    };
    let cat = Arc::new(Catalog::new(&records, &defs).unwrap());
    let deck = expand(&cat, &lines);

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

    let player_for = |plan: &Option<Plan>| -> Box<dyn Player> {
        match plan {
            Some(p) => Box::new(Scripted::new(p.clone())),
            None => Box::new(Goldfish),
        }
    };
    let new_player = || player_for(&plan);

    let plan_b = arg(&args, "--compare-plan").map(|p| {
        assert!(plan.is_some(), "--compare-plan needs --plan");
        Plan::parse(&std::fs::read_to_string(&p).expect("plan file")).expect("plan")
    });
    if compare_lines.is_some() || plan_b.is_some() {
        let (deck_b, removed, added) = match &compare_lines {
            Some(other) => align(&deck, &expand(&cat, other)),
            None => (deck.clone(), Vec::new(), Vec::new()),
        };
        let plan_b = plan_b.or_else(|| plan.clone());
        if let Some(p) = &plan_b {
            if let Err(e) = p.check(&cat, &deck_b) {
                println!("Note for B: {e}");
            }
        }
        let mut swap = describe_swap(&cat, &removed, '-');
        swap.extend(describe_swap(&cat, &added, '+'));
        if let (Some(a), Some(b)) = (&plan, &plan_b) {
            if a.name != b.name || compare_lines.is_none() {
                swap.push(format!("plan \"{}\" → \"{}\"", a.name, b.name));
            }
        }
        println!("Comparing B with A: {}", swap.join(", "));
        for &c in added.iter().chain(&removed) {
            let info = cat.get(c);
            if info.opponent_pending
                || matches!(info.coverage, Coverage::Missing | Coverage::Partial)
            {
                println!(
                    "  {}: {:?}{}",
                    info.name,
                    info.coverage,
                    if info.opponent_pending {
                        "; its opponent-only text does nothing in these games"
                    } else {
                        ""
                    }
                );
            }
        }
        println!("Each game plays A and B on the same seed. B−A is in percentage points; * means its 95% interval excludes 0.\n");
        for first in [true, false] {
            let run = |d: &[CardIdx], p: &Option<Plan>| -> Vec<GameRecord> {
                let mut player = player_for(p);
                (0..n)
                    .map(|i| {
                        goldfish_game(
                            &cat,
                            d,
                            first,
                            seed.wrapping_mul(1_000_003).wrapping_add(i as u64),
                            turns,
                            player.as_mut(),
                            false,
                        )
                        .unwrap()
                    })
                    .collect()
            };
            let (ra, rb) = (run(&deck, &plan), run(&deck_b, &plan_b));
            println!(
                "Going {} ({n} paired games):",
                if first { "first" } else { "second" }
            );
            for goal in &goals {
                for t in 1..=turns {
                    let d: Vec<f64> = ra
                        .iter()
                        .zip(&rb)
                        .map(|(a, b)| {
                            goal_hit(&cat, b, goal, t) as i32 as f64
                                - goal_hit(&cat, a, goal, t) as i32 as f64
                        })
                        .collect();
                    let pa =
                        ra.iter().filter(|r| goal_hit(&cat, r, goal, t)).count() as f64 / n as f64;
                    let pb =
                        rb.iter().filter(|r| goal_hit(&cat, r, goal, t)).count() as f64 / n as f64;
                    let mean = d.iter().sum::<f64>() / n as f64;
                    let var = d.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n as f64 - 1.0);
                    let h = 1.96 * (var / n as f64).sqrt();
                    let sig = if mean - h > 0.0 || mean + h < 0.0 {
                        "*"
                    } else {
                        " "
                    };
                    println!(
                        "  {goal:<34} T{t}  A {:5.1}%  B {:5.1}%  B−A {:+5.1} [{:+.1}, {:+.1}]{sig}",
                        100.0 * pa,
                        100.0 * pb,
                        100.0 * mean,
                        100.0 * (mean - h),
                        100.0 * (mean + h)
                    );
                }
            }
        }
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
        let mut player = new_player();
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
            let mut row = format!("  {goal:<32}");
            for t in 1..=turns {
                let k = recs.iter().filter(|r| goal_hit(&cat, r, goal, t)).count();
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

#[cfg(test)]
mod tests {
    use super::align;

    #[test]
    fn align_keeps_shared_cards_in_place() {
        let a = [1, 2, 3, 2, 4];
        let b = [4, 2, 1, 5, 3];
        let (out, removed, added) = align(&a, &b);
        assert_eq!(out, [1, 2, 3, 5, 4]);
        assert_eq!((removed, added), (vec![2], vec![5]));
    }

    #[test]
    fn board_requirements_parse_energy_and_tool() {
        let r = &super::parse_board(
            "Genesect with tool & Mega Lopunny ex>=1 with 1 energy and tool",
        )[..];
        assert_eq!(
            (r[0].name.as_str(), r[0].count, r[0].energy, r[0].tool),
            ("Genesect", 1, 0, true)
        );
        assert_eq!(
            (r[1].name.as_str(), r[1].count, r[1].energy, r[1].tool),
            ("Mega Lopunny ex", 1, 1, true)
        );
    }

    #[test]
    fn align_of_the_same_list_changes_nothing() {
        let a = [3, 1, 2, 1];
        let (out, removed, added) = align(&a, &[1, 1, 2, 3]);
        assert_eq!(out, a);
        assert!(removed.is_empty() && added.is_empty());
    }
}
