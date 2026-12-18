//! A whistle invites one of the six pump-house founders. The animal answers
//! the group. Only the keeper who offers a hand at the right moment takes it.
use super::pump::{Observation, Plate, bank, doorway};
use common::{orun, uuid::Uuid};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vek::Vec3;

pub const COUNT: usize = 6;
pub const BREATH: u16 = 60;
pub const OPEN: u16 = 210;
pub const STARTLE: u16 = 120;
pub const OUT: u16 = 90;
pub const POUR: u16 = OUT + 30;
pub const ROUND: u16 = POUR + OUT;
pub const SETTLE: u16 = 90;
pub const SIZE: [f32; COUNT] = [0.42, 0.36, 0.45, 0.39, 0.47, 0.40];

/// Stable across transfers, stream-out and a reload before first contact.
pub fn identity(campaign: &str, slot: u8) -> Uuid {
    founder(b"wildbound:orun:ledge:1\0", campaign, slot)
}

pub(super) fn founder(domain: &[u8], campaign: &str, slot: u8) -> Uuid {
    let hash = Sha256::new()
        .chain_update(domain)
        .chain_update(campaign)
        .chain_update([slot])
        .finalize();
    let mut bytes: [u8; 16] = hash[..16].try_into().unwrap();
    bytes[6] = (bytes[6] & 0xf) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Signal {
    #[default]
    Quiet,
    Listening {
        south: bool,
        left: u16,
    },
    Hidden(u16),
}

impl Signal {
    pub fn open(self, bank: bool) -> bool {
        matches!(self, Self::Listening{south,left} if bank == south && (1..=OPEN).contains(&left))
    }

    pub fn remaining(self) -> u16 {
        match self {
            Self::Quiet => 0,
            Self::Listening { left, .. } | Self::Hidden(left) => left,
        }
    }

    pub fn tick(&mut self) {
        *self = match *self {
            Self::Listening { south, left } if left > 1 => Self::Listening {
                south,
                left: left - 1,
            },
            Self::Hidden(left) if left > 1 => Self::Hidden(left - 1),
            _ => Self::Quiet,
        };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gesture {
    Whistle,
    Flinch,
    Bond,
    Send,
    Lure,
    Screen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Call {
    pub slot: u8,
    pub south: bool,
    pub gesture: Gesture,
}

pub fn perch(i: u8) -> Vec3<f32> {
    orun::feet(Vec3::new(
        108 + i32::from(i % 3),
        396 + i32::from(i / 3),
        24,
    ))
}

impl Call {
    pub fn jet(self) -> bool { matches!(self.gesture, Gesture::Lure | Gesture::Screen) }

    pub fn target(self) -> Vec3<f32> {
        if self.jet() {
            super::spray::mark()
        } else if self.gesture == Gesture::Send {
            perch(self.slot)
        } else {
            bank(self.slot, self.south)
        }
    }

    pub fn near(self, feet: Vec3<f32>) -> bool {
        let d = self.target().distance(feet);
        self.slot < COUNT as u8
            && match self.gesture {
                Gesture::Whistle => d > 0.96 && d <= 1.9,
                Gesture::Flinch | Gesture::Bond => d <= 0.96,
                Gesture::Lure | Gesture::Screen => d <= 0.78,
                Gesture::Send => !self.south && d <= 1.35,
            }
    }

    pub fn event(self) -> &'static str {
        match self.gesture {
            Gesture::Whistle => "whistle",
            Gesture::Flinch => "flinch",
            Gesture::Bond => "ledge",
            Gesture::Send => "relay",
            Gesture::Lure => "lure",
            Gesture::Screen => "screen_jet",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Runner {
    pub id: Uuid,
    pub keeper: Uuid,
    pub origin: u8,
    pub south: bool,
    pub drops: u32,
    pub full: bool,
    pub settling: u16,
    /// 0 at rest. Walk to the rows, tip the pouch, then run back.
    pub trip: u16,
}

impl Runner {
    pub fn ready(self) -> bool { self.trip == 0 && self.settling == 0 && self.full }

    /// Both paths stay inside the protected apron. The animal crosses the
    /// doorway before it turns south, including from the innermost bank.
    pub fn pose(self, i: u8) -> (Vec3<f32>, f32) {
        let home = perch(i);
        let (a, b, t, back) = if self.settling > 0 {
            let from = bank(self.origin, self.south);
            let via = if self.south {
                from + Vec3::unit_x() * 0.25
            } else {
                doorway()
            };
            let t = 1. - f32::from(self.settling) / f32::from(SETTLE);
            if t < 0.6 {
                (from, via, t / 0.6, false)
            } else {
                (via, home, (t - 0.6) / 0.4, false)
            }
        } else if self.trip > 0 {
            let turn = orun::feet(Vec3::new(111, 396, 24));
            let end = orun::feet(Vec3::new(114, 397, 24));
            let back = self.trip > POUR;
            let t = f32::from(if back {
                ROUND - self.trip
            } else {
                self.trip.min(OUT)
            }) / f32::from(OUT);
            if t < 0.4 {
                (home, turn, t / 0.4, back)
            } else {
                (turn, end, (t - 0.4) / 0.6, back)
            }
        } else {
            return (home, -1.95);
        };
        let dir = if back { a - b } else { b - a };
        (a + (b - a) * t, (-dir.x).atan2(dir.y))
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shoal {
    #[serde(default)]
    pub wheel: super::spray::Wheel,
    pub signals: [Signal; COUNT],
    pub roost: [Option<Runner>; COUNT],
}

impl Shoal {
    pub fn valid(self) -> bool {
        self.valid_wheel()
            && self.signals.iter().all(|s| match *s {
                Signal::Quiet => true,
                Signal::Listening { left, .. } => (1..=BREATH + OPEN).contains(&left),
                Signal::Hidden(left) => (1..=STARTLE).contains(&left),
            })
            && self.roost.iter().enumerate().all(|(i, r)| {
                r.is_none_or(|r| {
                    !r.id.is_nil()
                        && !r.keeper.is_nil()
                        && r.origin < COUNT as u8
                        && r.trip < ROUND
                        && r.settling <= SETTLE
                        && (r.trip == 0 || r.settling == 0)
                        && (r.trip == 0 || r.trip > POUR || r.full)
                        && !self.roost[..i]
                            .iter()
                            .flatten()
                            .any(|other| other.id == r.id)
                })
            })
    }

    pub fn active(self) -> bool {
        self.wheel.run.is_some()
            || self.signals.iter().any(|s| *s != Signal::Quiet)
            || self
                .roost
                .iter()
                .flatten()
                .any(|r| r.trip > 0 || r.settling > 0)
    }

    pub fn allows(self, call: Call, colony: Observation, plate: Plate, actor: Uuid) -> bool {
        let i = usize::from(call.slot);
        if i >= COUNT || actor.is_nil() {
            return false;
        }
        if call.jet() && self.wheel.run.is_some() {
            return false;
        }
        let owned = matches!(call.gesture, Gesture::Send | Gesture::Screen);
        if self.at_wheel(call.slot, owned) {
            return false;
        }
        if owned {
            return !call.south && self.roost[i].is_some_and(|r| r.keeper == actor && r.ready());
        }
        if colony.banks[usize::from(call.south)] & (1 << i) == 0
            || plate.tilted() != call.south
            || (call.gesture != Gesture::Lure && self.roost.iter().all(Option::is_some))
        {
            return false;
        }
        let s = self.signals[i];
        match call.gesture {
            Gesture::Whistle | Gesture::Lure => s == Signal::Quiet,
            Gesture::Flinch => !s.open(call.south) && !matches!(s, Signal::Hidden(_)),
            Gesture::Bond => s.open(call.south),
            Gesture::Send | Gesture::Screen => false,
        }
    }
}
