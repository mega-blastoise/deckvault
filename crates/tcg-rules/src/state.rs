//! Game state (DESIGN.md §4.1): zones, in-play stacks, and the turn log.

use crate::catalog::CardIdx;

/// A card in this game. Indexes `Game::cards`.
pub type Inst = u16;

/// A stable id for an in-play Pokémon, kept while it stays in play.
pub type SlotId = u32;

#[derive(Debug, Clone)]
pub struct Slot {
    pub id: SlotId,
    /// The Pokémon and the cards it evolved from, bottom first.
    pub stack: Vec<Inst>,
    pub energy: Vec<Inst>,
    pub tool: Option<Inst>,
    pub damage: u16,
    /// Turn it was put into play.
    pub entered_turn: u16,
    /// Turn it last evolved (0 if never).
    pub evolved_turn: u16,
    /// Bitmask of definition abilities used, valid for `abilities_turn`.
    pub abilities_used: u8,
    pub abilities_turn: u16,
    /// Special Conditions; only an Active Pokémon has any.
    pub cond: Conditions,
}

/// Asleep, Confused and Paralyzed turn the card, so only the latest applies.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Rotation {
    #[default]
    Upright,
    Asleep,
    Confused,
    Paralyzed,
}

/// A Pokémon's Special Conditions (rulebook p.15–16).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Conditions {
    pub rotation: Rotation,
    /// Game turn it was Paralyzed; it recovers at the Pokémon Checkup after
    /// its owner's next turn.
    pub paralyzed_turn: u16,
    pub poisoned: bool,
    pub burned: bool,
}

impl Conditions {
    /// Asleep or Paralyzed: can't attack or retreat.
    pub fn immobile(&self) -> bool {
        matches!(self.rotation, Rotation::Asleep | Rotation::Paralyzed)
    }
}

impl Slot {
    pub fn top(&self) -> Inst {
        *self.stack.last().expect("a slot always holds a Pokémon")
    }
    pub fn cards(&self) -> impl Iterator<Item = Inst> + '_ {
        self.stack
            .iter()
            .chain(self.energy.iter())
            .chain(self.tool.iter())
            .copied()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Player {
    /// Top of the deck is the last element.
    pub deck: Vec<Inst>,
    pub hand: Vec<Inst>,
    pub discard: Vec<Inst>,
    pub prizes: Vec<Inst>,
    /// Cards between zones: a Trainer being played, cards being looked at,
    /// cards held by an effect.
    pub limbo: Vec<Inst>,
    pub active: Option<Slot>,
    pub bench: Vec<Slot>,
    /// Number of turns this player has started.
    pub turns_taken: u16,
    pub mulligans: u8,
    pub supporter_played: bool,
    pub stadium_played: bool,
    /// Used the Stadium in play's once-per-turn action (Academy at Night).
    pub stadium_used: bool,
    /// The card this player last put on top of their deck by an effect;
    /// they know it while it's still the top card.
    pub stacked_top: Option<Inst>,
    pub energy_attached: bool,
    pub retreated: bool,
    /// Ability limit groups used this turn ("can't use more than 1 X Ability each turn").
    pub groups_used: Vec<String>,
}

impl Player {
    pub fn slots(&self) -> impl Iterator<Item = &Slot> {
        self.active.iter().chain(self.bench.iter())
    }
    pub fn slot(&self, id: SlotId) -> Option<&Slot> {
        self.slots().find(|s| s.id == id)
    }
    pub fn slot_mut(&mut self, id: SlotId) -> Option<&mut Slot> {
        self.active
            .iter_mut()
            .chain(self.bench.iter_mut())
            .find(|s| s.id == id)
    }
    /// Every card this player owns that the state knows about, for invariant checks.
    pub fn card_count(&self) -> usize {
        self.deck.len()
            + self.hand.len()
            + self.discard.len()
            + self.prizes.len()
            + self.limbo.len()
            + self.slots().map(|s| s.cards().count()).sum::<usize>()
    }
}

/// What happened, appended in order. Effects ask questions of this log
/// instead of keeping one-off flags (DESIGN.md §4.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The top card of a deck was discarded (Seek Inspiration).
    DiscardedTop {
        player: u8,
        card: CardIdx,
    },
    TurnStarted {
        player: u8,
        turn: u16,
    },
    Drew {
        player: u8,
        n: u8,
    },
    PutInPlay {
        player: u8,
        slot: SlotId,
        card: CardIdx,
    },
    Evolved {
        player: u8,
        slot: SlotId,
        card: CardIdx,
    },
    PlayedTrainer {
        player: u8,
        card: CardIdx,
    },
    AttachedEnergy {
        player: u8,
        slot: SlotId,
        card: CardIdx,
        from_hand: bool,
    },
    UsedAbility {
        player: u8,
        slot: SlotId,
        /// The Pokémon whose Ability it is.
        card: CardIdx,
        ability: u8,
    },
    /// A Pokémon moved from the Bench to the Active Spot.
    BecameActive {
        player: u8,
        slot: SlotId,
        turn: u16,
    },
    Attacked {
        player: u8,
        slot: SlotId,
        /// The card whose attack was used: the attacker, or the Benched
        /// Pokémon whose attack was copied (Mew ex's Memory Helix).
        card: CardIdx,
        attack: u8,
        damage: u16,
        turn: u16,
    },
    LeftPlay {
        player: u8,
        slot: SlotId,
    },
    /// Damage placed on `player`'s Pokémon: by an attack (after Weakness
    /// and Resistance), by Confusion, or at Pokémon Checkup.
    Damaged {
        player: u8,
        slot: SlotId,
        amount: u16,
        turn: u16,
    },
    KnockedOut {
        player: u8,
        slot: SlotId,
        /// The Knocked Out Pokémon (top of its stack).
        card: CardIdx,
        turn: u16,
    },
    TookPrizes {
        player: u8,
        n: u8,
        turn: u16,
    },
    CoinFlip {
        player: u8,
        heads: bool,
    },
    /// `player`'s Active Pokémon is now affected by `condition`.
    Conditioned {
        player: u8,
        slot: SlotId,
        condition: tcg_effects::SpecialCondition,
    },
    /// A Confused Pokémon's attack failed on tails.
    ConfusedAttackFailed {
        player: u8,
        slot: SlotId,
    },
}

/// Card-count, zone-size and structure checks (DESIGN.md §5). `stadium` is
/// the owner of the Stadium in play, if any.
pub fn check_invariants(
    players: &[Player; 2],
    deck_sizes: [usize; 2],
    stadium: Option<u8>,
    bench_limits: [usize; 2],
) -> Result<(), String> {
    for (p, pl) in players.iter().enumerate() {
        let count = pl.card_count() + usize::from(stadium == Some(p as u8));
        if count != deck_sizes[p] {
            return Err(format!(
                "player {p}: {count} cards, expected {}",
                deck_sizes[p]
            ));
        }
        if pl.bench.len() > bench_limits[p] {
            return Err(format!("player {p}: bench of {}", pl.bench.len()));
        }
        if pl.prizes.len() > 6 {
            return Err(format!("player {p}: {} prizes", pl.prizes.len()));
        }
        let mut seen: Vec<Inst> = pl
            .deck
            .iter()
            .chain(&pl.hand)
            .chain(&pl.discard)
            .chain(&pl.prizes)
            .chain(&pl.limbo)
            .copied()
            .chain(pl.slots().flat_map(|s| s.cards()))
            .collect();
        seen.sort_unstable();
        if seen.windows(2).any(|w| w[0] == w[1]) {
            return Err(format!("player {p}: a card is in two places"));
        }
    }
    Ok(())
}
