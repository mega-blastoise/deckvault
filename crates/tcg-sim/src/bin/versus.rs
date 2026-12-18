//! Two-player games: deck A against deck B, played to a result.
//!
//! versus --a <list> --b <list> [--a-plan <plan>] [--b-plan <plan>]
//!        [--db <tcg-data sqlite>] [--n 1000] [--seed 1] [--max-turns 60]
//!        [--trace N [--second]]
//!
//! Each seed is played twice, once with A going first and once with B going
//! first, on the same shuffles. Both sides use the heuristic player unless a
//! plan is given. `--trace N` prints game N's decisions (A going first, or
//! B going first with `--second`) and exits.

use std::sync::Arc;
use tcg_rules::{CardIdx, Catalog, Coverage, Outcome};
use tcg_sim::cli::{arg, expand, read_list, wilson};
use tcg_sim::{coverage, versus_game, Goldfish, Plan, Player, Scripted};

fn player(plan: &Option<Plan>) -> Box<dyn Player> {
    match plan {
        Some(p) => Box::new(Scripted::new(p.clone())),
        None => Box::new(Goldfish),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let a_path = arg(&args, "--a").expect("--a <list>");
    let b_path = arg(&args, "--b").expect("--b <list>");
    let n: u64 = arg(&args, "--n").map_or(1000, |s| s.parse().unwrap());
    let seed: u64 = arg(&args, "--seed").map_or(1, |s| s.parse().unwrap());
    let max_turns: u16 = arg(&args, "--max-turns").map_or(60, |s| s.parse().unwrap());

    let (a_lines, b_lines) = (read_list(&a_path), read_list(&b_path));
    let defs: Vec<_> = tcg_cards::definitions()
        .unwrap()
        .into_iter()
        .map(|(_, d)| d)
        .collect();
    let records = match arg(&args, "--db") {
        Some(db) => Catalog::records_from_sqlite(
            &db,
            &a_lines
                .iter()
                .chain(&b_lines)
                .map(|(_, id)| id.clone())
                .collect::<Vec<_>>(),
        )
        .unwrap(),
        None => Catalog::records_from_json(tcg_cards::fixtures::CARDS_JSON).unwrap(),
    };
    let cat = Arc::new(Catalog::new(&records, &defs).unwrap());
    let decks: [Vec<CardIdx>; 2] = [expand(&cat, &a_lines), expand(&cat, &b_lines)];
    let plans: [Option<Plan>; 2] = [arg(&args, "--a-plan"), arg(&args, "--b-plan")].map(|p| {
        p.map(|p| Plan::parse(&std::fs::read_to_string(&p).expect("plan file")).expect("plan"))
    });
    for (i, (deck, plan)) in decks.iter().zip(&plans).enumerate() {
        let who = ["A", "B"][i];
        if let Some(p) = plan {
            p.check(&cat, deck).expect("plan");
        }
        let gaps: Vec<String> = coverage(&cat, deck)
            .into_iter()
            .filter(|(_, c, _)| matches!(c, Coverage::Missing | Coverage::Partial))
            .map(|(name, c, q)| format!("{q} {name} ({c:?})"))
            .collect();
        println!(
            "{who}: {} ({})",
            [&a_path, &b_path][i],
            plan.as_ref().map_or("heuristic player".into(), |p| format!(
                "plan \"{}\"",
                p.name
            ))
        );
        if !gaps.is_empty() {
            println!("   not fully implemented: {}", gaps.join(", "));
        }
    }
    let game_seed = |i: u64| seed.wrapping_mul(1_000_003).wrapping_add(i);

    if let Some(i) = arg(&args, "--trace") {
        let i: u64 = i.parse().expect("--trace N");
        let a_first = !args.iter().any(|a| a == "--second");
        let (mut pa, mut pb) = (player(&plans[0]), player(&plans[1]));
        let mut lines = Vec::new();
        let rec = versus_game(
            &cat,
            [&decks[0], &decks[1]],
            a_first,
            game_seed(i),
            max_turns,
            [pa.as_mut(), pb.as_mut()],
            true,
            Some(&mut lines),
        )
        .unwrap();
        println!("{} going first\n", if a_first { "A" } else { "B" });
        for l in lines {
            println!("{l}");
        }
        println!(
            "\nresult: {} after {} turns; Prizes taken A {} B {}",
            result(&rec.outcome),
            rec.turns,
            rec.prizes_taken[0],
            rec.prizes_taken[1]
        );
        return;
    }

    // [A first, A second] × [A wins, B wins, tie, unfinished, unsupported]
    let mut tally = [[0u64; 5]; 2];
    let (mut turns, mut games) = (0u64, 0u64);
    let mut unsupported: Vec<String> = Vec::new();
    for i in 0..n {
        for (k, a_first) in [true, false].into_iter().enumerate() {
            let (mut pa, mut pb) = (player(&plans[0]), player(&plans[1]));
            let rec = versus_game(
                &cat,
                [&decks[0], &decks[1]],
                a_first,
                game_seed(i),
                max_turns,
                [pa.as_mut(), pb.as_mut()],
                false,
                None,
            )
            .unwrap_or_else(|e| panic!("game {i}: {e}"));
            let col = match &rec.outcome {
                Some(Outcome::Winner(0)) => 0,
                Some(Outcome::Winner(_)) => 1,
                Some(Outcome::Tie) => 2,
                None | Some(Outcome::Stopped) => 3,
                Some(Outcome::Unsupported(e)) => {
                    if !unsupported.contains(e) {
                        unsupported.push(e.clone());
                    }
                    4
                }
            };
            tally[k][col] += 1;
            if col < 3 {
                turns += u64::from(rec.turns);
                games += 1;
            }
        }
    }
    println!("\n{n} games each way, paired seeds (seed {seed}):");
    for (k, label) in ["A going first ", "A going second"].iter().enumerate() {
        let t = tally[k];
        let decided = (t[0] + t[1]) as usize;
        let (lo, hi) = wilson(t[0] as usize, decided.max(1));
        println!(
            "  {label}: A wins {:5.1}% [{:.1}–{:.1}] of {decided} decided; ties {}, unfinished {}, unsupported {}",
            100.0 * t[0] as f64 / decided.max(1) as f64,
            100.0 * lo,
            100.0 * hi,
            t[2],
            t[3],
            t[4]
        );
    }
    let (wins, decided) = (
        tally[0][0] + tally[1][0],
        tally[0][0] + tally[0][1] + tally[1][0] + tally[1][1],
    );
    let (lo, hi) = wilson(wins as usize, decided.max(1) as usize);
    println!(
        "  overall       : A wins {:5.1}% [{:.1}–{:.1}]; average game {:.1} turns",
        100.0 * wins as f64 / decided.max(1) as f64,
        100.0 * lo,
        100.0 * hi,
        turns as f64 / games.max(1) as f64
    );
    for e in unsupported.iter().take(5) {
        println!("  unsupported: {e}");
    }
}

fn result(o: &Option<Outcome>) -> String {
    match o {
        Some(Outcome::Winner(0)) => "A wins".into(),
        Some(Outcome::Winner(_)) => "B wins".into(),
        Some(Outcome::Tie) => "tie".into(),
        Some(Outcome::Unsupported(e)) => format!("unsupported: {e}"),
        Some(Outcome::Stopped) | None => "unfinished (turn cap)".into(),
    }
}
