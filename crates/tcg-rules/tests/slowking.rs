//! The Slowking list: Seek Inspiration, Academy at Night, Durable Body,
//! Powerglass, Boomerang Energy, Wondrous Patch, Trifrost and Thunder Raid.
use tcg_rules::testing::*;
use tcg_rules::{Action, Event, Game, Prompt};

const SLOWKING: &str = "sv7-58";
const SLOWPOKE: &str = "sv7-57";
const ACADEMY: &str = "sv6pt5-54";
const ANNIHILAPE: &str = "me5-41";
const BOOMERANG: &str = "sv6-166";
const KYUREM: &str = "sv6pt5-47";
const METAGROSS: &str = "me4-61";
const POWERGLASS: &str = "sv6pt5-63";
const PATCH: &str = "me2-94";
const ZERAORA: &str = "sv10-78";
const MEW: &str = "me55-66";
const LATIAS: &str = "sv8-76";
const DRAGAPULT: &str = "me2pt5-160";
const DREEPY: &str = "me2pt5-158";
const P: &str = "sve-5";
const W: &str = "sve-3";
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

fn knocked_out(g: &Game, name: &str) -> bool {
    g.log.iter().any(
        |e| matches!(e, Event::KnockedOut { player: 1, card, .. } if g.cat.get(*card).name == name),
    )
}

fn opp_damage(g: &Game, name: &str) -> u16 {
    g.players[1]
        .slots()
        .find(|s| g.info(s.top()).name == name)
        .map_or(0, |s| s.damage)
}

fn seek(top: &str) -> Game {
    Board::default()
        .two_player()
        .active(SLOWKING, &[P, P])
        .opponent_active(DRAGAPULT, &[])
        .opponent_bench(DREEPY)
        .opponent_deck(5)
        .deck(&[top, P, P])
        .build()
}

// ── Seek Inspiration ──

#[test]
fn seek_inspiration_uses_the_discarded_pokemons_attack() {
    let mut g = seek(ANNIHILAPE);
    attack(&mut g, "Seek Inspiration");
    // Ghostly Blow: 100 to the Active, 5 counters on a Benched Pokémon.
    while prompt(&g) == Some(Prompt::CounterTarget) {
        choose_opponent_slot(&mut g, "Dreepy");
    }
    assert!(discard(&g).contains(&"Annihilape".to_string()));
    assert_eq!(opp_damage(&g, "Dragapult ex"), 100);
    assert_eq!(opp_damage(&g, "Dreepy"), 50);
}

#[test]
fn seek_inspiration_ignores_the_copied_attacks_cost() {
    // Kyurem's Trifrost costs WWMMC; Slowking has only PP.
    let mut g = seek(KYUREM);
    attack(&mut g, "Seek Inspiration");
    while prompt(&g) == Some(Prompt::DamageTarget) {
        let opts = offered(&g);
        let pick = if opts.iter().any(|o| o == "Dragapult ex") {
            "Dragapult ex"
        } else {
            "Dreepy"
        };
        choose_opponent_slot(&mut g, pick);
    }
    // 110 to up to 3 of the opponent's Pokémon: both of them here.
    assert_eq!(opp_damage(&g, "Dragapult ex"), 110);
    assert!(knocked_out(&g, "Dreepy"), "Dreepy (70 HP) takes 110");
    // Trifrost discards all Energy from the Pokémon using it: Slowking.
    assert!(g.players[0].active.as_ref().unwrap().energy.is_empty());
}

#[test]
fn seek_inspiration_does_nothing_for_a_rule_box_pokemon() {
    let mut g = seek(MEW);
    attack(&mut g, "Seek Inspiration");
    assert!(discard(&g).contains(&"Mew ex".to_string()));
    assert_eq!(opp_damage(&g, "Dragapult ex"), 0);
    assert!(g
        .log
        .iter()
        .any(|e| matches!(e, Event::Attacked { player: 0, .. })));
}

#[test]
fn seek_inspiration_does_nothing_for_a_non_pokemon() {
    let mut g = seek(P);
    let deck = deck_len(&g);
    attack(&mut g, "Seek Inspiration");
    assert_eq!(deck_len(&g), deck - 1, "the top card is discarded");
    assert_eq!(opp_damage(&g, "Dragapult ex"), 0);
}

#[test]
fn seek_inspiration_chooses_among_the_copied_attacks() {
    let mut g = seek(METAGROSS);
    attack(&mut g, "Seek Inspiration");
    assert_eq!(prompt(&g), Some(Prompt::CopyAttack));
    g.answer(&[1]).unwrap(); // Metallic Hammer
    assert_eq!(opp_damage(&g, "Dragapult ex"), 150);
}

// ── Academy at Night ──

#[test]
fn academy_at_night_puts_a_card_on_top_once_per_turn() {
    let mut g = Board::default()
        .two_player()
        .active(SLOWKING, &[P, P])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .hand(&[ACADEMY, KYUREM, ZERAORA])
        .deck(&[P, P])
        .build();
    play(&mut g, "Academy at Night");
    assert!(g.legal_actions(0).contains(&Action::UseStadium));
    act(&mut g, |_, a| a == Action::UseStadium);
    choose(&mut g, &["Kyurem"]);
    let top = *g.players[0].deck.last().unwrap();
    assert_eq!(g.info(top).name, "Kyurem");
    assert!(!hand(&g).contains(&"Kyurem".to_string()));
    assert!(
        !g.legal_actions(0).contains(&Action::UseStadium),
        "once during each player's turn"
    );
}

