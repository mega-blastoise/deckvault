//! One or more tests per card definition, written from the card text
//! (DESIGN.md §4.4). Each builds a board and plays through the public API.

use tcg_rules::testing::*;
use tcg_rules::{Action, Event, Outcome, Prompt};

// Pokémon
const BUNEARY: &str = "me2-83";
const LOPUNNY: &str = "me2-84";
const DREEPY: &str = "me2pt5-158";
const DRAKLOAK: &str = "me2pt5-159";
const DRAGAPULT: &str = "me2pt5-160";
const ABRA: &str = "me1-54";
const KADABRA: &str = "me1-55";
const DUNSPARCE: &str = "sv5-128";
const DUDUNSPARCE: &str = "sv5-129";
const FAN_ROTOM: &str = "me2pt5-250";
const MEOWTH_EX: &str = "me3-62";
const KANGASKHAN: &str = "me1-104";
const FEZANDIPITI: &str = "me2pt5-142";
const BUDEW: &str = "me2pt5-16";
const MUNKIDORI: &str = "me2pt5-99";
const CLEFAIRY_EX: &str = "me2pt5-76";
const BELDUM: &str = "sv5-113";
const METANG: &str = "sv5-114";
const METAGROSS: &str = "me4-61";
const OGERPON: &str = "sv6-25";
const GENESECT_EX: &str = "zsv10pt5-67";
const APPLIN_G: &str = "sv6-17";
const CELEBI_80HP: &str = "me1-12";
// Energy
const GRASS: &str = "swsh12pt5-152";
const FIRE: &str = "swsh12pt5-153";
const PSY: &str = "swsh12pt5-156";
const TELEPATHIC: &str = "me3-88";
const ENRICHING: &str = "sv8-191";
// Trainers
const ULTRA_BALL: &str = "me1-131";
const ULTRA_BALL_ME2PT5: &str = "me2pt5-264";
const POFFIN: &str = "me2pt5-184";
const POKE_PAD: &str = "me3-81";
const POKEGEAR: &str = "sv1-186";
const NIGHT_STRETCHER: &str = "me2pt5-196";
const HILDA: &str = "rsv10pt5-84";
const LILLIE: &str = "me1-119";
const SWITCH: &str = "me1-130";
const RARE_CANDY: &str = "me1-125";
const DAWN: &str = "me2-87";
const BROCK: &str = "sv9-146";
const PETREL: &str = "me2pt5-207";
const CYRANO: &str = "sv8-170";
const CRISPIN: &str = "sv7-133";
const EXPLORER: &str = "sv5-147";
const NAVEEN: &str = "me3-79";
const JUDGE: &str = "me3-76";
const TROLLEY: &str = "sv8-185";
const LANA: &str = "sv6-155";
const BUG_SET: &str = "sv6-143";
const BOSS: &str = "me1-114";

fn board() -> Board {
    Board::default().active(BUNEARY, &[])
}

#[test]
fn ultra_ball_discards_two_then_finds_a_pokemon() {
    let mut g = board()
        .hand(&[ULTRA_BALL, PSY, FIRE, BOSS])
        .deck(&[GRASS, DRAGAPULT, PSY])
        .build();
    play(&mut g, "Ultra Ball");
    assert_eq!(prompt(&g), Some(Prompt::Discard));
    assert_eq!(bounds(&g), (2, 2));
    choose(&mut g, &["Psychic Energy", "Fire Energy"]);
    assert_eq!(offered(&g), sorted(&["Dragapult ex"]));
    choose(&mut g, &["Dragapult ex"]);
    assert_eq!(hand(&g), sorted(&["Boss's Orders", "Dragapult ex"]));
    assert_eq!(
        discard(&g),
        sorted(&["Fire Energy", "Psychic Energy", "Ultra Ball"])
    );
}

#[test]
fn ultra_ball_needs_two_other_cards() {
    let g = board().hand(&[ULTRA_BALL, PSY]).deck(&[DRAGAPULT]).build();
    assert!(!can_play(&g, "Ultra Ball"));
}

