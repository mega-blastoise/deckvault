//! Phase 2: the reference Basic Box list. Glass Trumpet, Twin Shotels and
//! Love Resonance; Fairy Zone with a Psychic attacker.
use tcg_rules::testing::*;
use tcg_rules::{Action, Event, Game};

const TRUMPET: &str = "me2pt5-189";
const IRON_CROWN: &str = "sv5-81";
const ENAMORUS: &str = "sv6-93";
const KANGASKHAN: &str = "me1-104";
const TEAL: &str = "sv6-211";
const LATIAS: &str = "sv8-76";
const CLEFAIRY: &str = "me2pt5-76";
const DRAGAPULT: &str = "me2pt5-160";
const DREEPY: &str = "me2pt5-158";
const MUNKIDORI: &str = "me2pt5-99";
const P: &str = "sve-5";
const G: &str = "sve-1";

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

#[test]
fn glass_trumpet_needs_a_tera_pokemon_and_feeds_benched_colorless() {
    let g = Board::default()
        .active(LATIAS, &[])
        .bench(KANGASKHAN, &[])
        .hand(&[TRUMPET])
        .discard(&[P, G])
        .deck(&[P])
        .build();
    assert!(!can_play(&g, "Glass Trumpet"), "no Tera Pokémon in play");
    let mut g = Board::default()
        .active(TEAL, &[])
        .bench(KANGASKHAN, &[])
        .bench(LATIAS, &[])
        .hand(&[TRUMPET])
        .discard(&[P])
        .deck(&[P])
        .build();
    play(&mut g, "Glass Trumpet");
    while prompt(&g).is_some() && g.current == 0 && !offered(&g).is_empty() {
        let o = offered(&g);
        choose(&mut g, &[o[0].as_str()]);
    }
    let k = g.players[0]
        .bench
        .iter()
        .find(|s| g.info(s.top()).name == "Mega Kangaskhan ex")
        .unwrap();
    assert_eq!(
        k.energy.len(),
        1,
        "Latias ex is Psychic, so only Kangaskhan qualifies"
    );
}

#[test]
fn twin_shotels_hits_an_active_tera_pokemon_and_ignores_weakness() {
    let mut g = Board::default()
        .two_player()
        .active(IRON_CROWN, &[P, P, P])
        .bench(CLEFAIRY, &[])
        .opponent_active(DRAGAPULT, &[])
        .opponent_bench(DREEPY)
        .opponent_deck(5)
        .build();
    attack(&mut g, "Twin Shotels");
    // Only two opponent's Pokémon: both are hit, chosen in one or two
    // decisions.
    while prompt(&g).is_some() && g.current == 0 {
        let (_, max) = bounds(&g);
        let all: Vec<usize> = (0..max.min(g.decision().unwrap().options.len())).collect();
        g.answer(&all).unwrap();
    }
    let dmg: Vec<u16> = g.players[1].slots().map(|s| s.damage).collect();
    assert_eq!(dmg, [50, 50], "both hit; no Psychic Weakness doubling");
}

#[test]
fn love_resonance_adds_120_when_types_match() {
    let mut g = Board::default()
        .two_player()
        .active(ENAMORUS, &[P, P, P])
        .opponent_active(DRAGAPULT, &[])
        .opponent_bench(MUNKIDORI)
        .opponent_deck(5)
        .build();
    attack(&mut g, "Love Resonance");
    assert_eq!(damaged(&g, 1), vec![200]);
    let mut g = Board::default()
        .two_player()
        .active(ENAMORUS, &[P, P, P])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .build();
    attack(&mut g, "Love Resonance");
    assert_eq!(damaged(&g, 1), vec![80]);
}

#[test]
fn fairy_zone_doubles_latias_into_dragapult() {
    let mut g = Board::default()
        .two_player()
        .active(LATIAS, &[P, P, P])
        .bench(CLEFAIRY, &[])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .build();
    attack(&mut g, "Eon Blade");
    assert_eq!(damaged(&g, 1), vec![400]);
}