// ── Durable Body ──

#[test]
fn durable_body_survives_a_knock_out_on_heads() {
    let mut g = Board::default()
        .two_player()
        .active(SLOWKING, &[P, P, P])
        .opponent_active(ANNIHILAPE, &[])
        .opponent_damage(100)
        .opponent_bench(DREEPY)
        .opponent_deck(5)
        .deck(&[P, P])
        .build();
    attack(&mut g, "Super Psy Bolt");
    let heads = g
        .log
        .iter()
        .rev()
        .find_map(|e| match e {
            Event::CoinFlip { player: 1, heads } => Some(*heads),
            _ => None,
        })
        .expect("Durable Body flips");
    let survived = g.players[1]
        .slots()
        .any(|s| g.info(s.top()).name == "Annihilape");
    assert_eq!(survived, heads);
    if heads {
        assert_eq!(opp_damage(&g, "Annihilape"), 140, "remaining HP becomes 10");
    }
}

// ── Powerglass ──

#[test]
fn powerglass_attaches_basic_energy_from_discard_at_end_of_turn() {
    let mut g = Board::default()
        .two_player()
        .active(SLOWKING, &[P])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .hand(&[POWERGLASS])
        .discard(&[P])
        .deck(&[P, P])
        .build();
    act(
        &mut g,
        |g, a| matches!(a, Action::AttachTool(c, _) if g.info(c).name == "Powerglass"),
    );
    act(&mut g, |_, a| a == Action::EndTurn);
    let s = g.players[0].active.as_ref().unwrap();
    assert_eq!(s.energy.len(), 2);
    assert!(!discard(&g).contains(&"Basic Psychic Energy".to_string()));
}

#[test]
fn powerglass_does_nothing_on_the_bench() {
    let mut g = Board::default()
        .two_player()
        .active(SLOWPOKE, &[])
        .bench(SLOWKING, &[P])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .hand(&[POWERGLASS])
        .discard(&[P])
        .deck(&[P, P])
        .build();
    act(&mut g, |g, a| match a {
        Action::AttachTool(c, s) => {
            g.info(c).name == "Powerglass" && g.players[0].bench.iter().any(|b| b.id == s)
        }
        _ => false,
    });
    act(&mut g, |_, a| a == Action::EndTurn);
    assert_eq!(g.players[0].bench[0].energy.len(), 1);
}

// ── Boomerang Energy ──

#[test]
fn boomerang_energy_comes_back_after_its_own_attack_discards_it() {
    let mut g = Board::default()
        .two_player()
        .active(KYUREM, &[W, W, M, M, BOOMERANG])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .deck(&[P, P])
        .build();
    attack(&mut g, "Trifrost");
    while prompt(&g) == Some(Prompt::DamageTarget) {
        choose_opponent_slot(&mut g, "Dragapult ex");
    }
    let s = g.players[0].active.as_ref().unwrap();
    let names: Vec<_> = s.energy.iter().map(|&e| g.info(e).name.clone()).collect();
    assert_eq!(names, ["Boomerang Energy"]);
    assert_eq!(discard(&g).len(), 4);
}

// ── Wondrous Patch ──

#[test]
fn wondrous_patch_attaches_to_a_benched_psychic_pokemon() {
    let mut g = Board::default()
        .two_player()
        .active(SLOWPOKE, &[])
        .bench(ZERAORA, &[])
        .bench(SLOWPOKE, &[])
        .opponent_active(DRAGAPULT, &[])
        .opponent_deck(5)
        .hand(&[PATCH])
        .discard(&[P])
        .deck(&[P, P])
        .build();
    play(&mut g, "Wondrous Patch");
    // The only Benched Psychic Pokémon (Zeraora is Lightning).
    if prompt(&g) == Some(Prompt::AttachTarget) {
        choose_slot(&mut g, "Slowpoke");
    }
    assert!(g.players[0].bench[0].energy.is_empty(), "not Zeraora");
    assert_eq!(g.players[0].bench[1].energy.len(), 1);
    assert!(g.players[0].active.as_ref().unwrap().energy.is_empty());
}

// ── Thunder Raid ──

#[test]
fn thunder_raid_hits_only_a_benched_pokemon_ex() {
    let mut g = Board::default()
        .two_player()
        .active(SLOWKING, &[P, P])
        .opponent_active(DRAGAPULT, &[])
        .opponent_bench(DREEPY)
        .opponent_bench(LATIAS)
        .opponent_deck(5)
        .deck(&[ZERAORA, P, P])
        .build();
    attack(&mut g, "Seek Inspiration");
    assert_eq!(prompt(&g), Some(Prompt::CopyAttack));
    g.answer(&[1]).unwrap(); // Thunder Raid
    assert!(
        knocked_out(&g, "Latias ex"),
        "210 to the Benched Latias ex (210 HP)"
    );
    assert!(!knocked_out(&g, "Dreepy"));
    assert_eq!(opp_damage(&g, "Dreepy"), 0);
    assert_eq!(opp_damage(&g, "Dragapult ex"), 0);
}
