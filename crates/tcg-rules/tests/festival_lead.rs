//! Phase 2: the Festival Lead list. Festival Lead (attack twice), Festival
//! Grounds, Boom Boom Groove, Gladion's Final Battle, Kieran, Brave Bangle,
//! Spherical Shield, Growing Grass Energy and Secret Box.
use tcg_rules::testing::*;
use tcg_rules::{Action, Event, Game};

const DIPPLIN: &str = "sv6-18";
const GOLDEEN: &str = "sv6-44";
const THWACKEY: &str = "sv6-15";
const GROOKEY: &str = "sv6-14";
const RELLOR: &str = "sv5-23";
const RABSCA: &str = "sv5-24";
const GROUNDS: &str = "sv6-149";
const GLADION: &str = "me5-77";
const KIERAN: &str = "sv6-154";
const BANGLE: &str = "rsv10pt5-80";
const GROWING: &str = "me3-86";
const SECRET_BOX: &str = "sv6-163";
const BOSS: &str = "me1-114";
const BALLOON: &str = "me2pt5-181";
const KANGASKHAN: &str = "me1-104";
const TEAL: &str = "sv6-211";
const DRAGAPULT: &str = "me2pt5-160";
const DREEPY: &str = "me2pt5-158";
const G: &str = "sve-1";
const P: &str = "sve-5";
const R: &str = "sve-2";

fn attack(g: &mut Game, name: &str) {
    act(g, |g, a| match a {
        Action::Attack(n) => {
            let top = g.players[g.current as usize].active.as_ref().unwrap().top();
            g.info(top).attacks[n as usize].name == name
        }
        _ => false,
    });
}

fn attacks(g: &Game) -> usize {
    g.log
        .iter()
        .filter(|e| matches!(e, Event::Attacked { player: 0, .. }))
        .count()
}

fn can_attack(g: &Game) -> bool {
    g.current == 0
        && g.legal_actions(0)
            .iter()
            .any(|a| matches!(a, Action::Attack(_)))
}

fn festival(active: &str, energy: &[&str]) -> Board {
    Board::default()
        .two_player()
        .active(active, energy)
        .bench(GROOKEY, &[])
        .bench(RELLOR, &[])
        .opponent_active(DRAGAPULT, &[])
        .opponent_bench(DREEPY)
        .opponent_deck(5)
        .deck(&[P, P, P])
}

// ── Festival Lead ──

#[test]
fn festival_lead_attacks_twice_with_festival_grounds() {
    let mut g = festival(DIPPLIN, &[G]).hand(&[GROUNDS]).build();
    play(&mut g, "Festival Grounds");
    attack(&mut g, "Do the Wave");
    assert!(can_attack(&g), "a second attack is offered");
    assert!(
        !g.legal_actions(0)
            .iter()
            .any(|a| matches!(a, Action::PlayTrainer(_) | Action::Retreat(_))),
        "only attacks or ending the turn"
    );
    attack(&mut g, "Do the Wave");
    assert_eq!(attacks(&g), 2);
    assert_eq!(g.players[1].active.as_ref().unwrap().damage, 80);
    assert_eq!(g.current, 1, "then the turn ends");
}

#[test]
fn festival_lead_needs_festival_grounds() {
    let mut g = festival(DIPPLIN, &[G]).build();
    attack(&mut g, "Do the Wave");
    assert_eq!(attacks(&g), 1);
    assert_eq!(g.current, 1);
}

#[test]
fn festival_lead_attacks_the_new_active_after_a_knock_out() {
    let mut g = Board::default()
        .two_player()
        .active(DIPPLIN, &[G])
        .bench(GROOKEY, &[])
        .bench(RELLOR, &[])
        .bench(GOLDEEN, &[])
        .hand(&[GROUNDS])
        .opponent_active(DREEPY, &[])
        .opponent_bench(DREEPY)
        .opponent_deck(5)
        .deck(&[P, P, P])
        .build();
    play(&mut g, "Festival Grounds");
    attack(&mut g, "Do the Wave");
    // Dreepy (70 HP) is Knocked Out by 60; the opponent promotes the other.
    while g.current == 1
        || (prompt(&g).is_some() && !can_attack(&g) && g.decision().unwrap().actor == 1)
    {
        let o = offered(&g);
        if o.is_empty() {
            choose_opponent_slot(&mut g, "Dreepy");
        } else {
            choose(&mut g, &[o[0].as_str()]);
        }
    }
    assert!(can_attack(&g));
    attack(&mut g, "Do the Wave");
    assert_eq!(attacks(&g), 2);
}

#[test]
fn boom_boom_groove_needs_a_festival_lead_active() {
    let g = Board::default()
        .active(TEAL, &[])
        .bench(THWACKEY, &[])
        .deck(&[P, P])
        .build();
    assert!(!can_use_ability(&g, "Thwackey"));
    let mut g = Board::default()
        .active(DIPPLIN, &[])
        .bench(THWACKEY, &[])
        .deck(&[R, P])
        .build();
    use_ability(&mut g, "Thwackey");
    choose(&mut g, &["Basic Fire Energy"]);
    assert_eq!(hand(&g), ["Basic Fire Energy"]);
}

