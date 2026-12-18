//! Free nursery contract. The public egg has no random seed or rolled
//! phenotype. Appearance IDs address compatible parts of the 48-cell Dewgullet
//! rig.
use super::dew::{Action, Decision};
use common::{orun, uuid::Uuid};
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub const RULES: u16 = 1;
pub const DURATION: i64 = 90;
pub const MEAL: u8 = 2;
pub const PANTRY: u8 = 6;

pub fn garden() -> Vec3<f32> { orun::feet(Vec3::new(199, 130, 36)) }
pub fn bench() -> Vec3<f32> { orun::feet(Vec3::new(119, 396, 24)) }
pub fn near(point: Vec3<f32>, feet: Vec3<f32>) -> bool { point.distance(feet) <= 2.7 }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Care {
    Shade,
    Bond,
    Harvest,
    Pair([Uuid; 2]),
    Teach,
    Rest,
    Repair(Uuid),
    Ration(Uuid),
    Flower(super::pollen::Task),
    Terrace(super::terrace::Tend),
    Survey(super::spring::Find),
    Lash,
    Wild(super::wild::Call),
    Wing(super::wing::Task),
    Release { stored: u8, watered: i16 },
    Trail(super::mist::Task),
    FirstLight(super::firstlight::Order),
    Skim,
    Temper(super::temper::Task),
}

impl Care {
    pub fn can_skim(cistern: Option<u8>, crust: bool, night: bool, s: &orun::Snapshot) -> bool {
        !night && crust && cistern == Some(0) && s.diverted && s.crop_flow >= 2
            && s.joinery.free_elbows(s.tank.is_some(), true) >= 0
    }

    /// Pin both ends of a manual transfer. An automatic pour or a new
    /// reservation invalidates the preview before it can empty the tank.
    pub fn release(stored: Option<u8>, night: bool, s: &orun::Snapshot) -> Option<Self> {
        let stored = stored?;
        let watered = s.jug.watered;
        (!night && stored > 0 && s.joinery.free_elbows(s.tank.is_some(), true) >= 0
            && s.jug.carried == 0
            && watered < orun::jug::ROWS)
            .then_some(Self::Release { stored, watered })
    }

    pub fn species(self) -> &'static str {
        match self {
            Self::Flower(_) | Self::Wing(_) => "003",
            Self::Skim => "061",
            Self::Temper(_) => "083",
            Self::Terrace(job) => job.species(),
            Self::Survey(find) => find.species(),
            _ => "001",
        }
    }

    pub fn target(self) -> Vec3<f32> {
        match self {
            Self::Temper(task) => task.target(),
            Self::Wing(task) => super::wing::root(task.station()),
            Self::Wild(call) => call.target(),
            Self::Terrace(job) => job.spot().feet(),
            Self::Flower(task) => task.flower().root(),
            Self::Survey(find) => find.point(),
            Self::Trail(t) => t.site().feet(),
            Self::Shade | Self::Lash | Self::Bond => garden(),
            Self::Repair(_) | Self::Ration(_) | Self::Release { .. } | Self::Skim => super::dew::tap(),
            _ => bench(),
        }
    }

    pub fn result(self) -> Decision {
        match self {
            Self::Wing(task) => {
                use super::wing::Task::*;
                match task {
                    Reach(_) => Decision::Startled,
                    Bond(_) => Decision::Captured,
                    _ => Decision::Pollination,
                }
            },
            Self::Wild(call) => {
                use super::wild::Gesture::*;
                match call.gesture {
                    Whistle => Decision::Whistled,
                    Flinch => Decision::Startled,
                    Bond => Decision::Captured,
                    Send | Lure | Screen => Decision::Dispatched,
                }
            },
            Self::Temper(super::temper::Task::Bond { .. }) => Decision::Captured,
            Self::Temper(_) | Self::Terrace(_) => Decision::Tended,
            Self::Flower(_) => Decision::Pollination,
            Self::Trail(super::mist::Task::Pick) => Decision::Harvested,
            Self::Trail(super::mist::Task::Weave) => Decision::Shaded,
            Self::Survey(_) | Self::Trail(_) => Decision::Surveyed,
            Self::Shade | Self::Lash => Decision::Shaded,
            Self::Bond => Decision::Veilmist,
            Self::Harvest => Decision::Harvested,
            Self::Pair(_) => Decision::Incubating,
            Self::FirstLight(_) => Decision::Dispatched,
            Self::Teach => Decision::NightShift,
            Self::Rest => Decision::OffDuty,
            Self::Repair(_) => Decision::RepairQueued,
            Self::Ration(_) => Decision::RationUsed,
            Self::Release { .. } => Decision::Watered,
            Self::Skim => Decision::Tended,
        }
    }

    pub fn event(self) -> &'static str {
        match self {
            Self::Wing(task) => task.event(),
            Self::Temper(task) => task.event(),
            Self::Wild(call) => call.event(),
            Self::Terrace(job) => job.event(),
            Self::Flower(task) => task.event(),
            Self::Survey(find) => find.event(),
            Self::Trail(t) => t.event(),
            Self::Lash => "lash",
            Self::Shade => "shade",
            Self::Bond => "mist",
            Self::Harvest => "harvest",
            Self::Pair(_) => "pair",
            Self::FirstLight(_) => "first_light",
            Self::Teach => "teach",
            Self::Rest => "off_duty",
            Self::Repair(_) => "dispatch",
            Self::Ration(_) => "ration",
            Self::Release { .. } => "tap",
            Self::Skim => "skim",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    pub resolver: u16,
    pub body: u8,
    pub ears: [u8; 2],
    pub tail: u8,
    pub pouch: [u8; 3],
    pub palette: u8,
}