#[test]
fn ultra_ball_reprint_shares_the_definition() {
    let g = board()
        .hand(&[ULTRA_BALL_ME2PT5, PSY, FIRE])
        .deck(&[DRAGAPULT])
        .build();
    assert!(can_play(&g, "Ultra Ball"));
}

#[test]
fn poffin_benches_up_to_two_basics_with_70_hp_or_less() {
    let mut g = board()
        .hand(&[POFFIN])
        .deck(&[DREEPY, BUNEARY, MUNKIDORI, FAN_ROTOM, DRAKLOAK, CELEBI_80HP])
        .build();
    play(&mut g, "Buddy-Buddy Poffin");
    assert_eq!(offered(&g), sorted(&["Buneary", "Dreepy", "Fan Rotom"]));
    assert_eq!(bounds(&g), (0, 2));
    choose(&mut g, &["Dreepy", "Fan Rotom"]);
    assert_eq!(bench(&g), sorted(&["Dreepy", "Fan Rotom"]));
}

#[test]
fn poffin_respects_bench_space() {
    let mut g = board()
        .bench(DREEPY, &[])
        .bench(DREEPY, &[])
        .bench(DREEPY, &[])
        .bench(DREEPY, &[])
        .hand(&[POFFIN])
        .deck(&[BUNEARY, BUNEARY])
        .build();
    play(&mut g, "Buddy-Buddy Poffin");
    assert_eq!(bounds(&g), (0, 1));
}

#[test]
fn poke_pad_finds_a_pokemon_without_a_rule_box() {
    let mut g = board()
        .hand(&[POKE_PAD])
        .deck(&[DRAGAPULT, DRAKLOAK, MEOWTH_EX])
        .build();
    play(&mut g, "Poké Pad");
    assert_eq!(offered(&g), sorted(&["Drakloak"]));
    choose(&mut g, &["Drakloak"]);
    assert_eq!(hand(&g), sorted(&["Drakloak"]));
}

#[test]
fn pokegear_looks_at_seven_and_may_take_a_supporter() {
    let mut g = board()
        .hand(&[POKEGEAR])
        .deck(&[PSY, PSY, HILDA, PSY, PSY, PSY, PSY, LILLIE])
        .build();
    play(&mut g, "Pokégear 3.0");
    assert_eq!(offered(&g), sorted(&["Hilda"]));
    assert_eq!(bounds(&g), (0, 1));
    choose(&mut g, &["Hilda"]);
    assert_eq!(hand(&g), sorted(&["Hilda"]));
    assert_eq!(deck_len(&g), 7);
}

#[test]
fn night_stretcher_returns_a_pokemon_or_basic_energy() {
    let mut g = board()
        .hand(&[NIGHT_STRETCHER])
        .discard(&[DREEPY, PSY, ULTRA_BALL])
        .build();
    play(&mut g, "Night Stretcher");
    assert_eq!(offered(&g), sorted(&["Dreepy", "Psychic Energy"]));
    assert_eq!(bounds(&g), (1, 1));
    choose(&mut g, &["Dreepy"]);
    assert_eq!(hand(&g), sorted(&["Dreepy"]));
}

#[test]
fn night_stretcher_needs_a_target() {
    let g = board()
        .hand(&[NIGHT_STRETCHER])
        .discard(&[ULTRA_BALL])
        .build();
    assert!(!can_play(&g, "Night Stretcher"));
}

#[test]
fn hilda_finds_an_evolution_and_an_energy() {
    let mut g = board()
        .hand(&[HILDA])
        .deck(&[DRAKLOAK, DREEPY, PSY, TELEPATHIC])
        .build();
    play(&mut g, "Hilda");
    assert_eq!(offered(&g), sorted(&["Drakloak"]));
    choose(&mut g, &["Drakloak"]);
    assert_eq!(
        offered(&g),
        sorted(&["Psychic Energy", "Telepathic Psychic Energy"])
    );
    choose(&mut g, &["Psychic Energy"]);
    assert_eq!(hand(&g), sorted(&["Drakloak", "Psychic Energy"]));
}

