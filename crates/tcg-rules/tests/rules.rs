//! Rulebook scenarios (DESIGN.md §5). Page numbers refer to the Pokémon TCG
//! rulebook, February 2026 edition.

use tcg_rules::game::choice_min;
use tcg_rules::testing::*;
use tcg_rules::{Action, Game, Opt, Outcome, Prompt};

const BUNEARY: &str = "me2-83";
const LOPUNNY: &str = "me2-84";
const DREEPY: &str = "me2pt5-158";
const DRAKLOAK: &str = "me2pt5-159";
const PSY: &str = "swsh12pt5-156";
const HILDA: &str = "rsv10pt5-84";
const LILLIE: &str = "me1-119";
const MEGA_KANGASKHAN: &str = "me1-104";

fn actions(g: &Game) -> Vec<Action> {
    g.decision()
        .unwrap()
        .options
        .iter()
        .filter_map(|o| {
            if let Opt::Action(a) = o {
                Some(*a)
            } else {
                None
            }
        })
        .collect()
}

fn has(g: &Game, f: impl Fn(&Action) -> bool) -> bool {
    actions(g).iter().any(f)
}

#[test]
fn p13_first_player_cannot_attack_on_their_first_turn() {
    let g = Board::default()
        .active(BUNEARY, &[PSY])
        .deck(&[PSY])
        .turn(1)
        .build();
    assert!(!has(&g, |a| matches!(a, Action::Attack(_))));
    let g = Board::default()
        .active(BUNEARY, &[PSY])
        .deck(&[PSY])
        .turn(1)
        .going_second()
        .build();
    assert!(has(&g, |a| matches!(a, Action::Attack(_))));
}

#[test]
fn p12_first_player_cannot_play_a_supporter_on_their_first_turn() {
    let g = Board::default()
        .active(BUNEARY, &[])
        .hand(&[HILDA])
        .deck(&[PSY])
        .turn(1)
        .build();
    assert!(!can_play(&g, "Hilda"));
    let g = Board::default()
        .active(BUNEARY, &[])
        .hand(&[HILDA])
        .deck(&[PSY])
        .turn(1)
        .going_second()
        .build();
    assert!(can_play(&g, "Hilda"));
}

#[test]
fn p12_one_supporter_per_turn() {
    let mut g = Board::default()
        .active(BUNEARY, &[])
        .hand(&[HILDA, LILLIE])
        .deck(&[PSY; 10])
        .build();
    play(&mut g, "Hilda");
    while g.decision().unwrap().prompt != Prompt::Main {
        let d = g.decision().unwrap();
        let picks: Vec<usize> = (0..d.min).collect();
        g.answer(&picks).unwrap();
    }
    assert!(!can_play(&g, "Lillie's Determination"));
}

#[test]
fn p11_no_evolving_on_your_first_turn() {
    let g = Board::default()
        .active(BUNEARY, &[])
        .hand(&[LOPUNNY])
        .deck(&[PSY])
        .turn(1)
        .going_second()
        .build();
    assert!(!has(&g, |a| matches!(a, Action::Evolve(..))));
}

#[test]
fn p11_no_evolving_a_pokemon_put_into_play_this_turn_or_twice() {
    let mut g = Board::default()
        .active(DREEPY, &[])
        .hand(&[BUNEARY, LOPUNNY])
        .deck(&[PSY])
        .build();
    act(
        &mut g,
        |g, a| matches!(a, Action::PlayBasic(c) if g.info(c).name == "Buneary"),
    );
    assert!(
        !has(&g, |a| matches!(a, Action::Evolve(..))),
        "Buneary entered play this turn"
    );

    let mut g = Board::default()
        .active(DREEPY, &[])
        .hand(&[DRAKLOAK, DRAKLOAK])
        .deck(&[PSY])
        .build();
    act(&mut g, |_, a| matches!(a, Action::Evolve(..)));
    assert!(
        !has(&g, |a| matches!(a, Action::Evolve(..))),
        "already evolved this turn"
    );
}

#[test]
fn p11_one_energy_attachment_per_turn() {
    let mut g = Board::default()
        .active(BUNEARY, &[])
        .hand(&[PSY, PSY])
        .deck(&[PSY])
        .build();
    act(&mut g, |_, a| matches!(a, Action::AttachEnergy(..)));
    assert!(!has(&g, |a| matches!(a, Action::AttachEnergy(..))));
}

#[test]
fn p10_bench_holds_five() {
    let mut b = Board::default().active(BUNEARY, &[]);
    for _ in 0..5 {
        b = b.bench(DREEPY, &[]);
    }
    let g = b.hand(&[BUNEARY]).deck(&[PSY]).build();
    assert!(!has(&g, |a| matches!(a, Action::PlayBasic(_))));
}

#[test]
fn p12_retreat_discards_energy_once_per_turn() {
    let mut g = Board::default()
        .active(MEGA_KANGASKHAN, &[PSY, PSY, PSY, PSY])
        .bench(DREEPY, &[])
        .deck(&[PSY])
        .build();
    act(&mut g, |_, a| matches!(a, Action::Retreat(_)));
    assert_eq!(prompt(&g), Some(Prompt::RetreatEnergy));
    assert_eq!(
        bounds(&g),
        (3, 3),
        "Mega Kangaskhan ex has a Retreat Cost of 3"
    );
    g.answer(&[0, 1, 2]).unwrap();
    assert_eq!(active(&g), "Dreepy");
    assert_eq!(discard(&g).len(), 3);
    assert!(!has(&g, |a| matches!(a, Action::Retreat(_))));
}

#[test]
fn p10_losing_by_deck_out_at_the_start_of_your_turn() {
    let mut g = Board::default().active(BUNEARY, &[]).build();
    act(&mut g, |_, a| matches!(a, Action::EndTurn));
    assert_eq!(g.outcome, Some(Outcome::Winner(1)));
}

#[test]
fn p21_drawing_past_the_end_of_the_deck_is_not_a_loss() {
    let mut g = Board::default()
        .active(BUNEARY, &[])
        .hand(&[LILLIE])
        .deck(&[PSY, PSY])
        .build();
    play(&mut g, "Lillie's Determination");
    assert_eq!(g.players[0].hand.len(), 2);
    assert_eq!(g.outcome, None);
}

#[test]
fn p21_how_many_cards_must_be_chosen() {
    // (is_attack, up_to, hidden, filter_any, max, available) -> min
    assert_eq!(
        choice_min(false, true, true, false, 2, 5),
        0,
        "searching the deck for a kind of card may find nothing"
    );
    assert_eq!(
        choice_min(false, false, true, true, 1, 5),
        1,
        "a search for any card must find one"
    );
    assert_eq!(
        choice_min(true, true, false, false, 3, 5),
        0,
        "'up to' in an attack allows 0"
    );
    assert_eq!(
        choice_min(false, true, false, false, 3, 5),
        1,
        "'up to' outside an attack means at least 1"
    );
    assert_eq!(
        choice_min(false, false, false, false, 2, 1),
        1,
        "can't choose more than there are"
    );
}

#[test]
fn p8_a_player_with_no_pokemon_in_play_loses() {
    let mut g = Board::default()
        .active("sv5-128", &[])
        .evolved("sv5-129")
        .deck(&[PSY; 5])
        .build();
    use_ability(&mut g, "Dudunsparce");
    assert_eq!(g.outcome, Some(Outcome::Winner(1)));
}
