//! The card effect language (DESIGN.md §4.3).
//!
//! A card definition says what a card does as data: typed steps with
//! parameters, run by the interpreter in `tcg-rules`. Printed facts (HP,
//! stage, attack cost and base damage, retreat cost, Energy type) are not
//! repeated here; they come from tcg-data.
//!
//! Rules that hold for every card live in the engine, not in definitions. For
//! example, whether "up to" allows choosing zero depends on whether the effect
//! is an attack and on what is being searched (rulebook p.21), so a definition
//! only says `up_to = true`.

use serde::Deserialize;
use std::sync::Arc;

/// A sequence of steps, run in order.
pub type Steps = Arc<[Step]>;

fn no_steps() -> Steps {
    Arc::from(Vec::new())
}

/// One card definition, shared by every printing whose name and text match.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardDef {
    pub name: String,
    /// The card text this definition implements, normalized by
    /// `tcg_rules::catalog::effect_text`. A printing whose text differs is
    /// not covered by this definition.
    pub text: String,
    #[serde(default)]
    pub status: Status,
    /// Notes for reviewers: rulings applied, open questions.
    #[serde(default)]
    pub notes: Vec<String>,
    /// What playing the card does (Trainer cards).
    #[serde(default)]
    pub play: Option<Play>,
    #[serde(default)]
    pub abilities: Vec<Ability>,
    #[serde(default)]
    pub attacks: Vec<Attack>,
    /// Special Energy behavior. Basic Energy needs no definition.
    #[serde(default)]
    pub energy: Option<EnergyDef>,
    /// Always-on effects. A Tool's or Energy's apply to the Pokémon it's
    /// attached to; a Pokémon's (from an Ability) to that Pokémon; a
    /// Stadium's while it's in play.
    #[serde(default)]
    pub continuous: Vec<Continuous>,
}

