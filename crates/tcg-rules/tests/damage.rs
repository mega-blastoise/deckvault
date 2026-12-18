//! Phase 2: attack damage on the Defending Pokémon, Weakness and Resistance,
//! Knock Outs, Prize cards and win conditions (rulebook p.13 and p.20).
use tcg_rules::testing::*;
use tcg_rules::{Action, Event, Game, Outcome, Prompt};

const BUNEARY: &str = "me2-83";
const LOPUNNY: &str = "me2-84";
const DRILBUR: &str = "me5-46";
const FAN_ROTOM: &str = "me2pt5-250";
const MEW_EX: &str = "me55-66";
const DUNSPARCE: &str = "sv5-128";
const HEROS_CAPE: &str = "sv5-152";
const COLORLESS: &str = "swsh12pt5-152";
const FIGHTING: &str = "swsh12pt5-157";

fn attack(g: &mut Game, name: &str) {
    act(g, |g, a| match a {
        Action::Attack(n) => {
            let top = g.players[0].active.as_ref().unwrap().top();
            g.info(top).attacks[n as usize].name == name
        }
        _ => false,
    });
}

fn opponent_active_damage(g: &Game) -> u16 {
    g.players[1].active.as_ref().map_or(0, |s| s.damage)
}

fn prizes_taken(g: &Game) -> Vec<(u8, u8)> {
    g.log
        .iter()
        .filter_map(|e| match e {
            Event::TookPrizes { player, n, .. } => Some((*player, *n)),
            _ => None,
        })
        .collect()
}

fn digger() -> Board {
    Board::default()
        .two_player()
        .active(DRILBUR, &[FIGHTING, FIGHTING, FIGHTING])
        .prizes(6)
        .opponent_deck(3)
}

#[test]
fn weakness_doubles_and_knocks_out() {
    // Dig Claws 50 on Buneary (Weakness Fighting ×2): 100 ≥ 70.
    let mut g = digger()
        .opponent_active(BUNEARY, &[])
        .opponent_bench(DUNSPARCE)
        .build();
    attack(&mut g, "Dig Claws");
    assert!(g.log.iter().any(|e| matches!(
        e,
        Event::Damaged {
            player: 1,
            amount: 100,
            ..
        }
    )));
    assert!(g
        .log
        .iter()
        .any(|e| matches!(e, Event::KnockedOut { player: 1, .. })));
    assert_eq!(prizes_taken(&g), [(0, 1)]);
    assert_eq!(g.players[0].prizes.len(), 5);
    assert_eq!(names(&g, &g.players[1].discard), ["Buneary"]);
}

#[test]
fn resistance_reduces_after_weakness() {
    // Fan Rotom resists Fighting −30: 50 − 30 = 20.
    let mut g = digger().opponent_active(FAN_ROTOM, &[]).build();
    attack(&mut g, "Dig Claws");
    assert_eq!(opponent_active_damage(&g), 20);
    assert!(prizes_taken(&g).is_empty());
    assert_eq!(g.outcome, None);
}

#[test]
fn no_weakness_or_resistance_between_unrelated_types() {
    // Colorless Gale Thrust on Mew ex (Weakness Darkness, Resistance Fighting).
    let mut g = Board::default()
        .two_player()
        .active(LOPUNNY, &[COLORLESS])
        .opponent_active(MEW_EX, &[])
        .opponent_deck(3)
        .build();
    attack(&mut g, "Gale Thrust");
    assert_eq!(opponent_active_damage(&g), 60);
}

fn hopper_on(id: &str, damage: u16) -> Game {
    let mut g = Board::default()
        .two_player()
        .active(LOPUNNY, &[COLORLESS, COLORLESS])
        .prizes(6)
        .opponent_active(id, &[])
        .opponent_damage(damage)
        .opponent_bench(DUNSPARCE)
        .opponent_deck(3)
        .build();
    attack(&mut g, "Spiky Hopper");
    g
}

