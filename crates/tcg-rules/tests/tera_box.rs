//! Phase 2: the Tera Box (Basic Box) list. Area Zero Underdepths, Mega
//! Kangaskhan ex, Pikachu ex, the Ogerpon masks, Raging Bolt ex, Latias ex,
//! Iron Leaves ex, Galvantula, and the Trainers and Energy that support them.
use tcg_rules::testing::*;
use tcg_rules::{Action, Event, Game, Opt, Prompt};

const KANGASKHAN: &str = "me1-182";
const PIKACHU: &str = "sv8-57";
const CORNERSTONE: &str = "sv8pt5-160";
const TEAL: &str = "sv6-211";
const WELLSPRING: &str = "sv6-194";
const RAGING_BOLT: &str = "sv5-208";
const LATIAS: &str = "sv8-76";
const IRON_LEAVES: &str = "sv5-203";
const JOLTIK: &str = "sv7-50";
const GALVANTULA: &str = "sv6pt5-2";
const CHIEN_PAO: &str = "sv8-56";
const MUNKIDORI: &str = "sv6pt5-72";
const DRAGAPULT: &str = "me2pt5-160";
const BUNEARY: &str = "me2-83";
const AREA_ZERO: &str = "sv8pt5-94";
const LIGHT_BALL: &str = "me2pt5-191";
const VOLTAIC: &str = "me5-84";
const ENERGY_SWITCH: &str = "me5-107";
const BIANCA: &str = "sv5-142";
const CODEBREAKING: &str = "sv8pt5-104";
const HASSEL: &str = "sv6-205";
const ULTRA_BALL: &str = "me2pt5-264";
const G: &str = "sve-1";
const W: &str = "sve-3";
const L: &str = "sve-4";
const P: &str = "sve-5";
const F: &str = "sve-6";
const M: &str = "sve-8";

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

fn vs(attacker: &str, energy: &[&str], defender: &str) -> Game {
    Board::default()
        .two_player()
        .active(attacker, energy)
        .opponent_active(defender, &[])
        .opponent_deck(5)
        .build()
}

fn has_action(g: &Game, f: impl Fn(&Action) -> bool) -> bool {
    g.decision()
        .unwrap()
        .options
        .iter()
        .any(|o| matches!(o, Opt::Action(a) if f(a)))
}

fn energy_of(g: &Game, name: &str) -> usize {
    g.players[0]
        .slots()
        .find(|s| g.info(s.top()).name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .energy
        .len()
}

// ── Area Zero Underdepths ──

#[test]
fn area_zero_allows_eight_benched_with_a_tera_pokemon_and_trims_when_it_leaves() {
    let mut b = Board::default().active(TEAL, &[]);
    for _ in 0..5 {
        b = b.bench(JOLTIK, &[]);
    }
    let mut g = b.hand(&[AREA_ZERO, BUNEARY, CHIEN_PAO]).build();
    assert!(
        !has_action(&g, |a| matches!(a, Action::PlayBasic(_))),
        "5 is the limit"
    );
    play(&mut g, "Area Zero Underdepths");
    act(
        &mut g,
        |g, a| matches!(a, Action::PlayBasic(c) if g.info(c).name == "Buneary"),
    );
    assert_eq!(g.players[0].bench.len(), 6);
    // Chien-Pao's Snow Sink discards the Stadium: back to 5.
    act(
        &mut g,
        |g, a| matches!(a, Action::PlayBasic(c) if g.info(c).name == "Chien-Pao"),
    );
    yes(&mut g);
    assert_eq!(prompt(&g), Some(Prompt::DiscardStadium));
    g.answer(&[0]).unwrap();
    assert_eq!(g.players[0].bench.len(), 5);
    assert!(g.stadium.is_none());
    assert!(discard(&g).contains(&"Area Zero Underdepths".to_string()));
}

#[test]
fn area_zero_needs_a_tera_pokemon_of_your_own() {
    let mut b = Board::default().active(KANGASKHAN, &[]);
    for _ in 0..5 {
        b = b.bench(JOLTIK, &[]);
    }
    let mut g = b.hand(&[AREA_ZERO, BUNEARY]).build();
    play(&mut g, "Area Zero Underdepths");
    assert!(!has_action(&g, |a| matches!(a, Action::PlayBasic(_))));
}

// ── Mega Kangaskhan ex ──

#[test]
fn run_errand_draws_two_only_from_the_active_spot() {
    let mut g = Board::default()
        .active(KANGASKHAN, &[])
        .bench(KANGASKHAN, &[])
        .deck(&[G, G, G, G])
        .build();
    let n = g
        .decision()
        .unwrap()
        .options
        .iter()
        .filter(|o| matches!(o, Opt::Action(Action::UseAbility(..))))
        .count();
    assert_eq!(n, 1, "only the Active Kangaskhan");
    use_ability(&mut g, "Mega Kangaskhan ex");
    assert_eq!(g.players[0].hand.len(), 2);
    assert!(
        !can_use_ability(&g, "Mega Kangaskhan ex"),
        "1 Run Errand per turn"
    );
}

#[test]
fn rapid_fire_combo_adds_50_per_heads_until_tails() {
    for seed in 0..12 {
        let mut g = vs(KANGASKHAN, &[G, G, G], DRAGAPULT);
        g.reseed(seed);
        attack(&mut g, "Rapid-Fire Combo");
        let heads = g
            .log
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    Event::CoinFlip {
                        player: 0,
                        heads: true
                    }
                )
            })
            .count() as u16;
        assert_eq!(damaged(&g, 1), [200 + 50 * heads], "seed {seed}");
    }
}

