//! The wash bowl is a timing instrument. It never transfers water to the jug.
use common::orun;
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub const REACH: f32 = 3.0;
pub const BEAT_MS: i64 = 1000;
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
}

pub fn plate() -> Vec3<f32> {
    orun::feet(Vec3::new(103, 395, 24)) + Vec3::unit_z() * 0.85
}

impl Control {
    pub fn target(self) -> Vec3<f32> {
        match self {
            Self::Bowl | Self::Restart => trough(),
            Self::Transfer | Self::Brace => plate(),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plate {
    pub full: bool,
    pub braced: bool,
}

impl Plate {
    pub const LIMIT: i32 = 5;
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
}

impl Pulse {
    pub fn beat(self) -> i64 { self.ms / BEAT_MS }

    pub fn elapsed(self) -> i64 { self.ms - self.since }

    pub fn warm(self) -> bool { self.stage == Stage::Echo && self.elapsed() >= RESPONSE_MS }

    pub fn ripple(self) -> bool {
        !matches!(self.stage, Stage::Running | Stage::Still)
            && self.beat() % 3 == 2
            && self.beat() * BEAT_MS >= self.since
    }
}