#[test]
fn a_mega_ex_gives_up_three_prizes() {
    let g = hopper_on(LOPUNNY, 170);
    assert_eq!(prizes_taken(&g), [(0, 3)]);
    assert_eq!(g.players[0].prizes.len(), 3);
    assert_eq!(g.players[0].hand.len(), 3);
}

#[test]
fn an_ex_gives_up_two_prizes() {
    let g = hopper_on(MEW_EX, 0);
    assert_eq!(prizes_taken(&g), [(0, 2)]);
}

#[test]
fn heros_cape_hp_counts_for_knock_outs() {
    // 170 + 160 = 330: Knocked Out at 330 HP, survives at 430 with Hero's Cape.
    let mut g = Board::default()
        .two_player()
        .active(LOPUNNY, &[COLORLESS, COLORLESS])
        .prizes(6)
        .opponent_active(LOPUNNY, &[])
        .opponent_tool(HEROS_CAPE)
        .opponent_damage(170)
        .opponent_deck(3)
        .build();
    attack(&mut g, "Spiky Hopper");
    assert_eq!(opponent_active_damage(&g), 330);
    assert!(prizes_taken(&g).is_empty());
}

#[test]
fn the_knocked_out_player_chooses_a_new_active_before_the_turn_passes() {
    let mut g = digger()
        .opponent_active(BUNEARY, &[])
        .opponent_bench(DUNSPARCE)
        .opponent_bench(FAN_ROTOM)
        .build();
    attack(&mut g, "Dig Claws");
    let d = g.decision().unwrap();
    assert_eq!((d.actor, d.prompt), (1, Prompt::NewActive));
    assert_eq!(g.current, 0, "the turn has not passed yet");
    let i = d
        .options
        .iter()
        .position(|o| matches!(o, tcg_rules::Opt::Slot(id) if g.players[1].bench.iter().any(|s| s.id == *id && g.info(s.top()).name == "Fan Rotom")))
        .unwrap();
    g.answer(&[i]).unwrap();
    assert_eq!(
        g.info(g.players[1].active.as_ref().unwrap().top()).name,
        "Fan Rotom"
    );
    let d = g.decision().unwrap();
    assert_eq!((d.actor, d.prompt), (1, Prompt::Main));
}

#[test]
fn taking_the_last_prize_wins() {
    let mut g = Board::default()
        .two_player()
        .active(DRILBUR, &[FIGHTING, FIGHTING, FIGHTING])
        .prizes(1)
        .opponent_active(BUNEARY, &[])
        .opponent_bench(DUNSPARCE)
        .opponent_deck(3)
        .build();
    attack(&mut g, "Dig Claws");
    assert_eq!(g.outcome, Some(Outcome::Winner(0)));
    assert!(g.decision().is_none());
}

#[test]
fn knocking_out_the_last_pokemon_wins() {
    let mut g = digger().opponent_active(BUNEARY, &[]).build();
    attack(&mut g, "Dig Claws");
    assert_eq!(g.outcome, Some(Outcome::Winner(0)));
}

#[test]
fn prizes_stop_at_what_is_left() {
    // Two Prizes left, Mega ex worth three: take two and win.
    let mut g = Board::default()
        .two_player()
        .active(LOPUNNY, &[COLORLESS, COLORLESS])
        .prizes(2)
        .opponent_active(LOPUNNY, &[])
        .opponent_damage(170)
        .opponent_bench(DUNSPARCE)
        .opponent_deck(3)
        .build();
    attack(&mut g, "Spiky Hopper");
    assert_eq!(prizes_taken(&g), [(0, 2)]);
    assert_eq!(g.outcome, Some(Outcome::Winner(0)));
}

#[test]
fn goldfish_attacks_hit_nothing() {
    let mut g = Board::default()
        .active(DRILBUR, &[FIGHTING, FIGHTING, FIGHTING])
        .prizes(6)
        .build();
    attack(&mut g, "Dig Claws");
    assert!(!g
        .log
        .iter()
        .any(|e| matches!(e, Event::Damaged { .. } | Event::KnockedOut { .. })));
    assert_eq!(g.players[0].prizes.len(), 6);
}