#[test]
fn lillie_draws_eight_with_six_prizes() {
    let mut g = board()
        .hand(&[LILLIE, PSY, PSY])
        .deck(&[FIRE; 10])
        .prizes(6)
        .build();
    play(&mut g, "Lillie's Determination");
    assert_eq!(g.players[0].hand.len(), 8);
    assert_eq!(deck_len(&g), 12 - 8);
}

#[test]
fn lillie_draws_six_otherwise() {
    let mut g = board()
        .hand(&[LILLIE, PSY, PSY])
        .deck(&[FIRE; 10])
        .prizes(5)
        .build();
    play(&mut g, "Lillie's Determination");
    assert_eq!(g.players[0].hand.len(), 6);
}

#[test]
fn switch_swaps_with_a_benched_pokemon() {
    let mut g = board()
        .bench(DREEPY, &[])
        .bench(BUNEARY, &[])
        .evolved(LOPUNNY)
        .hand(&[SWITCH])
        .build();
    play(&mut g, "Switch");
    assert_eq!(prompt(&g), Some(Prompt::SwitchTarget));
    choose_slot(&mut g, "Mega Lopunny ex");
    assert_eq!(active(&g), "Mega Lopunny ex");
    assert!(g
        .log
        .iter()
        .any(|e| matches!(e, Event::BecameActive { .. })));
}

#[test]
fn switch_needs_a_benched_pokemon() {
    let g = board().hand(&[SWITCH]).build();
    assert!(!can_play(&g, "Switch"));
}

#[test]
fn rare_candy_evolves_a_basic_into_stage_2() {
    let mut g = board()
        .bench(DREEPY, &[])
        .hand(&[RARE_CANDY, DRAGAPULT])
        .turn(2)
        .build();
    play(&mut g, "Rare Candy");
    assert_eq!(prompt(&g), Some(Prompt::EvolveTarget));
    g.answer(&[0]).unwrap();
    assert_eq!(bench(&g), sorted(&["Dragapult ex"]));
}

#[test]
fn rare_candy_not_on_your_first_turn() {
    let g = board()
        .bench(DREEPY, &[])
        .hand(&[RARE_CANDY, DRAGAPULT])
        .turn(1)
        .build();
    assert!(!can_play(&g, "Rare Candy"));
}

#[test]
fn rare_candy_not_on_a_basic_played_this_turn() {
    let mut g = board()
        .hand(&[RARE_CANDY, DRAGAPULT, DREEPY])
        .turn(2)
        .build();
    assert!(!can_play(&g, "Rare Candy"));
    act(
        &mut g,
        |g, a| matches!(a, Action::PlayBasic(c) if g.info(c).name == "Dreepy"),
    );
    assert!(!can_play(&g, "Rare Candy"));
}

#[test]
fn dawn_finds_one_of_each_stage() {
    let mut g = board()
        .hand(&[DAWN])
        .deck(&[DREEPY, DRAKLOAK, DRAGAPULT, ABRA])
        .build();
    play(&mut g, "Dawn");
    assert_eq!(offered(&g), sorted(&["Abra", "Dreepy"]));
    choose(&mut g, &["Dreepy"]);
    assert_eq!(offered(&g), sorted(&["Drakloak"]));
    choose(&mut g, &["Drakloak"]);
    assert_eq!(offered(&g), sorted(&["Dragapult ex"]));
    choose(&mut g, &["Dragapult ex"]);
    assert_eq!(hand(&g), sorted(&["Dragapult ex", "Drakloak", "Dreepy"]));
}

