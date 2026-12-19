//! The wash bowl is a timing instrument. It never transfers water to the jug.
use common::orun;
use serde::{Deserialize, Serialize};
use vek::Vec3;

mod road;
pub use road::PackRoad;
pub mod survey;

pub const REACH: f32 = 3.0;
pub use common::orun::BEAT_MS;
pub const RESPONSE_MS: i64 = 1500;

/// Above the two copper lips at A. The ray stops in the air over the channel.
pub fn trough() -> Vec3<f32> { orun::feet(Vec3::new(109, 391, 24)) + Vec3::unit_z() * 1.15 }

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Operate {
    pub epoch: i64,
    pub expected: i64,
    pub control: Control,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Control {
    Bowl,
    Restart,
    Transfer,
    Brace,
    Sight,
    FitBranch,
    TurnBranch,
    PackBranch,
}

/// The old roof notch lies below the middle of the broken ring at G.
/// Stand on the brass axis, within one step of the centre front to back.
pub fn ring() -> Vec3<f32> { orun::feet(orun::SITES[6].1) }

pub fn aligned(pos: Vec3<f32>) -> bool {
    let d = pos - ring();
    d.x.abs() <= 0.5 && d.y.abs() <= 1.5 && d.z.abs() <= 0.65
}

pub fn plate() -> Vec3<f32> {
    orun::feet(Vec3::new(103, 395, 24)) + Vec3::unit_z() * 0.85
}

pub fn takeoff() -> Vec3<f32> { doorway() + Vec3::new(0., 0.68, 0.93) }

impl Control {
    pub fn branch(self) -> bool { matches!(self, Self::FitBranch | Self::TurnBranch | Self::PackBranch) }

    pub fn reach(self) -> f32 { if self.branch() { 1.38 } else { REACH } }

    pub fn target(self) -> Vec3<f32> {
        match self {
            Self::Bowl | Self::Restart => trough(),
            Self::Transfer | Self::Brace => plate(),
            Self::Sight => ring() + Vec3::unit_z(),
            Self::FitBranch | Self::TurnBranch | Self::PackBranch => takeoff(),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plate {
    pub full: bool,
    pub braced: bool,
}

impl Plate {
    pub const LIMIT: i32 = common::orun::BEARING_LIMIT as i32;
    pub fn tank(self) -> i32 { if self.full { 4 } else { 0 } }
    pub fn load(self) -> i32 { (2 + self.tank()) / if self.braced { 2 } else { 1 } }
    pub fn tilted(self) -> bool { self.load() > Self::LIMIT }

    /// Four units move between the header and tank. The lip transfers the
    /// remaining three between the buffer and the outside wash groove.
    pub fn cells(self) -> impl Iterator<Item = (Vec3<i32>, bool)> {
        let cell = |x,y,z| orun::world(vek::Vec2::new(x,y)).with_z(orun::SEA + z);
        (0..4).flat_map(move |n| [
            (cell(109, 387+n, 24), !self.full),
            (cell(101+n%2, 394+n/2, 23), self.full),
        ]).chain((0..3).flat_map(move |n| [
            (cell(103+n, 392, 23), !self.tilted()),
            (cell(109, 391+n, 24), self.tilted()),
        ]))
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Running,
    Still,
    Dipped,
    Open,
    Early,
    Late,
    Echo,
}

/// Milliseconds of active room time. Grace and offline time never fill the
/// bowl.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pulse {
    pub ms: i64,
    pub since: i64,
    pub stage: Stage,
    pub notes: i32,
    pub plate: Plate,
    pub colony: Observation,
    pub joint: Joint,
    pub river_saw: Option<RiverSaw>,
    pub watch: orun::watch::Watch,
    /// Shared instrument readings survive a dry garden and a stopped wheel.
    pub sight: Option<i64>,
    pub irrigated: bool,
    pub survey: survey::Survey,
}

/// A public lead, never an authorisation to spend. Inspect the bench for
/// current stock, rights and a quote before dispatching an animal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FarmNotice {
    Restock {
        fitted: common::uuid::Uuid,
        price: orun::crew::caravan::Price,
        missing: u8,
    },
    HandSaw,
    Collect,
    Purchase {
        price: orun::crew::caravan::Price,
        missing: u8,
        mill_pair: Option<common::uuid::Uuid>,
    },
}

/// The disengaged wheel stays at its last quarter turn. Do not
/// expose a locker, order or keeper identity in the district pulse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandDrive {
    pub quarter: u8,
    pub seconds: u8,
    pub sheltered: bool,
}

/// One installed water wheel is visible to every observer of this district.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RiverSaw {
    /// One receiving bank, independent of the number of saws in town.
    pub outfall: Vec3<i32>,
    pub notice: Option<FarmNotice>,
    pub hand: Option<HandDrive>,
    pub caravan: Option<orun::crew::caravan::Run>,
    /// The loaded walk after this pulse, replaced at each new survey.
    pub road: Option<PackRoad>,
    pub pos: Vec3<i32>,
    pub end: Option<u64>,
}

impl RiverSaw {
    pub fn speed(self, joint: Joint) -> u8 {
        if self.end.is_some_and(|n| joint.rinsed_units < n) {
            joint.wash().through
        } else {
            0
        }
    }
}

/// Committed response of the deep sill at Spring Cut.
pub use common::orun::sill::SILL;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Joint {
    /// Physical forecast at the next three-beat boundary, before further edits.
    pub next_vent: u8,
    pub restoration: orun::sill::recovery::Register,
    pub exposed: bool,
    pub rinsed: bool,
    pub mineral: u8,
    pub irritation: u8,
    pub flex: bool,
    pub recovered: bool,
    pub events: i64,
    pub load: u8,
    pub last_warning: u8,
    pub away_cycles: u32,
    pub supplied: u64,
    pub rinsed_units: u64,
    pub vented: u64,
    pub bank: orun::sill::Bank,
    pub step: orun::step::Step,
    pub trial: orun::warning::Trial,
    pub clutch: orun::clutch::Clutch,
}

impl Joint {
    pub fn before_groove(self) -> orun::sill::Wash {
        self.bank.wash(orun::sill::Wash::split(self.rinsed, self.mineral, self.flex, self.load))
    }

    pub fn wash(self) -> orun::sill::Wash { self.trial.wash(self.before_groove()) }

    /// Spill reaching the timber before a removable flume intercepts it.
    pub fn shelf_spill(self) -> bool {
        self.exposed && if self.rinsed {
            self.wash().vent > 0
        } else {
            self.trial.cut != orun::warning::Cut::Groove
        }
    }

    pub fn task(self, jug: orun::jug::Jug) -> Option<orun::sill::Task> {
        if !self.exposed { return None; }
        self.bank.task(self.rinsed, self.mineral, self.wash(), jug)
    }
}

impl Pulse {
    pub fn beat(self) -> i64 { self.ms / BEAT_MS }

    pub fn elapsed(self) -> i64 { self.ms - self.since }

    pub fn answered(self) -> bool {
        self.sight.is_some() && self.notes > 0 && self.irrigated
    }

    pub fn warm(self) -> bool { self.stage == Stage::Echo && self.elapsed() >= RESPONSE_MS }

    pub fn ripple(self) -> bool {
        !matches!(self.stage, Stage::Running | Stage::Still)
            && self.beat() % 3 == 2
            && self.beat() * BEAT_MS >= self.since
    }
}

/// Six stable slots belong to the pump-house colony. Observers share one
/// reservation mask. No player equipment or carrier cargo is represented.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    pub banks: [u8; 2],
    pub moving: u8,
    pub southbound: bool,
    pub due: i64,
    pub event: i64,
    pub overflow: [u8; 3],
    pub notes: u8,
    pub live: u8,
}

