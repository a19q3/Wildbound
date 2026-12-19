//! The whistle and Spring Cut use the same active room clock.
use super::{Chart, Port};
use common::{
    orun::{BEAT_MS, SEA},
    uuid::Uuid,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vek::{Vec2, Vec3};

pub const CALDERA: Vec2<i32> = Vec2::new(496, 1520);

pub fn furnace(x: i32, y: i32) -> Vec3<f32> {
    (CALDERA + Vec2::new(x, y)).with_z(SEA + 2).as_::<f32>() + Vec3::new(0.5, 0.5, 0.)
}

pub fn package() -> [u8; 32] {
    static HASH: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    *HASH.get_or_init(|| {
        Sha256::new()
            .chain_update(include_bytes!("../../../../../../world/src/mordane.rs"))
            .chain_update(include_bytes!("furnace.rs"))
            .chain_update(include_bytes!("../voyage.rs"))
            .chain_update(include_bytes!("refuge.rs"))
            .finalize()
            .into()
    })
}

pub fn beat(ms: i64) -> i64 { ms / BEAT_MS % 3 + 1 }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Choice {
    Mine,
    Vent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finish {
    pub keeper: Uuid,
    pub choice: Choice,
    pub active_ms: i64,
    pub revision: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Strike {
    pub voyage: Uuid,
    pub encounter: i64,
    pub keeper: Uuid,
    pub active_ms: i64,
    pub revision: i64,
    pub finish: Option<Finish>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tools {
    pub collar: bool,
    pub timing: bool,
}

impl Tools {
    pub fn land(&mut self, choice: Choice) {
        match choice {
            Choice::Mine => self.collar = true,
            Choice::Vent => self.timing = true,
        }
    }

    /// Only the initial shock of uncovering the living sill changes.
    pub fn shock(self, ms: i64) -> u8 {
        if self.timing && beat(ms) == 3 {
            0
        } else if self.collar {
            2
        } else {
            5
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Face {
    #[default]
    Crust,
    Split,
    Cut(Choice),
}

impl Chart {
    pub fn face(&self) -> Face {
        let Some(trip) = self.passage.as_ref().filter(|_| self.port == Port::Mordane) else {
            return Face::Crust;
        };
        match self.strike.filter(|s| s.encounter == trip.encounter) {
            Some(Strike {
                finish: Some(end), ..
            }) => Face::Cut(end.choice),
            Some(s) if s.voyage == trip.id => Face::Split,
            _ => Face::Crust,
        }
    }

    pub fn can_strike(&self, now: i64, choice: Option<Choice>) -> bool {
        self.port == Port::Mordane
            && self
                .passage
                .as_ref()
                .is_some_and(|t| (t.opens..t.closes()).contains(&now))
            && match (self.face(), choice) {
                (Face::Crust, None) | (Face::Split, Some(Choice::Mine)) => true,
                (Face::Split, Some(Choice::Vent)) => beat(now) == 3,
                _ => false,
            }
    }
}
