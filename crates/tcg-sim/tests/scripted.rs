//! The scripted player follows its plan (DESIGN.md §4.5, tier 1).

use tcg_rules::testing::*;
use tcg_rules::{Event, Game, Opt};
use tcg_sim::{Goldfish, Plan, Player, Scripted};

const FAN_ROTOM: &str = "me2pt5-250";
const DUNSPARCE: &str = "sv9-120";
const BUNEARY: &str = "me2-83";
const LOPUNNY: &str = "me2-84";
const MEW_EX: &str = "me55-66";
const MUNKIDORI: &str = "me2pt5-99";
const PSY: &str = "swsh12pt5-156";
const PRISM: &str = "zsv10pt5-86";
const BATTLE_CAGE: &str = "me2-85";
const GENESECT: &str = "sv6pt5-40";
const AIR_BALLOON: &str = "me2pt5-181";
const HEROS_CAPE: &str = "sv5-152";
const LILLIE: &str = "me1-184";
const HILDA: &str = "rsv10pt5-171";
const POKE_PAD: &str = "me3-113";
const ULTRA_BALL: &str = "me2pt5-264";
const DUDUNSPARCE: &str = "sv8pt5-80";

const PLAN: &str = r#"
name = "test plan"
start = ["Fan Rotom"]
avoid_start = ["Genesect"]
bench = [
  { name = "Fan Rotom", count = 1 },
  { name = "Dunsparce", count = 2 },
  { name = "Buneary", count = 2 },
  { name = "Genesect", count = 1 },
]
evolve = ["Mega Lopunny ex", "Dudunsparce"]
energy_to = ["Mega Lopunny ex", "Fan Rotom"]
reserve = [{ card = "Prism Energy", only_on = ["Mew ex", "Munkidori"] }]
first_turn_attack = { pokemon = "Fan Rotom", needs_in_hand = ["Mega Lopunny ex"], energy_in_hand = 2 }
supporters = ["Lillie's Determination", "Hilda"]
tools = [
  { card = "Hero's Cape", on = ["Mega Lopunny ex", "Buneary"] },
  { card = "Air Balloon", on = ["Genesect", "pivot"] },
]
never = ["Mew ex"]
"#;

fn scripted() -> Scripted {
    Scripted::new(Plan::parse(PLAN).unwrap())
}

/// What the player picks for the current decision, described.
fn picks(g: &Game, p: &mut dyn Player) -> Vec<String> {
    let d = g.decision().unwrap().clone();
    p.decide(&g.observe(0), &d)
        .into_iter()
        .map(|i| match d.options[i] {
            Opt::Card(c) => g.info(c).name.clone(),
            o => format!("{o:?}"),
        })
        .collect()
}

/// Let the player play until its turn ends.
fn play_turn(g: &mut Game, p: &mut dyn Player) {
    let t = g.players[0].turns_taken;
    while let Some(d) = g.decision() {
        if d.actor != 0 || g.players[0].turns_taken != t {
            break;
        }
        let d = d.clone();
        let a = p.decide(&g.observe(0), &d);
        g.answer(&a).unwrap();
    }
}

fn damage(g: &Game) -> Option<u16> {
    g.log.iter().find_map(|e| match e {
        Event::Attacked { damage, .. } => Some(*damage),
        _ => None,
    })
}

#[test]
fn plan_names_must_be_in_the_deck() {
    let cat = catalog();
    let deck = decklist(&cat, "4 me2pt5-250\n56 swsh12pt5-156");
    let err = scripted().plan.check(&cat, &deck).unwrap_err();
    assert!(err.contains("Dunsparce") && err.contains("Mew ex"), "{err}");
}

#[test]
fn unknown_plan_fields_are_errors() {
    assert!(Plan::parse("name = \"x\"\nbenchh = []").is_err());
}

#[test]
fn a_search_takes_only_the_copies_the_plan_needs() {
    let mut g = Board::default()
        .active(FAN_ROTOM, &[])
        .deck(&[DUNSPARCE, DUNSPARCE, DUNSPARCE, BUNEARY, BUNEARY])
        .turn(1)
        .build();
    use_ability(&mut g, "Fan Rotom");
    let mut got = picks(&g, &mut scripted());
    got.sort();
    assert_eq!(got, ["Buneary", "Dunsparce", "Dunsparce"]);
}

