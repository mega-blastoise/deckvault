//! Phase 2: damage counters from effects, attack damage to chosen Pokémon,
//! and the protections that stop them (Battle Cage, Flower Curtain, Tera).
use tcg_rules::testing::*;
use tcg_rules::{Action, Event, Game, Prompt};

const DRAGAPULT: &str = "me2pt5-160";
const FEZANDIPITI: &str = "me2pt5-142";
const MUNKIDORI: &str = "sv6pt5-72";
const SHAYMIN: &str = "sv10-10";
const MEW_EX: &str = "me55-66";
const LOPUNNY: &str = "me2-84";
const BUNEARY: &str = "me2-83";
const DUNSPARCE: &str = "sv5-128";
const BATTLE_CAGE: &str = "me2-85";
const FIRE: &str = "swsh12pt5-153";
const PSY: &str = "swsh12pt5-156";
const DARK: &str = "swsh12pt5-158";
const COLORLESS: &str = "swsh12pt5-152";
const PRISM: &str = "zsv10pt5-86";

fn attack(g: &mut Game, name: &str) {
    act(g, |g, a| match a {
        Action::Attack(n) => {
            let top = g.players[0].active.as_ref().unwrap().top();
            g.info(top).attacks[n as usize].name == name
        }
        _ => false,
    });
}

/// Damage on the opponent's Pokémon named `name`.
fn opp_damage(g: &Game, name: &str) -> u16 {
    g.players[1]
        .slots()
        .find(|s| g.info(s.top()).name == name)
        .unwrap_or_else(|| panic!("opponent has no {name}"))
        .damage
}

fn my_damage(g: &Game, name: &str) -> u16 {
    g.players[0]
        .slots()
        .find(|s| g.info(s.top()).name == name)
        .unwrap()
        .damage
}

fn prizes_taken(g: &Game) -> u8 {
    g.log
        .iter()
        .map(|e| match e {
            Event::TookPrizes { player: 0, n, .. } => *n,
            _ => 0,
        })
        .sum()
}

fn dragapult(bench: &[&str], cage: bool) -> Game {
    let mut b = Board::default()
        .two_player()
        .active(DRAGAPULT, &[FIRE, PSY])
        .prizes(6)
        .opponent_active(LOPUNNY, &[])
        .opponent_deck(3);
    for id in bench {
        b = b.opponent_bench(id);
    }
    if cage {
        b = b.hand(&[BATTLE_CAGE]);
    }
    let mut g = b.build();
    if cage {
        play(&mut g, "Battle Cage");
    }
    attack(&mut g, "Phantom Dive");
    g
}

#[test]
fn phantom_dive_places_six_counters_in_any_way() {
    let mut g = dragapult(&[BUNEARY, DUNSPARCE], false);
    assert_eq!(opp_damage(&g, "Mega Lopunny ex"), 200);
    for name in [
        "Buneary",
        "Buneary",
        "Dunsparce",
        "Buneary",
        "Dunsparce",
        "Dunsparce",
    ] {
        assert_eq!(g.decision().unwrap().prompt, Prompt::CounterTarget);
        choose_opponent_slot(&mut g, name);
    }
    assert_eq!(opp_damage(&g, "Buneary"), 30);
    assert_eq!(opp_damage(&g, "Dunsparce"), 30);
    assert_eq!(prizes_taken(&g), 0);
}

#[test]
fn phantom_dive_counters_can_knock_out() {
    let mut g = dragapult(&[BUNEARY, DUNSPARCE], false);
    for _ in 0..6 {
        choose_opponent_slot(&mut g, "Dunsparce");
    }
    assert!(g
        .log
        .iter()
        .any(|e| matches!(e, Event::KnockedOut { player: 1, .. })));
    assert_eq!(prizes_taken(&g), 1);
}

#[test]
fn phantom_dive_with_one_benched_pokemon_puts_all_six_there() {
    let g = dragapult(&[BUNEARY], false);
    assert_eq!(opp_damage(&g, "Buneary"), 60);
    assert_eq!(prizes_taken(&g), 0, "60 doesn't Knock Out 70 HP Buneary");
}

#[test]
fn battle_cage_stops_phantom_dive_counters_but_not_its_damage() {
    let g = dragapult(&[BUNEARY, DUNSPARCE], true);
    assert_eq!(opp_damage(&g, "Mega Lopunny ex"), 200);
    assert_eq!(opp_damage(&g, "Buneary"), 0);
    assert_eq!(opp_damage(&g, "Dunsparce"), 0);
    assert_ne!(g.decision().unwrap().prompt, Prompt::CounterTarget);
}

