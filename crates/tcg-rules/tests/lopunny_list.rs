//! Phase 2: the Mega Lopunny ex list's cards whose text acts on the
//! opponent: ACE Nullifier, Fairy Zone, Mist Energy, Pouncing Trap, Special
//! Red Card, Eri, and Damp with the Cursed Blast it stops.
use tcg_rules::testing::*;
use tcg_rules::{Action, Event, Game, Opt, Prompt, Rotation};

const BUNEARY: &str = "me2-83";
const LOPUNNY: &str = "me2-84";
const DUNSPARCE: &str = "sv5-128";
const DREEPY: &str = "me2pt5-158";
const DRAGAPULT: &str = "me2pt5-160";
const GENESECT: &str = "sv6pt5-40";
const CLEFAIRY_EX: &str = "me2pt5-280";
const MUNKIDORI: &str = "sv6pt5-72";
const STUNFISK: &str = "me2pt5-62";
const PSYDUCK: &str = "me2pt5-39";
const DUSKNOIR: &str = "sv8pt5-37";
const AIR_BALLOON: &str = "me2pt5-181";
const HEROS_CAPE: &str = "sv5-152";
const RED_CARD: &str = "me4-113";
const ERI: &str = "sv5-146";
const POKE_PAD: &str = "me3-81";
const LILLIE: &str = "me1-119";
const BATTLE_CAGE: &str = "me2-85";
const MIST: &str = "sv5-161";
const COLORLESS: &str = "swsh12pt5-152";
const FIRE: &str = "swsh12pt5-153";
const PSY: &str = "swsh12pt5-156";
const LIGHTNING: &str = "swsh12pt5-155";

fn attack(g: &mut Game, name: &str) {
    act(g, |g, a| match a {
        Action::Attack(n) => {
            let top = g.players[g.current as usize].active.as_ref().unwrap().top();
            g.info(top).attacks[n as usize].name == name
        }
        _ => false,
    });
}

