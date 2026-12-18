# Phase 0 spike (a): benchmark card classification

Every distinct card effect in the benchmark decks (DESIGN.md §7), classified by reading its text.
Phase 2 checks this by implementing them.

- **now**: expressible with the spike's effect language (`crates/tcg-effects`). "done" means a definition and tests exist.
- **planned**: needs a building block DESIGN.md §4.3 already names but the spike doesn't implement (listed).
- **escape**: needs Rust (layer 3).

Benchmark: 13 decks (12 public archetype lists plus one personal list), 155 distinct non-Basic-Energy effects, 3 with no text. Of the 152 with text: **37 now (24%), 110 planned (72%), 5 escape (3.3%)**.

Planned building blocks by number of cards that need them:

- turn-effect: 17
- count: 12
- counters: 10
- prevent: 9
- coin-flips: 7
- damage-target: 6
- discard-energy: 5
- heal: 5
- trigger:damaged: 4
- switch-opponent: 4
- stadium action: 4
- query:provided-energy: 3
- prize-mod: 3
- query:retreat: 3
- copy-attack: 3
- query:has-ability: 3
- damage-self: 3
- move-energy: 3
- opponent-hand: 3
- target filter: 3
- query:hp: 2
- cond:ko-last-turn: 2
- special-condition: 2
- query:attack-cost: 2
- discard-stadium: 2
- self-ko: 2
- query:damage: 2
- trigger:benched: 2
- dest:deck: 2
- trigger:discarded-by-own-attack: 1
- return-to-hand: 1
- query:weakness: 1
- move-counters: 1
- query:can-play: 1
- return-energy: 1
- filter:ability-name: 1
- evolve-from-deck: 1
- cond:type-match: 1
- mill-opponent: 1
- energy-to-deck: 1
- attach any way you like: 1
- cond:opponent-active: 1
- dest:deck-top ordered: 1
- query:can-evolve: 1
- cond:prize-compare: 1
- query:special-conditions: 1
- cond:last-card: 1
- attach to several targets: 1
- query:tool-effects: 1
- ends turn: 1