#[test]
fn brocks_scouting_two_basics_or_one_evolution() {
    let mut g = board()
        .hand(&[BROCK])
        .deck(&[DREEPY, ABRA, DRAKLOAK])
        .build();
    play(&mut g, "Brock's Scouting");
    assert_eq!(prompt(&g), Some(Prompt::Mode));
    g.answer(&[1]).unwrap();
    assert_eq!(offered(&g), sorted(&["Drakloak"]));
    assert_eq!(bounds(&g), (0, 1));
}

#[test]
fn petrel_finds_a_trainer() {
    let mut g = board()
        .hand(&[PETREL])
        .deck(&[DREEPY, ULTRA_BALL, PSY])
        .build();
    play(&mut g, "Team Rocket's Petrel");
    assert_eq!(offered(&g), sorted(&["Ultra Ball"]));
}

#[test]
fn cyrano_finds_up_to_three_pokemon_ex() {
    let mut g = board()
        .hand(&[CYRANO])
        .deck(&[MEOWTH_EX, FEZANDIPITI, DREEPY, DRAGAPULT])
        .build();
    play(&mut g, "Cyrano");
    assert_eq!(
        offered(&g),
        sorted(&["Dragapult ex", "Fezandipiti ex", "Meowth ex"])
    );
    assert_eq!(bounds(&g), (0, 3));
}

#[test]
fn crispin_one_to_hand_one_attached_different_types() {
    let mut g = board()
        .bench(DREEPY, &[])
        .hand(&[CRISPIN])
        .deck(&[GRASS, GRASS, FIRE, PSY])
        .build();
    play(&mut g, "Crispin");
    let d = g.decision().unwrap().clone();
    let grass: Vec<usize> = (0..d.options.len())
        .filter(|&i| matches!(d.options[i], tcg_rules::Opt::Card(c) if g.info(c).name == "Grass Energy"))
        .collect();
    assert!(
        g.answer(&grass).is_err(),
        "two Grass Energy are the same type"
    );
    choose(&mut g, &["Grass Energy", "Fire Energy"]);
    assert_eq!(prompt(&g), Some(Prompt::MoveSelection));
    choose(&mut g, &["Fire Energy"]);
    assert_eq!(prompt(&g), Some(Prompt::AttachTarget));
    choose_slot(&mut g, "Dreepy");
    assert_eq!(hand(&g), sorted(&["Fire Energy"]));
    let dreepy = g.players[0]
        .bench
        .iter()
        .find(|s| g.info(s.top()).name == "Dreepy")
        .unwrap();
    assert_eq!(names(&g, &dreepy.energy), sorted(&["Grass Energy"]));
}

#[test]
fn explorers_guidance_takes_two_of_six_and_discards_the_rest() {
    let mut g = board()
        .hand(&[EXPLORER])
        .deck(&[PSY, FIRE, GRASS, DREEPY, ABRA, BUNEARY, PSY, PSY])
        .build();
    play(&mut g, "Explorer's Guidance");
    assert_eq!(bounds(&g), (2, 2));
    choose(&mut g, &["Dreepy", "Abra"]);
    assert_eq!(hand(&g), sorted(&["Abra", "Dreepy"]));
    assert_eq!(discard(&g).len(), 5, "4 looked-at cards and the Supporter");
    assert_eq!(deck_len(&g), 2);
}

#[test]
fn naveen_discards_any_number_then_draws_to_five() {
    let mut g = board()
        .hand(&[NAVEEN, PSY, PSY, PSY, FIRE, FIRE, FIRE])
        .deck(&[GRASS; 6])
        .build();
    play(&mut g, "Naveen");
    assert_eq!(bounds(&g), (0, 6));
    choose(&mut g, &["Fire Energy", "Fire Energy", "Fire Energy"]);
    assert_eq!(g.players[0].hand.len(), 5);
}

#[test]
fn naveen_with_a_small_hand() {
    let mut g = board().hand(&[NAVEEN, PSY]).deck(&[GRASS; 6]).build();
    play(&mut g, "Naveen");
    g.answer(&[]).unwrap();
    assert_eq!(g.players[0].hand.len(), 5);
}

