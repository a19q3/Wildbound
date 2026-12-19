//! One named pack animal belongs to the farm depot. It never borrows a
//! resident's construction grant or becomes a tradable companion.
use crate::uuid::Uuid;
use serde::{Deserialize, Serialize};
use vek::Vec3;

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
pub struct Run {
    pub order: Uuid,
    pub carrier: Uuid,
    pub actor: Uuid,
    pub farm: Vec3<i32>,
    pub intake: Vec3<i32>,
    pub feet: Option<Vec3<i32>>,
    pub leg: Leg,
    pub price: Price,
    pub cursor: u32,
    pub stalled: bool,
}

impl Run {
    pub fn destination(self) -> Vec3<i32> {
        if self.leg == Leg::Payment {
            self.intake
        } else {
            self.farm
        }
    }

    pub fn may_recall(self, actor: Uuid, bench: Vec3<i32>) -> bool {
        self.actor == actor && self.farm == bench && self.leg == Leg::Payment
    }
}
