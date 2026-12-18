//! Track rubbings belong to the home. The night carrier tends one local
//! plant between the covered trough and the Veilmist spring.
use super::{
    nursery::{self, PANTRY},
    spring,
};
use common::{
    orun,
    terrain::{Block, BlockKind},
};
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub const BANK: u16 = 90;
pub const DRINK: u16 = BANK + 45;
pub const ROOT: u16 = DRINK + 120;
pub const FINISH: u16 = ROOT + 45;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    Pool,
    Saddle,
    Lamp,
}

impl Site {
    pub fn feet(self) -> Vec3<f32> {
        match self {
            Self::Pool => orun::feet(orun::SITES[2].1),
            Self::Saddle => orun::feet(orun::SITES[4].1),
            Self::Lamp => orun::feet(Vec3::new(201, 130, 36)),
        }
    }

    pub fn at(pos: Vec3<f32>) -> Option<Self> {
        [Self::Pool, Self::Saddle, Self::Lamp]
            .into_iter()
            .find(|s| {
                let d = s.feet() - pos;
                d.z.abs() < 0.7 && d.magnitude() <= if *s == Self::Lamp { 0.95 } else { 1.6 }
            })
    }

    pub fn supported(self, get: impl Fn(Vec3<i32>) -> Option<Block>) -> bool {
        let firm = |point: Vec3<f32>| {
            let p = point.floor().as_::<i32>();
            get(p - Vec3::unit_z()).is_some_and(|b| b.is_solid())
                && [p, p + Vec3::unit_z()]
                    .into_iter()
                    .all(|q| get(q).is_some_and(|b| !b.is_solid() && !b.kind().is_liquid()))
        };
        let wet = |point: Vec3<f32>| {
            get(point.floor().as_::<i32>() - Vec3::unit_z())
                .is_some_and(|b| b.kind() == BlockKind::Water)
        };
        firm(self.feet())
            && match self {
                Self::Pool => wet(orun::feet(orun::jug::POOL)),
                Self::Saddle => true,
                Self::Lamp => {
                    wet(spring::source())
                        && (0..=3).all(|dy| {
                            firm(orun::feet(Vec3::new(199, 130 + dy, 36)))
                                && firm(orun::feet(Vec3::new(198, 130 + dy, 36)))
                        })
                },
            }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Task {
    Print,
    Dew,
    Weave,
    Screen,
    Light,
    Pick,
}

impl Task {
    pub fn site(self) -> Site {
        match self {
            Self::Print => Site::Pool,
            Self::Dew => Site::Saddle,
            _ => Site::Lamp,
        }
    }

    pub fn event(self) -> &'static str {
        match self {
            Self::Print => "day_print",
            Self::Dew => "dew_print",
            Self::Weave => "weave",
            Self::Screen => "screen",
            Self::Light => "light",
            Self::Pick => "mist_pick",
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Lane {
    pub pool: bool,
    pub saddle: bool,
    pub covered: bool,
    pub leg: u16,
    pub ripe: bool,
    pub spent: bool,
}

impl Lane {
    pub fn matched(self) -> bool { self.pool && self.saddle }

    pub fn valid(self, shaded: bool, reserved: bool) -> bool {
        (!self.covered || self.matched() && shaded && !reserved)
            && (self.leg == 0 || self.covered && !self.ripe && !self.spent && self.leg < FINISH)
            && (!(self.ripe || self.spent) || self.matched() && shaded)
    }

    pub fn task(
        self,
        site: Site,
        shaded: bool,
        reserved: bool,
        pods: u8,
        sneak: bool,
    ) -> Option<Task> {
        match site {
            Site::Pool => (!self.pool).then_some(Task::Print),
            Site::Saddle => (!self.saddle).then_some(Task::Dew),
            Site::Lamp if !self.matched() => None,
            Site::Lamp if sneak => self.covered.then_some(Task::Light),
            Site::Lamp if self.ripe => (pods < PANTRY).then_some(Task::Pick),
            Site::Lamp if reserved || self.covered => None,
            Site::Lamp if !shaded => Some(Task::Weave),
            Site::Lamp => Some(Task::Screen),
        }
    }

    // The pod is rooted here. Changing workers never carries it abroad.
    pub fn stop(&mut self) {
        self.covered = false;
        self.leg = 0;
    }

    pub fn apply(&mut self, t: Task, shaded: bool, reserved: bool, pods: &mut u8) -> Option<()> {
        if self.task(t.site(), shaded, reserved, *pods, t == Task::Light) != Some(t) {
            return None;
        }
        match t {
            Task::Print => self.pool = true,
            Task::Dew => self.saddle = true,
            Task::Weave | Task::Screen => self.covered = true,
            Task::Light => self.stop(),
            Task::Pick => {
                self.ripe = false;
                *pods += 1;
            },
        }
        Some(())
    }

    /// Dawn clears the shift, never an unpicked pod. Empty homes can see
    /// daylight, but cannot perform a new trip while nobody is playing.
    pub fn sunrise(&mut self) {
        self.spent = false;
        self.leg = 0;
    }

    pub fn running(self, night: bool) -> bool { night && self.covered && !self.ripe && !self.spent }

    pub fn tick(&mut self, night: bool) -> bool {
        if !night {
            self.sunrise();
        }
        if !self.running(night) {
            return false;
        }
        self.leg += 1;
        if self.leg < FINISH {
            return false;
        }
        self.leg = 0;
        self.spent = true;
        self.ripe = true;
        true
    }

    pub fn pose(self) -> (Vec3<f32>, f32) {
        let start = nursery::garden();
        let stop = spring::bank();
        let d = stop - start;
        let (t, yaw) = if self.leg <= DRINK {
            (
                f32::from(self.leg.min(BANK)) / f32::from(BANK),
                (-d.x).atan2(d.y),
            )
        } else {
            (
                f32::from(ROOT.saturating_sub(self.leg)) / f32::from(ROOT - DRINK),
                d.x.atan2(-d.y),
            )
        };
        (start + d * t, yaw)
    }
}

#[test]
fn opening_the_lamp_or_restarting_the_shift_cannot_grow_a_second_pod() {
    let mut l = Lane::default();
    let mut pods = 0;
    for t in [Task::Dew, Task::Print, Task::Weave] {
        assert_eq!(l.apply(t, false, false, &mut pods), Some(()));
        assert_eq!(l.apply(t, false, false, &mut pods), None);
    }
    for _ in 0..DRINK {
        assert!(!l.tick(true));
    }
    assert_eq!(l.pose().0, spring::bank());
    assert_eq!(l.apply(Task::Light, true, false, &mut pods), Some(()));
    assert_eq!(l.leg, 0);
    assert_eq!(l.apply(Task::Screen, true, true, &mut pods), None);
    l.apply(Task::Screen, true, false, &mut pods).unwrap();
    for i in 1..=FINISH {
        assert_eq!(l.tick(true), i == FINISH);
    }
    let mut full = PANTRY;
    assert_eq!(l.apply(Task::Pick, true, false, &mut full), None);
    l.apply(Task::Pick, true, false, &mut pods).unwrap();
    l.stop();
    l.apply(Task::Screen, true, false, &mut pods).unwrap();
    for _ in 0..FINISH {
        assert!(!l.tick(true));
    }
    assert_eq!(pods, 1);
    l.tick(false);
    for i in 1..=FINISH {
        assert_eq!(l.tick(true), i == FINISH);
    }
    l.sunrise();
    assert!(l.ripe);
}
