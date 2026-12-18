//! The wet boot. Positions are shared by the collision sampler, field
//! hints and moving figures. Only the room decides who stood in the jet.
use super::wild::{COUNT, Call, Gesture, Shoal, perch};
use common::{orun, uuid::Uuid};
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub const ARRIVE: u16 = 75;
pub const FIRE: u16 = ARRIVE + 60;
pub const CLEAR: u16 = FIRE + 36;
pub const END: u16 = CLEAR + ARRIVE;

pub fn mark() -> Vec3<f32> { orun::feet(Vec3::new(112, 399, 24)) }
pub fn nozzle() -> Vec3<f32> { mark() - Vec3::unit_x() * 2. }
pub fn wheel() -> Vec3<f32> { mark() + Vec3::unit_x() * 2. }

/// South lip of the service bench, clear of all six send stations.
pub fn rinse_socket() -> Vec3<f32> { mark() + Vec3::new(-3.4, -0.75, 0.) }
pub fn by_rinse(pos: Vec3<f32>) -> bool { pos.distance(rinse_socket()) <= 0.95 }

/// Stay on the apron. Jumping straight up or leaving the district cannot
/// turn the wheel. A second keeper standing in the stream still gets wet.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lane {
    clear: bool,
    aside: bool,
}

impl Lane {
    pub fn sample(caller: Uuid, feet: impl Iterator<Item = (Uuid, Vec3<f32>)>) -> Self {
        let mut lane = Self {
            clear: true,
            aside: false,
        };
        for (id, p) in feet {
            let d = p - mark();
            if !d.x.is_finite() || !d.y.is_finite() || !d.z.is_finite() {
                continue;
            }
            if d.x.abs() <= 2. && d.y.abs() <= 0.56 && (-1.2..=0.65).contains(&d.z) {
                lane.clear = false;
            }
            if id == caller
                && d.x.abs() <= 1.25
                && d.z.abs() <= 0.45
                && (0.85..=2.55).contains(&d.y.abs())
            {
                lane.aside = true;
            }
        }
        lane
    }

    pub fn hit(self) -> bool { self.aside && self.clear }

    pub fn blocked(self) -> bool { !self.clear }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Impact {
    Boots,
    Miss,
    Reverse,
    Bed,
    Reserved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub caller: Uuid,
    pub call: Call,
    pub age: u16,
    pub impact: Option<Impact>,
}

impl Run {
    pub fn owned(self) -> bool { self.call.gesture == Gesture::Screen }

    pub fn pose(self) -> (Vec3<f32>, f32) {
        let home = if self.owned() {
            perch(self.call.slot)
        } else {
            super::pump::bank(self.call.slot, self.call.south)
        };
        let path = [
            home,
            if self.owned() || self.call.south {
                Vec3::new(nozzle().x, home.y, home.z)
            } else {
                super::pump::doorway()
            },
            nozzle(),
        ];
        let t = f32::from(self.age.min(END - self.age).min(ARRIVE)) / f32::from(ARRIVE);
        if t == 1. {
            return (nozzle(), -std::f32::consts::FRAC_PI_2);
        }
        let (a, b, t) = if t < 0.5 {
            (path[0], path[1], t * 2.)
        } else {
            (path[1], path[2], t * 2. - 1.)
        };
        let d = if self.age > CLEAR { a - b } else { b - a };
        (a + (b - a) * t, (-d.x).atan2(d.y))
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wheel {
    pub run: Option<Run>,
    pub learned: bool,
    pub last: Option<Impact>,
}

impl Shoal {
    pub fn at_wheel(&self, slot: u8, owned: bool) -> bool {
        self.wheel
            .run
            .is_some_and(|r| r.owned() == owned && r.call.slot == slot)
    }

    pub fn valid_wheel(&self) -> bool {
        let Some(r) = self.wheel.run else { return true };
        let i = usize::from(r.call.slot);
        if i >= COUNT
            || r.caller.is_nil()
            || r.age >= END
            || !r.call.jet()
            || (r.age >= FIRE) != r.impact.is_some()
        {
            return false;
        }
        if r.owned() {
            !r.call.south
                && self.roost[i].is_some_and(|a| {
                    a.keeper == r.caller
                        && a.settling == 0
                        && a.trip == 0
                        && a.full == (r.age < FIRE || r.impact == Some(Impact::Reserved))
                })
        } else {
            !matches!(r.impact, Some(Impact::Bed | Impact::Reserved))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_room_checks_the_caller_and_every_bystander() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let side = mark() + Vec3::unit_y();
        let hit = |p| Lane::sample(a, std::iter::once((a, p))).hit();
        assert!(hit(side) && hit(mark() - Vec3::unit_y()));
        assert!(!hit(mark()) && !hit(side + Vec3::unit_z()) && !hit(nozzle()));
        assert!(!Lane::sample(a, [(a, side), (b, mark())].into_iter()).hit());
        assert!(!Lane::sample(a, [(b, side)].into_iter()).hit());
    }
}
