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
to Benched Pokémon, and damage counters placed by effects (see slice 3).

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

## Slice 3: damage counters, Bench damage and their protections

- **Order of an attack** (rulebook p.20, F): effects before damage, then
  damage, then all other effects. Steps that compute damage (`add_damage`,
  `set_damage`, `damage_per`, conditionals) come first in a definition, and
  the first other step places the damage. Phantom Dive's 200 lands before
  its counters.
- **Damage counters from effects** (`place_counters`) are not damage:
  Weakness, Resistance and damage prevention don't apply. Targets: the
  opponent's Active Pokémon, 1 of their Pokémon, or their Benched Pokémon
  "in any way you like", with one choice per counter.
- **Attack damage to chosen Pokémon** (`damage_opponent_pokemon`): Weakness
  and Resistance apply only if the Active is chosen.
- **Moving counters** (`move_counters`): choose your Pokémon, how many (up
  to the maximum and to what it has), then the opponent's Pokémon.
- **Battle Cage** keeps the opponent's counters from attack and Ability
  effects off Benched Pokémon. Attack damage still lands. Moved counters
  still leave your Pokémon and vanish instead of landing (Rules Team,
  2026-01-22, via the Pokémon Rulings Compendium).
- **Flower Curtain** (Shaymin) prevents attack damage from the opponent's
  Pokémon to its owner's Benched Pokémon without a Rule Box. It does not
  stop damage counters.
- **Tera Pokémon** take no attack damage while on the Bench.
- Knock Outs are checked after every Ability and Trainer effect as well as
  after attacks, so counters placed by an Ability give Prize cards at once.

Conditions: `this_has_energy_type` (Energy that provides every type, such
as Prism Energy on a Basic Pokémon, counts) and `knocked_out_last_turn`.

Cards: Dragapult ex, Fezandipiti ex (new); Munkidori's Adrena-Brain,
Shaymin's Flower Curtain and Battle Cage (no longer placeholders).

Not yet: effects on the Defending Pokémon (step 5), Ability-blocking
(Psyduck's Damp), and counters on your own Pokémon from effects (see
slice 4 for the last two that landed).

## Slice 4: the Dragapult ex list

Every card in `fixtures/decks/dragapult-ex.txt` now has a definition.

- **Effects through the opponent's next turn** (`next_turn`): Item lock
  (Budew's Itchy Pollen), "prevent all damage from and effects of attacks
  done to this Pokémon" (Dunsparce's Dig), and "takes N less damage" after
  Weakness and Resistance (Genesect ex's Protect Charge, damage step 5).
  They apply during the next game turn only. Effects on a Pokémon end
  when it goes to the Bench or evolves (rulebook p.9).
- **Item lock** does not stop Pokémon Tools, Supporters or Stadiums: the
  2026 rulebook lists Tools as their own Trainer type ("You can play as
  many Item and Pokémon Tool cards as you like").
- **Prevented effects of attacks** cover damage, damage counters, Special
  Conditions and Energy removal from attacks.
- **Coin flips in effects** (`flip { heads, tails }`): Crushing Hammer, Dig.
- **Boss's Orders** (`switch { who = "opponent" }`): you choose 1 of the
  opponent's Benched Pokémon. It can't be played if they have none.
- **Energy removal** (`discard_opponent_energy`): you choose the Pokémon
  and the Energy.
- **Risky Ruins**: a Basic non-Darkness Pokémon put onto its owner's Bench
  during their turn, by playing it or by an effect such as Buddy-Buddy
  Poffin, takes 2 damage counters.
- **Rosa's Encouragement** (`more_prizes_than_opponent`, Stage 2 target),
  **Unfair Stamp** (`knocked_out_last_turn`), **Meowth ex's Tuck Tail**
  (`put_this_into_hand`, after the attack's damage).

## Slice 5: the Mega Lopunny ex list

The Mega Lopunny ex list has no missing, partial or opponent-pending cards.

- **ACE Nullifier** (Genesect): while it has a Tool attached, the opponent
  can't play ACE SPEC cards from their hand, including attaching an ACE
  SPEC Tool such as Hero's Cape. Cards put into play from elsewhere are
  not blocked (Pokémon Rulings Compendium). Prism Energy is not an ACE
  SPEC.
- **Fairy Zone** (Lillie's Clefairy ex): the opponent's Dragon Pokémon have
  Psychic Weakness, replacing any printed Weakness, applied ×2.
- **Mist Energy** prevents all effects of the opponent's attacks on its
  Pokémon: Special Conditions, damage counters, lingering effects and
  Energy removal. Damage is not an effect. Effects of attached Energy are
  now read with those of the Pokémon and its Tool.
- **Pouncing Trap** (Stunfisk): the Defending Pokémon can't retreat during
  the opponent's next turn and takes 100 more damage during your next
  turn, after Weakness and Resistance. `next_turn` gained `on = "defending"`
  and `during = "your_next_turn"`.
- **Special Red Card** (`hand_to_deck_bottom`): the opponent's hand goes to
  the bottom of their deck in random order; they draw 3 only if they had
  any cards.
- **Eri** (`discard_from_opponent_hand`): you choose up to 2 Item cards from
  the revealed hand. Tools are not Items.
- **Damp** (Psyduck): Abilities that Knock Out the Pokémon using them
  (`knock_out_this`) can't be used while any Pokémon in play has Damp.
  Dusclops and Dusknoir (Cursed Blast) are now defined. Under Battle Cage,
  Cursed Blast's counters can't land on a Benched Pokémon, but the user is
  still Knocked Out.

Goldfish: `Step::opponent_only` and `Continuous::opponent_only` now decide
which cards do nothing without an opponent, so goldfish games still skip
them now that they have real effects.

## Slice 6: two-player games

`versus` plays two decklists against each other to a result:

```sh
versus --a <list> --b <list> [--a-plan <plan>] [--b-plan <plan>] \
       [--db <tcg-data sqlite>] [--n 1000] [--seed 1] [--max-turns 60]
versus ... --trace N [--second]
```

- Each seed is played twice, once with each list going first, on the same
  shuffles. A's win rate is reported going first, going second and
  overall, with Wilson 95% intervals, plus ties, unfinished games (turn
  cap) and games stopped on unimplemented text.
- `--trace N` prints every decision: both boards (damage, Energy, Tool),
  Prizes and deck sizes, the Stadium, the chooser's hand and choice, and
  the attacks, damage, Knock Outs and Prizes in between. Damage counters
  placed by effects (Phantom Dive, Adrena-Brain) show on the boards, not as
  lines of their own.
- Both sides use the heuristic player unless a plan is given; a plan
  scripts the setup turns and falls back to the heuristic.

Heuristic player changes, found by reading traces:

- With an opponent in play, Trainers that act only on the opponent are
  played; gust effects only when the Active can Knock Out the target.
- Counter-placing choices skip targets Battle Cage protects.
- Energy is attached where it brings an attack closer to its cost, not
  wherever the Pokémon has fewer Energy than its largest cost (two Fire
  don't pay for Phantom Dive). Goldfish Dragapult ex reaches Phantom Dive
  by turn 3 17.4% of the time going first, up from 14.2%; the other
  fixture decks and plan-driven results are unchanged.

The heuristic player is a baseline, not a strong player: win rates
measure the decks as it plays them.
