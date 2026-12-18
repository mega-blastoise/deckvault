//! Phase 1 card tests, written from the card text before the definitions
//! (PHASE0.md, "Changes for Phase 1").

use tcg_rules::testing::*;
use tcg_rules::{Action, Coverage, Event, Prompt};

const BUNEARY: &str = "me2-83";
const LOPUNNY: &str = "me2-84";
const DUNSPARCE_JTG: &str = "sv9-120";
const DUNSPARCE_PRE: &str = "sv8pt5-79";
const DUDUNSPARCE_EX: &str = "sv9-121";
const DREEPY: &str = "me2pt5-158";
const DRAKLOAK: &str = "me2pt5-159";
const KANGASKHAN: &str = "me1-104";
const CLEFAIRY_EX: &str = "me2pt5-280";
const MEW_EX: &str = "me55-66";
const MUNKIDORI: &str = "sv6pt5-72";
const STUNFISK: &str = "me2pt5-62";
const SHAYMIN: &str = "sv10-10";
const PSYDUCK: &str = "me2pt5-39";
const GENESECT: &str = "sv6pt5-40";
const PSY: &str = "swsh12pt5-156";
const FIRE: &str = "swsh12pt5-153";
const PRISM: &str = "zsv10pt5-86";
const MIST: &str = "sv5-161";
const AIR_BALLOON: &str = "me2pt5-181";
const HEROS_CAPE: &str = "sv5-152";
const WALLY: &str = "me1-132";
const BATTLE_CAGE: &str = "me2-85";
const BOSS_GHETSIS: &str = "sv2-172";
const RED_CARD: &str = "me4-113";

fn damage_dealt(g: &tcg_rules::Game) -> Option<u16> {
    g.log.iter().find_map(|e| {
        if let Event::Attacked { damage, .. } = e {
            Some(*damage)
        } else {
            None
        }
    })
}

fn coverage(id: &str) -> Coverage {
    let cat = catalog();
    cat.get(cat.idx(id).unwrap()).coverage
}

fn opponent_pending(id: &str) -> bool {
    let cat = catalog();
    cat.get(cat.idx(id).unwrap()).opponent_pending
}

// ── switch attacks ──

#[test]
fn buneary_run_around_switches_and_ends_the_turn() {
    let mut g = Board::default()
        .active(BUNEARY, &[PSY])
        .bench(DREEPY, &[])
        .bench(DREEPY, &[])
        .deck(&[PSY; 3])
        .build();
    act(&mut g, |g, a| {
        matches!(a, Action::Attack(0)) && g.players[0].active.is_some()
    });
    assert_eq!(prompt(&g), Some(Prompt::SwitchTarget));
    g.answer(&[0]).unwrap();
    assert_eq!(active(&g), "Dreepy");
    assert_eq!(damage_dealt(&g), Some(0));
    assert!(
        g.players[0].turns_taken > 2 || g.outcome.is_some(),
        "attacking ends the turn"
    );
}

#[test]
fn dunsparce_trading_places_switches() {
    let mut g = Board::default()
        .active(DUNSPARCE_JTG, &[PSY])
        .bench(BUNEARY, &[])
        .deck(&[PSY; 3])
        .build();
    act(&mut g, |_, a| matches!(a, Action::Attack(0)));
    assert_eq!(active(&g), "Buneary");
}

#[test]
fn dunsparce_dig_does_30() {
    let mut g = Board::default()
        .active(DUNSPARCE_PRE, &[PSY, PSY])
        .deck(&[PSY; 3])
        .build();
    act(&mut g, |_, a| matches!(a, Action::Attack(1)));
    assert_eq!(damage_dealt(&g), Some(30));
    assert_eq!(g.outcome, None);
    // Phase 2 implemented its coin flip (tests/dragapult_list.rs).
    assert!(!opponent_pending(DUNSPARCE_PRE));
}

// ── Tools ──

