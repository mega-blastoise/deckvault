//! Phase 2: the Mega Rayquaza list. Ruler's Roar, Storm Emerald, Excited
//! Dive, Golden Flame, Shining Feathers, Initialization, Volt Cyclone,
//! Legendary Pyroduct and Blowtorch.
use tcg_rules::testing::*;
use tcg_rules::{Action, Event, Game};

const RAYQUAZA: &str = "me6-84";
const TALONFLAME: &str = "me6-88";
const HO_OH: &str = "me2pt5-26";
const THORNS: &str = "sv6-77";
const PYRODUCT: &str = "me6-94";
const BLOWTORCH: &str = "me2-86";
const DRAKLOAK: &str = "me2pt5-159";
const DRAGAPULT: &str = "me2pt5-160";
const TEAL: &str = "sv6-211";
const BALLOON: &str = "me2pt5-181";
const R: &str = "sve-2";
const L: &str = "sve-4";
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

fn energy_on(g: &Game, name: &str) -> usize {
    g.players[0]
        .slots()
        .find(|s| g.info(s.top()).name == name)
        .map_or(0, |s| s.energy.len())
}

fn can_dive(g: &Game) -> bool {
    g.legal_actions(0)
        .iter()
        .any(|a| matches!(a, Action::UseHandAbility(..)))
}

// ── Mega Rayquaza ex ──

#[test]
fn rulers_roar_attaches_a_basic_energy_from_the_top_four() {
    let mut g = Board::default()
        .active(TEAL, &[])
        .hand(&[RAYQUAZA])
        .deck(&[P, P, R, P, P, P])
        .build();
    act(&mut g, |_, a| matches!(a, Action::PlayBasic(_)));
    yes(&mut g);
    choose(&mut g, &["Basic Fire Energy"]);
    assert_eq!(energy_on(&g, "Mega Rayquaza ex"), 1);
    assert_eq!(deck_len(&g), 5);
}

#[test]
fn storm_emerald_counts_fire_and_lightning_on_all_your_pokemon() {
    let mut g = Board::default()
        .two_player()
        .active(RAYQUAZA, &[R, L, P])
        .bench(TEAL, &[R, L])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .build();
    attack(&mut g, "Storm Emerald");
    assert_eq!(damaged(&g, 1), vec![50 * 4]);
}

// ── Talonflame ex ──

#[test]
fn excited_dive_needs_a_colorless_mega_in_play() {
    let g = Board::default()
        .active(TEAL, &[])
        .hand(&[TALONFLAME])
        .deck(&[P])
        .build();
    assert!(!can_dive(&g));
    let mut g = Board::default()
        .active(RAYQUAZA, &[])
        .hand(&[TALONFLAME])
        .deck(&[P])
        .build();
    assert!(can_dive(&g));
    act(&mut g, |_, a| matches!(a, Action::UseHandAbility(..)));
    assert_eq!(bench(&g), ["Talonflame ex"]);
    assert!(hand(&g).is_empty());
}

// ── Ethan's Ho-Oh ex ──

#[test]
fn golden_flame_attaches_two_fire_to_a_benched_ethans_pokemon() {
    let mut g = Board::default()
        .active(TEAL, &[])
        .bench(HO_OH, &[])
        .hand(&[R, R, L])
        .deck(&[P])
        .build();
    use_ability(&mut g, "Ethan's Ho-Oh ex");
    choose(&mut g, &["Basic Fire Energy", "Basic Fire Energy"]);
    assert_eq!(energy_on(&g, "Ethan's Ho-Oh ex"), 2);
    assert_eq!(hand(&g), ["Basic Lightning Energy"]);
}

#[test]
fn shining_feathers_heals_50_from_each_of_your_pokemon() {
    let mut g = Board::default()
        .two_player()
        .active(HO_OH, &[R, R, R, R])
        .damage(80)
        .bench(TEAL, &[])
        .damage(30)
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .build();
    attack(&mut g, "Shining Feathers");
    let dmg: Vec<u16> = g.players[0].slots().map(|s| s.damage).collect();
    assert_eq!(dmg, [30, 0]);
}

// ── Iron Thorns ex ──

#[test]
fn initialization_turns_off_rule_box_abilities_not_others() {
    let g = Board::default()
        .active(THORNS, &[])
        .bench(TEAL, &[])
        .bench(DRAKLOAK, &[])
        .hand(&[G])
        .deck(&[P, P])
        .build();
    assert!(!can_use_ability(&g, "Teal Mask Ogerpon ex"));
    assert!(can_use_ability(&g, "Drakloak"));
    let g = Board::default()
        .active(DRAKLOAK, &[])
        .bench(THORNS, &[])
        .bench(TEAL, &[])
        .hand(&[G])
        .deck(&[P, P])
        .build();
    assert!(
        can_use_ability(&g, "Teal Mask Ogerpon ex"),
        "only while Active"
    );
}

#[test]
fn volt_cyclone_moves_an_energy_to_the_bench() {
    let mut g = Board::default()
        .two_player()
        .active(THORNS, &[L, P, P])
        .bench(TEAL, &[])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .build();
    attack(&mut g, "Volt Cyclone");
    choose(&mut g, &["Basic Lightning Energy"]);
    if prompt(&g).is_some() && g.current == 0 {
        choose_slot(&mut g, "Teal Mask Ogerpon ex");
    }
    assert_eq!(energy_on(&g, "Teal Mask Ogerpon ex"), 1);
    assert_eq!(damaged(&g, 1), vec![140]);
}

// ── Legendary Pyroduct ──

#[test]
fn legendary_pyroduct_turns_off_evolution_abilities() {
    let mut g = Board::default()
        .active(TEAL, &[])
        .bench(DRAKLOAK, &[])
        .hand(&[PYRODUCT, G])
        .deck(&[P, P])
        .build();
    assert!(can_use_ability(&g, "Drakloak"));
    play(&mut g, "Legendary Pyroduct");
    assert!(!can_use_ability(&g, "Drakloak"));
    assert!(can_use_ability(&g, "Teal Mask Ogerpon ex"));
}

// ── Blowtorch ──

#[test]
fn blowtorch_discards_a_fire_energy_and_an_opponents_tool() {
    let g = Board::default()
        .two_player()
        .active(TEAL, &[])
        .hand(&[BLOWTORCH])
        .opponent_active(DRAGAPULT, &[])
        .opponent_tool(BALLOON)
        .opponent_deck(5)
        .build();
    assert!(
        !can_play(&g, "Blowtorch"),
        "needs a Basic Fire Energy to discard"
    );
    let mut g = Board::default()
        .two_player()
        .active(TEAL, &[])
        .hand(&[BLOWTORCH, R])
        .opponent_active(DRAGAPULT, &[])
        .opponent_tool(BALLOON)
        .opponent_deck(5)
        .build();
    play(&mut g, "Blowtorch");
    if offered(&g).contains(&"Basic Fire Energy".to_string()) {
        choose(&mut g, &["Basic Fire Energy"]);
    }
    if prompt(&g).is_some() && g.current == 0 && offered(&g).contains(&"Air Balloon".to_string()) {
        choose(&mut g, &["Air Balloon"]);
    }
    assert!(g.players[1].active.as_ref().unwrap().tool.is_none());
    assert_eq!(names(&g, &g.players[1].discard), ["Air Balloon"]);
    assert!(discard(&g).contains(&"Basic Fire Energy".to_string()));
}
