//! Rules core for the Pokémon TCG engine (DESIGN.md §4).

pub mod catalog;
pub mod game;
pub mod state;
pub mod testing;

pub use catalog::{CardIdx, Catalog, Coverage};
pub use game::{
    can_pay, Action, Constraint, Decision, Game, Observation, Opt, Options, Outcome, Prompt, Prov,
};
pub use state::{Conditions, Event, Inst, Rotation, Slot, SlotId};