/// Feet positions from the buffer ledge, through the pump door, to the
/// outside groove. The world verifies these same cells in both load states.
pub fn bank(slot: u8, south: bool) -> Vec3<f32> {
    let x = if south { 108 } else { 104 };
    let y = if south { 394 } else { 393 };
    orun::feet(Vec3::new(
        x + i32::from(slot % 3),
        y + i32::from(slot / 3),
        24,
    ))
}

pub fn doorway() -> Vec3<f32> { orun::feet(Vec3::new(107, 395, 24)) }

impl Pulse {
    pub fn door_flow(self) -> orun::step::Flow {
        self.joint.step.flow(self.beat(), self.stage == Stage::Running, self.plate.tilted())
    }

    /// The smallest resident crosses the lip, shakes one ear and doubles back.
    /// Use this same path for support samples and the streamed figure.
    pub fn outing(self, slot: u8) -> Option<(Vec3<f32>, f32, bool)> {
        if slot != 1 || self.colony.banks[0] & 2 == 0 { return None; }
        let t = self.ms - self.joint.step.walk_crest? * BEAT_MS;
        let home = bank(slot, false);
        let lip = doorway();
        let far = bank(3, true);
        let (a, b, k) = match t {
            -2900..=-1201 => (home, lip, (t + 2900) as f32 / 1700.),
            -1200..=249 => (lip, far, 0.),
            250..=899 => (lip, far, (t - 250) as f32 / 650.),
            900..=1799 => (far, lip, 0.),
            1800..=2399 => (far, lip, (t - 1800) as f32 / 600.),
            2400..=4099 => (lip, home, (t - 2400) as f32 / 1700.),
            _ => return None,
        };
        let d = b - a;
        Some((a + d * k, (-d.x).atan2(d.y), (-1200..250).contains(&t)))
    }

    pub fn wild(self, slot: u8) -> Option<(Vec3<f32>, f32, bool)> {
        if slot >= 6 || self.colony.live & (1 << slot) == 0
            || (self.colony.banks[0] | self.colony.banks[1] | self.colony.moving) & (1 << slot) == 0 {
            return None;
        }
        if let Some((p, yaw, _)) = self.outing(slot) {
            return Some((p, yaw, true));
        }
        let c = self.colony;
        let south = c.banks[1] & (1 << slot) != 0;
        if c.moving & (1 << slot) == 0 {
            let p = bank(slot, south);
            return Some((p, 0., false));
        }
        let start = bank(slot, !c.southbound);
        let end = bank(slot, c.southbound);
        let t = (1. - ((c.due * BEAT_MS - self.ms) as f32 / (3 * BEAT_MS) as f32)).clamp(0., 1.);
        let door = doorway() + Vec3::unit_y() * if slot % 2 == 0 { 0.22 } else { -0.22 };
        let (a, b, u) = if t < 0.5 {
            (start, door, t * 2.)
        } else {
            (door, end, (t - 0.5) * 2.)
        };
        let d = b - a;
        Some((a + d * u, (-d.x).atan2(d.y), true))
    }
}

/// Private ledger page addressed to one active character. No account
/// identifier, no authority to revive a grant on the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Service { Support, Dredge, Siphon }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reed {
    pub keeper: i64,
    pub incident: i64,
    pub service: Service,
    pub date: String,
    pub xp: u32,
    pub clay: bool,
    pub remaining_ms: u64,
}