#[test]
fn air_balloon_lowers_retreat_cost_by_two() {
    let mut g = Board::default()
        .active(KANGASKHAN, &[PSY])
        .bench(DREEPY, &[])
        .hand(&[AIR_BALLOON])
        .deck(&[PSY])
        .build();
    assert!(
        !g.legal_actions(0)
            .iter()
            .any(|a| matches!(a, Action::Retreat(_))),
        "Retreat Cost 3, one Energy"
    );
    act(
        &mut g,
        |g, a| matches!(a, Action::AttachTool(_, s) if g.players[0].active.as_ref().unwrap().id == s),
    );
    let a = g.players[0].active.as_ref().unwrap().clone();
    assert_eq!(g.retreat_cost(&a), 1);
    act(&mut g, |_, a| matches!(a, Action::Retreat(_)));
    assert_eq!(active(&g), "Dreepy");
    assert_eq!(discard(&g), sorted(&["Psychic Energy"]));
}

#[test]
fn air_balloon_makes_a_one_cost_retreat_free() {
    let mut g = Board::default()
        .active(BUNEARY, &[])
        .bench(DREEPY, &[])
        .hand(&[AIR_BALLOON])
        .deck(&[PSY])
        .build();
    act(&mut g, |_, a| matches!(a, Action::AttachTool(..)));
    act(&mut g, |_, a| matches!(a, Action::Retreat(_)));
    assert_eq!(active(&g), "Dreepy");
}

#[test]
fn heros_cape_adds_100_hp() {
    let mut g = Board::default()
        .active(BUNEARY, &[])
        .hand(&[HEROS_CAPE])
        .deck(&[PSY])
        .build();
    act(&mut g, |_, a| matches!(a, Action::AttachTool(..)));
    let a = g.players[0].active.as_ref().unwrap().clone();
    assert_eq!(g.max_hp(&a), 170);
}

// ── Special Energy ──

#[test]
fn prism_energy_provides_any_type_on_a_basic() {
    let g = Board::default()
        .active(DREEPY, &[PRISM])
        .deck(&[PSY])
        .build();
    assert!(
        g.legal_actions(0).contains(&Action::Attack(0)),
        "Petty Grudge costs Psychic"
    );
}

#[test]
fn prism_energy_provides_colorless_on_an_evolution() {
    let g = Board::default()
        .active(DREEPY, &[PRISM, FIRE])
        .evolved(DRAKLOAK)
        .deck(&[PSY])
        .build();
    assert!(
        !g.legal_actions(0)
            .iter()
            .any(|a| matches!(a, Action::Attack(_))),
        "Dragon Headbutt costs Fire and Psychic"
    );
}

#[test]
fn mist_energy_provides_colorless() {
    let g = Board::default()
        .active(BUNEARY, &[MIST])
        .deck(&[PSY])
        .build();
    assert!(g.legal_actions(0).contains(&Action::Attack(0)));
    assert!(!opponent_pending(MIST), "implemented in Phase 2");
}

// ── Supporters, Items, Stadium ──

#[test]
fn wally_heals_a_mega_and_returns_its_energy() {
    let mut g = Board::default()
        .active(BUNEARY, &[PSY, MIST])
        .evolved(LOPUNNY)
        .damage(100)
        .hand(&[WALLY])
        .deck(&[PSY])
        .build();
    play(&mut g, "Wally's Compassion");
    let a = g.players[0].active.as_ref().unwrap();
    assert_eq!(a.damage, 0);
    assert!(a.energy.is_empty());
    assert_eq!(hand(&g), sorted(&["Mist Energy", "Psychic Energy"]));
}

#[test]
fn wally_returns_nothing_if_nothing_was_healed() {
    let mut g = Board::default()
        .active(BUNEARY, &[PSY])
        .evolved(LOPUNNY)
        .hand(&[WALLY])
        .deck(&[PSY])
        .build();
    play(&mut g, "Wally's Compassion");
    assert_eq!(g.players[0].active.as_ref().unwrap().energy.len(), 1);
}

#[test]
fn wally_needs_a_mega_evolution_pokemon_ex() {
    let g = Board::default()
        .active(CLEFAIRY_EX, &[])
        .damage(50)
        .hand(&[WALLY])
        .deck(&[PSY])
        .build();
    assert!(!can_play(&g, "Wally's Compassion"));
}