/// Always-on effects, answered when the engine asks a question such as
/// "what is this Pokémon's Retreat Cost?" (DESIGN.md §4.3, layer 2).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Continuous {
    /// "+100 HP".
    Hp {
        amount: i16,
        /// Only if the Pokémon is this type (Growing Grass Energy).
        #[serde(default)]
        pokemon_type: Option<EnergyType>,
    },
    /// Retreat Cost change in Energy ("ColorlessColorless less" is -2).
    RetreatCost { amount: i8 },
    /// "This Pokémon can use the attacks of any of your Benched Pokémon."
    UseBenchedAttacks,
    /// Stadium (Gravity Mountain): every Pokémon of `stage` in play gets
    /// `amount` HP (both players).
    HpForStage { amount: i16, stage: Stage },
    /// Stadium (N's Castle): Pokémon in play matching `filter` have no
    /// Retreat Cost (both players).
    NoRetreatFor { filter: Filter },
    /// Stadium (Team Rocket's Watchtower): Pokémon in play matching `filter`
    /// have no Abilities (both players).
    NoAbilitiesFor { filter: Filter },
    /// Stadium (Battle Cage): damage counters from effects of the opponent's
    /// attacks and Abilities can't be placed on Benched Pokémon.
    PreventBenchCounters,
    /// Shaymin's Flower Curtain: prevent attack damage from the opponent's
    /// Pokémon to your Benched Pokémon that don't have a Rule Box.
    ProtectBenchedWithoutRuleBox,
    /// Stadium (Risky Ruins): whenever a player puts a Basic Pokémon onto
    /// their Bench during their turn, place `n` damage counters on it,
    /// unless it is of type `except`.
    CountersOnBenchedBasics {
        n: u8,
        #[serde(default)]
        except: Option<EnergyType>,
    },
    /// Prevent all damage done to this Pokémon by attacks from the
    /// opponent's Pokémon ex (Crustle).
    PreventDamageFromEx,
    /// Genesect's ACE Nullifier: while this Pokémon has a Tool attached, the
    /// opponent can't play ACE SPEC cards from their hand.
    OpponentNoAceSpecWithTool,
    /// Lillie's Clefairy ex's Fairy Zone: the opponent's Pokémon of type
    /// `of` have Weakness (×2) to `becomes`.
    OpponentWeakness { of: EnergyType, becomes: EnergyType },
    /// Mist Energy: prevent all effects of the opponent's attacks done to
    /// the Pokémon this is attached to (damage is not an effect).
    PreventAttackEffects,
    /// Psyduck's Damp: Pokémon in play lose Abilities that Knock Out the
    /// Pokémon using them.
    Damp,
    /// Area Zero Underdepths: a player with a Tera Pokémon in play can have
    /// up to `n` Benched Pokémon.
    BenchSizeWithTera { n: u8 },
    /// Cornerstone Stance: prevent all damage done to this Pokémon by
    /// attacks from the opponent's Pokémon that have an Ability.
    PreventDamageFromAbilityPokemon,
    /// Attacks used by the holder do `amount` more damage to the opponent's
    /// Active Pokémon, before Weakness and Resistance. `holder` and
    /// `attacker_type` restrict the attacker (Light Ball: Pikachu ex;
    /// Voltaic Energy: Lightning Pokémon); `defender_ex` and
    /// `defender_has_ability` restrict the Defending Pokémon.
    AttackBonus {
        amount: u16,
        #[serde(default)]
        holder: Option<String>,
        #[serde(default)]
        attacker_type: Option<EnergyType>,
        #[serde(default)]
        defender_ex: bool,
        #[serde(default)]
        defender_has_ability: bool,
        /// Only for an attacker without a Rule Box (Brave Bangle).
        #[serde(default)]
        no_rule_box: bool,
        /// Only while the holder is Poisoned (Binding Mochi).
        #[serde(default)]
        holder_poisoned: bool,
    },
    /// Resolute Heart: with full HP, damage from an attack that would Knock
    /// this Pokémon Out leaves it at 10 HP instead.
    SurviveAtFullHp,
    /// Durable Body: damage from an attack that would Knock this Pokémon
    /// Out flips a coin; on heads it survives with 10 HP.
    SurviveOnHeads,
    /// Powerglass: at the end of your turn, if the holder is Active, you may
    /// attach a Basic Energy card from your discard pile to it.
    EndOfTurnAttachFromDiscard,
    /// Boomerang Energy: discarded by an effect of an attack of the Pokémon
    /// it's attached to, it is attached again after attacking.
    ReturnAfterAttack,
    /// Skyliner: your Basic Pokémon in play have no Retreat Cost.
    NoRetreatForYourBasics,
    /// Wild Growth: each Basic `energy_type` Energy attached to your
    /// Pokémon provides 2 of that type. Doesn't stack.
    BasicEnergyProvidesTwo { energy_type: EnergyType },
    /// Forest of Vitality (on a Stadium): each player's `pokemon_type`
    /// Pokémon can evolve into `pokemon_type` Pokémon the turn they're
    /// played, except during that player's first turn.
    EvolveSameTurn { pokemon_type: EnergyType },
    /// Festival Lead: with Festival Grounds in play, this Pokémon may attack
    /// twice a turn.
    FestivalLead,
    /// Festival Grounds: Pokémon with Energy attached recover from and
    /// can't be affected by Special Conditions.
    NoConditionsWithEnergy,
    /// Spherical Shield: prevent all damage from and effects of the
    /// opponent's attacks done to your Benched Pokémon.
    ProtectBenched,
    /// Legendary Pyroduct (on a Stadium): Evolution Pokémon in play (both
    /// players') have no Abilities.
    NoAbilitiesForEvolution,
    /// Initialization: while this Pokémon is Active, Pokémon with a Rule Box
    /// in play (both players') have no Abilities, except Future Pokémon.
    NoRuleBoxAbilitiesWhileActive,
    /// Not yet implemented.
    Todo {
        note: String,
        #[serde(default)]
        needs: Needs,
    },
}

impl Continuous {
    /// Only matters with an opponent: it protects against, or acts on, the
    /// opponent's cards (Risky Ruins is played to punish the opponent).
    pub fn opponent_only(&self) -> bool {
        matches!(
            self,
            Continuous::Todo {
                needs: Needs::Opponent,
                ..
            } | Continuous::PreventBenchCounters
                | Continuous::ProtectBenchedWithoutRuleBox
                | Continuous::CountersOnBenchedBasics { .. }
                | Continuous::PreventDamageFromEx
                | Continuous::OpponentNoAceSpecWithTool
                | Continuous::OpponentWeakness { .. }
                | Continuous::PreventAttackEffects
                | Continuous::Damp
        )
    }
}