fn end_turn(g: &mut Game) {
    act(g, |_, a| matches!(a, Action::EndTurn));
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

fn named(g: &Game, p: usize, name: &str) -> tcg_rules::Slot {
    g.players[p]
        .slots()
        .find(|s| g.info(s.top()).name == name)
        .unwrap_or_else(|| panic!("player {p} has no {name}"))
        .clone()
}

fn can_attach_tool(g: &Game, name: &str) -> bool {
    g.decision()
        .unwrap()
        .options
        .iter()
        .any(|o| matches!(o, Opt::Action(Action::AttachTool(c, _)) if g.info(*c).name == name))
}

// ── Genesect: ACE Nullifier ──

#[test]
fn ace_nullifier_with_a_tool_stops_ace_spec_cards_from_hand() {
    let build = |tool: bool| {
        let mut b = Board::default()
            .two_player()
            .active(BUNEARY, &[])
            .hand(&[HEROS_CAPE, AIR_BALLOON])
            .opponent_active(GENESECT, &[])
            .opponent_deck(3);
        if tool {
            b = b.opponent_tool(AIR_BALLOON);
        }
        b.build()
    };
    let g = build(false);
    assert!(can_attach_tool(&g, "Hero's Cape"), "no Tool on Genesect");
    let g = build(true);
    assert!(
        !can_attach_tool(&g, "Hero's Cape"),
        "Hero's Cape is an ACE SPEC"
    );
    assert!(
        can_attach_tool(&g, "Air Balloon"),
        "other cards are unaffected"
    );
}

// ── Lillie's Clefairy ex: Fairy Zone ──

#[test]
fn fairy_zone_gives_the_opponents_dragons_psychic_weakness() {
    let build = |clefairy: bool| {
        let mut b = Board::default()
            .two_player()
            .active(MUNKIDORI, &[PSY, COLORLESS]);
        if clefairy {
            b = b.bench(CLEFAIRY_EX, &[]);
        }
        let mut g = b.opponent_active(DRAGAPULT, &[]).opponent_deck(3).build();
        attack(&mut g, "Mind Bend");
        g
    };
    assert_eq!(
        damaged(&build(false), 1),
        [60],
        "Dragapult ex has no Weakness"
    );
    assert_eq!(damaged(&build(true), 1), [120], "Psychic Weakness ×2");
}

// ── Mist Energy ──

#[test]
fn mist_energy_prevents_effects_of_attacks_but_not_damage() {
    let mut g = Board::default()
        .two_player()
        .active(MUNKIDORI, &[PSY, COLORLESS])
        .opponent_active(LOPUNNY, &[MIST])
        .opponent_deck(3)
        .build();
    attack(&mut g, "Mind Bend");
    let def = g.players[1].active.as_ref().unwrap();
    assert_eq!((def.damage, def.cond.rotation), (60, Rotation::Upright));
}

#[test]
fn mist_energy_stops_phantom_dive_counters_on_that_pokemon() {
    let mut g = Board::default()
        .two_player()
        .active(DRAGAPULT, &[FIRE, PSY])
        .opponent_active(LOPUNNY, &[])
        .opponent_bench_energy(BUNEARY, &[MIST])
        .opponent_bench(DUNSPARCE)
        .opponent_deck(3)
        .build();
    attack(&mut g, "Phantom Dive");
    for name in [
        "Buneary",
        "Buneary",
        "Buneary",
        "Dunsparce",
        "Dunsparce",
        "Dunsparce",
    ] {
        choose_opponent_slot(&mut g, name);
    }
    assert_eq!(named(&g, 1, "Buneary").damage, 0, "Mist Energy: prevented");
    assert_eq!(named(&g, 1, "Dunsparce").damage, 30);
    assert_eq!(
        named(&g, 1, "Mega Lopunny ex").damage,
        200,
        "damage is not an effect"
    );
}

// ── Stunfisk: Pouncing Trap ──

#[test]
fn pouncing_trap_stops_retreat_then_adds_100_on_your_next_turn() {
    let mut g = Board::default()
        .two_player()
        .active(STUNFISK, &[LIGHTNING])
        .deck(&[COLORLESS, COLORLESS])
        .opponent_active(LOPUNNY, &[COLORLESS, COLORLESS])
        .opponent_bench(BUNEARY)
        .opponent_deck(5)
        .build();
    attack(&mut g, "Pouncing Trap");
    assert_eq!(g.current, 1);
    let opts = g.decision().unwrap().options.clone();
    assert!(!opts
        .iter()
        .any(|o| matches!(o, Opt::Action(Action::Retreat(_)))));
    end_turn(&mut g);
    attack(&mut g, "Pouncing Trap");
    assert_eq!(damaged(&g, 1), [30, 130]);
}

#[test]
fn mist_energy_stops_pouncing_trap_effects() {
    let mut g = Board::default()
        .two_player()
        .active(STUNFISK, &[LIGHTNING])
        .deck(&[COLORLESS, COLORLESS])
        .opponent_active(LOPUNNY, &[MIST, COLORLESS])
        .opponent_bench(BUNEARY)
        .opponent_deck(5)
        .build();
    attack(&mut g, "Pouncing Trap");
    assert!(g.lingering.is_empty());
    let opts = g.decision().unwrap().options.clone();
    assert!(opts
        .iter()
        .any(|o| matches!(o, Opt::Action(Action::Retreat(_)))));
}

// ── Special Red Card ──

#[test]
fn special_red_card_puts_the_opponents_hand_on_the_bottom_and_they_draw_3() {
    let mut g = Board::default()
        .two_player()
        .active(BUNEARY, &[])
        .hand(&[RED_CARD])
        .opponent_active(LOPUNNY, &[])
        .opponent_prizes(3)
        .opponent_hand(&[POKE_PAD, POKE_PAD, LILLIE, LILLIE, LILLIE])
        .opponent_deck(4)
        .build();
    play(&mut g, "Special Red Card");
    let o = &g.players[1];
    assert_eq!(o.hand.len(), 3);
    assert_eq!(o.deck.len(), 6);
    // The draw came from the top: the old hand is still on the bottom.
    let bottom: Vec<String> = o.deck[..5]
        .iter()
        .map(|&c| g.info(c).name.clone())
        .collect();
    assert!(bottom
        .iter()
        .all(|n| n == "Poké Pad" || n == "Lillie's Determination"));
}

#[test]
fn special_red_card_with_an_empty_hand_draws_nothing() {
    let mut g = Board::default()
        .two_player()
        .active(BUNEARY, &[])
        .hand(&[RED_CARD])
        .opponent_active(LOPUNNY, &[])
        .opponent_prizes(2)
        .opponent_deck(4)
        .build();
    play(&mut g, "Special Red Card");
    assert_eq!(g.players[1].hand.len(), 0);
}

// ── Eri ──

#[test]
fn eri_discards_up_to_two_items_from_the_opponents_hand() {
    let mut g = Board::default()
        .two_player()
        .active(BUNEARY, &[])
        .hand(&[ERI])
        .opponent_active(LOPUNNY, &[])
        .opponent_hand(&[POKE_PAD, POKE_PAD, POKE_PAD, LILLIE, AIR_BALLOON])
        .opponent_deck(4)
        .build();
    play(&mut g, "Eri");
    let d = g.decision().unwrap();
    assert_eq!(
        (d.actor, d.prompt, d.min, d.max),
        (0, Prompt::Discard, 0, 2)
    );
    assert!(
        d.options
            .iter()
            .all(|o| matches!(o, Opt::Card(c) if g.info(*c).name == "Poké Pad")),
        "Tools and Supporters are not Items"
    );
    g.answer(&[0, 1]).unwrap();
    assert_eq!(names(&g, &g.players[1].discard), ["Poké Pad", "Poké Pad"]);
    assert_eq!(g.players[1].hand.len(), 3);
}

// ── Dusknoir's Cursed Blast and Psyduck's Damp ──

fn cursed(extra: &[&str], cage: bool) -> Game {
    let mut b = Board::default()
        .two_player()
        .active(BUNEARY, &[])
        .bench(DUSKNOIR, &[])
        .prizes(6)
        .opponent_active(LOPUNNY, &[])
        .opponent_bench(DUNSPARCE)
        .opponent_prizes(6)
        .opponent_deck(3);
    for id in extra {
        b = b.opponent_bench(id);
    }
    if cage {
        b = b.hand(&[BATTLE_CAGE]);
    }
    let mut g = b.build();
    if cage {
        play(&mut g, "Battle Cage");
    }
    g
}

#[test]
fn cursed_blast_places_13_counters_and_knocks_out_dusknoir() {
    let mut g = cursed(&[], false);
    use_ability(&mut g, "Dusknoir");
    choose_opponent_slot(&mut g, "Mega Lopunny ex");
    assert_eq!(named(&g, 1, "Mega Lopunny ex").damage, 130);
    assert!(g
        .log
        .iter()
        .any(|e| matches!(e, Event::KnockedOut { player: 0, .. })));
    assert_eq!(
        g.players[1].prizes.len(),
        5,
        "the opponent takes a Prize for Dusknoir"
    );
}

#[test]
fn cursed_blast_under_battle_cage_still_knocks_out_dusknoir() {
    let mut g = cursed(&[], true);
    use_ability(&mut g, "Dusknoir");
    choose_opponent_slot(&mut g, "Dunsparce");
    assert_eq!(named(&g, 1, "Dunsparce").damage, 0);
    assert_eq!(g.players[1].prizes.len(), 5);
}

#[test]
fn damp_on_either_side_turns_off_cursed_blast() {
    assert!(can_use_ability(&cursed(&[], false), "Dusknoir"));
    assert!(!can_use_ability(&cursed(&[PSYDUCK], false), "Dusknoir"));
}

#[test]
fn dreepy_is_a_dragon_for_fairy_zone_too() {
    let mut g = Board::default()
        .two_player()
        .active(MUNKIDORI, &[PSY, COLORLESS])
        .bench(CLEFAIRY_EX, &[])
        .opponent_active(DREEPY, &[])
        .opponent_bench(BUNEARY)
        .opponent_deck(3)
        .build();
    attack(&mut g, "Mind Bend");
    assert_eq!(damaged(&g, 1), [120]);
}

#[test]
fn opponent_only_cards_are_recognized_for_goldfish() {
    // The goldfish player skips Trainers whose every step acts only on the
    // opponent; real steps must count as well as placeholders.
    let cat = catalog();
    let def = |id: &str| cat.get(cat.idx(id).unwrap()).def.clone().unwrap();
    for id in [RED_CARD, ERI, "me1-114", "me3-71"] {
        let d = def(id);
        let play = d.play.as_ref().unwrap();
        assert!(play.steps.iter().all(|s| s.opponent_only()), "{}", d.name);
    }
    for id in [GENESECT, CLEFAIRY_EX, MIST, PSYDUCK, BATTLE_CAGE] {
        let d = def(id);
        assert!(d.continuous.iter().all(|c| c.opponent_only()), "{}", d.name);
    }
    let lillie = def(LILLIE);
    assert!(!lillie
        .play
        .as_ref()
        .unwrap()
        .steps
        .iter()
        .all(|s| s.opponent_only()));
}
