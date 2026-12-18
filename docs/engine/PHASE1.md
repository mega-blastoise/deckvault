# Phase 1 progress

Phase 1 of [DESIGN.md](./DESIGN.md) §8: setup simulation. This log records
each batch of work. The plan and exit criteria are in
[PHASE0.md](./PHASE0.md), "Phase 1 next steps".

## Batch 1: cards for a Mega Lopunny ex list

19 definitions, all `provisional`:

- Buneary, both Dunsparce printings, Dudunsparce ex;
- Lillie's Clefairy ex, Mew ex, Munkidori, Stunfisk, Shaymin, Psyduck,
  Genesect;
- Prism Energy, Mist Energy;
- Air Balloon, Hero's Cape, Wally's Compassion, Battle Cage, Boss's Orders
  (Ghetsis), Special Red Card.

### Engine changes

- **Continuous effects** (DESIGN.md §4.3, layer 2):
  - HP and Retreat Cost changes from Tools;
  - "can use the attacks of your Benched Pokémon" (a new `CopiedAttack`
    action);
  - Energy that provides something else on a Basic Pokémon (Prism Energy).
- **New steps:**
  - damage per counted thing (`damage_per`), counting Benched Pokémon or
    Pokémon in play;
  - `heal`;
  - `return_attached_energy`;
  - optional switching ("You may switch").
- **Opponent-only text.** Text that only acts on the opponent is marked
  `needs = "opponent"`. Goldfish games skip it, since it can't change them,
  and the coverage report flags it. The card counts as provisional, not
  partial. Phase 2 must implement this text before two-player games are
  trusted.
- **Fix:** the invariant check didn't count a Stadium in play, so playing
  any Stadium under invariant checks failed. No Phase 0 test played one.
- **Goldfish player:**
  - never plays a Trainer that can't change a goldfish game (Boss's Orders,
    Special Red Card, Battle Cage, Wally's Compassion with nothing to heal);
  - uses the effective Retreat Cost;
  - scores copied attacks.

### Results

| Measure                                   | Result                                                                |
| ----------------------------------------- | --------------------------------------------------------------------- |
| Tests written before the definitions      | 24                                                                    |
| Passing on the first run                  | 23 of 24. The failure was the Stadium invariant bug, not a definition |
| Deliberate errors caught (mutation check) | 6 of 7, then 7 of 7                                                   |

The tests were written from the card text before any definition existed, but
by the same model in the same session that extended the engine. They are
blind to the definitions, not independent of the author.

The missed mutation counted only your own Bench for Lillie's Clefairy ex
("both yours and your opponent's"). A goldfish opponent has no Bench, so the
tests couldn't tell the difference. A test now puts Pokémon on the opponent's
Bench.

Tests: 89, all passing.

### Open rulings

- **Wally's Compassion:** can it be played when no Mega Evolution Pokémon ex
  has damage? The engine allows it if one is in play.
- **Munkidori:** Adrena-Brain's Darkness Energy condition isn't checked yet.
  This only matters once the ability's effect is implemented.

### Still to do for this list

- Psyduck's Damp (partial).
- The opponent-only text on nine cards, in Phase 2.
- A scripted player that follows a deck plan. The generic goldfish heuristic
  rarely sets up Mew ex or the move to the Active Spot that Gale Thrust
  needs.

## Batch 2: scripted player

The scripted player (tier 1 in DESIGN.md §4.5) follows a deck plan the player
writes, and falls back to the goldfish heuristics wherever the plan says
nothing.

### Plan format

A TOML file. Lists are in priority order, and every name must be a card in
the deck, so typos are errors.

| Key          | Meaning                                                                                                                                        |
| ------------ | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| `start`      | Basics to start in the Active Spot. Without one, the player starts the plan Pokémon with the lowest Retreat Cost.                              |
| `bench`      | Pokémon to have in play, with counts. An evolved Pokémon still counts as its earlier stages. Unlisted Pokémon are never benched.               |
| `evolve`     | Evolutions to make. Unlisted ones are never made.                                                                                              |
| `energy_to`  | Pokémon that get Energy. A name covers what it evolves from. The player also puts Energy on the Active to pay a retreat into a ready attacker. |
| `reserve`    | Energy cards limited to certain Pokémon.                                                                                                       |
| `tools`      | Which Pokémon each Tool goes on.                                                                                                               |
| `supporters` | Supporters to play. Unlisted ones are never played.                                                                                            |
| `never`      | Cards never played or searched for.                                                                                                            |

### Running it

```sh
goldfish --deck list.txt --plan plan.toml \
  --goal "damage:230" \
  --goal "board:Mega Lopunny ex with 1 energy & Dunsparce>=2"
goldfish --deck list.txt --plan plan.toml --trace 7   # every decision of game 7
```

Goal kinds:

- `in_play:NAME`: NAME was in play at some point by the turn.
- `damage:N`: an attack did at least N damage.
- `ability:NAME`: you used the Ability.
- `board:...`: requirements on your board, checked at your last decision of
  each turn rather than accumulated.
- `prized:NAME>=N`: at least N copies of NAME are among your Prize cards.

A `board:` goal checks your board at your last decision of each turn.
`--trace` prints the board, the hand and the choice for every decision in
one game, so you can check the player follows your plan.

### Fixes found by tracing games

- **Attack choice** compared printed damage, so a Pokémon that had just moved
  to the Active Spot used Spiky Hopper (160) over Gale Thrust (230). It now
  compares actual damage. The damage estimate also applied the "moved to the
  Active Spot this turn" bonus only hypothetically, never when the Pokémon
  had actually moved.
- **Goldfish player:** it now plays a Stadium when one of the deck's attacks
  needs a Stadium in play (Fan Rotom's Assault Landing). Batch 1 had it never
  play Battle Cage.
- **Scripted player:**
  - searches count cards already picked (Fan Call took three Dunsparce for a
    plan wanting two);
  - Energy is attached after evolving, Items and Supporters, so it lands on
    the Pokémon the turn ends up needing.

Plan rules added while reviewing a real plan with its player:

- `avoid_start`: Basics never to start in the Active Spot unless there is no
  other.
- a `pivot` Tool target: the Active Pokémon when it has a Retreat Cost and
  isn't the main attacker.
- `first_turn_attack`: an attack on turn 1 going second, only when a Stadium,
  named cards and spare Energy are in hand.
- Supporter choice between a search Supporter and a draw Supporter. A search
  Supporter takes the evolution that no Item in hand can find.

Prize math can't be measured without an opponent, which is Phase 2. A
goldfish game can still report damage thresholds that stand in for
knockouts, and which cards are prized.

25 tests cover the plan rules and these fixes. A mutation check of three of
the fixes caught all three.

## Batch 3: paired comparisons

`goldfish --deck A.txt --compare B.txt` plays both lists on the same seeds
and reports, for each goal and turn, B's rate minus A's with a 95%
interval on the paired difference. The second list is aligned to the first
card by card, so a shared seed gives both the same shuffle, with only the
swapped cards in different places. Because the shuffles are shared, a one-card
swap that moves a goal by one percentage point is measurable in 40,000 games.

`--compare-plan <plan>` (with `--plan`) compares two plans for the same
list the same way, and can be combined with `--compare` to change both. Board
goals can require a Tool (`board:Genesect with tool`).

A comparison only measures what a game with no opponent can see. A swap that
adds a card whose effect only acts on the opponent (Eri, Boss's Orders)
measures the setup cost of the card it replaces, not the new card's value.
The output notes this for such cards.

Eri is now defined: its text only acts on the opponent.
