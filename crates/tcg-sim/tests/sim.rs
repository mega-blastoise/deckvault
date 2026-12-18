//! Statistical and fuzz checks (DESIGN.md §5).

use std::sync::Arc;
use tcg_rules::testing::{catalog, decklist};
use tcg_rules::{Catalog, Game, Options, Outcome, Prompt};
use tcg_sim::{goldfish_game, Goldfish, RandomPlayer};

fn deck(cat: &Arc<Catalog>, name: &str) -> Vec<u16> {
    let src = tcg_cards::fixtures::DECKS
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap()
        .1;
    decklist(cat, src)
}

/// C(n, k) as f64.
fn choose(n: u64, k: u64) -> f64 {
    (0..k).fold(1.0, |acc, i| acc * (n - i) as f64 / (i + 1) as f64)
}

/// Opening hands must follow the hypergeometric distribution, conditioned on
/// holding a Basic Pokémon (rulebook p.8 and p.18).
#[test]
fn opening_hands_match_hypergeometric_odds() {
    let cat = catalog();
    let d = deck(&cat, "dragapult-ex");
    let basics = d.iter().filter(|&&c| cat.get(c).is_basic_pokemon()).count() as u64;
    let dreepy = cat.idx("me2pt5-158").unwrap();
    let k = d.iter().filter(|&&c| c == dreepy).count() as u64;
    let p_no_basic = choose(60 - basics, 7) / choose(60, 7);
    let p_dreepy = (1.0 - choose(60 - k, 7) / choose(60, 7)) / (1.0 - p_no_basic);

    let n = 40_000;
    let (mut with_dreepy, mut mulligans, mut hands) = (0usize, 0usize, 0usize);
    for seed in 0..n {
        let g = Game::new(
            cat.clone(),
            [d.clone(), vec![]],
            0,
            seed,
            Options {
                check_invariants: false,
                ..Default::default()
            },
        );
        assert_eq!(g.decision().unwrap().prompt, Prompt::SetupActive);
        let p = &g.players[0];
        assert_eq!(p.hand.len(), 7);
        with_dreepy += p.hand.iter().any(|&c| g.idx(c) == dreepy) as usize;
        mulligans += p.mulligans as usize;
        hands += 1 + p.mulligans as usize;
    }
    let got = with_dreepy as f64 / n as f64;
    let sd = (p_dreepy * (1.0 - p_dreepy) / n as f64).sqrt();
    assert!(
        (got - p_dreepy).abs() < 4.0 * sd,
        "Dreepy in opening hand: {got:.4} vs exact {p_dreepy:.4}"
    );
    // Each hand drawn is a mulligan with probability p_no_basic.
    let rate = mulligans as f64 / hands as f64;
    let sd = (p_no_basic * (1.0 - p_no_basic) / hands as f64).sqrt();
    assert!(
        (rate - p_no_basic).abs() < 4.0 * sd,
        "mulligan rate per hand: {rate:.4} vs exact {p_no_basic:.4}"
    );
}

/// Random legal play must never break an invariant or leave a player with no
/// legal decision (DESIGN.md §5).
#[test]
fn random_play_keeps_invariants() {
    let cat = catalog();
    for name in ["dragapult-ex", "alakazam-dudunsparce", "festival-lead"] {
        let d = deck(&cat, name);
        for seed in 0..300u64 {
            let mut p = RandomPlayer::new(seed);
            let rec = goldfish_game(&cat, &d, seed % 2 == 0, seed, 8, &mut p, true)
                .unwrap_or_else(|e| panic!("{name} seed {seed}: {e}"));
            match rec.outcome {
                Some(Outcome::Stopped) | Some(Outcome::Winner(_)) => {}
                Some(Outcome::Unsupported(ref e)) if e.starts_with("not implemented") => {}
                other => panic!("{name} seed {seed}: {other:?}"),
            }
        }
    }
}

#[test]
fn goldfish_games_finish() {
    let cat = catalog();
    for name in ["dragapult-ex", "alakazam-dudunsparce", "festival-lead"] {
        let d = deck(&cat, name);
        for seed in 0..200u64 {
            let rec = goldfish_game(&cat, &d, seed % 2 == 0, seed, 4, &mut Goldfish, true).unwrap();
            assert_eq!(rec.outcome, Some(Outcome::Stopped), "{name} seed {seed}");
        }
    }
}

#[test]
fn same_seed_same_game() {
    let cat = catalog();
    let d = deck(&cat, "dragapult-ex");
    let a = goldfish_game(&cat, &d, true, 42, 4, &mut Goldfish, true).unwrap();
    let b = goldfish_game(&cat, &d, true, 42, 4, &mut Goldfish, true).unwrap();
    assert_eq!(a.opening_hand, b.opening_hand);
    assert_eq!(a.prized, b.prized);
    assert_eq!(a.attacks, b.attacks);
    assert_eq!(a.in_play_by, b.in_play_by);
}
