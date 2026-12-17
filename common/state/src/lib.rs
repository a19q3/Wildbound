//! This crate contains the [`State`] and shared between
//! server (`wildbound-server`) and the client (`wildbound-client`)

mod special_areas;
mod state;
// TODO: breakup state module and remove glob
pub use special_areas::*;
pub use state::{BlockChange, BlockDiff, ScheduledBlockChange, State, TerrainChanges};
