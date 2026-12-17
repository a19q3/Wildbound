//! A single observed carrier. Only the room advances its journey.
use common::uuid::Uuid;
use serde::{Deserialize, Serialize};
use vek::Vec3;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    #[default]
    Drink,
    Haul,
    Sulk,
    Return,
    Pour,
    Offer,
    Home,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Dew {
    pub individual: Uuid,
    pub species: super::species::Id,
    pub pos: Vec3<f32>,
    pub yaw: f32,
    pub action: Action,
    pub pouch: u8,
    pub sleeping: bool,
    pub owner: Option<Uuid>,
    pub working: bool,
    pub deliveries: u32,
    pub spills: u32,
    pub sequence: i64,
    pub dry_in: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub id: Uuid,
    pub revision: i64,
    pub result: Decision,
    pub replay: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Decision {
    Befriend,
    Irrigate,
    Rest,
    Declined,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Talk {
    pub id: Uuid,
    pub individual: Uuid,
    pub epoch: i64,
    pub sequence: i64,
}

impl Dew {
    pub fn can_handle(self, actor: Uuid) -> bool {
        !self.sleeping
            && (self.owner == Some(actor) || (self.owner.is_none() && self.action == Action::Offer))
    }

    pub fn nearby(self, keeper: Vec3<f32>) -> bool { self.pos.distance(keeper) <= 3.4 }
}
