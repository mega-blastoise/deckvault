//! Two-player games run to a result, deterministically, with invariants on.

use tcg_rules::testing::{catalog, decklist};
use tcg_rules::Outcome;
use tcg_sim::{versus_game, Goldfish, RandomPlayer};

fn deck(cat: &tcg_rules::Catalog, name: &str) -> Vec<u16> {
    let src = tcg_cards::fixtures::DECKS
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap()
        .1;
    decklist(cat, src)
}

#[test]
fn heuristic_mirror_games_finish_and_repeat() {
    let cat = catalog();
    let d = deck(&cat, "dragapult-ex");
    for seed in 0..40u64 {
        let run = || {
            let (mut a, mut b) = (Goldfish, Goldfish);
            versus_game(
                &cat,
                [&d, &d],
                seed % 2 == 0,
                seed,
                80,
                [&mut a, &mut b],
                true,
                None,
            )
            .unwrap_or_else(|e| panic!("seed {seed}: {e}"))
        };
        let (r1, r2) = (run(), run());
        assert!(
            matches!(r1.outcome, Some(Outcome::Winner(_)) | Some(Outcome::Tie)),
            "seed {seed}: {:?}",
            r1.outcome
        );
        assert_eq!((r1.turns, r1.prizes_taken), (r2.turns, r2.prizes_taken));
    }
}

#[test]
fn random_two_player_games_keep_invariants() {
    let cat = catalog();
    let d = deck(&cat, "dragapult-ex");
    for seed in 0..100u64 {
        let (mut a, mut b) = (RandomPlayer::new(seed), RandomPlayer::new(seed + 7));
        let rec = versus_game(&cat, [&d, &d], true, seed, 60, [&mut a, &mut b], true, None)
            .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        if let Some(Outcome::Unsupported(e)) = rec.outcome {
            assert!(e.starts_with("not implemented"), "seed {seed}: {e}");
        }
    }
}