#[test]
fn judge_shuffles_and_draws_four() {
    let mut g = board()
        .hand(&[JUDGE, PSY, PSY, PSY, PSY, PSY, PSY])
        .deck(&[FIRE; 5])
        .build();
    play(&mut g, "Judge");
    assert_eq!(g.players[0].hand.len(), 4);
    assert_eq!(deck_len(&g), 11 - 4);
}

#[test]
fn precious_trolley_benches_any_number_of_basics() {
    let mut g = board()
        .bench(DREEPY, &[])
        .hand(&[TROLLEY])
        .deck(&[DREEPY, BUNEARY, MUNKIDORI, DRAKLOAK])
        .build();
    play(&mut g, "Precious Trolley");
    assert_eq!(offered(&g), sorted(&["Buneary", "Dreepy", "Munkidori"]));
    assert_eq!(bounds(&g), (0, 3));
    choose(&mut g, &["Buneary", "Dreepy", "Munkidori"]);
    assert_eq!(g.players[0].bench.len(), 4);
}

#[test]
fn lanas_aid_returns_non_rule_box_pokemon_and_basic_energy() {
    let mut g = board()
        .hand(&[LANA])
        .discard(&[DREEPY, MEOWTH_EX, PSY, ULTRA_BALL, TELEPATHIC])
        .build();
    play(&mut g, "Lana's Aid");
    assert_eq!(offered(&g), sorted(&["Dreepy", "Psychic Energy"]));
    assert_eq!(bounds(&g), (1, 2));
}

#[test]
fn bug_catching_set_grass_pokemon_and_basic_grass_energy() {
    let mut g = board()
        .hand(&[BUG_SET])
        .deck(&[BUDEW, GRASS, APPLIN_G, OGERPON, DREEPY, FIRE, PSY, GRASS])
        .build();
    play(&mut g, "Bug Catching Set");
    assert_eq!(
        offered(&g),
        sorted(&["Applin", "Budew", "Grass Energy", "Teal Mask Ogerpon ex"])
    );
    assert_eq!(bounds(&g), (0, 2));
}

#[test]
fn fan_rotom_fan_call_on_your_first_turn_only() {
    let mut g = Board::default()
        .active(FAN_ROTOM, &[])
        .deck(&[BUNEARY, MEOWTH_EX, DUNSPARCE, KANGASKHAN, DREEPY])
        .turn(1)
        .build();
    use_ability(&mut g, "Fan Rotom");
    assert_eq!(offered(&g), sorted(&["Buneary", "Dunsparce"]));
    assert_eq!(bounds(&g), (0, 2));
    let g2 = Board::default()
        .active(FAN_ROTOM, &[])
        .deck(&[BUNEARY])
        .turn(2)
        .build();
    assert!(!can_use_ability(&g2, "Fan Rotom"));
}

#[test]
fn fan_rotom_assault_landing_does_nothing_without_a_stadium() {
    let mut g = Board::default()
        .active(FAN_ROTOM, &[PSY])
        .deck(&[PSY; 3])
        .turn(2)
        .build();
    act(&mut g, |_, a| matches!(a, Action::Attack(0)));
    assert!(g
        .log
        .iter()
        .any(|e| matches!(e, Event::Attacked { damage: 0, .. })));
}

#[test]
fn dudunsparce_draws_three_and_shuffles_itself_in() {
    let mut g = board()
        .bench(DUNSPARCE, &[PSY])
        .evolved(DUDUNSPARCE)
        .deck(&[FIRE; 5])
        .build();
    use_ability(&mut g, "Dudunsparce");
    assert_eq!(g.players[0].hand.len(), 3);
    assert!(g.players[0].bench.is_empty());
    assert_eq!(deck_len(&g), 5 - 3 + 3);
}