// ── Latias ex: Skyliner ──

#[test]
fn skyliner_frees_basic_pokemon_but_not_evolved_ones() {
    let g = Board::default()
        .active(TEAL, &[])
        .bench(LATIAS, &[])
        .build();
    assert!(has_action(&g, |a| matches!(a, Action::Retreat(_))));
    let g = Board::default()
        .active(JOLTIK, &[])
        .evolved(GALVANTULA)
        .bench(LATIAS, &[])
        .build();
    assert!(!has_action(&g, |a| matches!(a, Action::Retreat(_))));
}

#[test]
fn eon_blade_cannot_be_used_on_the_next_turn() {
    let mut g = Board::default()
        .two_player()
        .active(LATIAS, &[P, P, G])
        .deck(&[G, G])
        .opponent_active(KANGASKHAN, &[])
        .opponent_deck(5)
        .build();
    attack(&mut g, "Eon Blade");
    act(&mut g, |_, a| matches!(a, Action::EndTurn));
    assert_eq!(g.current, 0);
    assert!(!has_action(&g, |a| matches!(a, Action::Attack(_))));
}

// ── Damage bonuses ──

#[test]
fn light_ball_adds_50_only_against_pokemon_ex() {
    for (defender, want) in [(DRAGAPULT, 350), (MUNKIDORI, 300)] {
        let mut g = Board::default()
            .two_player()
            .active(PIKACHU, &[G, L, M])
            .hand(&[LIGHT_BALL])
            .opponent_active(defender, &[])
            .opponent_deck(5)
            .build();
        act(&mut g, |_, a| matches!(a, Action::AttachTool(..)));
        attack(&mut g, "Topaz Bolt");
        assert_eq!(damaged(&g, 1), [want], "{defender}");
        assert!(discard(&g).iter().filter(|n| n.contains("Energy")).count() == 3);
    }
}

#[test]
fn voltaic_energy_adds_20_for_lightning_pokemon() {
    let mut g = vs(PIKACHU, &[G, VOLTAIC, M], DRAGAPULT);
    attack(&mut g, "Topaz Bolt");
    assert_eq!(damaged(&g, 1), [320]);
}

#[test]
fn compound_eyes_adds_50_against_an_active_with_an_ability() {
    for (defender, want) in [(MUNKIDORI, 180), (DRAGAPULT, 130)] {
        let mut g = Board::default()
            .two_player()
            .active(JOLTIK, &[G, L])
            .evolved(GALVANTULA)
            .opponent_active(defender, &[])
            .opponent_deck(5)
            .build();
        attack(&mut g, "Shocking Web");
        assert_eq!(damaged(&g, 1), [want], "{defender}");
    }
}

#[test]
fn myriad_leaf_shower_counts_energy_on_both_actives() {
    let mut g = Board::default()
        .two_player()
        .active(TEAL, &[G, G, G])
        .opponent_active(DRAGAPULT, &[P, P])
        .opponent_deck(5)
        .build();
    attack(&mut g, "Myriad Leaf Shower");
    assert_eq!(damaged(&g, 1), [30 + 30 * 5]);
}

// ── Cornerstone Mask Ogerpon ex ──