| Card                        | Type    | Decks | Class   | Needs                                            |
| --------------------------- | ------- | ----- | ------- | ------------------------------------------------ |
| Telepathic Psychic Energy   | Energy  | 4     | now     | done                                             |
| Mist Energy                 | Energy  | 3     | planned | prevent                                          |
| Growing Grass Energy        | Energy  | 2     | planned | query:hp                                         |
| Boomerang Energy            | Energy  | 1     | planned | trigger:discarded-by-own-attack                  |
| Enriching Energy            | Energy  | 1     | now     | done                                             |
| Legacy Energy               | Energy  | 1     | planned | query:provided-energy, prize-mod                 |
| Prism Energy                | Energy  | 1     | planned | query:provided-energy                            |
| Spiky Energy                | Energy  | 1     | planned | trigger:damaged, counters                        |
| Fezandipiti ex              | Pokémon | 8     | planned | cond:ko-last-turn, damage-target                 |
| Meowth ex                   | Pokémon | 7     | planned | return-to-hand (ability done)                    |
| Lillie's Clefairy ex        | Pokémon | 5     | planned | query:weakness, count                            |
| Munkidori                   | Pokémon | 5     | planned | move-counters, special-condition                 |
| Budew                       | Pokémon | 4     | planned | turn-effect                                      |
| Dragapult ex                | Pokémon | 3     | planned | counters                                         |
| Drakloak                    | Pokémon | 3     | now     | done                                             |
| Dudunsparce                 | Pokémon | 3     | now     | done                                             |
| Latias ex                   | Pokémon | 3     | planned | query:retreat, turn-effect                       |
| Mega Kangaskhan ex          | Pokémon | 3     | planned | coin-flips                                       |
| Applin                      | Pokémon | 2     | planned | coin-flips; Find a Friend is now                 |
| Dipplin                     | Pokémon | 2     | escape  | Festival Lead: attack twice                      |
| Dunsparce                   | Pokémon | 2     | planned | coin-flips, turn-effect; Trading Places is now   |
| Dunsparce                   | Pokémon | 2     | planned | coin-flips, turn-effect; Trading Places is now   |
| Genesect                    | Pokémon | 2     | planned | query:can-play                                   |
| Metagross                   | Pokémon | 2     | planned | switch-opponent, discard-energy                  |
| Mew ex                      | Pokémon | 2     | planned | copy-attack                                      |
| Psyduck                     | Pokémon | 2     | planned | query:has-ability                                |
| Teal Mask Ogerpon ex        | Pokémon | 2     | planned | count (ability done)                             |
| Abra                        | Pokémon | 1     | now     | switch                                           |
| Alakazam                    | Pokémon | 1     | planned | counters, count (ability is now)                 |
| Applin                      | Pokémon | 1     | planned | coin-flips; Find a Friend is now                 |
| Banette                     | Pokémon | 1     | planned | prevent (attack is now)                          |
| Bayleef                     | Pokémon | 1     | planned | switch-opponent                                  |
| Beldum                      | Pokémon | 1     | planned | damage-self                                      |
| Blaziken ex                 | Pokémon | 1     | planned | turn-effect (ability is now)                     |
| Bloodmoon Ursaluna ex       | Pokémon | 1     | planned | query:attack-cost, turn-effect                   |
| Buneary                     | Pokémon | 1     | now     | switch                                           |
| Celebi                      | Pokémon | 1     | now     | search                                           |
| Chi-Yu                      | Pokémon | 1     | planned | discard-stadium                                  |
| Chien-Pao                   | Pokémon | 1     | planned | discard-stadium, return-energy                   |
| Chikorita                   | Pokémon | 1     | planned | turn-effect                                      |
| Combusken                   | Pokémon | 1     | planned | coin-flips                                       |
| Crustle                     | Pokémon | 1     | planned | prevent                                          |
| Dhelmise                    | Pokémon | 1     | planned | filter:ability-name                              |
| Drilbur                     | Pokémon | 1     | now     | search to bench                                  |
| Dudunsparce ex              | Pokémon | 1     | planned | count                                            |
| Dusclops                    | Pokémon | 1     | planned | counters, self-ko, turn-effect                   |
| Dusknoir                    | Pokémon | 1     | planned | counters, self-ko, turn-effect                   |
| Duskull                     | Pokémon | 1     | now     | search discard to bench                          |
| Dwebble                     | Pokémon | 1     | planned | evolve-from-deck                                 |
| Enamorus                    | Pokémon | 1     | planned | cond:type-match                                  |
| Fan Rotom                   | Pokémon | 1     | now     | done                                             |
| Flutter Mane                | Pokémon | 1     | planned | query:has-ability, counters                      |
| Genesect ex                 | Pokémon | 1     | planned | turn-effect (ability done)                       |
| Goldeen                     | Pokémon | 1     | escape  | Festival Lead: attack twice                      |
| Hydrapple ex                | Pokémon | 1     | planned | heal, count                                      |
| Iron Crown ex               | Pokémon | 1     | planned | query:damage, damage-target                      |
| Iron Leaves ex              | Pokémon | 1     | planned | trigger:benched, move-energy                     |
| Kadabra                     | Pokémon | 1     | now     | done                                             |
| Kyurem                      | Pokémon | 1     | planned | query:attack-cost, damage-target, discard-energy |
| Mega Excadrill ex           | Pokémon | 1     | planned | mill-opponent, count                             |
| Mega Lopunny ex             | Pokémon | 1     | now     | done                                             |
| Mega Skarmory ex            | Pokémon | 1     | planned | damage-target, energy-to-deck                    |
| Meganium                    | Pokémon | 1     | planned | query:provided-energy                            |
| Metang                      | Pokémon | 1     | planned | attach any way you like                          |
| Moltres                     | Pokémon | 1     | planned | cond:opponent-active                             |
| N's Reshiram                | Pokémon | 1     | planned | count                                            |
| N's Zekrom                  | Pokémon | 1     | planned | turn-effect                                      |
| N's Zoroark ex              | Pokémon | 1     | planned | copy-attack (ability is now)                     |
| Pecharunt ex                | Pokémon | 1     | planned | special-condition, count                         |
| Poltchageist                | Pokémon | 1     | planned | prevent, counters                                |
| Rabsca                      | Pokémon | 1     | planned | prevent, count                                   |
| Raging Bolt ex              | Pokémon | 1     | planned | discard-energy, count (Burst Roar is now)        |
| Rellor                      | Pokémon | 1     | planned | damage-self                                      |
| Seaking                     | Pokémon | 1     | escape  | Festival Lead: attack twice                      |
| Shaymin                     | Pokémon | 1     | planned | prevent                                          |
| Shuppet                     | Pokémon | 1     | planned | prevent                                          |
| Sinistcha                   | Pokémon | 1     | planned | prevent, counters, count                         |
| Slowking                    | Pokémon | 1     | planned | copy-attack                                      |
| Slowpoke                    | Pokémon | 1     | now     | search discard                                   |
| Spiritomb                   | Pokémon | 1     | escape  | quadruple damage counters                        |
| Stunfisk                    | Pokémon | 1     | planned | turn-effect                                      |
| Tapu Bulu                   | Pokémon | 1     | planned | damage-self                                      |
| Thwackey                    | Pokémon | 1     | now     | search                                           |
| Torchic                     | Pokémon | 1     | now     | draw                                             |
| Wellspring Mask Ogerpon ex  | Pokémon | 1     | planned | turn-effect, damage-target                       |
| Yveltal                     | Pokémon | 1     | planned | turn-effect                                      |
| Zeraora                     | Pokémon | 1     | planned | discard-energy, damage-target                    |
| Boss's Orders               | Trainer | 10    | planned | switch-opponent                                  |
| Lillie's Determination      | Trainer | 10    | now     | done                                             |
| Night Stretcher             | Trainer | 10    | now     | done                                             |
| Poké Pad                    | Trainer | 10    | now     | done                                             |
| Ultra Ball                  | Trainer | 10    | now     | done                                             |
| Buddy-Buddy Poffin          | Trainer | 9     | now     | done                                             |
| Judge                       | Trainer | 5     | now     | done                                             |
| Special Red Card            | Trainer | 5     | planned | opponent-hand                                    |
| Unfair Stamp                | Trainer | 5     | planned | cond:ko-last-turn                                |
| Crispin                     | Trainer | 4     | now     | done                                             |
| Dawn                        | Trainer | 4     | now     | done                                             |
| Switch                      | Trainer | 4     | now     | done                                             |
| Team Rocket's Watchtower    | Trainer | 4     | planned | query:has-ability                                |
| Ciphermaniac's Codebreaking | Trainer | 3     | planned | dest:deck-top ordered                            |
| Hero's Cape                 | Trainer | 3     | planned | query:hp                                         |
| Hilda                       | Trainer | 3     | now     | done                                             |
| Pokégear 3.0                | Trainer | 3     | now     | done                                             |
| Air Balloon                 | Trainer | 2     | planned | query:retreat                                    |
| Battle Cage                 | Trainer | 2     | planned | prevent                                          |
| Cyrano                      | Trainer | 2     | now     | done                                             |
| Forest of Vitality          | Trainer | 2     | planned | query:can-evolve                                 |
| Jumbo Ice Cream             | Trainer | 2     | planned | heal                                             |
| Lana's Aid                  | Trainer | 2     | now     | done                                             |
| Prism Tower                 | Trainer | 2     | planned | stadium action                                   |
| Rare Candy                  | Trainer | 2     | now     | done                                             |
| Rosa's Encouragement        | Trainer | 2     | planned | cond:prize-compare, target filter                |
| Secret Box                  | Trainer | 2     | now     | search_each                                      |
| Team Rocket's Petrel        | Trainer | 2     | now     | done                                             |
| Wondrous Patch              | Trainer | 2     | planned | target filter                                    |
| Academy at Night            | Trainer | 1     | planned | stadium action                                   |
| Area Zero Underdepths       | Trainer | 1     | escape  | bench size 8 and leave-play discards             |
| Bianca's Devotion           | Trainer | 1     | planned | heal                                             |
| Black Belt's Training       | Trainer | 1     | planned | turn-effect                                      |
| Boss's Orders (Ghetsis)     | Trainer | 1     | planned | switch-opponent                                  |
| Brave Bangle                | Trainer | 1     | planned | query:damage                                     |
| Briar                       | Trainer | 1     | planned | prize-mod                                        |
| Brock's Scouting            | Trainer | 1     | now     | done                                             |
| Bug Catching Set            | Trainer | 1     | now     | done                                             |
| Crushing Hammer             | Trainer | 1     | planned | coin-flips, discard-energy                       |
| Energy Recycler             | Trainer | 1     | planned | dest:deck                                        |
| Energy Switch               | Trainer | 1     | planned | move-energy                                      |
| Eri                         | Trainer | 1     | planned | opponent-hand                                    |
| Explorer's Guidance         | Trainer | 1     | now     | done                                             |
| Festival Grounds            | Trainer | 1     | planned | query:special-conditions                         |
| Gladion's Final Battle      | Trainer | 1     | planned | turn-effect, cond:last-card                      |
| Glass Trumpet               | Trainer | 1     | planned | attach to several targets                        |
| Gwynn                       | Trainer | 1     | planned | count                                            |
| Handheld Fan                | Trainer | 1     | planned | trigger:damaged, move-energy                     |
| Jamming Tower               | Trainer | 1     | planned | query:tool-effects                               |
| Kieran                      | Trainer | 1     | planned | turn-effect (switch mode is now)                 |
| Lillie's Pearl              | Trainer | 1     | planned | prize-mod                                        |
| Lucky Helmet                | Trainer | 1     | planned | trigger:damaged                                  |
| Lumiose City                | Trainer | 1     | planned | stadium action, ends turn                        |
| N's Castle                  | Trainer | 1     | planned | query:retreat                                    |
| N's PP Up                   | Trainer | 1     | planned | target filter                                    |
| Naveen                      | Trainer | 1     | now     | done                                             |
| Pokémon Center Lady         | Trainer | 1     | planned | heal                                             |
| Precious Trolley            | Trainer | 1     | now     | done                                             |
| Punk Helmet                 | Trainer | 1     | planned | trigger:damaged, counters                        |
| Risky Ruins                 | Trainer | 1     | planned | trigger:benched, counters                        |
| Sacred Ash                  | Trainer | 1     | planned | dest:deck                                        |
| Team Rocket's Factory       | Trainer | 1     | planned | stadium action                                   |
| Ultra Ball                  | Trainer | 1     | now     | done                                             |
| Wally's Compassion          | Trainer | 1     | planned | heal                                             |
| Xerosic's Machinations      | Trainer | 1     | planned | opponent-hand                                    |