/// What unimplemented text needs before it can change a game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Needs {
    /// It can matter in any game, including goldfish games.
    #[default]
    Any,
    /// It only acts on the opponent, their cards, or their attacks, so it
    /// can't change a goldfish game. Goldfish games skip it.
    Opponent,
}

/// Whether a definition can be trusted (DESIGN.md §4.4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Tests pass and a person has reviewed them.
    Implemented,
    /// Drafted, tests may pass, not yet reviewed.
    #[default]
    Provisional,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Play {
    /// Conditions that must hold to play the card at all.
    #[serde(default)]
    pub requires: Vec<Cond>,
    /// Steps that must be fully payable to play the card, done first
    /// ("You can use this card only if you discard 2 other cards").
    #[serde(default = "no_steps")]
    pub cost: Steps,
    #[serde(default = "no_steps")]
    pub steps: Steps,
    /// Mutually exclusive modes ("Choose 1:"). When present, `steps` is
    /// ignored and the player picks one mode whose `requires` hold.
    #[serde(default)]
    pub modes: Vec<Mode>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mode {
    pub label: String,
    #[serde(default)]
    pub requires: Vec<Cond>,
    pub steps: Steps,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ability {
    pub name: String,
    pub trigger: Trigger,
    /// "Once during your turn" (per Pokémon).
    #[serde(default)]
    pub once_per_turn: bool,
    /// "You can't use more than 1 <group> Ability each turn" (per player).
    #[serde(default)]
    pub limit_group: Option<String>,
    #[serde(default)]
    pub requires: Vec<Cond>,
    #[serde(default = "no_steps")]
    pub cost: Steps,
    #[serde(default = "no_steps")]
    pub steps: Steps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    /// Used from the main phase.
    Activated,
    /// Offered once when the card is played from hand onto the Bench.
    OnPlayToBench,
    /// Offered once when the card is played from hand to evolve a Pokémon.
    OnEvolveFromHand,
    /// Used from the main phase while the card is in your hand (Excited
    /// Dive).
    FromHand,
    /// Always on. Answered through continuous-effect queries; not yet in the spike.
    Passive,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attack {
    pub name: String,
    #[serde(default = "no_steps")]
    pub steps: Steps,
    /// "This attack's damage isn't affected by any effects on your opponent's Active Pokémon."
    #[serde(default)]
    pub ignore_defender_effects: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnergyDef {
    pub provides: Provides,
    /// "When you attach this card from your hand to a Pokémon, ..."
    #[serde(default)]
    pub on_attach_from_hand: Option<Triggered>,
    /// What it provides instead while attached to a Basic Pokémon (Prism Energy).
    #[serde(default)]
    pub on_basic: Option<Provides>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Triggered {
    #[serde(default)]
    pub requires: Vec<Cond>,
    pub steps: Steps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provides {
    Colorless,
    Grass,
    Fire,
    Water,
    Lightning,
    Psychic,
    Fighting,
    Darkness,
    Metal,
    Dragon,
    /// Every type, one at a time.
    AnyType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnergyType {
    Colorless,
    Grass,
    Fire,
    Water,
    Lightning,
    Psychic,
    Fighting,
    Darkness,
    Metal,
    Dragon,
}

/// One effect step.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// Draw cards. Drawing past the end of the deck draws what is left (rulebook p.21).
    Draw {
        n: Amount,
        #[serde(default)]
        who: Who,
    },
    /// Draw until the hand has `hand` cards.
    DrawUntil {
        hand: u8,
    },
    /// Shuffle the hand into the deck.
    ShuffleHandIntoDeck {
        #[serde(default)]
        who: Who,
    },
    ShuffleDeck,
    /// Search a zone for cards matching `filter` and move them to `to`.
    Search {
        #[serde(default)]
        from: Zone,
        #[serde(default)]
        filter: Filter,
        max: Max,
        #[serde(default)]
        up_to: bool,
        to: Dest,
        #[serde(default)]
        reveal: bool,
        /// Chosen cards must all differ in this property.
        #[serde(default)]
        distinct: Option<Distinct>,
    },
    /// Search for one card per slot ("a Basic Pokémon, a Stage 1 Pokémon, and
    /// a Stage 2 Pokémon"). Each slot may be left empty.
    SearchEach {
        #[serde(default)]
        from: Zone,
        slots: Vec<Filter>,
        to: Dest,
        #[serde(default)]
        reveal: bool,
    },
    /// Look at the top `n` cards, take some, and deal with the rest.
    LookTop {
        n: u8,
        pick: Pick,
        rest: Rest,
    },
    /// Discard cards from a zone you choose from.
    Discard {
        #[serde(default = "zone_hand")]
        from: Zone,
        #[serde(default)]
        filter: Filter,
        max: Max,
        #[serde(default)]
        up_to: bool,
        /// "any number": zero allowed even outside attacks.
        #[serde(default)]
        any_number: bool,
    },
    /// Move cards held from an earlier step (`to = "selection"`) somewhere.
    MoveSelection {
        count: u8,
        to: Dest,
    },
    /// Attach every held card (`to = "selection"`) to one Pokémon.
    AttachSelection {
        to: Target,
    },
    /// Attach cards to a Pokémon.
    Attach {
        from: Zone,
        #[serde(default)]
        filter: Filter,
        max: Max,
        #[serde(default)]
        up_to: bool,
        to: Target,
    },
    /// Put `n` damage counters on the opponent's Pokémon. Counters are not
    /// damage: Weakness, Resistance and damage prevention don't apply.
    PlaceCounters {
        n: u8,
        on: CounterTarget,
    },
    /// "This attack does `amount` damage to `count` of your opponent's
    /// Pokémon" (Benched only if `benched`). Weakness and Resistance apply
    /// only to the Active Pokémon.
    DamageOpponentPokemon {
        amount: u16,
        #[serde(default = "one")]
        count: u8,
        #[serde(default)]
        benched: bool,
        #[serde(default)]
        filter: Filter,
    },
    /// Move up to `max` damage counters from 1 of your Pokémon to 1 of your
    /// opponent's Pokémon.
    MoveCounters {
        max: u8,
    },
    /// Flip a coin and run `heads` or `tails`.
    Flip {
        #[serde(default = "no_steps")]
        heads: Steps,
        #[serde(default = "no_steps")]
        tails: Steps,
    },
    /// Discard `n` Energy from 1 of your opponent's Pokémon (you choose).
    DiscardOpponentEnergy {
        n: u8,
    },
    /// An effect that lasts through your opponent's next turn.
    NextTurn {
        effect: NextTurnEffect,
        /// The Pokémon affected (Item lock affects no Pokémon).
        #[serde(default)]
        on: LingerOn,
        #[serde(default)]
        during: During,
    },
    /// The opponent shuffles their hand and puts it on the bottom of their
    /// deck; `previous_step_moved_any` is true if there were any cards.
    HandToDeckBottom {
        #[serde(default)]
        who: Who,
    },
    /// The opponent reveals their hand and you discard up to `max` cards
    /// matching `filter` from it.
    DiscardFromOpponentHand {
        max: u8,
        #[serde(default)]
        filter: Filter,
    },
    /// The Pokémon using this is Knocked Out.
    KnockOutThis,
    /// This attack's damage isn't affected by Weakness or Resistance, or by
    /// any effects on the opponent's Active Pokémon (Demolish).
    IgnoreDefenderEffects,
    /// Flip a coin until you get tails; `per` more damage for each heads.
    FlipUntilTails {
        per: u16,
    },
    /// Discard `n` Energy attached to this Pokémon (all of them if fewer),
    /// or put them into your hand with `to_hand`.
    DiscardThisEnergy {
        n: u8,
        #[serde(default)]
        to_hand: bool,
    },
    /// Switch this Benched Pokémon with your Active Pokémon.
    SwitchThisToActive,
    /// Discard any amount of Basic Energy from your Pokémon; the attack
    /// does `per` damage for each card discarded (Bellowing Thunder).
    DiscardEnergyForDamage {
        per: u16,
    },
    /// You may shuffle `n` Energy attached to this Pokémon into your deck;
    /// `previous_step_moved_any` is true if you did.
    ShuffleThisEnergyIntoDeck {
        n: u8,
    },
    /// Move Energy between your Pokémon. Energy Switch: 1 Basic Energy from
    /// one Pokémon to another. Rapid Vernier (`to_this`, `any_amount`): any
    /// amount from your other Pokémon to this one.
    MoveEnergy {
        #[serde(default)]
        basic: bool,
        #[serde(default)]
        to_this: bool,
        /// From this Pokémon to 1 of your Benched Pokémon (Volt Cyclone).
        #[serde(default)]
        from_this: bool,
        #[serde(default)]
        any_amount: bool,
    },
    /// Heal all damage from 1 of your Pokémon with `max_remaining` HP or
    /// less remaining.
    HealAllLowHp {
        max_remaining: u16,
    },
    /// Discard your hand.
    DiscardHand,
    /// You may discard a Stadium in play.
    DiscardStadium,
    /// Put the Pokémon using this and all attached cards into your hand.
    PutThisIntoHand,
    /// `who`'s Active Pokémon is now affected by a Special Condition.
    Inflict {
        condition: SpecialCondition,
        who: Who,
    },
    /// The previous step's target recovers from all Special Conditions.
    Recover,
    /// Switch your Active Pokémon with one of your Benched Pokémon.
    Switch {
        #[serde(default)]
        who: Who,
        /// "You may switch": the player can decline.
        #[serde(default)]
        may: bool,
        /// "Your opponent chooses the new Active Pokémon" (Push Down).
        #[serde(default)]
        they_choose: bool,
        /// Only Benched Pokémon matching this can come in (Subjugating Chains).
        #[serde(default)]
        filter: Filter,
    },
    /// Evolve a Pokémon in play from a card in hand (Rare Candy).
    EvolveFromHand {
        #[serde(default)]
        skip_stage_1: bool,
    },
    /// Shuffle this Pokémon and all attached cards into the deck.
    ShuffleSelfIntoDeck,
    /// Attack damage modifier, before Weakness and Resistance.
    AddDamage {
        amount: u16,
        #[serde(default, rename = "if")]
        cond: Option<Cond>,
    },
    /// Attack damage per counted thing. "60×" sets damage to `amount` × count;
    /// "20 more for each" (`add = true`) adds it to the printed damage.
    DamagePer {
        amount: u16,
        count: Count,
        #[serde(default)]
        add: bool,
    },
    /// Heal 1 of your Pokémon matching `filter`, chosen if several.
    /// `amount = "any"` heals all damage. The healed Pokémon becomes the
    /// target for later steps, and `previous_step_moved_any` is true if any
    /// damage was healed.
    Heal {
        #[serde(default)]
        filter: Filter,
        amount: Max,
        /// Heal the previous step's target ("heal 30 damage from that
        /// Pokémon") instead of choosing.
        #[serde(default)]
        that_pokemon: bool,
    },
    /// Put the card whose hand Ability is being used onto your Bench.
    BenchThisFromHand,
    /// "Heal `amount` damage from each of your Pokémon."
    HealEach {
        amount: u16,
    },
    /// Blowtorch: discard a Pokémon Tool or Special Energy from 1 of your
    /// opponent's Pokémon, or a Stadium in play.
    DiscardOpponentToolEnergyOrStadium,
    /// "This Pokémon also does `amount` damage to itself."
    DamageThis {
        amount: u16,
    },
    /// Briar: this turn, when your Tera Pokémon's attack Knocks Out your
    /// opponent's Active Pokémon, take 1 more Prize card.
    ExtraPrizeForTeraKo,
    /// Put all Energy attached to the previous step's target into `to`.
    ReturnAttachedEnergy {
        to: Dest,
    },
    /// Set attack damage ("If there is no Stadium in play, this attack does nothing").
    SetDamage {
        amount: u16,
        #[serde(default, rename = "if")]
        cond: Option<Cond>,
    },
    If {
        #[serde(rename = "cond")]
        cond: Cond,
        then: Steps,
        #[serde(default = "no_steps", rename = "else")]
        otherwise: Steps,
    },
    /// A card implemented in Rust because the language can't express it
    /// (DESIGN.md §4.3, layer 3). Listed in the coverage report.
    Escape {
        id: String,
    },
    /// Seek Inspiration: discard the top card of your deck; if it's a
    /// Pokémon without a Rule Box, use 1 of its attacks as this attack. Must
    /// be the attack's only step; the engine resolves it when the attack starts.
    SeekInspiration,
    /// Night Joker: choose 1 attack of one of your Benched Pokémon matching
    /// `filter` and use it as this attack, its cost ignored. Must be the
    /// attack's only step; the engine offers each such attack as an action.
    CopyBenchedAttack {
        #[serde(default)]
        filter: Filter,
    },
    /// Transformation Tome (played with a second copy): a Basic Pokémon from
    /// your discard pile replaces one of your Basic Pokémon in play, keeping
    /// its attached cards, damage, conditions and turns in play.
    TomeSwap,
    /// Text not yet implemented. Running it stops the game as unsupported,
    /// and the card counts as partial in coverage, never as blank.
    Todo {
        note: String,
        #[serde(default)]
        needs: Needs,
    },
}

/// Things an amount can count.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Count {
    /// Benched Pokémon.
    Benched {
        #[serde(default)]
        who: Who,
    },
    /// Pokémon in play matching `filter`.
    InPlay {
        #[serde(default)]
        who: Who,
        #[serde(default)]
        filter: Filter,
    },
    /// Energy attached to both Active Pokémon.
    EnergyOnActives,
    /// Energy attached to your opponent's Active Pokémon.
    EnergyOnOpponentActive,
    /// `energy_type` Energy provided by all of your Pokémon's attached
    /// Energy (Syrup Storm; Wild Growth counts double).
    EnergyInPlay { energy_type: EnergyType },
    /// Damage counters on the Pokémon using the attack (Powerful Rage).
    CountersOnThis,
    /// Prize cards `who` has taken (Irritated Outburst: the opponent's).
    PrizesTaken {
        #[serde(default)]
        who: Who,
    },
    /// Basic Energy cards in `who`'s discard pile (Back Draft).
    BasicEnergyInDiscard {
        #[serde(default)]
        who: Who,
    },
}

impl Step {
    /// Every step, including those nested in `if`.
    /// Acts only on the opponent's side, so it does nothing in a game with
    /// no opponent (goldfish).
    pub fn opponent_only(&self) -> bool {
        match self {
            Step::Todo {
                needs: Needs::Opponent,
                ..
            }
            | Step::Switch {
                who: Who::Opponent, ..
            }
            | Step::Inflict {
                who: Who::Opponent, ..
            }
            | Step::Draw {
                who: Who::Opponent, ..
            }
            | Step::HandToDeckBottom { who: Who::Opponent }
            | Step::PlaceCounters { .. }
            | Step::DamageOpponentPokemon { .. }
            | Step::DiscardOpponentEnergy { .. }
            | Step::DiscardFromOpponentHand { .. }
            | Step::MoveCounters { .. }
            | Step::NextTurn {
                effect: NextTurnEffect::OpponentCantPlayItems,
                ..
            }
            | Step::NextTurn {
                on: LingerOn::Defending,
                ..
            } => true,
            Step::Flip { heads, tails } => {
                heads.iter().chain(tails.iter()).all(Step::opponent_only)
            }
            Step::If {
                then, otherwise, ..
            } => then.iter().chain(otherwise.iter()).all(Step::opponent_only),
            _ => false,
        }
    }

    pub fn walk<'a>(steps: &'a [Step], out: &mut Vec<&'a Step>) {
        for s in steps {
            out.push(s);
            match s {
                Step::If {
                    then, otherwise, ..
                } => {
                    Step::walk(then, out);
                    Step::walk(otherwise, out);
                }
                Step::Flip { heads, tails } => {
                    Step::walk(heads, out);
                    Step::walk(tails, out);
                }
                _ => {}
            }
        }
    }
}

impl CardDef {
    /// Every step in the definition.
    pub fn steps(&self) -> Vec<&Step> {
        let mut out = Vec::new();
        if let Some(p) = &self.play {
            Step::walk(&p.cost, &mut out);
            Step::walk(&p.steps, &mut out);
            for m in &p.modes {
                Step::walk(&m.steps, &mut out);
            }
        }
        for a in &self.abilities {
            Step::walk(&a.cost, &mut out);
            Step::walk(&a.steps, &mut out);
        }
        for a in &self.attacks {
            Step::walk(&a.steps, &mut out);
        }
        if let Some(t) = self
            .energy
            .as_ref()
            .and_then(|e| e.on_attach_from_hand.as_ref())
        {
            Step::walk(&t.steps, &mut out);
        }
        out
    }

    /// Unimplemented text, from steps and continuous effects.
    pub fn todos(&self) -> Vec<(&str, Needs)> {
        let mut out: Vec<(&str, Needs)> = self
            .steps()
            .into_iter()
            .filter_map(|s| match s {
                Step::Todo { note, needs } => Some((note.as_str(), *needs)),
                _ => None,
            })
            .collect();
        for c in &self.continuous {
            if let Continuous::Todo { note, needs } = c {
                out.push((note.as_str(), *needs));
            }
        }
        out
    }
}

fn one() -> u8 {
    1
}

fn zone_hand() -> Zone {
    Zone::Hand
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Max {
    N(u8),
    Any(AnyNumber),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnyNumber {
    Any,
}

impl Max {
    pub fn limit(self) -> usize {
        match self {
            Max::N(n) => n as usize,
            Max::Any(_) => usize::MAX,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Amount {
    Fixed(u8),
    Cond {
        #[serde(rename = "if")]
        cond: Cond,
        then: u8,
        #[serde(rename = "else")]
        otherwise: u8,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    #[default]
    You,
    Opponent,
    Each,
}

/// What `next_turn` does during the opponent's next turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NextTurnEffect {
    /// "they can't play any Item cards from their hand"
    OpponentCantPlayItems,
    /// "prevent all damage from and effects of attacks done to this Pokémon"
    ThisPreventAttacks,
    /// "this Pokémon takes `amount` less damage from attacks (after
    /// applying Weakness and Resistance)"
    ThisTakesLess { amount: u16 },
    /// "can't retreat"
    CantRetreat,
    /// "takes `amount` more damage from attacks (after applying Weakness
    /// and Resistance)"
    TakesMore { amount: u16 },
    /// "this Pokémon can't attack"
    ThisCantAttack,
    /// "attacks used by the Defending Pokémon do `amount` less damage
    /// (before applying Weakness and Resistance)"
    DealsLess { amount: u16 },
    /// This turn, your attacks do `amount` more to the opponent's Active
    /// Pokémon (only ex if `defender_ex`; only from attackers without a Rule
    /// Box if `no_rule_box`). Gladion's Final Battle, Kieran.
    AttacksDoMore {
        amount: u16,
        #[serde(default)]
        defender_ex: bool,
        #[serde(default)]
        no_rule_box: bool,
    },
}

/// Which Pokémon a `next_turn` effect is on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LingerOn {
    /// The Pokémon using the attack.
    #[default]
    This,
    /// The opponent's Active Pokémon.
    Defending,
}

/// Which coming turn a `next_turn` effect applies during.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum During {
    #[default]
    OpponentsNextTurn,
    YourNextTurn,
    ThisTurn,
}

/// Where `place_counters` puts damage counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CounterTarget {
    /// "on your opponent's Active Pokémon"
    OpponentActive,
    /// "on 1 of your opponent's Pokémon"
    OpponentPokemon,
    /// "on your opponent's Benched Pokémon in any way you like": one choice
    /// per counter.
    OpponentBenched,
}

/// Special Conditions (rulebook p.15). They only affect an Active Pokémon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecialCondition {
    Asleep,
    Burned,
    Confused,
    Paralyzed,
    Poisoned,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    #[default]
    Deck,
    Hand,
    Discard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dest {
    Hand,
    Bench,
    Discard,
    DeckBottom,
    /// On top of the deck, in the order chosen.
    DeckTop,
    /// Held for a following `move_selection` or `attach` step.
    Selection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// The Pokémon using the ability or attack.
    This,
    /// One of your Pokémon, chosen.
    YourPokemon,
    YourBenched,
    YourActive,
    /// One of your Stage 2 Pokémon.
    YourStage2,
    /// One of your Benched Ethan's Pokémon.
    YourBenchedEthans,
    /// One of your Benched Colorless Pokémon.
    YourBenchedColorless,
    YourBenchedPsychic,
    /// One of your Benched N's Pokémon.
    YourBenchedNs,
    /// One of your Darkness Pokémon.
    YourDarkness,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rest {
    ShuffleIntoDeck,
    DeckBottom,
    Discard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Distinct {
    EnergyType,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    #[serde(default)]
    pub filter: Filter,
    pub max: Max,
    #[serde(default)]
    pub up_to: bool,
    pub to: Dest,
    #[serde(default)]
    pub reveal: bool,
}

/// Conditions. All refer to the player using the effect unless `who` says otherwise.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Cond {
    /// The card being played is the last card in your hand.
    LastCardInHand,
    /// You have a Pokémon in play matching `filter`.
    InPlay {
        filter: Filter,
    },
    /// Your opponent has a Pokémon Tool or Special Energy attached, or a
    /// Stadium is in play (Blowtorch).
    ToolSpecialEnergyOrStadium,
    /// One of your Pokémon in play is the same type as one of your
    /// opponent's (Love Resonance).
    SharesTypeWithOpponent,
    PrizesRemaining {
        #[serde(default)]
        who: Who,
        #[serde(default)]
        eq: Option<u8>,
        #[serde(default)]
        at_most: Option<u8>,
    },
    /// It is your first turn of the game.
    YourFirstTurn,
    /// The Pokémon using this moved from your Bench to the Active Spot this turn.
    ThisMovedToActiveThisTurn,
    ThisIsActive,
    /// The previous step moved at least one card ("If you drew any cards in this way").
    PreviousStepMovedAny,
    /// The Pokémon being attached to matches (Energy `on_attach_from_hand`).
    AttachTargetIs {
        filter: Filter,
    },
    /// Your Active Pokémon has an Ability with this name.
    ActiveHasAbility {
        name: String,
    },
    DeckNotEmpty,
    /// A zone of yours holds at least `at_least` matching cards.
    Has {
        zone: Zone,
        #[serde(default)]
        filter: Filter,
        #[serde(default = "one")]
        at_least: u8,
    },
    StadiumInPlay,
    /// The Pokémon using this has Energy attached that provides this type.
    ThisHasEnergyType {
        energy_type: EnergyType,
    },
    /// Any of your Pokémon were Knocked Out during your opponent's last turn.
    KnockedOutLastTurn,
    /// You have more Prize cards remaining than your opponent.
    MorePrizesThanOpponent,
    /// One of your Pokémon has `max_remaining` HP or less remaining.
    HasPokemonWithRemainingHp {
        max_remaining: u16,
    },
    /// One of your Pokémon has Basic Energy attached and you have another
    /// Pokémon to move it to.
    CanMoveBasicEnergy,
    /// Another copy of the card being played is in your hand ("You must play
    /// 2 Transformation Tome cards at once").
    CopyInHand,
    /// You have a Basic Pokémon in your discard pile and one in play.
    BasicInDiscardAndPlay,
    /// The previous attach step attached to your Active Pokémon (Janine's
    /// Secret Art).
    AttachedToActive,
    Not(Box<Cond>),
}

/// A card filter. Every field that is set must match; if `any_of` is
/// non-empty, at least one of its filters must also match.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    #[serde(default)]
    pub supertype: Option<Supertype>,
    #[serde(default)]
    pub trainer: Option<TrainerKind>,
    #[serde(default)]
    pub stage: Option<Stage>,
    /// Stage 1 or Stage 2 ("Evolution Pokémon").
    #[serde(default)]
    pub evolution: Option<bool>,
    #[serde(default)]
    pub basic_energy: Option<bool>,
    #[serde(default)]
    pub energy_type: Option<EnergyType>,
    #[serde(default)]
    pub pokemon_type: Option<EnergyType>,
    #[serde(default)]
    pub max_hp: Option<u16>,
    #[serde(default)]
    pub rule_box: Option<bool>,
    #[serde(default)]
    pub ex: Option<bool>,
    /// Mega Evolution Pokémon.
    #[serde(default)]
    pub mega: Option<bool>,
    /// Tera Pokémon.
    #[serde(default)]
    pub tera: Option<bool>,
    #[serde(default)]
    pub name: Option<String>,
    /// The name starts with this ("N's ").
    #[serde(default)]
    pub name_prefix: Option<String>,
    /// Any name but this one ("except any Pecharunt ex").
    #[serde(default)]
    pub not_name: Option<String>,
    #[serde(default)]
    pub any_of: Vec<Filter>,
}

impl Filter {
    /// True when the filter matches every card ("search your deck for a card").
    pub fn is_any(&self) -> bool {
        *self == Filter::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Supertype {
    Pokemon,
    Trainer,
    Energy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrainerKind {
    Item,
    Supporter,
    Stadium,
    Tool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Basic,
    Stage1,
    Stage2,
}

/// Parse one definition file. Unknown fields and steps are errors.
pub fn parse(src: &str) -> Result<CardDef, String> {
    toml::from_str(src).map_err(|e| e.to_string())
}
