//! Phase 2: Special Conditions and Pokémon Checkup (rulebook p.14–16).
use tcg_rules::testing::*;
use tcg_rules::{Action, Event, Game, Outcome, Prompt, Rotation};

const BUNEARY: &str = "me2-83";
const LOPUNNY: &str = "me2-84";
const DUNSPARCE: &str = "sv5-128";
const FAN_ROTOM: &str = "me2pt5-250";
const MUNKIDORI: &str = "sv6pt5-72";
const PCL: &str = "me1-123";
const COLORLESS: &str = "swsh12pt5-152";
const PSY: &str = "swsh12pt5-156";

fn attack(g: &mut Game, name: &str) {
    act(g, |g, a| match a {
        Action::Attack(n) => {
            let top = g.players[g.current as usize].active.as_ref().unwrap().top();
            g.info(top).attacks[n as usize].name == name
        }
        _ => false,
    });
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

fn opp(g: &Game) -> &tcg_rules::Slot {
    g.players[1].active.as_ref().unwrap()
}

fn me(g: &Game) -> &tcg_rules::Slot {
    g.players[0].active.as_ref().unwrap()
}

/// Munkidori uses Mind Bend on the opponent's Buneary.
fn mind_bend() -> Game {
    let mut g = Board::default()
        .two_player()
        .active(MUNKIDORI, &[PSY, COLORLESS])
        .bench(DUNSPARCE, &[])
        .deck(&[COLORLESS, COLORLESS, COLORLESS])
        .prizes(6)
        .opponent_active(LOPUNNY, &[COLORLESS, COLORLESS])
        .opponent_bench(DUNSPARCE)
        .opponent_deck(3)
        .build();
    attack(&mut g, "Mind Bend");
    g
}

#[test]
fn mind_bend_confuses_the_defending_pokemon() {
    let g = mind_bend();
    assert_eq!(opp(&g).damage, 60);
    assert_eq!(opp(&g).cond.rotation, Rotation::Confused);
    assert!(g
        .log
        .iter()
        .any(|e| matches!(e, Event::Conditioned { player: 1, .. })));
    // Confusion has no Checkup effect; the opponent's turn starts.
    assert_eq!(g.current, 1);
    assert_eq!(g.decision().unwrap().prompt, Prompt::Main);
}

#[test]
fn a_confused_attack_flips_and_tails_costs_30_and_the_turn() {
    // Over many seeds, both outcomes happen and each follows the rulebook.
    let (mut heads, mut tails) = (0, 0);
    for seed in 0..40 {
        let mut g = mind_bend();
        g.reseed(seed);
        let before = flips(&g).len();
        attack(&mut g, "Spiky Hopper");
        let f = flips(&g)[before..].to_vec();
        assert_eq!(f.len(), 1, "one flip before attacking");
        if f[0] {
            heads += 1;
            // Spiky Hopper's 160 Knocks Out Munkidori (110 HP).
            assert!(g.log.iter().any(|e| matches!(
                e,
                Event::Damaged {
                    player: 0,
                    amount: 160,
                    ..
                }
            )));
            assert_eq!(g.decision().unwrap().prompt, Prompt::NewActive);
        } else {
            tails += 1;
            assert_eq!(opp(&g).damage, 90, "tails: 30 damage on itself");
            assert_eq!(me(&g).damage, 0, "tails: no attack");
            assert!(g
                .log
                .iter()
                .any(|e| matches!(e, Event::ConfusedAttackFailed { player: 1, .. })));
            assert_eq!(g.current, 0, "the turn ended");
        }
    }
    assert!(heads > 5 && tails > 5, "heads {heads}, tails {tails}");
}

#[test]
fn retreating_removes_conditions() {
    let mut g = mind_bend();
    act(&mut g, |_, a| matches!(a, Action::Retreat(_)));
    if g.decision().unwrap().prompt == Prompt::RetreatEnergy {
        let n = g.decision().unwrap().min;
        g.answer(&(0..n).collect::<Vec<_>>()).unwrap();
    }
    let benched = g.players[1]
        .bench
        .iter()
        .find(|s| g.info(s.top()).name == "Mega Lopunny ex")
        .unwrap();
    assert_eq!(benched.cond.rotation, Rotation::Upright);
}

fn conditioned(cond: &str) -> Game {
    let mut g = Board::default()
        .two_player()
        .active(FAN_ROTOM, &[])
        .bench(DUNSPARCE, &[])
        .deck(&[COLORLESS, COLORLESS, COLORLESS])
        .opponent_active(BUNEARY, &[COLORLESS, COLORLESS])
        .opponent_bench(DUNSPARCE)
        .opponent_deck(3)
        .build();
    inflict(&mut g, 1, cond);
    g
}

fn end_turn(g: &mut Game) {
    act(g, |_, a| matches!(a, Action::EndTurn));
}

#[test]
fn poison_places_one_counter_each_checkup() {
    let mut g = conditioned("poisoned");
    end_turn(&mut g);
    assert_eq!(opp(&g).damage, 10);
    assert!(opp(&g).cond.poisoned);
    end_turn(&mut g);
    assert_eq!(opp(&g).damage, 20);
}

#[test]
fn burn_places_two_counters_then_flips() {
    for seed in 0..20 {
        let mut g = conditioned("burned");
        g.reseed(seed);
        end_turn(&mut g);
        assert_eq!(opp(&g).damage, 20);
        let heads = *flips(&g).last().unwrap();
        assert_eq!(opp(&g).cond.burned, !heads);
    }
}

#[test]
fn asleep_blocks_attacks_and_retreat_and_wakes_on_heads() {
    let mut woke = 0;
    for seed in 0..20 {
        let mut g = conditioned("asleep");
        g.reseed(seed);
        end_turn(&mut g);
        let heads = *flips(&g).last().unwrap();
        let asleep = opp(&g).cond.rotation == Rotation::Asleep;
        assert_eq!(asleep, !heads);
        let acts = g.decision().unwrap().options.clone();
        let can = acts.iter().any(|o| {
            matches!(
                o,
                tcg_rules::Opt::Action(Action::Attack(_) | Action::Retreat(_))
            )
        });
        assert_eq!(can, !asleep);
        woke += usize::from(!asleep);
    }
    assert!(woke > 3 && woke < 17);
}

#[test]
fn paralysis_lasts_through_the_owners_next_turn() {
    // Paralyzed during player 0's turn: still Paralyzed for player 1's turn,
    // recovers at the Checkup after it.
    let mut g = conditioned("paralyzed");
    end_turn(&mut g);
    assert_eq!(g.current, 1);
    assert_eq!(opp(&g).cond.rotation, Rotation::Paralyzed);
    let acts = g.decision().unwrap().options.clone();
    assert!(!acts.iter().any(|o| matches!(
        o,
        tcg_rules::Opt::Action(Action::Attack(_) | Action::Retreat(_))
    )));
    end_turn(&mut g);
    assert_eq!(opp(&g).cond.rotation, Rotation::Upright);
}

#[test]
fn checkup_knock_outs_give_prizes_and_can_win() {
    let mut g = Board::default()
        .two_player()
        .active(FAN_ROTOM, &[])
        .prizes(1)
        .deck(&[COLORLESS])
        .opponent_active(BUNEARY, &[])
        .opponent_damage(60)
        .opponent_bench(DUNSPARCE)
        .opponent_deck(3)
        .build();
    inflict(&mut g, 1, "poisoned");
    end_turn(&mut g);
    assert!(g
        .log
        .iter()
        .any(|e| matches!(e, Event::KnockedOut { player: 1, .. })));
    assert_eq!(g.outcome, Some(Outcome::Winner(0)));
}

#[test]
fn evolving_removes_conditions() {
    let mut g = Board::default()
        .two_player()
        .active(BUNEARY, &[])
        .hand(&[LOPUNNY])
        .opponent_active(DUNSPARCE, &[])
        .opponent_deck(3)
        .build();
    inflict(&mut g, 0, "poisoned");
    inflict(&mut g, 0, "asleep");
    act(&mut g, |_, a| matches!(a, Action::Evolve(..)));
    assert_eq!(me(&g).cond, Default::default());
}

#[test]
fn pokemon_center_lady_heals_60_and_removes_conditions() {
    let mut g = Board::default()
        .two_player()
        .active(LOPUNNY, &[])
        .damage(100)
        .hand(&[PCL])
        .opponent_active(DUNSPARCE, &[])
        .opponent_deck(3)
        .build();
    inflict(&mut g, 0, "burned");
    inflict(&mut g, 0, "confused");
    play(&mut g, "Pokémon Center Lady");
    if g.decision().unwrap().prompt == Prompt::HealTarget {
        choose_slot(&mut g, "Mega Lopunny ex");
    }
    assert_eq!(me(&g).damage, 40);
    assert_eq!(me(&g).cond, Default::default());
}
