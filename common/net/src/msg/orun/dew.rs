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
    /// A physical crust on the reed screen, independent of the crew's knowledge.
    #[serde(default)]
    pub crust: bool,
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
        self.install.is_some() || matches!(self.care, Some(Care::Repair(_) | Care::Ration(_) | Care::Release { .. } | Care::Skim))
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

/// Automatic irrigation in one dry night round, before any worker arrives.
/// A forecast runs this on a copy. Only the room commits the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Irrigation {
    Sluice,
    Pipe,
    Cistern,
}

pub fn catches_reeds(s: &common::orun::Snapshot, cistern: Option<u8>, reed_filter: bool) -> bool {
    reed_filter && cistern.is_some_and(|level| level < CAPACITY)
        && s.jug.watered == 0 && s.jug.carried < common::orun::jug::ROWS
        && s.diverted && s.crop_flow >= 2
}

pub fn night_water(
    s: &mut common::orun::Snapshot, cistern: &mut Option<u8>, bonded: bool, reed_filter: bool,
) -> Option<Irrigation> {
    use common::orun::jug::ROWS;
    if !bonded && s.tank.is_none() && cistern.is_none() {
        return None;
    }
    let limit = ROWS - s.jug.carried;
    let caught = catches_reeds(s, *cistern, reed_filter);
    let lower = s.jug.watered == 0 && limit > 0 && s.diverted && s.crop_flow >= 2;
    s.jug.watered += i16::from(lower);
    // The reed screen catches the second measure of the same pulse.
    if caught && let Some(n) = cistern {
        *n += 1;
    }
    // With a second elbow, top up the rows the gravity run could not reach.
    // Report the pipe whenever its meter moved so the ledger writes both stores.
    let piped = s.tank.as_mut().is_some_and(|tank| tank.release(&mut s.jug) > 0);
    let mut supplied = lower.then_some(Irrigation::Sluice);
    if let Some(n) = cistern {
        let amount = (*n).min((limit - s.jug.watered).max(0) as u8);
        if amount > 0 {
            *n -= amount;
            s.jug.watered += i16::from(amount);
            supplied = Some(Irrigation::Cistern);
        }
    }
    if piped { Some(Irrigation::Pipe) } else { supplied }
}