#[test]
fn benches_only_up_to_the_planned_count() {
    let g = Board::default()
        .active(FAN_ROTOM, &[])
        .bench(DUNSPARCE, &[])
        .bench(DUNSPARCE, &[])
        .hand(&[DUNSPARCE])
        .deck(&[PSY])
        .build();
    assert_eq!(picks(&g, &mut scripted()), ["Action(EndTurn)"]);
}

#[test]
fn never_plays_cards_on_the_never_list() {
    let g = Board::default()
        .active(FAN_ROTOM, &[])
        .hand(&[MEW_EX])
        .deck(&[PSY])
        .build();
    assert_eq!(picks(&g, &mut scripted()), ["Action(EndTurn)"]);
}

#[test]
fn reserved_energy_stays_in_hand_while_its_pokemon_needs_it() {
    let g = Board::default()
        .active(FAN_ROTOM, &[])
        .bench(BUNEARY, &[])
        .bench(MUNKIDORI, &[PRISM])
        .hand(&[PRISM, MUNKIDORI])
        .deck(&[PSY])
        .build();
    let mut p = scripted();
    let picked = picks(&g, &mut p);
    assert!(
        !picked[0].starts_with("Action(AttachEnergy"),
        "kept for the Munkidori in hand: {picked:?}"
    );
}

#[test]
fn reserved_energy_goes_on_the_pokemon_it_is_kept_for() {
    let mut g = Board::default()
        .active(FAN_ROTOM, &[])
        .bench(MUNKIDORI, &[])
        .bench(BUNEARY, &[])
        .hand(&[PRISM])
        .deck(&[PSY])
        .build();
    play_turn(&mut g, &mut scripted());
    let m = g.players[0]
        .bench
        .iter()
        .find(|s| g.info(s.top()).name == "Munkidori")
        .unwrap();
    assert_eq!(m.energy.len(), 1);
}

#[test]
fn reserved_energy_is_ordinary_when_nothing_needs_it() {
    // Mew ex is on the plan's never list, so it doesn't count.
    let mut g = Board::default()
        .active(FAN_ROTOM, &[])
        .bench(BUNEARY, &[])
        .hand(&[PRISM, MEW_EX])
        .deck(&[PSY])
        .build();
    play_turn(&mut g, &mut scripted());
    let b = g.players[0]
        .bench
        .iter()
        .find(|s| g.info(s.top()).name == "Buneary")
        .unwrap();
    assert_eq!(b.energy.len(), 1);
}

#[test]
fn energy_goes_to_the_mega_lopunny_line_not_dunsparce() {
    let mut g = Board::default()
        .active(FAN_ROTOM, &[PSY])
        .bench(DUNSPARCE, &[])
        .bench(BUNEARY, &[])
        .hand(&[PSY])
        .deck(&[PSY])
        .build();
    play_turn(&mut g, &mut scripted());
    let buneary = g.players[0]
        .bench
        .iter()
        .find(|s| g.info(s.top()).name == "Buneary");
    assert_eq!(buneary.unwrap().energy.len(), 1);
}

#[test]
fn burns_energy_to_retreat_into_gale_thrust() {
    let mut g = Board::default()
        .active(FAN_ROTOM, &[])
        .bench(BUNEARY, &[PSY])
        .evolved(LOPUNNY)
        .hand(&[PSY])
        .deck(&[PSY])
        .build();
    play_turn(&mut g, &mut scripted());
    assert_eq!(damage(&g), Some(230));
}

#[test]
fn evolves_before_attaching_energy() {
    let mut g = Board::default()
        .active(FAN_ROTOM, &[PSY])
        .bench(BUNEARY, &[])
        .bench(BUNEARY, &[])
        .hand(&[PSY, LOPUNNY])
        .deck(&[PSY])
        .build();
    play_turn(&mut g, &mut scripted());
    assert_eq!(
        damage(&g),
        Some(230),
        "evolve, attach to Lopunny, retreat, Gale Thrust"
    );
}

#[test]
fn goldfish_plays_a_stadium_its_attack_needs() {
    let mut g = Board::default()
        .active(FAN_ROTOM, &[PSY])
        .hand(&[BATTLE_CAGE])
        .deck(&[PSY])
        .build();
    play_turn(&mut g, &mut Goldfish);
    assert!(g.stadium.is_some());
    assert_eq!(damage(&g), Some(70));
}

#[test]
fn attacks_choose_by_actual_damage() {
    // Gale Thrust (60, +170 after moving up) beats Spiky Hopper (160).
    let mut g = Board::default()
        .active(DUNSPARCE, &[PSY])
        .bench(BUNEARY, &[PSY, PSY])
        .evolved(LOPUNNY)
        .deck(&[PSY])
        .build();
    play_turn(&mut g, &mut Goldfish);
    assert_eq!(damage(&g), Some(230));
}

