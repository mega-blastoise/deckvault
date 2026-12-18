# Game engine: research and design

Status: **proposal for review**. Nothing here is built yet. It ends in a list of
decisions to make before code is written.

## 1. Why a new engine

The engine exists to answer the questions a competitive player asks while
preparing for an event. The coach (johto-coach in KiroCrew) can't answer them
with single-card odds alone:

- How often does this list set up its plan by turn 2, going first and going
  second?
- What does a swap such as −1 Hilda / +1 Ultra Ball change, measured on the same
  shuffles?
- How do key pieces getting prized, or a missing evolution line, affect the
  game?
- Against a given meta deck, where does the game swing, and how does the
  matchup compare with what tournament results say?

### What `@pokemon/engine` is today

`@pokemon/engine` (`packages/@engine`) is a TypeScript full-game simulator,
about 14k lines, with random and greedy AI players.

| Finding                                                                                                                                       | Consequence                                                                   |
| --------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| Card effects are hand-written per card in a registry (`lib/effects/*`, about 200 trainer registrations).                                      | Coverage grows one card at a time.                                            |
| None of the Pokémon, special Energy or two of the Trainers in a current Cup list are implemented (Mega Lopunny ex / Dudunsparce, 2026-12-12). | Win rates for real decks would be silently wrong.                             |
| It reads its own copy of a card database (`database/pokemon-data.sqlite3.db`, Aug 2026, legacy schema).                                       | It duplicates tcg-data and drifts from it. It also has its own legality code. |
| The AI is random or greedy one-ply, with full visibility of state.                                                                            | Matchup numbers would reflect the bots, not the decks.                        |
| The planned consumers (`.claude/specs/simulation-platform`) are the deckvault.gg web app and web workers.                                     | That web stack is retired in Phase E. The consumer is now Johto.              |

The decision to make is whether to extend it or rebuild on the lessons below.
This document proposes rebuilding. §9 says what to keep.

## 2. Prior art