#[test]
fn battle_cage_stays_in_play_once() {
    let mut g = Board::default()
        .active(BUNEARY, &[])
        .hand(&[BATTLE_CAGE, BATTLE_CAGE])
        .deck(&[PSY])
        .build();
    play(&mut g, "Battle Cage");
    assert_eq!(
        g.stadium.map(|s| g.info(s).name.clone()),
        Some("Battle Cage".into())
    );
    assert!(!can_play(&g, "Battle Cage"));
    // Phase 2 implemented its effect (tests/bench_damage.rs).
    assert!(!opponent_pending(BATTLE_CAGE));
}

#[test]
fn boss_does_nothing_in_goldfish_and_gusts_in_a_two_player_game() {
    let mut g = Board::default()
        .active(BUNEARY, &[])
        .hand(&[BOSS_GHETSIS])
        .deck(&[PSY])
        .build();
    play(&mut g, "Boss's Orders (Ghetsis)");
    assert_eq!(g.outcome, None);
    let g = Board::default()
        .active(BUNEARY, &[])
        .hand(&[BOSS_GHETSIS])
        .deck(&[PSY])
        .two_player()
        .opponent_active(BUNEARY, &[])
        .build();
    assert!(
        !can_play(&g, "Boss's Orders (Ghetsis)"),
        "no Benched Pokémon"
    );
    let mut g = Board::default()
        .active(BUNEARY, &[])
        .hand(&[BOSS_GHETSIS])
        .deck(&[PSY])
        .two_player()
        .opponent_active(BUNEARY, &[])
        .opponent_bench(DUNSPARCE_PRE)
        .build();
    play(&mut g, "Boss's Orders (Ghetsis)");
    assert_eq!(
        g.info(g.players[1].active.as_ref().unwrap().top()).name,
        "Dunsparce"
    );
}

#[test]
fn special_red_card_needs_the_opponent_at_three_prizes_or_fewer() {
    let g = Board::default()
        .active(BUNEARY, &[])
        .hand(&[RED_CARD])
        .deck(&[PSY])
        .opponent_prizes(4)
        .build();
    assert!(!can_play(&g, "Special Red Card"));
    let g = Board::default()
        .active(BUNEARY, &[])
        .hand(&[RED_CARD])
        .deck(&[PSY])
        .opponent_prizes(3)
        .build();
    assert!(can_play(&g, "Special Red Card"));
}

// ── attacks that count ──

#[test]
fn clefairy_full_moon_rondo_counts_both_benches() {
    let mut g = Board::default()
        .active(CLEFAIRY_EX, &[PSY, PSY])
        .bench(DREEPY, &[])
        .bench(BUNEARY, &[])
        .deck(&[PSY])
        .build();
    act(&mut g, |_, a| matches!(a, Action::Attack(0)));
    assert_eq!(damage_dealt(&g), Some(20 + 2 * 20));
    // Fairy Zone: implemented in Phase 2 (tests/lopunny_list.rs).
    assert!(!opponent_pending(CLEFAIRY_EX));
}

#[test]
fn dudunsparce_ex_tenacious_tail_counts_opponent_pokemon_ex() {
    let mut g = Board::default()
        .active(DUNSPARCE_JTG, &[PSY])
        .evolved(DUDUNSPARCE_EX)
        .deck(&[PSY])
        .build();
    act(&mut g, |_, a| matches!(a, Action::Attack(0)));
    assert_eq!(
        damage_dealt(&g),
        Some(0),
        "no opponent Pokémon ex in a goldfish game"
    );
}

#[test]
fn dudunsparce_ex_destructive_drill() {
    let mut g = Board::default()
        .active(DUNSPARCE_JTG, &[PSY, PSY, PSY])
        .evolved(DUDUNSPARCE_EX)
        .deck(&[PSY])
        .build();
    act(&mut g, |_, a| matches!(a, Action::Attack(1)));
    assert_eq!(damage_dealt(&g), Some(150));
}