#[test]
fn avoids_starting_pokemon_on_the_avoid_list() {
    use tcg_rules::{Decision, Prompt};
    let mut g = Board::default().active(FAN_ROTOM, &[]).deck(&[PSY]).build();
    let genesect = g.cards.len() as tcg_rules::Inst;
    let buneary = genesect + 1;
    g.cards.push((g.cat.idx("sv6pt5-40").unwrap(), 0));
    g.cards.push((g.cat.idx(BUNEARY).unwrap(), 0));
    let d = Decision {
        actor: 0,
        prompt: Prompt::SetupActive,
        options: vec![Opt::Card(genesect), Opt::Card(buneary)],
        min: 1,
        max: 1,
        constraint: tcg_rules::Constraint::None,
        source: None,
    };
    assert_eq!(scripted().decide(&g.observe(0), &d), [1]);
}

#[test]
fn first_air_balloon_on_genesect_the_second_on_the_pivot() {
    let mut g = Board::default()
        .active(FAN_ROTOM, &[])
        .bench(GENESECT, &[])
        .hand(&[AIR_BALLOON, AIR_BALLOON])
        .deck(&[PSY])
        .build();
    play_turn(&mut g, &mut scripted());
    let tool = |name: &str| {
        let s = g.players[0]
            .slots()
            .find(|s| g.info(s.top()).name == name)
            .unwrap();
        s.tool.map(|t| g.info(t).name.clone())
    };
    assert_eq!(tool("Genesect").as_deref(), Some("Air Balloon"));
    assert_eq!(tool("Fan Rotom").as_deref(), Some("Air Balloon"));
}

#[test]
fn no_air_balloon_on_the_main_attacker() {
    let mut g = Board::default()
        .active(BUNEARY, &[])
        .evolved(LOPUNNY)
        .hand(&[AIR_BALLOON])
        .deck(&[PSY])
        .build();
    play_turn(&mut g, &mut scripted());
    assert!(g.players[0].active.as_ref().unwrap().tool.is_none());
}

#[test]
fn heros_cape_goes_on_buneary_not_fan_rotom() {
    let mut g = Board::default()
        .active(FAN_ROTOM, &[])
        .bench(BUNEARY, &[])
        .hand(&[HEROS_CAPE])
        .deck(&[PSY])
        .build();
    play_turn(&mut g, &mut scripted());
    let b = &g.players[0].bench[0];
    assert_eq!(
        b.tool.map(|t| g.info(t).name.clone()).as_deref(),
        Some("Hero's Cape")
    );
    assert!(g.players[0].active.as_ref().unwrap().tool.is_none());
}

fn going_second_turn_1(hand: &[&str]) -> Game {
    Board::default()
        .active(FAN_ROTOM, &[])
        .bench(BUNEARY, &[])
        .hand(hand)
        .deck(&[PSY; 10])
        .going_second()
        .turn(1)
        .build()
}

#[test]
fn first_turn_attack_with_stadium_lopunny_and_a_spare_energy() {
    let mut g = going_second_turn_1(&[PSY, PSY, LOPUNNY, BATTLE_CAGE, LILLIE]);
    play_turn(&mut g, &mut scripted());
    assert_eq!(damage(&g), Some(70));
    assert_eq!(
        g.players[0].bench[0].energy.len(),
        0,
        "the Energy went to Fan Rotom"
    );
}

#[test]
fn no_first_turn_attack_without_a_stadium() {
    let mut g = going_second_turn_1(&[PSY, PSY, LOPUNNY]);
    play_turn(&mut g, &mut scripted());
    assert_eq!(damage(&g), None);
    assert_eq!(
        g.players[0].bench[0].energy.len(),
        1,
        "the Energy went to Buneary"
    );
}

#[test]
fn no_first_turn_attack_without_lopunny_or_a_spare_energy() {
    for hand in [
        &[PSY, PSY, BATTLE_CAGE][..],
        &[PSY, LOPUNNY, BATTLE_CAGE][..],
    ] {
        let mut g = going_second_turn_1(hand);
        play_turn(&mut g, &mut scripted());
        assert_eq!(g.players[0].bench[0].energy.len(), 1, "{hand:?}");
    }
}

