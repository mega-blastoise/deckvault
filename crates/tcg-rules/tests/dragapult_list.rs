//! Phase 2: the rest of the Dragapult ex benchmark list. Effects that last
//! through the opponent's next turn, coin flips, Boss's Orders, Energy
//! removal, Risky Ruins, Rosa's Encouragement, Unfair Stamp and Tuck Tail.
use tcg_rules::testing::*;
use tcg_rules::{Action, Event, Game, Opt, Prompt, Rotation};

const BUNEARY: &str = "me2-83";
const LOPUNNY: &str = "me2-84";
const DUNSPARCE: &str = "sv5-128";
const DREEPY: &str = "me2pt5-158";
const DRAGAPULT: &str = "me2pt5-160";
const BUDEW: &str = "me2pt5-16";
const MEOWTH_EX: &str = "me3-62";
const MUNKIDORI: &str = "sv6pt5-72";
const GENESECT_EX: &str = "zsv10pt5-67";
const YVELTAL: &str = "me1-88";
const BOSS: &str = "me1-114";
const HAMMER: &str = "me3-71";
const RUINS: &str = "me1-127";
const ROSA: &str = "me3-84";
const STAMP: &str = "sv6-165";
const POKE_PAD: &str = "me3-81";
const POFFIN: &str = "me2pt5-184";
const AIR_BALLOON: &str = "me2pt5-181";
const LILLIE: &str = "me1-119";
const COLORLESS: &str = "swsh12pt5-152";
const FIRE: &str = "swsh12pt5-153";
const PSY: &str = "swsh12pt5-156";
const METAL: &str = "swsh12pt5-159";

/// The current player uses the attack named `name`.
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

fn named(g: &Game, p: usize, name: &str) -> tcg_rules::Slot {
    g.players[p]
        .slots()
        .find(|s| g.info(s.top()).name == name)
        .unwrap_or_else(|| panic!("player {p} has no {name}"))
        .clone()
}

fn active_name(g: &Game, p: usize) -> String {
    g.info(g.players[p].active.as_ref().unwrap().top())
        .name
        .clone()
}

fn flips(g: &Game) -> Vec<bool> {
    g.log
        .iter()
        .filter_map(|e| match e {
            Event::CoinFlip { heads, .. } => Some(*heads),
            _ => None,
        })
        .collect()
}

// ── Boss's Orders ──

#[test]
fn boss_orders_switches_in_the_benched_pokemon_you_choose() {
    let mut g = Board::default()
        .two_player()
        .active(BUNEARY, &[])
        .hand(&[BOSS])
        .opponent_active(LOPUNNY, &[])
        .opponent_bench(BUNEARY)
        .opponent_bench(DUNSPARCE)
        .opponent_deck(3)
        .build();
    inflict(&mut g, 1, "confused");
    play(&mut g, "Boss's Orders");
    let d = g.decision().unwrap();
    assert_eq!((d.actor, d.prompt), (0, Prompt::SwitchTarget));
    choose_opponent_slot(&mut g, "Dunsparce");
    assert_eq!(active_name(&g, 1), "Dunsparce");
    assert_eq!(
        named(&g, 1, "Mega Lopunny ex").cond.rotation,
        Rotation::Upright
    );
}

#[test]
fn boss_orders_needs_a_benched_opponent() {
    let g = Board::default()
        .two_player()
        .active(BUNEARY, &[])
        .hand(&[BOSS])
        .opponent_active(LOPUNNY, &[])
        .opponent_deck(3)
        .build();
    assert!(!can_play(&g, "Boss's Orders"));
}

// ── Budew: Item lock for one turn ──

#[test]
fn itchy_pollen_locks_items_but_not_tools_or_supporters_for_one_turn() {
    let mut g = Board::default()
        .two_player()
        .active(BUDEW, &[])
        .deck(&[COLORLESS, COLORLESS])
        .opponent_active(BUNEARY, &[])
        .opponent_hand(&[POKE_PAD, AIR_BALLOON, LILLIE, RUINS])
        .opponent_deck(10)
        .build();
    attack(&mut g, "Itchy Pollen");
    assert_eq!(g.current, 1);
    assert!(!can_play(&g, "Poké Pad"), "Item locked");
    assert!(
        g.decision()
            .unwrap()
            .options
            .iter()
            .any(|o| matches!(o, Opt::Action(Action::AttachTool(..)))),
        "Tools are not Items"
    );
    assert!(can_play(&g, "Lillie's Determination"));
    assert!(can_play(&g, "Risky Ruins"), "Stadiums are not Items");
    end_turn(&mut g);
    end_turn(&mut g);
    assert_eq!(g.current, 1);
    assert!(can_play(&g, "Poké Pad"), "the lock lasted one turn");
}

