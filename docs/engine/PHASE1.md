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
