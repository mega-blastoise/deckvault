# Phase 0 results

Phase 0 of [DESIGN.md](./DESIGN.md) §8: three spikes that test the design before
we commit to it. Decision 1 (§10) is made: **Rust**. The spike code is in
[`crates/`](../../crates).

| Spike                                                             | Target                           | Result                                                                                                                                          | Met?                                     |
| ----------------------------------------------------------------- | -------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------- |
| (a) Does the effect language fit?                                 | At most 15% need Rust            | 5 of 152 benchmark effects (3.3%) need Rust                                                                                                     | Yes                                      |
| (b) How often do drafted definitions pass their tests first time? | Measure it                       | 30 of 30 definitions, 45 of 45 tests passed on the first run; a mutation check caught 2 of 3 deliberate errors before one test was strengthened | Measured, but not independent; see below |
| (c) How fast are goldfish games?                                  | At least 10,000 games per second | About 27,000–29,000 three-turn games per second on one Apple M3 core                                                                            | Yes, with caveats                        |

**Recommendation: go to Phase 1**, with two changes to the process (see
"Changes for Phase 1").

## Sources

- The official Pokémon TCG rulebook, February 2026 edition (44 pages), read
  from `assets/asc_rulebook_en.pdf` in this repo. The newer edition at
  pokemon.com
  ([dlr_rulebook_en.pdf](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/trading-card-game/rulebook/dlr_rulebook_en.pdf))
  blocks automated downloads, so it still needs to be compared by hand. The
  rules the spike relies on (setup, turn structure, first-turn limits,
  evolution, retreat, "up to" and searching, drawing past the end of the deck)
  rarely change between editions.
- tcg-data for card facts and text. Johto for legality.
- The prior art in DESIGN.md §2.

### Rules the rulebook settles for the engine

These live in the engine, so card definitions don't repeat them. Each has a
test in `crates/tcg-rules/tests/rules.rs`, named by page.

| Rule                                                                                                 | Page  |
| ---------------------------------------------------------------------------------------------------- | ----- |
| Setup: draw 7, mulligan until there's a Basic, Active, up to 5 Benched, then 6 Prizes                | 8, 18 |
| Draw at the start of every turn; you lose if you can't                                               | 10    |
| Bench holds 5                                                                                        | 10    |
| Evolve only Pokémon in play since the start of your turn, once per turn, never on your first turn    | 11    |
| One Energy attachment per turn                                                                       | 11    |
| One Supporter and one Stadium per turn; the first player plays no Supporter on their first turn      | 12    |
| Retreat once per turn, discarding Energy equal to the Retreat Cost                                   | 12    |
| The first player doesn't attack on their first turn                                                  | 13    |
| "Up to" allows 0 in attacks and at least 1 elsewhere; a search for an unspecified card must find one | 21    |
| Drawing past the end of the deck draws what is left and is not a loss                                | 21    |
| A player with no Pokémon in play loses                                                               | 8     |

