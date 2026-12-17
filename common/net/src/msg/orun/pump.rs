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
    pub restart: bool,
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