#[test]
fn cornerstone_stance_blocks_attackers_with_an_ability() {
    let mut g = vs(MUNKIDORI, &[P, G], CORNERSTONE);
    attack(&mut g, "Mind Bend");
    assert!(damaged(&g, 1).is_empty(), "Munkidori has Adrena-Brain");
    let mut g = vs(KANGASKHAN, &[G, G, G], CORNERSTONE);
    attack(&mut g, "Rapid-Fire Combo");
    assert!(damaged(&g, 1).is_empty(), "Kangaskhan has Run Errand");
    let mut g = vs(DRAGAPULT, &[G, G], CORNERSTONE);
    attack(&mut g, "Jet Headbutt");
    assert_eq!(damaged(&g, 1), [70], "Dragapult ex has no Ability");
}

#[test]
fn demolish_ignores_weakness() {
    // Mega Kangaskhan ex is weak to Fighting.
    let mut g = vs(CORNERSTONE, &[F, G, G], KANGASKHAN);
    attack(&mut g, "Demolish");
    assert_eq!(damaged(&g, 1), [140]);
}

// ── Pikachu ex: Resolute Heart ──

#[test]
fn resolute_heart_survives_at_10_from_full_hp_only() {
    let mut g = vs(DRAGAPULT, &[], PIKACHU);
    g.players[0].active.as_mut().unwrap().energy.clear();
    let mut g2 = Board::default()
        .two_player()
        .active(PIKACHU, &[G, L, M])
        .opponent_active(PIKACHU, &[])
        .opponent_deck(5)
        .build();
    attack(&mut g2, "Topaz Bolt");
    assert_eq!(damaged(&g2, 1), [190]);
    assert!(g2.players[1].active.is_some());
    let mut g3 = Board::default()
        .two_player()
        .active(PIKACHU, &[G, L, M])
        .opponent_active(PIKACHU, &[])
        .opponent_damage(10)
        .opponent_deck(5)
        .build();
    attack(&mut g3, "Topaz Bolt");
    assert!(g3
        .log
        .iter()
        .any(|e| matches!(e, Event::KnockedOut { player: 1, .. })));
    let _ = &mut g;
}

// ── Raging Bolt ex ──

#[test]
fn bellowing_thunder_does_70_per_basic_energy_discarded() {
    let mut g = Board::default()
        .two_player()
        .active(RAGING_BOLT, &[L, F])
        .bench(TEAL, &[G, G])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .build();
    attack(&mut g, "Bellowing Thunder");
    assert_eq!(prompt(&g), Some(Prompt::DiscardForDamage));
    assert_eq!(bounds(&g), (0, 4));
    choose(
        &mut g,
        &[
            "Basic Grass Energy",
            "Basic Grass Energy",
            "Basic Lightning Energy",
        ],
    );
    assert_eq!(damaged(&g, 1), [210]);
    assert_eq!(
        (
            energy_of(&g, "Raging Bolt ex"),
            energy_of(&g, "Teal Mask Ogerpon ex")
        ),
        (1, 0)
    );
}

#[test]
fn burst_roar_discards_the_hand_and_draws_six() {
    let mut g = Board::default()
        .two_player()
        .active(RAGING_BOLT, &[G])
        .hand(&[BIANCA, HASSEL])
        .deck(&[G, G, G, G, G, G, G])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .build();
    attack(&mut g, "Burst Roar");
    assert!(discard(&g).contains(&"Hassel".to_string()));
    assert_eq!(g.players[0].hand.len(), 6);
}

// ── Energy movement ──

#[test]
fn energy_switch_moves_one_basic_energy() {
    let g = Board::default()
        .active(TEAL, &[])
        .bench(RAGING_BOLT, &[])
        .hand(&[ENERGY_SWITCH])
        .build();
    assert!(!can_play(&g, "Energy Switch"), "no Energy to move");
    let mut g = Board::default()
        .active(TEAL, &[])
        .bench(RAGING_BOLT, &[G])
        .hand(&[ENERGY_SWITCH])
        .build();
    play(&mut g, "Energy Switch");
    choose_slot(&mut g, "Raging Bolt ex");
    choose(&mut g, &["Basic Grass Energy"]);
    choose_slot(&mut g, "Teal Mask Ogerpon ex");
    assert_eq!(
        (
            energy_of(&g, "Teal Mask Ogerpon ex"),
            energy_of(&g, "Raging Bolt ex")
        ),
        (1, 0)
    );
}