#[test]
fn no_first_turn_attack_going_first() {
    let mut g = Board::default()
        .active(FAN_ROTOM, &[])
        .bench(BUNEARY, &[])
        .hand(&[PSY, PSY, LOPUNNY, BATTLE_CAGE])
        .deck(&[PSY; 10])
        .turn(2)
        .build();
    play_turn(&mut g, &mut scripted());
    assert_eq!(g.players[0].bench[0].energy.len(), 1);
}

/// Turn 2 going first: Buneary and Dunsparce on the Bench, both evolutions in the deck.
fn hilda_board(hand: &[&str]) -> Game {
    Board::default()
        .active(FAN_ROTOM, &[PSY])
        .bench(BUNEARY, &[])
        .bench(DUNSPARCE, &[])
        .hand(hand)
        .deck(&[LOPUNNY, DUDUNSPARCE, PSY, PSY, PSY])
        .build()
}

fn hilda_finds(hand: &[&str]) -> String {
    let mut g = hilda_board(hand);
    play(&mut g, "Hilda");
    picks(&g, &mut scripted()).join(",")
}

#[test]
fn hilda_finds_lopunny_when_poke_pad_can_get_dudunsparce() {
    assert_eq!(hilda_finds(&[HILDA, POKE_PAD]), "Mega Lopunny ex");
}

#[test]
fn hilda_finds_dudunsparce_when_ultra_ball_can_get_lopunny() {
    assert_eq!(hilda_finds(&[HILDA, ULTRA_BALL, PSY, PSY]), "Dudunsparce");
}

#[test]
fn hilda_finds_dudunsparce_when_lopunny_is_in_hand() {
    assert_eq!(hilda_finds(&[HILDA, LOPUNNY]), "Dudunsparce");
}

/// The Trainer the player plays first this turn.
fn first_trainer(g: &mut Game) -> String {
    let mut p = scripted();
    loop {
        let d = g.decision().unwrap().clone();
        let i = p.decide(&g.observe(0), &d)[0];
        if let Opt::Action(tcg_rules::Action::PlayTrainer(c)) = d.options[i] {
            return g.info(c).name.clone();
        }
        assert_ne!(
            d.options[i],
            Opt::Action(tcg_rules::Action::EndTurn),
            "no Trainer played"
        );
        g.answer(&[i]).unwrap();
    }
}

#[test]
fn hilda_over_lillie_when_an_evolution_is_missing() {
    let mut g = hilda_board(&[HILDA, LILLIE, PSY]);
    assert_eq!(first_trainer(&mut g), "Hilda");
}

#[test]
fn lillie_over_hilda_when_evolutions_and_energy_are_covered() {
    // Both evolutions and an Energy are in hand.
    let mut g = hilda_board(&[HILDA, LILLIE, PSY, LOPUNNY, DUDUNSPARCE]);
    assert_eq!(first_trainer(&mut g), "Lillie's Determination");
}

#[test]
fn lillie_on_turn_1_going_second() {
    let mut g = Board::default()
        .active(FAN_ROTOM, &[])
        .bench(BUNEARY, &[])
        .hand(&[HILDA, LILLIE])
        .deck(&[LOPUNNY, PSY, PSY, PSY, PSY, PSY, PSY, PSY, PSY])
        .going_second()
        .turn(1)
        .build();
    assert_eq!(first_trainer(&mut g), "Lillie's Determination");
}

#[test]
fn ultra_ball_keeps_the_best_supporter() {
    let mut g = Board::default()
        .active(FAN_ROTOM, &[])
        .bench(BUNEARY, &[])
        .hand(&[ULTRA_BALL, LILLIE, HILDA, PSY])
        .deck(&[LOPUNNY, GENESECT, PSY])
        .turn(3)
        .build();
    play(&mut g, "Ultra Ball");
    let mut d = picks(&g, &mut scripted());
    d.sort();
    assert_eq!(d, ["Hilda", "Psychic Energy"]);
}

#[test]
fn ultra_ball_finds_the_main_attacker_once_it_can_evolve() {
    let mut g = Board::default()
        .active(FAN_ROTOM, &[])
        .bench(BUNEARY, &[PSY])
        .hand(&[ULTRA_BALL, PSY, PSY])
        .deck(&[LOPUNNY, GENESECT, PSY])
        .turn(3)
        .build();
    // Two other cards in hand: the discard is forced.
    play(&mut g, "Ultra Ball");
    assert_eq!(picks(&g, &mut scripted()), ["Mega Lopunny ex"]);
}