// ── Dunsparce: Dig ──

#[test]
fn dig_on_heads_prevents_damage_and_effects_of_attacks_next_turn() {
    let (mut heads, mut tails) = (0, 0);
    for seed in 0..30 {
        let mut g = Board::default()
            .two_player()
            .active(DUNSPARCE, &[COLORLESS, COLORLESS])
            .deck(&[COLORLESS, COLORLESS])
            .opponent_active(MUNKIDORI, &[PSY, COLORLESS])
            .opponent_deck(5)
            .build();
        g.reseed(seed);
        attack(&mut g, "Dig");
        let h = *flips(&g).last().unwrap();
        attack(&mut g, "Mind Bend");
        let hit = g.log.iter().any(|e| {
            matches!(
                e,
                Event::Damaged {
                    player: 0,
                    amount: 60,
                    ..
                }
            )
        });
        if h {
            heads += 1;
            let me = g.players[0].active.as_ref().unwrap();
            assert!(!hit);
            assert_eq!((me.damage, me.cond.rotation), (0, Rotation::Upright));
        } else {
            tails += 1;
            assert!(hit, "60 damage Knocks Out 60 HP Dunsparce");
        }
    }
    assert!(heads > 3 && tails > 3);
}

#[test]
fn dig_protection_ends_when_the_pokemon_leaves_the_active_spot() {
    for seed in 0..30 {
        let mut g = Board::default()
            .two_player()
            .active(DUNSPARCE, &[COLORLESS, COLORLESS])
            .bench(BUNEARY, &[])
            .opponent_active(MUNKIDORI, &[PSY, COLORLESS])
            .opponent_hand(&[BOSS])
            .opponent_deck(5)
            .build();
        g.reseed(seed);
        attack(&mut g, "Dig");
        if !*flips(&g).last().unwrap() {
            continue;
        }
        assert_eq!(g.lingering.len(), 1);
        play(&mut g, "Boss's Orders");
        assert_eq!(active_name(&g, 0), "Buneary", "the only Benched Pokémon");
        assert!(g.lingering.is_empty(), "benched: effects of attacks end");
        return;
    }
    panic!("no heads in 30 seeds");
}

// ── Genesect ex: Protect Charge ──

#[test]
fn protect_charge_reduces_damage_after_weakness_next_turn() {
    let mut g = Board::default()
        .two_player()
        .active(GENESECT_EX, &[METAL, METAL, COLORLESS])
        .deck(&[COLORLESS, COLORLESS])
        .opponent_active(LOPUNNY, &[COLORLESS, COLORLESS])
        .opponent_deck(5)
        .build();
    attack(&mut g, "Protect Charge");
    attack(&mut g, "Spiky Hopper");
    assert_eq!(g.players[0].active.as_ref().unwrap().damage, 130);
    // Only during the opponent's next turn.
    attack(&mut g, "Protect Charge");
    assert!(g.lingering.iter().all(|l| l.turn > g.turn - 1));
}

// ── Crushing Hammer ──

#[test]
fn crushing_hammer_discards_an_opponent_energy_on_heads() {
    let (mut heads, mut tails) = (0, 0);
    for seed in 0..30 {
        let mut g = Board::default()
            .two_player()
            .active(BUNEARY, &[])
            .hand(&[HAMMER])
            .opponent_active(LOPUNNY, &[COLORLESS])
            .opponent_bench(DUNSPARCE)
            .opponent_deck(3)
            .build();
        g.reseed(seed);
        play(&mut g, "Crushing Hammer");
        if *flips(&g).last().unwrap() {
            heads += 1;
            // Only Lopunny has Energy, so it is the only choice.
            let d = g.decision().unwrap();
            assert_eq!(d.prompt, Prompt::EnergyHolder);
            g.answer(&[0]).unwrap();
            if g.decision().unwrap().prompt == Prompt::Discard {
                g.answer(&[0]).unwrap();
            }
            assert!(named(&g, 1, "Mega Lopunny ex").energy.is_empty());
            assert_eq!(names(&g, &g.players[1].discard), ["Grass Energy"]);
        } else {
            tails += 1;
            assert_eq!(named(&g, 1, "Mega Lopunny ex").energy.len(), 1);
        }
        assert_eq!(names(&g, &g.players[0].discard), ["Crushing Hammer"]);
    }
    assert!(heads > 3 && tails > 3);
}

