//! One emergency hand-watering round. The host carries the campaign jug.
//! The three marked shallows are a finite reserve, separate from spring flow.
use super::{Intent, Outcome, PLANK, feet};
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub const DRAW_ID: &str = "orun.c.shallows.01";
pub const POUR_ID: &str = "orun.a.upper_herbs.01";
pub const SPILL_ID: &str = "orun.b.splash.01";
pub const POOL: Vec3<i32> = Vec3::new(258, 330, 21);
pub const BED: Vec3<i32> = Vec3::new(116, 398, 24);
pub const ROWS: i16 = 2;
pub const RESERVE: i16 = 3;

pub fn pool() -> Vec3<f32> { feet(POOL) + Vec3::unit_z() * 0.05 }
pub fn bed() -> Vec3<f32> { feet(BED) + Vec3::unit_z() * 0.5 }

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Jug {
    pub carried: i16,
    pub watered: i16,
    pub spilled: i16,
}

impl Jug {
    pub fn remaining(self) -> i16 { RESERVE - self.carried - self.watered - self.spilled }

    pub fn change(mut self, intent: Intent) -> Option<(Self, Outcome)> {
        let result = match intent {
            Intent::DrawWater if self.carried == 0 && self.watered < ROWS => {
                self.carried = (ROWS - self.watered).min(self.remaining());
                if self.carried == 0 {
                    return None;
                }
                Outcome::Filled
            },
            Intent::Spill if self.carried == ROWS && self.spilled == 0 => {
                self.carried -= 1;
                self.spilled += 1;
                Outcome::Spilled
            },
            Intent::WaterHerbs if self.carried > 0 => {
                self.watered += self.carried;
                self.carried = 0;
                Outcome::Watered
            },
            _ => return None,
        };
        Some((self, result))
    }
}

/// Crossing the uphill face of the bare seat. Interpolate between server
/// samples so a diagonal stride doesn't miss the edge or hit the next aisle.
pub fn crossed_lip(from: Vec3<f32>, to: Vec3<f32>) -> bool {
    let center = feet(PLANK);
    let plane = center.x - 0.5;
    if from.x < plane || to.x >= plane || from.distance_squared(to) > 9. {
        return false;
    }
    let hit = from + (to - from) * ((plane - from.x) / (to.x - from.x));
    (hit.y - center.y).abs() < 1.5 && (-0.1..=1.1).contains(&(hit.z - center.z))
}