#[test]
fn dudunsparce_stays_if_it_drew_nothing() {
    let mut g = board().bench(DUNSPARCE, &[]).evolved(DUDUNSPARCE).build();
    use_ability(&mut g, "Dudunsparce");
    assert_eq!(bench(&g), sorted(&["Dudunsparce"]));
}

#[test]
fn drakloak_recon_directive_one_to_hand_one_to_bottom() {
    let mut g = board()
        .bench(DREEPY, &[])
        .evolved(DRAKLOAK)
        .deck(&[PSY, FIRE, GRASS])
        .build();
    use_ability(&mut g, "Drakloak");
    assert_eq!(offered(&g), sorted(&["Fire Energy", "Psychic Energy"]));
    assert_eq!(bounds(&g), (1, 1));
    choose(&mut g, &["Fire Energy"]);
    assert_eq!(hand(&g), sorted(&["Fire Energy"]));
    let bottom = g.players[0].deck[0];
    assert_eq!(g.info(bottom).name, "Psychic Energy");
}

#[test]
fn meowth_ex_finds_a_supporter_when_benched() {
    let mut g = board()
        .hand(&[MEOWTH_EX, MEOWTH_EX])
        .deck(&[HILDA, ULTRA_BALL])
        .build();
    act(
        &mut g,
        |g, a| matches!(a, Action::PlayBasic(c) if g.info(c).name == "Meowth ex"),
    );
    yes(&mut g);
    assert_eq!(offered(&g), sorted(&["Hilda"]));
    choose(&mut g, &["Hilda"]);
    assert!(hand(&g).contains(&"Hilda".to_string()));
    act(
        &mut g,
        |g, a| matches!(a, Action::PlayBasic(c) if g.info(c).name == "Meowth ex"),
    );
    assert_eq!(
        prompt(&g),
        Some(Prompt::Main),
        "only 1 Last-Ditch Ability each turn"
    );
}

#[test]
fn kadabra_draws_two_when_evolved_from_hand() {
    let mut g = board()
        .bench(ABRA, &[])
        .hand(&[KADABRA])
        .deck(&[PSY; 4])
        .build();
    act(
        &mut g,
        |g, a| matches!(a, Action::Evolve(c, _) if g.info(c).name == "Kadabra"),
    );
    yes(&mut g);
    assert_eq!(g.players[0].hand.len(), 2);
}

#[test]
fn genesect_ex_finds_evolution_metal_pokemon() {
    let mut g = board()
        .bench(GENESECT_EX, &[])
        .deck(&[METANG, METAGROSS, BELDUM, DRAKLOAK])
        .build();
    use_ability(&mut g, "Genesect ex");
    assert_eq!(offered(&g), sorted(&["Metagross", "Metang"]));
    assert_eq!(bounds(&g), (0, 2));
}

#[test]
fn ogerpon_teal_dance_attaches_grass_and_draws() {
    let mut g = Board::default()
        .active(OGERPON, &[])
        .hand(&[GRASS, FIRE])
        .deck(&[PSY, PSY])
        .build();
    use_ability(&mut g, "Teal Mask Ogerpon ex");
    let a = g.players[0].active.as_ref().unwrap();
    assert_eq!(names(&g, &a.energy), sorted(&["Grass Energy"]));
    assert_eq!(hand(&g), sorted(&["Fire Energy", "Psychic Energy"]));
    assert!(
        !g.players[0].energy_attached,
        "an Ability attachment is not the turn's attachment"
    );
}

#[test]
fn ogerpon_teal_dance_needs_basic_grass_in_hand() {
    let g = Board::default().active(OGERPON, &[]).hand(&[FIRE]).build();
    assert!(!can_use_ability(&g, "Teal Mask Ogerpon ex"));
}

