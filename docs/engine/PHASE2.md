# Phase 2: full rules

Phase 2 turns goldfish games into two-player games (DESIGN.md §8). Its
exit criteria: all benchmark decks fully implemented, and a million fuzzed
games with no invariant violations. It lands in slices, each with rule tests
against the rulebook.

## Slice 1: damage, Knock Outs and Prize cards

From the 2026 web rulebook (attacking, p.13; damage order, p.20; winning,
p.21):

- An attack's damage goes on the opponent's Active Pokémon. The damage
  includes the attacker's own modifiers (steps 1–2). Weakness (×2) applies
  next, then Resistance (−N). Nothing is placed if the result is 0 or less.
  Weakness and Resistance use the attacking Pokémon's type and the Defending
  Pokémon's top card. Every Weakness in the Standard-era data is ×2.
- After the attack, every Pokémon in play whose damage reaches its HP
  (including HP from Tools such as Hero's Cape) is Knocked Out. It and its
  attached cards go to the discard pile.
- The opponent takes Prize cards: 3 for a Mega Evolution Pokémon ex (and
  VMAX, TAG TEAM, V-UNION), 2 for other ex (and EX, GX, V, VSTAR), and 1
  otherwise, never more than they have left. The cards go to their hand.
- The player whose Active Pokémon was Knocked Out chooses a new one before
  the turn passes.
- Win conditions are counted for both players at once: taking your last
  Prize card, and the opponent having no Pokémon to put in the Active Spot.
  More ways wins; an equal nonzero count is `Outcome::Tie`, which the
  rulebook settles with a tiebreaker game.

New events: `Damaged`, `KnockedOut`, `TookPrizes`. Goldfish games are
unchanged, because the goldfish opponent has no Pokémon to hit.

Not yet in this slice: effects on the Defending Pokémon (step 5), damage
to Benched Pokémon, and damage counters placed by effects.

## Slice 2: Special Conditions and Pokémon Checkup

From the rulebook (Pokémon Checkup, p.14; Special Conditions, p.15–16):

- Asleep, Confused and Paralyzed turn the card, so only the latest one
  applies. Poisoned and Burned use markers and stack with them.
- Asleep and Paralyzed Pokémon can't attack or retreat. Switch effects
  still move them.
- A Confused Pokémon flips before attacking. On tails the attack doesn't
  happen, the Pokémon takes 30 damage, and the turn ends.
- Pokémon Checkup runs between turns for both players, in the order
  Poisoned (10 damage), Burned (20 damage, then heads recovers), Asleep
  (heads recovers), Paralyzed (recovers after its owner's next turn). Knock
  Outs and Prize cards follow, and a new Active is chosen before the next
  turn starts.
- Going to the Bench or evolving removes all Special Conditions.
- Damage from Confusion and Checkup ignores Weakness and Resistance.

Effect language: `inflict { condition, who }` on `who`'s Active Pokémon,
and `recover` for the previous step's target. Coin flips use the game's
seeded RNG and log `CoinFlip`. Cards: Munkidori's Mind Bend (Confused) and
Pokémon Center Lady.

Not yet: effects that make Pokémon immune to Special Conditions (Festival
Grounds), Pecharunt ex's Subjugating Chains, and Abilities that act during
Checkup.
