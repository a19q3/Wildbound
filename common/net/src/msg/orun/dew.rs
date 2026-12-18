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
    /// One kit at the herb beds. None means it is still packed.
    #[serde(default)]
    pub cistern: Option<u8>,
    #[serde(default)]
    pub family: Option<super::nursery::Family>,
    /// No dry, supported path for the current shift. Cargo stays on the animal.
    #[serde(default)]
    pub route_blocked: bool,
    #[serde(default)]
    pub service: Option<Service>,
}

/// The pump's current dependency. The room owns the timer and the spare meal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Service {
    pub wait: Wait,
    pub ration: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Wait {
    Tilted,
    Yard,
    Builder,
    Dispatch,
    Ready,
    Crop,
    Jug,
    Route,
    Water,
    Cycle(u8),
    Released,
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
    Installed,
    Packed,
    Shaded,
    Veilmist,
    Harvested,
    Incubating,
    NightShift,
    OffDuty,
    RepairQueued,
    RationUsed,
    Pollination,
    Tended,
    Surveyed,
    Whistled,
    Startled,
    Captured,
    Dispatched,
    Watered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Talk {
    pub id: Uuid,
    pub individual: Uuid,
    pub epoch: i64,
    pub sequence: i64,
    /// An explicit desired state prevents two retries from toggling the kit.
    #[serde(default)]
    pub install: Option<bool>,
    #[serde(default)]
    pub care: Option<super::nursery::Care>,
}

impl Talk {
    pub fn at_tap(self) -> bool {
        use super::nursery::Care;
        self.install.is_some() || matches!(self.care, Some(Care::Repair(_) | Care::Ration(_) | Care::Release { .. }))
    }
}

pub use common::orun::tank::CAPACITY;

pub fn tap() -> Vec3<f32> { common::orun::feet(Vec3::new(117, 402, 24)) + Vec3::unit_z() * 0.3 }

pub fn by_tap(pos: Vec3<f32>) -> bool { pos.distance(tap()) <= 2.45 }

impl Dew {
    pub fn can_handle(self, actor: Uuid) -> bool {
        self.family.is_none_or(|f| f.egg.is_none()) && !self.sleeping
            && (self.owner == Some(actor) || (self.owner.is_none() && self.action == Action::Offer))
    }

    pub fn nearby(self, keeper: Vec3<f32>) -> bool { self.pos.distance(keeper) <= 3.4 }
}