// ── Festival Grounds ──

#[test]
fn festival_grounds_cures_pokemon_with_energy() {
    let mut g = Board::default()
        .active(TEAL, &[G])
        .hand(&[GROUNDS, P])
        .deck(&[P, P])
        .build();
    play(&mut g, "Festival Grounds");
    inflict(&mut g, 0, "confused");
    act(&mut g, |_, a| matches!(a, Action::AttachEnergy(..)));
    assert!(!g.players[0].active.as_ref().unwrap().cond.immobile());
    assert_eq!(
        g.players[0].active.as_ref().unwrap().cond,
        Default::default()
    );
}

// ── Damage boosts ──

#[test]
fn gladions_final_battle_is_last_card_only_and_adds_80_for_non_rule_box() {
    let g = Board::default()
        .two_player()
        .active(RELLOR, &[P])
        .hand(&[GLADION, P])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .build();
    assert!(!can_play(&g, "Gladion's Final Battle"));
    let mut g = Board::default()
        .two_player()
        .active(RELLOR, &[P])
        .hand(&[GLADION])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .build();
    play(&mut g, "Gladion's Final Battle");
    attack(&mut g, "Slight Intrusion");
    assert_eq!(g.players[1].active.as_ref().unwrap().damage, 30 + 80);
}

#[test]
fn kieran_adds_30_against_an_ex() {
    let mut g = Board::default()
        .two_player()
        .active(RELLOR, &[P])
        .hand(&[KIERAN])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .build();
    play(&mut g, "Kieran");
    let d = g.decision().unwrap().clone();
    let i = d
        .options
        .iter()
        .position(|o| format!("{o:?}").contains("Mode(1)"))
        .expect("the damage mode");
    g.answer(&[i]).unwrap();
    attack(&mut g, "Slight Intrusion");
    assert_eq!(g.players[1].active.as_ref().unwrap().damage, 60);
}

#[test]
fn brave_bangle_adds_30_against_an_ex_for_non_rule_box_only() {
    let mut g = Board::default()
        .two_player()
        .active(RELLOR, &[P])
        .hand(&[BANGLE])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .build();
    act(&mut g, |_, a| matches!(a, Action::AttachTool(..)));
    attack(&mut g, "Slight Intrusion");
    assert_eq!(g.players[1].active.as_ref().unwrap().damage, 60);
}

// ── Rabsca, Growing Grass Energy, Secret Box ──

#[test]
fn spherical_shield_protects_the_bench_from_attacks() {
    let mut g = Board::default()
        .two_player()
        .active(DRAGAPULT, &[R, P])
        .opponent_active(TEAL, &[])
        .opponent_bench(RABSCA)
        .opponent_bench(GROOKEY)
        .opponent_deck(5)
        .deck(&[P])
        .build();
    attack(&mut g, "Phantom Dive");
    let mut asked = 0;
    while prompt(&g) == Some(tcg_rules::Prompt::CounterTarget) {
        choose_opponent_slot(&mut g, "Grookey");
        asked += 1;
    }
    assert_eq!(asked, 6, "one choice per counter");
    let bench: Vec<u16> = g.players[1].bench.iter().map(|s| s.damage).collect();
    assert_eq!(bench, [0, 0]);
}

#[test]
fn growing_grass_energy_gives_grass_pokemon_20_hp() {
    let mut g = Board::default()
        .active(GROOKEY, &[])
        .bench(KANGASKHAN, &[])
        .hand(&[GROWING])
        .deck(&[P])
        .build();
    let before = g.max_hp(g.players[0].active.as_ref().unwrap());
    act(
        &mut g,
        |g, a| matches!(a, Action::AttachEnergy(_, s) if g.players[0].active.as_ref().unwrap().id == s),
    );
    assert_eq!(g.max_hp(g.players[0].active.as_ref().unwrap()), before + 20);
}

#[test]
fn secret_box_finds_one_of_each_trainer_kind() {
    let mut g = Board::default()
        .active(TEAL, &[])
        .hand(&[SECRET_BOX, P, P, P])
        .deck(&[BOSS, BALLOON, GROUNDS, SECRET_BOX, P])
        .build();
    play(&mut g, "Secret Box");
    while prompt(&g).is_some() && !offered(&g).is_empty() && g.legal_actions(0).is_empty() {
        let o = offered(&g);
        choose(&mut g, &[o[0].as_str()]);
    }
    for _ in 0..4 {
        if prompt(&g) == Some(tcg_rules::Prompt::Main) {
            break;
        }
        let o = offered(&g);
        choose(&mut g, &[o[0].as_str()]);
    }
    let mut h = hand(&g);
    h.sort();
    assert_eq!(
        h,
        [
            "Air Balloon",
            "Boss's Orders",
            "Festival Grounds",
            "Secret Box"
        ]
    );
}
