//! One wild clutch at Spring Cut. It belongs to the landscape. Moving it
//! never writes a nursery egg or grants an animal to the keeper.
use super::{sill::Task, warning};
use crate::uuid::Uuid;
use serde::{Deserialize, Serialize};
use vek::{Vec2, Vec3};

/// Durations count three-beat wash cycles with the room active.
pub const FLOOD: u8 = 12;
pub const CARRY: u8 = 40;
pub const HATCH: u8 = 3;

/// The gully north of the timber is two blocks deep. Turn west one
/// metre before climbing. These same bearings drive the walking test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trail {
    Shoulder,
    North,
    Turn,
    Stair,
    Cradle,
}

impl Trail {
    pub fn from_feet(feet: Vec3<f32>) -> Self {
        let cell = super::local(Vec2::new(feet.x.floor() as i32, feet.y.floor() as i32));
        if feet.z >= target(true).z - 0.1 && cell.y >= 240 {
            Self::Cradle
        } else if (343..=345).contains(&cell.x) && cell.y <= 240 {
            Self::Stair
        } else if cell.y <= 237 {
            Self::Turn
        } else if cell.y >= 243 && cell.x != 339 {
            Self::Shoulder
        } else {
            Self::North
        }
    }

    pub fn point(self) -> Vec3<i32> {
        let (x, y, z) = match self {
            Self::Shoulder => (339, 245, 41),
            Self::North => (339, 237, 43),
            Self::Turn => (343, 237, 43),
            Self::Stair => (343, 241, 46),
            Self::Cradle => (343, 244, 46),
        };
        Vec3::new(x, y, z)
    }
}

/// The lower timber and the capstone directly above it are fixed terrain.
pub fn shelf() -> Vec3<i32> { warning::post() - Vec3::unit_z() }
pub fn roof() -> Vec3<i32> { shelf() + Vec3::unit_z() * 3 }

pub fn target(high: bool) -> Vec3<f32> {
    if high {
        roof().as_::<f32>() + Vec3::new(0.5, 0.5, 0.99)
    } else {
        shelf().as_::<f32>() + Vec3::broadcast(0.5)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Route {
    Roof,
    Timber,
    Groove,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Nest {
    #[default]
    Low,
    Held {
        keeper: Uuid,
        left: u8,
    },
    High,
    Empty,
    Family(Route),
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clutch {
    pub nest: Nest,
    pub flume: bool,
    pub line: u8,
    pub fled: bool,
    pub sheltered: u8,
}

impl Clutch {
    pub fn taught(self) -> bool { matches!(self.nest, Nest::Family(_)) }

    pub fn valid(self) -> bool {
        self.line <= FLOOD
            && self.sheltered < HATCH
            && match self.nest {
                Nest::Held { keeper, left } => {
                    !keeper.is_nil() && (1..=CARRY).contains(&left) && self.sheltered == 0
                },
                Nest::Empty => self.fled && self.line > 0 && self.sheltered == 0,
                Nest::Low => self.line < FLOOD,
                Nest::High => true,
                Nest::Family(_) => self.sheltered == 0,
            }
    }

    pub fn action(self, keeper: Uuid, high: bool, sneak: bool) -> Option<Task> {
        if !high && sneak {
            return Some(if self.flume {
                Task::PackFlume
            } else {
                Task::FitFlume
            });
        }
        match self.nest {
            Nest::Low if !high => Some(Task::LiftEggs),
            Nest::Held { keeper: owner, .. } if owner == keeper && (high || self.line < FLOOD) => {
                Some(if high {
                    Task::NestEggs
                } else {
                    Task::ReturnEggs
                })
            },
            _ => None,
        }
    }

    pub fn tend(&mut self, actor: Uuid, task: Task) -> bool {
        if actor.is_nil() || self.action(actor, task == Task::NestEggs, task.flume()) != Some(task)
        {
            return false;
        }
        match task {
            Task::LiftEggs => {
                self.nest = Nest::Held {
                    keeper: actor,
                    left: CARRY,
                }
            },
            Task::NestEggs => self.nest = Nest::High,
            Task::ReturnEggs => self.nest = Nest::Low,
            Task::FitFlume => self.flume = true,
            Task::PackFlume => self.flume = false,
            _ => return false,
        }
        if self.nest != Nest::High || !task.flume() {
            self.sheltered = 0;
        }
        true
    }

    /// The dry wash has a one-unit spill from the farm branch. With the
    /// board closed only residual vent water can reach the shelf. Both
    /// routes are downstream of the water meters and yield no new stock.
    pub fn cycle(&mut self, exposed: bool, rinsed: bool, before_groove: u8, groove: bool) {
        let overflow = if !exposed {
            0
        } else if rinsed {
            before_groove
        } else {
            1
        };
        let wet = !self.flume && overflow > u8::from(groove);
        self.line = if wet {
            (self.line + 1).min(FLOOD)
        } else {
            self.line.saturating_sub(2)
        };
        if let Nest::Held { keeper, left } = self.nest {
            // A disconnected helper cannot strand the clutch indefinitely.
            self.nest = if left > 1 {
                Nest::Held {
                    keeper,
                    left: left - 1,
                }
            } else {
                Nest::Low
            };
        }
        if self.nest == Nest::Low && self.line == FLOOD {
            self.fled = true;
            self.nest = Nest::Empty;
        } else if self.nest == Nest::Empty && self.line == 0 {
            self.nest = Nest::Low;
        }
        let route = match self.nest {
            Nest::High => Some(Route::Roof),
            Nest::Low if overflow > 0 && !wet && self.line == 0 => Some(if self.flume {
                Route::Timber
            } else {
                Route::Groove
            }),
            _ => None,
        };
        if let Some(route) = route {
            self.sheltered += 1;
            if self.sheltered == HATCH {
                self.nest = Nest::Family(route);
                self.sheltered = 0;
            }
        } else {
            self.sheltered = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_basket_can_only_be_carried_by_its_keeper() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let mut c = Clutch::default();
        assert!(c.tend(a, Task::LiftEggs));
        assert!(!c.tend(b, Task::NestEggs));
        assert!(!c.tend(b, Task::LiftEggs));
        for _ in 1..CARRY {
            c.cycle(true, false, 0, false);
            assert!(c.valid());
        }
        assert!(!c.tend(a, Task::ReturnEggs));
        c.cycle(true, false, 0, false);
        assert_eq!(c.nest, Nest::Empty);
        for _ in 0..FLOOD / 2 {
            c.cycle(true, true, 0, false);
        }
        assert!(c.fled && c.valid() && c.tend(b, Task::LiftEggs));
        assert!(c.tend(b, Task::NestEggs));
        for _ in 0..HATCH {
            c.cycle(true, true, 3, false);
        }
        assert_eq!(c.nest, Nest::Family(Route::Roof));
    }

    #[test]
    fn only_a_real_diversion_or_an_actual_vent_can_teach_the_family() {
        let mut c = Clutch::default();
        for _ in 0..FLOOD {
            c.cycle(false, false, 0, false);
            c.cycle(true, true, 0, true);
        }
        assert_eq!(c, Clutch::default());
        for _ in 0..FLOOD {
            c.cycle(true, true, 2, true);
        }
        assert_eq!(c.nest, Nest::Empty);
        for _ in 0..FLOOD {
            c.cycle(true, false, 0, true);
        }
        assert_eq!(c.nest, Nest::Family(Route::Groove));
        assert!(c.valid());
    }
}