#[test]
fn telepathic_energy_benches_two_basic_psychic_pokemon() {
    let mut g = Board::default()
        .active(MUNKIDORI, &[])
        .hand(&[TELEPATHIC])
        .deck(&[CLEFAIRY_EX, ABRA, DREEPY, MUNKIDORI])
        .build();
    act(&mut g, |_, a| matches!(a, Action::AttachEnergy(..)));
    assert_eq!(
        offered(&g),
        sorted(&["Abra", "Lillie's Clefairy ex", "Munkidori"])
    );
    assert_eq!(bounds(&g), (0, 2));
    choose(&mut g, &["Abra", "Munkidori"]);
    assert_eq!(bench(&g), sorted(&["Abra", "Munkidori"]));
}

#[test]
fn telepathic_energy_only_on_a_psychic_pokemon() {
    let mut g = board().hand(&[TELEPATHIC]).deck(&[ABRA]).build();
    act(&mut g, |_, a| matches!(a, Action::AttachEnergy(..)));
    assert_eq!(prompt(&g), Some(Prompt::Main));
    assert!(g.players[0].bench.is_empty());
}

#[test]
fn enriching_energy_draws_four() {
    let mut g = board().hand(&[ENRICHING]).deck(&[PSY; 5]).build();
    act(&mut g, |_, a| matches!(a, Action::AttachEnergy(..)));
    assert_eq!(g.players[0].hand.len(), 4);
}

#[test]
fn lopunny_gale_thrust_after_moving_to_active() {
    let mut g = board()
        .bench(BUNEARY, &[PSY])
        .evolved(LOPUNNY)
        .hand(&[SWITCH])
        .deck(&[PSY; 3])
        .build();
    play(&mut g, "Switch");
    act(&mut g, |g, a| {
        matches!(a, Action::Attack(0)) && g.players[0].active.is_some()
    });
    let dmg = g.log.iter().find_map(|e| {
        if let Event::Attacked { damage, .. } = e {
            Some(*damage)
        } else {
            None
        }
    });
    assert_eq!(dmg, Some(60 + 170));
}

#[test]
fn lopunny_gale_thrust_without_moving() {
    let mut g = Board::default()
        .active(BUNEARY, &[PSY])
        .evolved(LOPUNNY)
        .deck(&[PSY; 3])
        .build();
    act(&mut g, |_, a| matches!(a, Action::Attack(0)));
    let dmg = g.log.iter().find_map(|e| {
        if let Event::Attacked { damage, .. } = e {
            Some(*damage)
        } else {
            None
        }
    });
    assert_eq!(dmg, Some(60));
}

#[test]
fn todo_text_stops_the_game_instead_of_doing_nothing() {
    // Every bundled attack is defined now, so make Myriad Leaf Shower's bonus
    // a placeholder again in a catalog of our own.
    let mut defs: Vec<_> = tcg_cards::definitions()
        .unwrap()
        .into_iter()
        .map(|(_, d)| d)
        .collect();
    let teal = defs
        .iter_mut()
        .find(|d| d.name == "Teal Mask Ogerpon ex")
        .unwrap();
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../tcg-cards/cards/teal-mask-ogerpon-ex.toml"))
        .unwrap()
        .replace(
            r#"steps = [{ damage_per = { amount = 30, count = "energy_on_actives", add = true } }]"#,
            r#"steps = [{ todo = { note = "30 more damage for each Energy attached to both Active Pokémon" } }]"#,
        );
    *teal = tcg_effects::parse(&src).unwrap();
    let records = tcg_rules::Catalog::records_from_json(tcg_cards::fixtures::CARDS_JSON).unwrap();
    let cat = std::sync::Arc::new(tcg_rules::Catalog::new(&records, &defs).unwrap());
    let mut g = Board::with_catalog(cat)
        .active(OGERPON, &[GRASS, GRASS, GRASS])
        .deck(&[PSY; 3])
        .build();
    act(
        &mut g,
        |g, a| matches!(a, Action::Attack(n) if g.info(g.players[0].active.as_ref().unwrap().top()).attacks[n as usize].name == "Myriad Leaf Shower"),
    );
    assert!(matches!(g.outcome, Some(Outcome::Unsupported(_))));
}