fn arrow(active: &str, bench: &[&str], cage: bool) -> Game {
    let mut b = Board::default()
        .two_player()
        .active(FEZANDIPITI, &[COLORLESS, COLORLESS, COLORLESS])
        .prizes(6)
        .opponent_active(active, &[])
        .opponent_deck(3);
    for id in bench {
        b = b.opponent_bench(id);
    }
    if cage {
        b = b.hand(&[BATTLE_CAGE]);
    }
    let mut g = b.build();
    if cage {
        play(&mut g, "Battle Cage");
    }
    attack(&mut g, "Cruel Arrow");
    g
}

#[test]
fn cruel_arrow_applies_weakness_only_to_the_active() {
    // Fezandipiti ex is Darkness; Munkidori is weak to Darkness.
    let mut g = arrow(MUNKIDORI, &[MUNKIDORI], false);
    assert_eq!(g.decision().unwrap().prompt, Prompt::DamageTarget);
    let active = g.players[1].active.as_ref().unwrap().id;
    let i = g
        .decision()
        .unwrap()
        .options
        .iter()
        .position(|o| *o == tcg_rules::Opt::Slot(active))
        .unwrap();
    g.answer(&[i]).unwrap();
    assert!(g.log.iter().any(|e| matches!(
        e,
        Event::Damaged {
            player: 1,
            amount: 200,
            ..
        }
    )));
    assert_eq!(prizes_taken(&g), 1, "200 Knocks Out 110 HP Munkidori");

    let mut g = arrow(MUNKIDORI, &[MUNKIDORI], false);
    let bench = g.players[1].bench[0].id;
    let i = g
        .decision()
        .unwrap()
        .options
        .iter()
        .position(|o| *o == tcg_rules::Opt::Slot(bench))
        .unwrap();
    g.answer(&[i]).unwrap();
    assert_eq!(g.players[1].bench[0].damage, 100);
}

#[test]
fn battle_cage_does_not_stop_attack_damage_to_the_bench() {
    let mut g = arrow(LOPUNNY, &[DUNSPARCE], true);
    choose_opponent_slot(&mut g, "Dunsparce");
    assert_eq!(prizes_taken(&g), 1);
}

#[test]
fn flower_curtain_protects_benched_pokemon_without_a_rule_box() {
    let mut g = arrow(LOPUNNY, &[SHAYMIN, DUNSPARCE, MEW_EX], false);
    choose_opponent_slot(&mut g, "Dunsparce");
    assert_eq!(opp_damage(&g, "Dunsparce"), 0);

    let mut g = arrow(LOPUNNY, &[SHAYMIN, DUNSPARCE, MEW_EX], false);
    choose_opponent_slot(&mut g, "Mew ex");
    assert_eq!(opp_damage(&g, "Mew ex"), 100, "Rule Box: not protected");

    let mut g = arrow(LOPUNNY, &[SHAYMIN, DUNSPARCE, MEW_EX], false);
    choose_opponent_slot(&mut g, "Mega Lopunny ex");
    assert_eq!(
        opp_damage(&g, "Mega Lopunny ex"),
        100,
        "the Active is not protected"
    );
}

#[test]
fn flower_curtain_does_not_stop_damage_counters() {
    let mut g = dragapult(&[SHAYMIN, DUNSPARCE], false);
    for _ in 0..6 {
        choose_opponent_slot(&mut g, "Dunsparce");
    }
    assert_eq!(prizes_taken(&g), 1);
}

#[test]
fn a_benched_tera_pokemon_takes_no_attack_damage() {
    let mut g = arrow(LOPUNNY, &[DRAGAPULT, DUNSPARCE], false);
    choose_opponent_slot(&mut g, "Dragapult ex");
    assert_eq!(opp_damage(&g, "Dragapult ex"), 0);
    let g = arrow(DRAGAPULT, &[], false);
    assert_eq!(
        opp_damage(&g, "Dragapult ex"),
        100,
        "the Active Tera Pokémon is hit"
    );
}

fn adrena(energy: &str, cage: bool) -> Game {
    let mut b = Board::default()
        .two_player()
        .active(LOPUNNY, &[])
        .damage(50)
        .bench(MUNKIDORI, &[energy])
        .prizes(6)
        .opponent_active(LOPUNNY, &[])
        .opponent_bench(BUNEARY)
        .opponent_deck(3);
    if cage {
        b = b.hand(&[BATTLE_CAGE]);
    }
    let mut g = b.build();
    if cage {
        play(&mut g, "Battle Cage");
    }
    g
}