#[test]
fn rapid_vernier_switches_in_and_moves_energy_then_prism_edge_locks() {
    let mut g = Board::default()
        .two_player()
        .active(TEAL, &[G, G])
        .bench(RAGING_BOLT, &[L])
        .hand(&[IRON_LEAVES])
        .deck(&[G, G])
        .opponent_active(KANGASKHAN, &[])
        .opponent_deck(5)
        .build();
    act(
        &mut g,
        |g, a| matches!(a, Action::PlayBasic(c) if g.info(c).name == "Iron Leaves ex"),
    );
    yes(&mut g);
    assert_eq!(prompt(&g), Some(Prompt::MoveEnergyCards));
    let n = g.decision().unwrap().options.len();
    g.answer(&(0..n).collect::<Vec<_>>()).unwrap();
    assert_eq!(active(&g), "Iron Leaves ex");
    assert_eq!(energy_of(&g, "Iron Leaves ex"), 3);
    attack(&mut g, "Prism Edge");
    assert_eq!(damaged(&g, 1), [180]);
    act(&mut g, |_, a| matches!(a, Action::EndTurn));
    assert!(!has_action(&g, |a| matches!(a, Action::Attack(_))));
}

#[test]
fn torrential_pump_may_shuffle_3_energy_for_120_on_the_bench() {
    let mut g = Board::default()
        .two_player()
        .active(WELLSPRING, &[W, G, G])
        .opponent_active(DRAGAPULT, &[])
        .opponent_bench(BUNEARY)
        .opponent_deck(5)
        .build();
    let deck = g.players[0].deck.len();
    attack(&mut g, "Torrential Pump");
    assert_eq!(prompt(&g), Some(Prompt::ShuffleEnergy));
    g.answer(&[0]).unwrap();
    assert_eq!(damaged(&g, 1), [100, 120]);
    assert_eq!(
        (
            energy_of(&g, "Wellspring Mask Ogerpon ex"),
            g.players[0].deck.len()
        ),
        (0, deck + 3)
    );
}

#[test]
fn joltik_attaches_grass_and_lightning_from_the_deck() {
    let mut g = Board::default()
        .two_player()
        .active(JOLTIK, &[G])
        .bench(PIKACHU, &[])
        .deck(&[G, G, L, L, P])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .build();
    attack(&mut g, "Jolting Charge");
    while let Some(d) = g.decision().cloned() {
        if d.actor != 0 || d.prompt == Prompt::Main {
            break;
        }
        let i = d
            .options
            .iter()
            .position(|o| matches!(o, Opt::Slot(s) if g.players[0].slot(*s).is_some_and(|s| g.info(s.top()).name == "Pikachu ex")))
            .unwrap_or(0);
        let k = d.max.max(d.min).min(1).max(d.min);
        let picks: Vec<usize> = if matches!(d.options[0], Opt::Slot(_)) {
            vec![i]
        } else {
            (0..k.max(1)).collect()
        };
        g.answer(&picks).unwrap();
    }
    assert_eq!(energy_of(&g, "Pikachu ex"), 4);
}

// ── Trainers ──

#[test]
fn biancas_devotion_heals_a_pokemon_with_30_hp_or_less_left() {
    let g = Board::default()
        .active(TEAL, &[])
        .damage(170)
        .hand(&[BIANCA])
        .build();
    assert!(!can_play(&g, "Bianca's Devotion"), "40 HP left");
    let mut g = Board::default()
        .active(TEAL, &[])
        .damage(180)
        .hand(&[BIANCA])
        .build();
    play(&mut g, "Bianca's Devotion");
    assert_eq!(g.players[0].active.as_ref().unwrap().damage, 0);
}

#[test]
fn codebreaking_puts_two_cards_on_top_in_the_chosen_order() {
    let mut g = Board::default()
        .active(TEAL, &[])
        .hand(&[CODEBREAKING])
        .deck(&[G, G, G, HASSEL, ULTRA_BALL, G])
        .build();
    play(&mut g, "Ciphermaniac's Codebreaking");
    choose(&mut g, &["Ultra Ball", "Hassel"]);
    let d = &g.players[0].deck;
    let top: Vec<String> = d[d.len() - 2..]
        .iter()
        .rev()
        .map(|&c| g.info(c).name.clone())
        .collect();
    assert_eq!(top, ["Ultra Ball", "Hassel"]);
}

#[test]
fn hassel_needs_a_knock_out_last_turn() {
    let mut g = Board::default()
        .active(TEAL, &[])
        .hand(&[HASSEL])
        .deck(&[G, G, G, G, G, G, G, G, G])
        .build();
    assert!(!can_play(&g, "Hassel"));
    knocked_out_last_turn(&mut g, 0);
    assert!(can_play(&g, "Hassel"));
    play(&mut g, "Hassel");
    // Engine convention: a Trainer's "up to" from known cards takes at least 1.
    assert_eq!(bounds(&g), (1, 3));
}