// ── Risky Ruins ──

#[test]
fn risky_ruins_damages_basics_benched_during_the_turn() {
    let mut g = Board::default()
        .two_player()
        .active(DREEPY, &[])
        .hand(&[RUINS, BUNEARY, YVELTAL, POFFIN])
        .deck(&[DUNSPARCE, COLORLESS])
        .opponent_active(LOPUNNY, &[])
        .opponent_deck(3)
        .build();
    play(&mut g, "Risky Ruins");
    act(
        &mut g,
        |g, a| matches!(a, Action::PlayBasic(c) if g.info(c).name == "Buneary"),
    );
    act(
        &mut g,
        |g, a| matches!(a, Action::PlayBasic(c) if g.info(c).name == "Yveltal"),
    );
    assert_eq!(named(&g, 0, "Buneary").damage, 20);
    assert_eq!(
        named(&g, 0, "Yveltal").damage,
        0,
        "Darkness Pokémon are exempt"
    );
    play(&mut g, "Buddy-Buddy Poffin");
    if g.decision().unwrap().prompt != Prompt::Main {
        choose(&mut g, &["Dunsparce"]);
    }
    assert_eq!(named(&g, 0, "Dunsparce").damage, 20, "benched by an effect");
    assert_eq!(named(&g, 0, "Dreepy").damage, 0, "already in play");
}

// ── Rosa's Encouragement ──

#[test]
fn rosa_needs_more_prizes_left_and_a_stage_2() {
    let build = |mine: usize, theirs: usize| {
        Board::default()
            .two_player()
            .active(DRAGAPULT, &[])
            .hand(&[ROSA])
            .discard(&[FIRE, PSY, COLORLESS])
            .prizes(mine)
            .opponent_active(LOPUNNY, &[])
            .opponent_prizes(theirs)
            .opponent_deck(3)
            .build()
    };
    assert!(!can_play(&build(4, 4), "Rosa's Encouragement"));
    let mut g = build(5, 3);
    play(&mut g, "Rosa's Encouragement");
    while let Some(d) = g.decision() {
        if d.prompt == Prompt::Main {
            break;
        }
        let k = d.max;
        g.answer(&(0..k).collect::<Vec<_>>()).unwrap();
    }
    assert_eq!(g.players[0].active.as_ref().unwrap().energy.len(), 2);
}

// ── Unfair Stamp ──

#[test]
fn unfair_stamp_needs_a_knock_out_and_resets_both_hands() {
    let build = || {
        Board::default()
            .two_player()
            .active(BUNEARY, &[])
            .hand(&[STAMP, COLORLESS, COLORLESS])
            .deck(&[COLORLESS; 8])
            .opponent_active(LOPUNNY, &[])
            .opponent_hand(&[POKE_PAD, POKE_PAD, POKE_PAD, POKE_PAD, POKE_PAD, POKE_PAD])
            .opponent_deck(4)
            .build()
    };
    assert!(!can_play(&build(), "Unfair Stamp"));
    let mut g = build();
    knocked_out_last_turn(&mut g, 0);
    play(&mut g, "Unfair Stamp");
    assert_eq!(g.players[0].hand.len(), 5);
    assert_eq!(g.players[1].hand.len(), 2);
    assert_eq!(g.players[1].deck.len(), 8);
}

// ── Meowth ex: Tuck Tail ──

#[test]
fn tuck_tail_returns_meowth_and_its_cards_to_hand() {
    let mut g = Board::default()
        .two_player()
        .active(MEOWTH_EX, &[COLORLESS, COLORLESS, COLORLESS])
        .bench(BUNEARY, &[])
        .opponent_active(LOPUNNY, &[])
        .opponent_deck(3)
        .build();
    attack(&mut g, "Tuck Tail");
    assert_eq!(named(&g, 1, "Mega Lopunny ex").damage, 60, "damage first");
    assert_eq!(
        sorted(&hand(&g).iter().map(String::as_str).collect::<Vec<_>>()),
        sorted(&["Meowth ex", "Grass Energy", "Grass Energy", "Grass Energy"])
    );
    let d = g.decision().unwrap();
    assert_eq!((d.actor, d.prompt), (0, Prompt::NewActive));
}
