//! Phase 2: the Ogerpon Meganium Hydrapple list. Wild Growth, Syrup Storm,
//! Ripening Charge, Forest of Vitality, Push Down, Growl, Wood Hammer,
//! Tumbling Attack and Briar.
use tcg_rules::testing::*;
use tcg_rules::{Action, Event, Game, Opt, Prompt};

const HYDRAPPLE: &str = "sv7-14";
const MEGANIUM: &str = "me1-10";
const BAYLEEF: &str = "me1-9";
const CHIKORITA: &str = "me2pt5-8";
const APPLIN: &str = "sv6-17";
const DIPPLIN: &str = "sv6-18";
const TAPU_BULU: &str = "sv6pt5-6";
const TEAL: &str = "sv6-211";
const DRAGAPULT: &str = "me2pt5-160";
const DREEPY: &str = "me2pt5-158";
const FOREST: &str = "me1-117";
const BRIAR: &str = "sv7-132";
const G: &str = "sve-1";
const P: &str = "sve-5";

fn attack(g: &mut Game, name: &str) {
    act(g, |g, a| match a {
        Action::Attack(n) => {
            let top = g.players[g.current as usize].active.as_ref().unwrap().top();
            g.info(top).attacks[n as usize].name == name
        }
        _ => false,
    });
}

fn damaged(g: &Game, player: u8) -> Vec<u16> {
    g.log
        .iter()
        .filter_map(|e| match e {
            Event::Damaged {
                player: q, amount, ..
            } if *q == player => Some(*amount),
            _ => None,
        })
        .collect()
}

fn vs(attacker: &str, energy: &[&str], defender: &str) -> Board {
    Board::default()
        .two_player()
        .active(attacker, energy)
        .opponent_active(defender, &[])
        .opponent_deck(5)
}

fn has_action(g: &Game, f: impl Fn(&Action) -> bool) -> bool {
    g.decision()
        .unwrap()
        .options
        .iter()
        .any(|o| matches!(o, Opt::Action(a) if f(a)))
}

// ── Meganium (Wild Growth) and Hydrapple ex (Syrup Storm) ──

#[test]
fn syrup_storm_counts_grass_energy_on_all_your_pokemon() {
    let mut g = vs(HYDRAPPLE, &[G, G], DRAGAPULT).bench(TEAL, &[G]).build();
    attack(&mut g, "Syrup Storm");
    assert_eq!(damaged(&g, 1), vec![30 + 30 * 3]);
}

#[test]
fn wild_growth_makes_basic_grass_energy_count_twice() {
    let mut g = vs(HYDRAPPLE, &[G, G], DRAGAPULT)
        .bench(TEAL, &[G])
        .bench(MEGANIUM, &[])
        .build();
    attack(&mut g, "Syrup Storm");
    assert_eq!(damaged(&g, 1), vec![30 + 30 * 6]);
}

#[test]
fn wild_growth_pays_for_two_grass_with_one_card_and_ignores_other_types() {
    // Solar Beam costs Grass, Grass, Colorless, Colorless: two Basic Grass
    // Energy provide four with Wild Growth.
    let g = vs(MEGANIUM, &[G, G], DRAGAPULT).build();
    assert!(has_action(&g, |a| matches!(a, Action::Attack(_))));
    let g = vs(MEGANIUM, &[G, P], DRAGAPULT).build();
    assert!(!has_action(&g, |a| matches!(a, Action::Attack(_))));
}

#[test]
fn ripening_charge_attaches_grass_and_heals_that_pokemon() {
    let mut g = Board::default()
        .active(HYDRAPPLE, &[])
        .damage(50)
        .hand(&[G])
        .build();
    use_ability(&mut g, "Hydrapple ex");
    let a = g.players[0].active.as_ref().unwrap();
    assert_eq!(a.energy.len(), 1);
    assert_eq!(a.damage, 20);
    assert!(!can_use_ability(&g, "Hydrapple ex"), "once per turn");
}

// ── Forest of Vitality ──

#[test]
fn forest_of_vitality_lets_grass_pokemon_evolve_the_turn_they_are_played() {
    let mut g = Board::default()
        .active(TEAL, &[])
        .hand(&[FOREST, APPLIN, DIPPLIN])
        .build();
    act(
        &mut g,
        |g, a| matches!(a, Action::PlayBasic(c) if g.info(c).name == "Applin"),
    );
    assert!(
        !has_action(&g, |a| matches!(a, Action::Evolve(..))),
        "not without the Stadium"
    );
    play(&mut g, "Forest of Vitality");
    assert!(has_action(&g, |a| matches!(a, Action::Evolve(..))));
}