fn move_three(g: &mut Game, to: &str) {
    use_ability(g, "Munkidori");
    assert_eq!(g.decision().unwrap().prompt, Prompt::CounterSource);
    choose_slot(g, "Mega Lopunny ex");
    assert_eq!(g.decision().unwrap().prompt, Prompt::CounterCount);
    let d = g.decision().unwrap();
    assert_eq!(d.options.len(), 3, "up to 3 of the 5 counters");
    let i = d
        .options
        .iter()
        .position(|o| *o == tcg_rules::Opt::Mode(3))
        .unwrap();
    g.answer(&[i]).unwrap();
    choose_opponent_slot(g, to);
}

#[test]
fn adrena_brain_moves_counters_to_the_opponent() {
    let mut g = adrena(DARK, false);
    move_three(&mut g, "Buneary");
    assert_eq!(my_damage(&g, "Mega Lopunny ex"), 20);
    assert_eq!(opp_damage(&g, "Buneary"), 30);
}

#[test]
fn adrena_brain_needs_darkness_energy_and_prism_counts() {
    assert!(!can_use_ability(&adrena(PSY, false), "Munkidori"));
    assert!(can_use_ability(&adrena(PRISM, false), "Munkidori"));
}

#[test]
fn under_battle_cage_moved_counters_vanish_from_the_bench_target() {
    let mut g = adrena(DARK, true);
    move_three(&mut g, "Buneary");
    assert_eq!(
        my_damage(&g, "Mega Lopunny ex"),
        20,
        "the counters still leave"
    );
    assert_eq!(opp_damage(&g, "Buneary"), 0, "and are not placed");

    let mut g = adrena(DARK, true);
    move_three(&mut g, "Mega Lopunny ex");
    assert_eq!(
        opp_damage(&g, "Mega Lopunny ex"),
        30,
        "the Active is not protected"
    );
}

#[test]
fn ability_knock_outs_give_prizes_right_away() {
    let mut g = Board::default()
        .two_player()
        .active(LOPUNNY, &[])
        .damage(50)
        .bench(MUNKIDORI, &[DARK])
        .prizes(6)
        .opponent_active(BUNEARY, &[])
        .opponent_damage(40)
        .opponent_bench(DUNSPARCE)
        .opponent_deck(3)
        .build();
    move_three(&mut g, "Buneary");
    assert_eq!(prizes_taken(&g), 1);
    assert_eq!(
        g.decision().unwrap().actor,
        1,
        "the opponent chooses a new Active"
    );
    assert_eq!(g.decision().unwrap().prompt, Prompt::NewActive);
}

#[test]
fn flip_the_script_needs_a_knock_out_last_turn() {
    let build = || {
        Board::default()
            .two_player()
            .active(FEZANDIPITI, &[])
            .deck(&[COLORLESS, COLORLESS, COLORLESS, COLORLESS])
            .opponent_active(BUNEARY, &[])
            .opponent_deck(3)
            .build()
    };
    let g = build();
    assert!(!can_use_ability(&g, "Fezandipiti ex"));
    let mut g = build();
    knocked_out_last_turn(&mut g, 1);
    assert!(
        !can_use_ability(&g, "Fezandipiti ex"),
        "only your own Pokémon count"
    );
    let mut g = build();
    knocked_out_last_turn(&mut g, 0);
    assert!(can_use_ability(&g, "Fezandipiti ex"));
    use_ability(&mut g, "Fezandipiti ex");
    assert_eq!(g.players[0].hand.len(), 3);
}

#[test]
fn adrena_brain_moves_at_most_the_counters_there() {
    let mut g = Board::default()
        .two_player()
        .active(LOPUNNY, &[])
        .damage(20)
        .bench(MUNKIDORI, &[DARK])
        .opponent_active(LOPUNNY, &[])
        .opponent_deck(3)
        .build();
    use_ability(&mut g, "Munkidori");
    choose_slot(&mut g, "Mega Lopunny ex");
    let d = g.decision().unwrap();
    assert_eq!(d.prompt, Prompt::CounterCount);
    assert_eq!(
        d.options,
        [tcg_rules::Opt::Mode(1), tcg_rules::Opt::Mode(2)]
    );
}
