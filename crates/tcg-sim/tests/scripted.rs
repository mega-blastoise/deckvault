//! The scripted player follows its plan (DESIGN.md §4.5, tier 1).

use tcg_rules::testing::*;
use tcg_rules::{Event, Game, Opt};
use tcg_sim::{Goldfish, Plan, Player, Scripted};

const FAN_ROTOM: &str = "me2pt5-250";
const DUNSPARCE: &str = "sv9-120";
const BUNEARY: &str = "me2-83";
const LOPUNNY: &str = "me2-84";
const MEW_EX: &str = "me55-66";
const PSY: &str = "swsh12pt5-156";
const PRISM: &str = "zsv10pt5-86";
const BATTLE_CAGE: &str = "me2-85";

const PLAN: &str = r#"
name = "test plan"
start = ["Fan Rotom"]
bench = [
  { name = "Fan Rotom", count = 1 },
  { name = "Dunsparce", count = 2 },
  { name = "Buneary", count = 2 },
]
evolve = ["Mega Lopunny ex"]
energy_to = ["Mega Lopunny ex", "Fan Rotom"]
reserve = [{ card = "Prism Energy", only_on = ["Mew ex"] }]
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
fn reserved_energy_stays_in_hand() {
    let g = Board::default()
        .active(FAN_ROTOM, &[])
        .bench(BUNEARY, &[])
        .hand(&[PRISM])
        .deck(&[PSY])
        .build();
    assert_eq!(picks(&g, &mut scripted()), ["Action(EndTurn)"]);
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
