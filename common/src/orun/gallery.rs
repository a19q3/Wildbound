//! One block per edit in the friable part of the west wall at Spring Cut.
//! Local indices survive unload. The roof, floor and jambs are never editable.
use super::{SEA, local, world};
use crate::terrain::CoordinateConversions;
use serde::{Deserialize, Serialize};
use vek::{Vec2, Vec3};

pub const ID: &str = "orun.d.gallery.01";
pub const CELLS: u8 = 4 * 3 * 3;

/// Three exposed seams on each outer face, away from the Spring Cut sill.
/// Backfill closes a cell but does not replenish its metal.
pub fn copper(index: u8) -> bool { index < CELLS && matches!(index % 12, 4 | 7) }

pub fn unmined(index: u8, spent: u64) -> bool { copper(index) && !is_open(spent, index) }

pub fn key() -> Vec2<i32> { world(Vec2::new(342, 245)).wpos_to_cpos() }

pub fn cell(index: u8) -> Option<Vec3<i32>> {
    let n = i32::from(index);
    (index < CELLS)
        .then(|| world(Vec2::new(342 + n % 4, 245 + n / 4 % 3)).with_z(SEA + 42 + n / 12))
}

pub fn index(p: Vec3<i32>) -> Option<u8> {
    let origin = cell(0)?;
    if !(origin.x..origin.x + 4).contains(&p.x)
        || !(origin.y - 2..=origin.y).contains(&p.y)
        || !(origin.z..origin.z + 3).contains(&p.z)
    {
        return None;
    }
    Some(((p.x - origin.x) + (origin.y - p.y) * 4 + (p.z - origin.z) * 12) as u8)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    pub index: u8,
    pub dig: bool,
}

impl Edit {
    pub fn target(self) -> Option<Vec3<f32>> {
        Some(cell(self.index)?.as_::<f32>() + Vec3::broadcast(0.5))
    }

    pub fn apply(self, mask: u64) -> Option<u64> {
        if self.index >= CELLS || mask >> CELLS != 0 || is_open(mask, self.index) == self.dig {
            return None;
        }
        Some(mask ^ (1 << self.index))
    }
}

pub fn is_open(mask: u64, index: u8) -> bool { index < CELLS && mask & (1 << index) != 0 }

/// Keep the entire lower chamber clear during backfill, including the
/// recessed wash. A keeper walking on the roof is on another level.
pub fn occupied(pos: Vec3<f32>) -> bool {
    let p = local(pos.xy().map(|v| v.floor() as i32));
    (341..=346).contains(&p.x)
        && (243..=248).contains(&p.y)
        && (SEA as f32 + 39.0..SEA as f32 + 45.).contains(&pos.z)
}