impl Look {
    pub const fn resolve(palette: u8) -> Self {
        Self {
            resolver: 1,
            body: 0,
            ears: [3, 4],
            tail: 8,
            pouch: [5, 6, 7],
            palette,
        }
    }

    pub fn supported(self) -> bool { self.palette <= 3 && self == Self::resolve(self.palette) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Egg {
    pub job: Uuid,
    pub parents: [Uuid; 2],
    pub revisions: [i64; 2],
    pub rhythms: [[u8; 2]; 2],
    pub rules: u16,
    pub finish_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Birth {
    pub egg: Egg,
    pub id: Uuid,
    pub owner: Uuid,
    pub rhythm: [u8; 2],
    pub markings: [u8; 2],
    pub look: Look,
}

impl Birth {
    pub fn nocturnal(self) -> bool { self.rhythm.contains(&1) }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Young {
    pub birth: Birth,
    #[serde(default)]
    pub relay: super::firstlight::Relay,
    /// Current caretaker. The birth certificate always names the original breeder.
    pub keeper: Uuid,
    pub taught: bool,
    pub assigned: bool,
    pub pos: Vec3<f32>,
    pub yaw: f32,
    pub action: Action,
    pub pouch: u8,
    pub deliveries: u32,
    pub spills: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Family {
    pub veilmist: Uuid,
    pub keeper: Option<Uuid>,
    pub shaded: bool,
    pub pods: u8,
    #[serde(default)]
    pub plot: super::pollen::Plot,
    #[serde(default)]
    pub survey: super::spring::Survey,
    #[serde(default)]
    pub shoal: super::wild::Shoal,
    #[serde(default)]
    pub grove: super::wing::Grove,
    #[serde(default)]
    pub kiln: super::temper::Kiln,
    #[serde(default)]
    pub lane: super::mist::Lane,
    pub night: bool,
    pub egg: Option<Egg>,
    pub seconds: u16,
    pub child: Option<Young>,
}

impl Family {
    pub fn valid_for(self, dew: &super::dew::Dew) -> bool {
        let valid_egg = |egg: Egg| {
            !egg.job.is_nil()
                && egg.parents.iter().all(|id| !id.is_nil())
                && egg.parents[0] != egg.parents[1]
                && egg.rules == RULES
                && egg.rhythms == [[0, 0], [1, 1]]
                && egg.finish_ms > 0
                && egg.revisions.iter().all(|r| *r >= 0)
        };
        !self.veilmist.is_nil()
            && self.veilmist != dew.individual
            && self.pods <= PANTRY
            && self.plot.valid()
            && self.survey.valid()
            && self.shoal.valid()
            && self.grove.valid()
            && self.kiln.valid()
            && self.lane.valid(self.shaded, self.egg.is_some())
            && self
                .keeper
                .is_none_or(|id| !id.is_nil() && self.shaded)
            && self
                .egg
                .is_none_or(|egg| self.child.is_none() && valid_egg(egg)
                    && self.keeper.is_some() && self.keeper == dew.owner
                    && egg.parents == [dew.individual, self.veilmist])
            && self.child.is_none_or(|y| {
                let b = y.birth;
                valid_egg(b.egg)
                    && !y.keeper.is_nil() && !b.owner.is_nil()
                    && b.id != dew.individual && b.id != self.veilmist
                    && !b.id.is_nil()
                    && !b.egg.parents.contains(&b.id)
                    && b.rhythm == [0, 1]
                    && b.markings.iter().all(|m| *m <= 1)
                    && (!y.assigned || y.taught)
                    && y.pouch <= 2
                    && y.relay.valid(self.night, y.assigned, y.action, y.pouch, self.plot.terrace.beads)
                    && y.pos.into_array().iter().all(|v| v.is_finite())
                    && y.yaw.is_finite()
            })
    }
}
