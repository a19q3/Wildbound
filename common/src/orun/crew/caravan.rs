//! One named pack animal belongs to the farm depot. It never borrows a
//! resident's construction grant or becomes a tradable companion.
use crate::uuid::Uuid;
use serde::{Deserialize, Serialize};
use vek::Vec3;

/// The public part of a sealed mill shipment. The dispatch changes at
/// each packing. No account or character identifier travels with the item.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct Waybill {
    pub dispatch: Uuid,
    pub lot: Uuid,
    pub origin: i32,
    pub saw: Option<i32>,
    pub from: i32,
    pub deliveries: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Price {
    One = 1,
    Two = 2,
    Three = 3,
}

impl Price {
    pub fn logs(self) -> u8 { self as u8 }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Leg {
    Payment,
    Boards,
    Recall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gap {
    pub pos: Vec3<i32>,
    pub damage: i64,
    /// Sealed at the wheel. No promise of payment without a specific lot.
    pub log: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trail {
    Clear,
    Occupied,
    Broken,
    Turn(Vec3<i32>),
    Gap(Gap),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub order: Uuid,
    pub carrier: Uuid,
    pub actor: Uuid,
    pub farm: Vec3<i32>,
    pub pickup: Vec3<i32>,
    pub from_wheel: bool,
    pub boards: Uuid,
    pub feet: Option<Vec3<i32>>,
    pub axis: super::LoadAxis,
    pub leg: Leg,
    pub price: Price,
    pub cursor: u32,
    /// World revision at which a route was last known to exist.
    pub surveyed: i64,
    pub trail: Trail,
}

impl Run {
    pub fn mark(self) -> Vec3<i32> {
        match self.trail {
            Trail::Turn(p) => p,
            Trail::Gap(g) => g.pos,
            _ => self.feet.unwrap_or(self.farm),
        }
    }

    pub fn destination(self) -> Vec3<i32> {
        if self.leg == Leg::Payment {
            self.pickup
        } else {
            self.farm
        }
    }

    pub fn may_recall(self, actor: Uuid, bench: Vec3<i32>) -> bool {
        self.actor == actor && self.farm == bench && self.leg == Leg::Payment
    }
}