Searching the deck for a kind of card may find nothing. The rulebook implies
this (p.21 makes an exception only for searches that don't specify a kind),
and the engine applies it to every filtered search of a hidden zone.

## What was built

- **`tcg-effects`: the effect language.** Card definitions are TOML, checked
  against a schema: unknown fields or steps are errors.
  - Steps: draw, draw until, shuffle hand into deck, search, search for one
    of each, look at the top, discard, held selection, attach, switch, evolve
    from hand, shuffle self into deck, damage modifiers, `if`, modes ("Choose
    1"), costs, `escape`, `todo`.
  - Conditions and filters cover what the 30 cards need.
- **`tcg-cards`: 30 definitions**, one file per card, embedded at build time.
  - Each definition carries the card's normalized text. A printing is covered
    only when its name and text match, so reprints share a definition
    automatically: both Ultra Ball printings in the fixtures do, despite
    whitespace differences in tcg-data.
  - Every definition is `provisional` until you review it.
- **`tcg-rules`: the rules core.**
  - **Catalog:** printed facts from tcg-data, matched to definitions, with a
    coverage level for every card: vanilla, implemented, provisional, partial
    or missing.
  - **State:** a turn-history event log. Gale Thrust's "moved from your Bench
    to the Active Spot this turn" is answered from the log.
  - **Decisions:** the engine advances until a choice is needed and returns a
    `Decision` with concrete options. Effects are step lists on a frame stack,
    so a choice inside an effect parks the stack until answered.
  - **Players** see an `Observation`, never the state.
  - **Invariants** are checked after every answer in tests.
- **`tcg-sim`:** a goldfish player, a random player for fuzzing, a coverage
  report, and the `goldfish` command with goal rates and 95% intervals.
- **64 tests:**
  - 45 card tests;
  - 12 rulebook tests;
  - coverage checks;
  - a hypergeometric check of opening hands and mulligan rates (40,000 deals);
  - 900 random-play fuzz games across three public lists;
  - a check that the same seed always gives the same game.
- **CI:** an `engine` job runs fmt, clippy and the tests.

The goldfish command runs against fixtures or the local tcg-data snapshot:

```sh
cargo run --release --manifest-path crates/Cargo.toml --bin goldfish -- \
  --deck crates/tcg-cards/fixtures/decks/dragapult-ex.txt --n 20000 --turns 3 \
  --goal "in_play:Dragapult ex" --goal "damage:200"
```

## Spike (a): does the effect language fit?

[CLASSIFICATION.md](./phase0/CLASSIFICATION.md) classifies every distinct
effect in the benchmark:

- 12 public archetype lists (the most common valid list for each top
  archetype in the last 90 days);
- one personal list.

Talonflame Dusknoir and Mega Rayquaza have no decklists in the catalog, so they
are not in it.

| Class                          | Cards | Share |
| ------------------------------ | ----- | ----- |
| Expressible now                | 37    | 24%   |
| Needs a planned building block | 110   | 72%   |
| Needs Rust (escape)            | 5     | 3.3%  |

The five escapes:

- Festival Lead on Dipplin, Goldeen and Seaking (attack twice);
- Spiritomb (quadruple damage counters);
- Area Zero Underdepths (bench size and discards when it leaves play).

The planned blocks most cards need:

- turn effects ("during your opponent's next turn", 17 cards);
- count amounts (12);
- placing damage counters (10);
- prevention (9);
- coin flips (7);
- damage to a chosen Pokémon (6).

Continuous queries (HP, Retreat, attack cost, provided Energy, has-Ability)
cover 13 more.

This is a classification by reading, not by implementing. Phase 2 confirms it.

## Spike (b): drafting definitions with tests

The 30 cards cover the search, draw and evolution effects the benchmark decks
use for setup. The model (Claude) drafted each definition and its tests from
the card text.

| Measure                                            | Result              |
| -------------------------------------------------- | ------------------- |
| Definitions that parsed and matched their printing | 30 of 30            |
| Card tests passing on the first run                | 45 of 45            |
| Deliberate errors caught (mutation check)          | 2 of 3, then 3 of 3 |

**The first-pass rate is not independent evidence.** The same model wrote the
engine, the definitions and the tests in one pass, so the tests share its
reading of the text.

The mutation check shows the risk. Raising Buddy-Buddy Poffin's HP limit from
70 to 80 passed every test, because no test deck had a Basic with 71–80 HP.
The test now includes Celebi (80 HP), and the mutation fails.

Ruling questions recorded in definitions' `notes`:

- **Crispin:** if only one Energy is found, it goes to the hand.
- **Naveen:** "can't use this card" is approximated by requiring a non-empty
  deck.
- **Brock's Scouting:** the mode is chosen before searching.

Also unsettled:

- whether attaching Energy from the hand by an effect triggers
  "when you attach this card from your hand";
- the common ruling that a card whose only effect can't happen can't be
  played. The engine applies it to Switch with no Bench and to Rare Candy with
  no target; the rulebook doesn't state it.

## Spike (c): throughput

`goldfish --n 20000 --turns 3`, release build, one thread:

| Deck                  | Going first | Going second |
| --------------------- | ----------- | ------------ |
| Dragapult ex (public) | 28,900/s    | 27,400/s     |
| Personal list         | 27,400/s    | 25,600/s     |

Caveats:

- Half or more of each deck's cards aren't implemented yet. Unimplemented
  Trainers are never played, so a fully implemented deck will be slower per
  game.
- Two-player games run the rules for both sides.
- Search players run many games per decision.

The roughly 3× margin over the target covers the first two. Search will need
to use all cores and stop cloning the full event log for every simulation.

### Check against exact odds

On 40,000 deals of the Dragapult list, two rates matched their exact
hypergeometric values within four standard deviations:

- the chance of Dreepy in the opening hand;
- the mulligan rate per hand.

DESIGN.md §5 calls for this check.

## What the spike found

- **tcg-data text needs normalizing before it's used as a key or as model
  input:**
  - Energy symbols are flattened ("ColorlessColorless less", "provides
    GrassGrass Energy");
  - some reminder text is mangled ("Pokémon V_atk");
  - reminder lines are present on some printings and missing on others;
  - whitespace differs between printings.

  The engine strips reminder lines and collapses whitespace. The symbol
  flattening should be fixed in tcg-data.

- **A player can lose to its own effect.** The goldfish player shuffled
  Dudunsparce away when it was the only Pokémon in play. The engine is right
  to call that a loss (now a rules test). The player no longer does it.
- **Results on real lists are not decision-grade yet.** On the personal list,
  32 of 60 cards are missing or partial, and the goldfish player's sequencing
  is crude. Its setup rates understate the deck, and the tool says so in its
  output.

## Changes for Phase 1

1. **Draft tests blind.** Tests for a card are drafted in a separate pass that
   sees the card text, the rulebook and rulings, but not the definition.
   Report the first-pass rate from that pass.
2. **Review tests, not definitions.** A person reviews each card's tests
   against the text. Passing reviewed tests is what makes a card
   `implemented` (DESIGN.md §4.4).

Also from the spike: **TOML data works** for every card so far (decision 2 in
§10), and nothing needed Rust builder code.

## Phase 1 next steps

1. Implement the remaining cards in the benchmark decks that matter for setup.
   For the personal list:
   - Buneary's Run Around;
   - Wally's Compassion;
   - Air Balloon, Hero's Cape and Battle Cage as continuous queries;
   - Mist and Prism Energy.
2. Goals as a small query language over the event log (DESIGN.md §4.6).
3. A scripted player that takes a deck plan from the coach.
4. Johto tools `simulate_setup` and `compare_setup`, using paired seeds for
   comparisons.
5. Settle decision 3: whether Johto joins the `crates/` workspace.