#[test]
fn forest_of_vitality_chains_chikorita_to_meganium_in_one_turn() {
    let mut g = Board::default()
        .active(TEAL, &[])
        .hand(&[FOREST, CHIKORITA, BAYLEEF, MEGANIUM])
        .deck(&[G])
        .build();
    play(&mut g, "Forest of Vitality");
    act(
        &mut g,
        |g, a| matches!(a, Action::PlayBasic(c) if g.info(c).name == "Chikorita"),
    );
    act(
        &mut g,
        |g, a| matches!(a, Action::Evolve(c, _) if g.info(c).name == "Bayleef"),
    );
    act(
        &mut g,
        |g, a| matches!(a, Action::Evolve(c, _) if g.info(c).name == "Meganium"),
    );
    assert_eq!(bench(&g), ["Meganium"]);
}

#[test]
fn without_forest_an_evolved_pokemon_waits_a_turn() {
    let mut g = Board::default()
        .active(TEAL, &[])
        .bench(CHIKORITA, &[])
        .hand(&[BAYLEEF, MEGANIUM])
        .deck(&[G])
        .build();
    act(
        &mut g,
        |g, a| matches!(a, Action::Evolve(c, _) if g.info(c).name == "Bayleef"),
    );
    assert!(!has_action(&g, |a| matches!(a, Action::Evolve(..))));
}

#[test]
fn forest_of_vitality_does_nothing_on_your_first_turn() {
    let mut g = Board::default()
        .active(TEAL, &[])
        .hand(&[FOREST, APPLIN, DIPPLIN])
        .turn(1)
        .build();
    play(&mut g, "Forest of Vitality");
    act(
        &mut g,
        |g, a| matches!(a, Action::PlayBasic(c) if g.info(c).name == "Applin"),
    );
    assert!(!has_action(&g, |a| matches!(a, Action::Evolve(..))));
}

// ── Attacks ──

#[test]
fn push_down_damages_then_the_opponent_chooses_their_new_active() {
    let mut g = vs(BAYLEEF, &[G, G], DRAGAPULT)
        .opponent_bench(DREEPY)
        .opponent_bench(DREEPY)
        .build();
    attack(&mut g, "Push Down");
    assert_eq!(damaged(&g, 1), vec![50]);
    let d = g.decision().unwrap();
    assert_eq!(d.prompt, Prompt::SwitchTarget);
    assert_eq!(d.actor, 1, "the opponent chooses");
}

#[test]
fn growl_reduces_the_defending_pokemons_next_attack() {
    let mut g = Board::default()
        .two_player()
        .active(CHIKORITA, &[G])
        .opponent_active(DRAGAPULT, &[P, P])
        .opponent_deck(5)
        .deck(&[G; 3])
        .build();
    attack(&mut g, "Growl");
    // Dragapult ex: Jet Headbutt does 70, 20 less after Growl.
    attack(&mut g, "Jet Headbutt");
    assert_eq!(damaged(&g, 0), vec![50]);
}

#[test]
fn wood_hammer_also_damages_tapu_bulu() {
    let mut g = vs(TAPU_BULU, &[G, G, G, G], DRAGAPULT).build();
    attack(&mut g, "Wood Hammer");
    assert_eq!(damaged(&g, 1), vec![220]);
    assert_eq!(g.players[0].active.as_ref().unwrap().damage, 30);
}

#[test]
fn tumbling_attack_does_10_or_30_placed_once() {
    let mut g = vs(APPLIN, &[G], DRAGAPULT).build();
    attack(&mut g, "Tumbling Attack");
    let d = damaged(&g, 1);
    assert_eq!(d.len(), 1, "damage placed once");
    assert!(d[0] == 10 || d[0] == 30, "got {d:?}");
}

// ── Briar ──

#[test]
fn briar_takes_one_more_prize_for_a_tera_knock_out_of_the_active() {
    let board = || {
        vs(TEAL, &[G, G, G], DRAGAPULT)
            .opponent_damage(300)
            .opponent_bench(DREEPY)
            .opponent_prizes(2)
            .prizes(6)
            .hand(&[BRIAR])
    };
    let mut g = board().build();
    assert!(can_play(&g, "Briar"));
    play(&mut g, "Briar");
    attack(&mut g, "Myriad Leaf Shower");
    assert_eq!(g.players[0].prizes.len(), 3, "2 for the ex, 1 for Briar");

    let mut g = board().build();
    attack(&mut g, "Myriad Leaf Shower");
    assert_eq!(g.players[0].prizes.len(), 4);
}

#[test]
fn briar_needs_the_opponent_at_exactly_two_prizes() {
    let g = vs(TEAL, &[G, G, G], DRAGAPULT)
        .opponent_prizes(3)
        .hand(&[BRIAR])
        .build();
    assert!(!can_play(&g, "Briar"));
}
