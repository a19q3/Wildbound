//! Response rules for the living joint. The gallery geometry belongs to the
//! versioned terrain package and stays identical across room upgrades.
use super::gallery::{cell, is_open};
use serde::{Deserialize, Serialize};
use vek::Vec3;

/// The one living sill and its recessed rinse lip. The safe central aisle
/// passes to the south. Excavating an ordinary cell never strikes the joint.
pub const SILL: u8 = 2;

pub fn lip() -> Vec3<i32> { cell(SILL).unwrap() - Vec3::unit_z() }

pub fn brush_target() -> Vec3<f32> { lip().as_::<f32>() + Vec3::new(0.5, 0.5, 0.99) }

/// The three northern capstones weigh two units each. The permanent jamb
/// and each continuous column below those stones share their load.
pub fn rib_load(mask: u64) -> u8 {
    let columns = (1..=3)
        .filter(|&x| (0..3).all(|z| !is_open(mask, x + 12 * z)))
        .count();
    6_u8.div_ceil(1 + columns as u8)
}

pub use super::BEARING_LIMIT as LIMIT;
pub const CYCLE_MS: i64 = 3 * super::BEAT_MS;
pub const FEED: u8 = 3;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wash {
    pub through: u8,
    pub vent: u8,
}

impl Wash {
    // The three-unit branch is a subset of the spring's wash. Excess
    // returns at the side lip without becoming a second crop supply.
    pub fn split(wet: bool, mineral: u8, flex: bool, load: u8) -> Self {
        if !wet {
            return Self::default();
        }
        let constriction = if flex { 2 } else { u8::from(load > LIMIT) };
        let vent = constriction + u8::from(mineral >= 4);
        Self {
            through: FEED - vent,
            vent,
        }
    }
}