| Project                                                              | What it is                                                | License       | Take                                                                                                                                                                            |
| -------------------------------------------------------------------- | --------------------------------------------------------- | ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [deckgym-core](https://github.com/bcollazo/deckgym-core)             | Rust engine for Pokémon TCG Pocket; powers deckgym.com    | **AGPL-3.0**  | Closest analogue. Study it; **do not copy code** into this repo.                                                                                                                |
| [ryuu-play](https://github.com/keeshii/ryuu-play)                    | TypeScript simulator for the physical TCG (older formats) | MIT           | Good model for continuous effects and player choices. The author doesn't intend to port all cards.                                                                              |
| [Forge](https://github.com/Card-Forge/forge/wiki/Card-scripting-API) | Magic: The Gathering rules engine                         | GPL-3.0       | Mature case for describing cards in data: plain-text card scripts interpreted by the engine, added without recompiling ([overview](https://cgomesu.com/blog/forge-xmage-mtg/)). |
| [SabberStone](https://github.com/rnilva/SabberStone)                 | Hearthstone simulator (C#); the linked fork is AGPL-3.0   | AGPL-3.0      | A generated test per card. It became the platform for the IEEE Hearthstone AI competition ([paper](https://arxiv.org/abs/1906.04238)).                                          |
| [TCG ONE](https://github.com/axpendix/tcgone-engine-contrib)         | Pokémon TCG simulator                                     | Engine closed | Only the card scripts are public.                                                                                                                                               |

What the two codebases we read in full show (deckgym-core at `f5e3bb1`,
2026-12-16; ryuu-play at `9cd20b6`, 2026-06-18):

**deckgym-core**

- **Effects are keyed by card text.** A map goes from an effect's text to a
  `Mechanic` enum value with parameters, e.g. `DiscardTopSelfDeck { count: 2 }`.
  The map is generated from the card database and filled in by hand. Reprints
  and identical texts share one implementation. The README badge reports 3,340
  of 3,761 cards (88.8%) implemented.
- **Coverage is a first-class tool.** A `card_status` binary lists incomplete
  cards. Contributors are pointed at Claude Code to implement them
  (`CONTRIBUTING.md`).
- **Choices inside effects are actions.** Effects push pending choices onto a
  `move_generation_stack`. The next decision for whichever player must choose is
  generated from that stack. Bots, humans, search and external processes all
  answer the same `decision_fn(state, possible_actions)`.
- **Chance is explicit.** Effects return `Outcomes`: weighted branches with their
  coin paths. Expectiminimax can enumerate them, and MCTS can sample them.
- **Many players share one interface:** random, weighted random, attach-and-attack,
  evolution-rusher, value-function, expectiminimax, MCTS and an external
  JSON-lines bot protocol (`docs/bot-protocol.md`).
- **Its MCTS searches the true state.** It clones the full state, including the
  opponent's hand and deck order. That is perfect-information search and lets
  the bot see hidden information. We avoid this (§6).
- **Speed:** the README reports about 10,000 simulated games in roughly 3 s. That
  is the order of magnitude search-based play needs.
- **Tests run at the game-API level**, grouped as engine, mechanics, cards and
  regressions (`TESTING.md`).

**ryuu-play**

- **Every rule query goes through an effect pipeline.** Each card is given each
  effect (`reduceEffect`), and in-play cards can modify it. Queries such as
  `CheckHpEffect`, `CheckRetreatCostEffect`, `CheckAttackCostEffect` and
  `CheckProvidedEnergyEffect`, and attack steps such as `DealDamageEffect` and
  `PutDamageEffect`, all flow through it. This is how Tools, Stadiums and
  passive Abilities change numbers without special cases in the core.
- **Player choices are typed prompts.** Examples: `ChooseCardsPrompt` with a
  filter and min/max, `ChoosePokemonPrompt` and `ShuffleDeckPrompt`. Card code is
  a coroutine that yields prompts. That reads naturally, but it ties card logic
  to the runtime.
- **The bot scores tactics** (`simple-bot`): per-action tactics plus a weighted
  board score.

**Research on generating card effects and on search**

- Writing card effects from card text with a model has been tried against a
  large engine API ([Card2Code / XMage](https://www.researchgate.net/publication/370625306_Code_Generation_for_Collectible_Card_Games_with_Complex_APIs)).
  A hobbyist model was trained on Forge's roughly 18k scripted cards
  ([ForgeScribe](https://slightlymagic.net/forum/viewtopic.php?f=52&t=22473)).
  Both point the same way: generate into a constrained target that can be
  checked, then test.
- Hidden information: information-set Monte Carlo tree search (ISMCTS) builds one
  search tree across sampled hidden states and outperforms searching single
  determinized states as if they were known
  ([Cowling, Powley and Whitehouse 2012](https://eprints.whiterose.ac.uk/75048/1/CowlingPowleyWhitehouse2012.pdf);
  [Whitehouse thesis](https://etheses.whiterose.ac.uk/id/eprint/8117/1/Feb%2016%20-%20FINAL.pdf)).

## 3. Principles

1. **Correct before broad.** A card is unimplemented until it passes its tests.
   An unimplemented card is never silently treated as blank. A simulation names
   the cards it couldn't run and refuses, or flags, results that depend on them.
2. **One source for cards and legality.** Card data comes from `@johto-ai/tcg-data`
   (the same snapshot Johto loads). Legality comes from Johto's validator. The
   engine has no card database and no legality code of its own.
3. **Deterministic and replayable.** The same decks, seed and players always give
   the same game. Every game can be exported as a replay.
4. **Hidden information stays hidden.** Players see an observation, never the
   state. Search samples hidden zones consistently with what the player knows.
5. **Every number carries its context:** sample size, confidence interval, card
   coverage, and which player models were used.
6. **Calibrate against reality.** Simulated matchups are compared with the
   tournament records in competitive-tcg-data, whose field results are already
   available through `matchup_stats`. Large gaps are bugs in the cards or the
   bots until shown otherwise.

## 4. Architecture

Proposed as a Rust library in this repo. Johto (`apps/mcp-server`, Rust) uses it
directly. §10 covers the language and placement decision.

```
crates/
  tcg-rules/     rules core: state, zones, turn structure, actions, decisions, chance
  tcg-effects/   effect language, its interpreter, continuous-effect queries, escape hatch
  tcg-cards/     card effect definitions (data) keyed to tcg-data, with per-card tests
  tcg-players/   goldfish, scripted, heuristic and ISMCTS players behind one interface
  tcg-sim/       runners: setup simulation, paired comparison, matchups, replays
apps/mcp-server  Johto: new tools call tcg-sim
```

### 4.1 State

- **Zones** for each player: deck, hand, prizes, discard, Active, Bench (up to 5;
  more with some effects) and Lost Zone. Stadium is shared. Each card in a game
  is a `CardInstance { id, card_ref }`. `card_ref` points at the tcg-data
  printing, and effect behavior is looked up by card identity.
- **In play:** each in-play Pokémon is a stack. The evolution chain, attached
  Energy and Tools, damage counters, Special Conditions and markers live on it.
- **Turn history:** an append-only event log for the turn and the game. Effects
  ask it questions rather than keeping bespoke flags. Mega Lopunny ex's Gale
  Thrust ("If this Pokémon moved from your Bench to the Active Spot this turn")
  is answered from the log, not from a `moved_this_turn` field.
- **Cheap to clone** for search: small vectors and integer ids rather than shared
  references.
- **Invariant checks after every action in debug builds:** 60 cards per player
  are conserved across zones, at most 6 prizes, one Active, Bench size, and no
  card in two zones.

### 4.2 Actions, decisions and chance

- **Every choice is a decision.** The engine advances until it needs input, then
  returns `Decision { actor, kind, options }`. Options are concrete and
  enumerable. Kinds include choosing an action in the main phase, choosing
  cards from a zone, choosing a Pokémon, ordering cards and yes/no. This
  combines deckgym's pending-choice stack with ryuu-play's typed prompts, without
  coroutines in card code.
- **Effects are resumable step machines.** An effect is a sequence of steps.
  When a step needs a choice, the machine parks on the decision stack and
  continues when it is answered. This keeps card definitions as data (§4.3).
- **Chance nodes:** shuffles, coin flips and random selections go through one RNG
  interface. Small outcome sets such as coin flips can be enumerated with
  probabilities for expectimax. Shuffles are always sampled.

### 4.3 Effect language

Three layers, used in this order:

1. **Declarative effects (the large majority).** Typed building blocks with
   parameters, for example:
   - **Moving cards:** `search(zone=deck, filter, min, max, to=hand|bench, reveal)`,
     `draw(n | until hand = n)`, `discard(from, filter, n)`, `shuffle(zone)`,
     `put_bottom`, `look_top(n)`.
   - **In-play effects:** `attach(energy filter, from, to target)`,
     `move_energy`, `switch`, `heal`, `damage(target, amount)`,
     `place_counters`, `special_condition`, `prevent_next`.
   - **Values and conditions:** `count(zone, filter)` and `if(condition)`, plus
     `coin_flips(n)` with per-heads values and simple arithmetic.
   - **Targets:** `self`, `active`, `bench`, `any`, filtered by type, stage, name
     or rule box.
2. **Continuous effects as typed queries (ryuu-play's pattern).** Questions such
   as `hp`, `retreat_cost`, `attack_cost`, `provided_energy`,
   `damage_dealt`, `damage_taken`, `can_use_ability`, `can_play` and
   `weakness_applies` are answered by folding contributions from every active
   source: Tools, Stadium, Abilities and turn effects. The order is defined
   (printed value, then modifiers in rulebook order). Each source declares the
   queries it contributes to, so evaluation doesn't scan every card.
3. **Escape hatch.** A card whose text doesn't fit implements a small Rust trait,
   with the same tests. Every use is listed in the coverage report, so a growing
   list shows where the language needs another building block.

**Keying and storage**

- Definitions are keyed by card name plus normalized text, so reprints share
  one definition. The tcg-data snapshot has 20,635 printings but only 4,450
  distinct names.
- They are stored as data files in `tcg-cards`, one file per card, checked by a
  schema at build time.
- An unknown building block, or a parameter of the wrong type, fails the build.
  It never fails during a game.

### 4.4 Effect authoring with models

```
tcg-data card text ──► draft definition (model) ──► schema check ──► per-card tests ──► review ──► implemented
                              ▲                                         │
                              └──────────── failure feedback ───────────┘
```

- The model drafts the definition from the card's text. It also drafts tests
  from the text and from official rulings where they exist: a board, an action,
  and the expected state.
- A card counts as **implemented** only when its tests pass and a person has
  reviewed them. Unreviewed drafts are **provisional** and reported as such.
- A coverage tool (as in deckgym's `card_status`) reports per deck and per format
  which cards are implemented, provisional, escape-hatch or missing.
- Card text is the specification. Behavior not on the card comes from the
  rulebook and rulings, recorded as rule tests in `tcg-rules`, never patched
  into one card.

### 4.5 Players

All players implement one interface: `decide(observation, decision) -> option`.

| Tier | Player                     | Used for                                                                                                                                                     |
| ---- | -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 0    | **Goldfish** (no opponent) | Setup simulation: plays your own turns 1–3 toward stated goals. Needs only card movement and search effects. **Ships first.**                                |
| 1    | **Scripted**               | A deck "plan" from the coach (priorities such as "bench Buneary, evolve, attack with Gale Thrust"), for stable comparisons.                                  |
| 2    | **Heuristic**              | One-ply search over a board evaluation, like ryuu-play's tactics and score.                                                                                  |
| 3    | **ISMCTS**                 | Matchup simulation. Hidden zones are re-sampled each iteration consistent with the observation: known cards, revealed cards, counts. Chance comes from §4.2. |
| —    | **External**               | JSON-lines protocol, as in deckgym, so other bots (including a model as a player) can be tried without changing the engine.                                  |

How bot strength is judged:

- a ladder of players against each other;
- for matchup results, calibration against tournament matchup records (§3.6).

### 4.6 Johto tools

| Tool               | Input                                    | Output                                                                                                                                    |
| ------------------ | ---------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `simulate_setup`   | deck, goals, first/second, N, seed       | Goal success rates by turn with confidence intervals; mulligans; prized-piece rates; the cards that block the goal most often; coverage.  |
| `compare_setup`    | two deck versions, goals, N, seed        | Paired comparison on identical shuffles: difference per goal with an interval, and which changes drove it.                                |
| `simulate_matchup` | deck vs archetype list, player models, N | Win rate with an interval, results going first and second, prize pacing, how games ended, calibration against the field record, coverage. |
| `replay_game`      | a seed from a previous run               | A turn-by-turn log of one game for the coach to explain.                                                                                  |

Goals are written in a small query language over the turn-history log, e.g.
`by_turn(2): in_play("Mega Lopunny ex") and active_energy >= 1`. The coach
writes them from the player's plan for the deck.

## 5. Validation

| Layer       | Check                                                                                                                                           |
| ----------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| Invariants  | Card conservation, zone sizes, and turn-structure legality after every action (debug builds and in CI).                                         |
| Rules       | Rulebook scenarios: setup and mulligans, first-turn restrictions, evolution timing, weakness/resistance order, checkup order, prizes, deck-out. |
| Cards       | Per-card tests at the game-API level (deckgym's convention). A card isn't implemented without them.                                             |
| Regressions | Every bug found in a replay becomes a test.                                                                                                     |
| Fuzzing     | Random legal games across many seeds must never violate an invariant or reach a state with no legal decision.                                   |
| Setup math  | Goldfish results for no-search goals must match the hypergeometric odds from `analyze_deck_probability` within tolerance.                       |
| Calibration | Simulated matchups against tournament matchup records, reported and never tuned to match.                                                       |

## 6. Hidden information

The interface makes it impossible to peek:

- `decide` receives an `Observation`.
- The observation contains only:
  - the player's own hand;
  - public zones;
  - counts of hidden zones;
  - cards revealed during play, including which revealed cards are still in a
    hidden zone (e.g. a Pokémon searched and shown).

Search players sample hidden states consistent with the observation and
whatever the opponent's decklist reveals, as ISMCTS requires. deckgym's MCTS
searches the true state; that is the behavior to avoid.

## 7. Scope

- **Format:** current Standard only, as tcg-data and Johto define it. Not Expanded,
  not older formats.
- **Benchmark card set:** the player's decks plus the meta archetypes they prepare
  for. At the time of writing that is Mega Lopunny ex / Dudunsparce, Dragapult,
  Festival Lead, Hydrapple/Ogerpon, Slowking, Mega Rayquaza, N's Zoroark and
  Talonflame Dusknoir. The list is derived from competitive-tcg-data's most
  played archetypes, so it moves with the meta.
- **Out of scope:**
  - any web UI (Fieldnotes may show results later);
  - online play;
  - an Expanded card pool.

## 8. Plan

Each phase ends in a demonstrable result and a go or no-go.

| Phase                        | Work                                                                                                                                                                                                                                                                                     | Exit criteria                                                                                                                         |
| ---------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| **0. Spikes** (1–2 sessions) | (a) Count the distinct cards in the benchmark decks and write the effect language for them on paper and count escape-hatch cards. (b) Model-draft definitions and tests for 30 of them and measure the first-pass test rate. (c) A goldfish turn loop in Rust: measure games per second. | Escape hatch ≤ 15% of cards; first-pass rate known; ≥ 10k goldfish games per second. Otherwise revisit §4.3 or the language choice.   |
| **1. Setup simulation**      | Rules core for setup and your own turns, card-movement building blocks, the benchmark decks' search, draw and evolution cards, goals, `simulate_setup` and `compare_setup` in Johto.                                                                                                     | Mega Lopunny list's setup rates reported with intervals; agree with hypergeometric odds where applicable; all used cards implemented. |
| **2. Full rules**            | Attacks, damage pipeline, continuous effects, conditions, checkup, prizes, KOs, win conditions; scripted and heuristic players; replays; fuzzing in CI.                                                                                                                                  | All benchmark decks fully implemented; 1M fuzzed games with no invariant violations.                                                  |
| **3. Matchups**              | ISMCTS player, `simulate_matchup`, calibration report against competitive-tcg-data.                                                                                                                                                                                                      | Calibration reviewed with the player; known gaps documented.                                                                          |
| **4. Retire the old engine** | Delete `packages/@engine` and its database, and close or rewrite `.claude/specs/simulation-platform` (part of Phase E).                                                                                                                                                                  | No consumers remain.                                                                                                                  |

## 9. What to keep from `@pokemon/engine`

- Its types and test cases for rules behavior (setup, checkup, combat) as a
  checklist for `tcg-rules` tests. They are ported, not reused as code.
- `simulation/opening.ts` metrics as the starting set of setup statistics.
- Nothing from `adapter.ts`, `database/` or its legality functions (§3.2).

## 10. Decisions needed

1. **Language and placement.** Proposed: Rust crates in this repo, used by Johto
   directly.
   - The alternative is a TypeScript engine as its own MCP server, reusing
     today's toolchain.
   - Rust's case: search needs about 10k games per second or more (deckgym's
     numbers suggest that's reachable in Rust), Johto is already Rust and already
     loads tcg-data, and there is one server to run.
2. **Effect data format.** Proposed: one TOML (or RON) file per card, with a
   schema. The alternative is Rust builder code. Data is easier to generate,
   diff and review; code is easier to type-check. The Phase 0 spike decides.
3. **Cargo workspace.** Johto is a single package today (`apps/mcp-server`).
   Proposed: a root Cargo workspace with `crates/*` plus `apps/mcp-server`.
4. **Public or private.** deckvault is public, so card effect files derived from
   card text would be public too. Card text is already public in tcg-data, but
   confirm this is acceptable.
5. **Licenses.** No code is taken from AGPL or GPL projects (deckgym-core,
   SabberStone, Forge). ryuu-play is MIT and may be adapted with attribution.
   The design above takes ideas only.

## Sources

- deckgym-core: <https://github.com/bcollazo/deckgym-core> (read at `f5e3bb1`; README, CONTRIBUTING, TESTING, `docs/bot-protocol.md`, `src/actions`, `src/players`, `src/state`)
- deckgym-core fork with mapping generators: <https://github.com/DoctorFun7/deckgym-core>
- ryuu-play: <https://github.com/keeshii/ryuu-play> (read at `9cd20b6`; `packages/common/src/store`, `packages/sets`, `packages/simple-bot`)
- Forge card scripting API: <https://github.com/Card-Forge/forge/wiki/Card-scripting-API>
- Forge and XMage overview: <https://cgomesu.com/blog/forge-xmage-mtg/>
- TCG ONE card implementations: <https://github.com/axpendix/tcgone-engine-contrib>
- PlayPokemonCards: <https://github.com/SahilBamb/PlayPokemonCards>
- pokemon-tcg-sim: <https://github.com/elknhns/pokemon-tcg-sim>
- Code generation for collectible card games: <https://www.researchgate.net/publication/370625306_Code_Generation_for_Collectible_Card_Games_with_Complex_APIs>
- ForgeScribe: <https://slightlymagic.net/forum/viewtopic.php?f=52&t=22473>
- Hearthstone AI competition (SabberStone): <https://arxiv.org/abs/1906.04238>
- Cowling, Powley and Whitehouse, _Information Set Monte Carlo Tree Search_ (2012): <https://eprints.whiterose.ac.uk/75048/1/CowlingPowleyWhitehouse2012.pdf>
- Whitehouse, PhD thesis (2014): <https://etheses.whiterose.ac.uk/id/eprint/8117/1/Feb%2016%20-%20FINAL.pdf>
