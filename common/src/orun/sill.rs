//! Response rules for the living joint. The gallery geometry belongs to the
//! versioned terrain package and stays identical across room upgrades.
pub mod recovery;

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

/// The east landing has room for one two-unit ridge. The same material
/// can be pressed into the joint. Water comes from the wash or the jug.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Task {
    Prime = 0,
    Rake = 1,
    Press = 2,
    Haul = 3,
    Scatter = 4,
    Knock = 5,
    Strut = 6,
    Groove = 7,
    LiftEggs = 8,
    NestEggs = 9,
    ReturnEggs = 10,
    FitFlume = 11,
    PackFlume = 12,
    CastHead = 13,
    TraceHead = 14,
    Shore = 15,
    Unshore = 16,
    Patch = 17,
}

impl Task {
    /// Resident work at the public spring. Casting must use the keeper's
    /// own clay. Timber fittings and the shared jug have separate rights.
    pub fn public_service(self) -> bool {
        self.at_post() || matches!(self, Self::Prime | Self::CastHead | Self::TraceHead | Self::Patch)
    }

    pub fn at_rack(self) -> bool {
        matches!(self, Self::CastHead | Self::TraceHead | Self::Shore | Self::Unshore)
    }
    pub fn west(self) -> bool { self.at_post() || self.at_nest() || self.at_rack() }
    pub fn carry(self) -> bool { matches!(self, Self::LiftEggs | Self::NestEggs | Self::ReturnEggs) }
    pub fn flume(self) -> bool { matches!(self, Self::FitFlume | Self::PackFlume) }
    pub fn at_nest(self) -> bool { self.carry() || self.flume() }
    pub fn at_post(self) -> bool { matches!(self, Self::Knock | Self::Strut | Self::Groove) }
}

/// A reserved, normally empty cell just outside the single-file passage.
/// It stays accessible from the landing even after the wall is backfilled.
pub fn ridge() -> Vec3<i32> { cell(7).unwrap() + Vec3::unit_x() }

pub fn ridge_target() -> Vec3<f32> { ridge().as_::<f32>() + Vec3::broadcast(0.5) }

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Seal {
    #[default]
    Bare,
    Wet(u8),
    Drying,
    Set,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Siphon {
    #[default]
    Empty,
    Filling,
    Running,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bank {
    pub ridge: bool,
    pub seal: Seal,
    pub siphon: Siphon,
}

impl Bank {
    /// Use a keeper's clay only on a leak the running siphon cannot carry.
    /// Ordinary silt and an available prime always keep their own actions.
    pub fn needs_patch(self, wash: Wash) -> bool {
        wash.vent > 0 && self.siphon == Siphon::Running && self.seal == Seal::Bare && !self.ridge
    }

    pub fn task(self, wet: bool, crust: u8, wash: Wash, jug: super::jug::Jug) -> Option<Task> {
        if self.seal == Seal::Bare {
            if self.ridge {
                if wet {
                    return Some(Task::Press);
                }
                // Use the jug's single return-flow slot. The two crop
                // units are always recoverable from a fresh draw.
                if jug.carried > 0 && jug.spilled == 0 {
                    return Some(Task::Haul);
                }
            } else if !wet && crust >= 2 {
                return Some(Task::Rake);
            }
        }
        (wet && wash.vent > 0
            && self.siphon == Siphon::Empty
            && matches!(self.seal, Seal::Bare | Seal::Set))
        .then_some(Task::Prime)
    }

    pub fn wash(self, mut flow: Wash) -> Wash {
        // The fixed intake empties below the lip. Prime from a vented
        // unit for one cycle before routing one unit past the choke.
        let saved = u8::from(self.siphon == Siphon::Running) + u8::from(self.seal == Seal::Set);
        let returned = flow.vent.min(saved);
        flow.through += returned;
        flow.vent -= returned;
        flow
    }
}