#[test]
fn clefairy_full_moon_rondo_counts_the_opponents_bench_too() {
    let mut g = Board::default()
        .active(CLEFAIRY_EX, &[PSY, PSY])
        .bench(DREEPY, &[])
        .opponent_bench(BUNEARY)
        .opponent_bench(BUNEARY)
        .deck(&[PSY])
        .build();
    act(&mut g, |_, a| matches!(a, Action::Attack(0)));
    assert_eq!(damage_dealt(&g), Some(20 + 3 * 20));
}

// ── Mew ex ──

#[test]
fn mew_memory_helix_uses_a_benched_pokemons_attack() {
    let mut g = Board::default()
        .active(MEW_EX, &[PSY])
        .bench(BUNEARY, &[])
        .evolved(LOPUNNY)
        .deck(&[PSY])
        .build();
    act(
        &mut g,
        |g, a| matches!(a, Action::CopiedAttack(s, 0) if g.players[0].slot(s).is_some_and(|s| g.info(s.top()).name == "Mega Lopunny ex")),
    );
    assert_eq!(
        damage_dealt(&g),
        Some(60),
        "Mew didn't move to the Active Spot this turn"
    );
}

#[test]
fn mew_gale_thrust_after_moving_up() {
    let mut g = Board::default()
        .active(BUNEARY, &[PSY])
        .bench(MEW_EX, &[PSY])
        .bench(BUNEARY, &[])
        .evolved(LOPUNNY)
        .deck(&[PSY])
        .build();
    act(
        &mut g,
        |g, a| matches!(a, Action::Retreat(s) if g.players[0].slot(s).is_some_and(|s| g.info(s.top()).name == "Mew ex")),
    );
    assert_eq!(active(&g), "Mew ex");
    act(
        &mut g,
        |g, a| matches!(a, Action::CopiedAttack(s, 0) if g.players[0].slot(s).is_some_and(|s| g.info(s.top()).name == "Mega Lopunny ex")),
    );
    assert_eq!(damage_dealt(&g), Some(230));
}

#[test]
fn mew_teleportation_burst_may_switch() {
    let mut g = Board::default()
        .active(MEW_EX, &[PSY])
        .bench(DREEPY, &[])
        .deck(&[PSY; 3])
        .build();
    act(&mut g, |_, a| matches!(a, Action::Attack(0)));
    assert_eq!(prompt(&g), Some(Prompt::SwitchTarget));
    assert_eq!(bounds(&g), (0, 1));
    g.answer(&[]).unwrap();
    assert_eq!(active(&g), "Mew ex");
    assert_eq!(damage_dealt(&g), Some(30));
}

// ── opponent-only Pokémon ──

#[test]
fn opponent_only_pokemon_are_complete_for_goldfish() {
    // All implemented in Phase 2 (tests/bench_damage.rs, lopunny_list.rs).
    for id in [STUNFISK, GENESECT, MUNKIDORI, SHAYMIN] {
        assert_eq!(coverage(id), Coverage::Provisional, "{id}");
        assert!(!opponent_pending(id), "{id}");
    }
}

#[test]
fn munkidori_mind_bend_does_60_in_goldfish() {
    let mut g = Board::default()
        .active(MUNKIDORI, &[PSY, PSY])
        .deck(&[PSY])
        .build();
    act(&mut g, |_, a| matches!(a, Action::Attack(0)));
    assert_eq!(damage_dealt(&g), Some(60));
    assert_eq!(g.outcome, None);
}

#[test]
fn psyduck_damp_is_defined() {
    assert_eq!(coverage(PSYDUCK), Coverage::Provisional);
}

#[test]
fn eri_acts_only_on_the_opponent() {
    const ERI: &str = "sv5-146";
    assert_eq!(coverage(ERI), Coverage::Provisional);
    assert!(!opponent_pending(ERI), "implemented in Phase 2");
    let mut g = Board::default()
        .active(BUNEARY, &[])
        .hand(&[ERI])
        .deck(&[PSY])
        .build();
    play(&mut g, "Eri");
    assert_eq!(g.outcome, None);
    assert!(g.players[0].supporter_played);
}
