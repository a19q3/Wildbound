//! The three flowering stations share the nursery water and pantry.
//! A pollen mark identifies the previous donor, never a second cargo slot.
use super::nursery::PANTRY;
use common::orun::{feet, jug::ROWS};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use vek::Vec3;

pub const FLIGHT: u8 = 54;
pub const REST: u8 = 60;
pub const STATIONS: [Bloom; 3] = [Bloom::Sun, Bloom::Bell, Bloom::Wild];

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub enum Bloom {
    Sun,
    Bell,
    Wild,
}

impl Bloom {
    pub fn root(self) -> Vec3<f32> {
        feet(match self {
            Self::Sun => Vec3::new(113, 391, 24),
            Self::Bell => Vec3::new(119, 391, 24),
            Self::Wild => Vec3::new(116, 388, 24),
        })
    }

    pub fn downwind(self) -> Vec3<f32> { self.root() - Vec3::unit_y() * 1.25 }

    pub fn at(pos: Vec3<f32>) -> Option<Self> {
        STATIONS
            .into_iter()
            .find(|b| b.downwind().distance(pos) <= 0.87)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Sun => "orun-pollen-sun",
            Self::Bell => "orun-pollen-bell",
            Self::Wild => "orun-pollen-wild",
        }
    }
}

/// Each peer measures its own samples. No timing claim travels on the wire.
#[derive(Clone, Copy)]
pub struct Approach {
    station: Bloom,
    origin: Vec3<f32>,
    start: Instant,
    seen: Instant,
}

impl Approach {
    const STILL: Duration = Duration::from_secs(1);

    pub fn sample(previous: Option<Self>, pos: Vec3<f32>, now: Instant) -> Option<Self> {
        let station = Self::station(pos)?;
        let mut current = previous.filter(|p| p.holds(pos, now)).unwrap_or(Self {
            station,
            origin: pos,
            start: now,
            seen: now,
        });
        current.seen = now;
        Some(current)
    }

    fn station(pos: Vec3<f32>) -> Option<Bloom> {
        Bloom::at(pos).or_else(|| super::wing::at(pos))
    }

    fn holds(self, pos: Vec3<f32>, now: Instant) -> bool {
        pos.distance(self.origin) <= 0.12
            && now.duration_since(self.seen) <= Duration::from_millis(350)
            && Self::station(pos) == Some(self.station)
    }

    pub fn observed_at(self, now: Instant) -> bool { self.seen == now }

    pub fn ready(self, pos: Vec3<f32>, now: Instant) -> bool {
        self.holds(pos, now) && now.duration_since(self.start) >= Self::STILL
    }

    /// Use only observed time so pausing never finishes the animation.
    pub fn opening(self, pos: Vec3<f32>, now: Instant) -> f32 {
        if self.holds(pos, now) {
            (self.seen.duration_since(self.start).as_secs_f32() / Self::STILL.as_secs_f32()).min(1.)
        } else {
            0.
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub enum Seed {
    Honey,
    Marsh,
}

impl Seed {
    pub fn name(self) -> &'static str {
        match self {
            Self::Honey => "orun-pollen-honey",
            Self::Marsh => "orun-pollen-marsh",
        }
    }

    pub fn rows(self) -> i16 { if self == Self::Marsh { 1 } else { ROWS } }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub enum Task {
    Lead(Bloom),
    Recall(Bloom),
    Save(Bloom, Seed),
    Sow(Seed),
}

impl Task {
    pub fn flower(self) -> Bloom {
        match self {
            Self::Lead(b) | Self::Recall(b) | Self::Save(b, _) => b,
            Self::Sow(_) => Bloom::Wild,
        }
    }

    pub fn event(self) -> &'static str {
        match self {
            Self::Lead(_) => "lead",
            Self::Recall(_) => "recall",
            Self::Save(..) => "seed",
            Self::Sow(_) => "sow",
        }
    }
}

#[derive(Debug, Default, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plot {
    pub last: Option<Bloom>,
    pub flight: Option<(Bloom, u8)>,
    pub rest: u8,
    pub donor: Option<Bloom>,
    pub seed: Option<Seed>,
    pub crop: Option<(Seed, u8)>,
    #[serde(default)]
    pub terrace: super::terrace::Terrace,
}

impl Plot {
    pub fn valid(self) -> bool {
        self.flight.is_none_or(|(to, ticks)| {
            (1..=FLIGHT).contains(&ticks) && self.last != Some(to) && self.rest == 0
        }) && self.rest <= REST
            && (self.rest == 0 || self.last.is_some())
            && self
                .donor
                .is_none_or(|from| self.last.is_some_and(|to| to != Bloom::Wild && to != from))
            && self.terrace.valid()
            && (self.terrace.plants == 0 || self.crop.is_some())
            && !(self.terrace.shade && matches!(self.flight, Some((Bloom::Bell, _))))
            && self.crop.is_none_or(|(_, n)| (1..=2).contains(&n))
    }

    pub fn cross(self) -> Option<Seed> {
        Some(if self.donor? == Bloom::Wild {
            Seed::Marsh
        } else {
            Seed::Honey
        })
    }

    pub fn task(self, station: Bloom, rows: i16, sneak: bool) -> Option<Task> {
        if let Some((to, _)) = self.flight {
            return (sneak && station == to).then_some(Task::Recall(to));
        }
        if sneak && station == Bloom::Wild && self.crop.is_none() {
            return self.seed.map(Task::Sow);
        }
        if sneak && self.last == Some(station) && self.seed.is_none() {
            let kind = self.cross()?;
            return (rows >= kind.rows()).then_some(Task::Save(station, kind));
        }
        (!sneak
            && self.last != Some(station)
            && self.rest == 0
            && !(self.terrace.shade && station == Bloom::Bell))
            .then_some(Task::Lead(station))
    }

    /// Return the water cost from the shared herb rows. The caller commits
    /// the plot, water balance and action receipt in one room edit.
    pub fn apply(&mut self, task: Task, rows: i16) -> Option<i16> {
        if self.task(task.flower(), rows, !matches!(task, Task::Lead(_))) != Some(task) {
            return None;
        }
        match task {
            Task::Lead(to) => self.flight = Some((to, FLIGHT)),
            Task::Recall(_) => self.flight = None,
            Task::Save(_, kind) => {
                self.seed = Some(kind);
                self.donor = None;
                return Some(1);
            },
            Task::Sow(kind) => {
                self.crop = Some((kind, 2));
                self.seed = None;
            },
        }
        Some(0)
    }

    /// Only a landing changes cargo. The wild margin accepts no seed.
    pub fn tick(&mut self) -> bool {
        self.rest = self.rest.saturating_sub(1);
        let Some((to, left)) = self.flight else {
            return false;
        };
        if left > 1 {
            self.flight = Some((to, left - 1));
            return false;
        }
        self.flight = None;
        self.donor = self.last.filter(|_| to != Bloom::Wild);
        if self.last.is_some() {
            self.rest = REST;
        }
        self.last = Some(to);
        true
    }

    pub fn harvest(self, rows: i16, pods: u8) -> Option<u8> {
        let amount = match (rows, self.crop) {
            (ROWS, Some((Seed::Honey, _))) => 5,
            (ROWS, _) => 3,
            (1, Some((Seed::Marsh, _))) => 2,
            _ => return None,
        };
        // A full harvest must still fit at least its ordinary yield.
        let space = PANTRY.checked_sub(pods)?;
        let bonus = self.terrace.plants.saturating_sub(1);
        (space >= amount.min(3)).then_some((amount + bonus).min(space))
    }

    pub fn picked(&mut self) {
        self.donor = None;
        self.crop = self
            .crop
            .and_then(|(kind, n)| (n > 1).then(|| (kind, n - 1)));
        if self.crop.is_none() {
            self.terrace.plants = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Bloom::*, Seed::*, Task::*, *};

    fn fly(plot: &mut Plot, to: Bloom) {
        assert_eq!(plot.apply(Lead(to), 2), Some(0));
        assert!(plot.valid());
        let cargo = plot.last;
        for _ in 1..FLIGHT {
            assert!(!plot.tick());
            assert_eq!(plot.last, cargo);
        }
        assert!(plot.tick());
        assert_eq!(plot.last, Some(to));
        assert!(plot.valid());
    }

    #[test]
    fn wings_track_the_current_visit_without_advancing_during_a_pause() {
        let pos = Bell.downwind();
        let start = Instant::now();
        let t = |ms| start + Duration::from_millis(ms);
        let mut visit = None;
        for i in 0..=4 {
            let now = t(i * 250);
            visit = Approach::sample(visit, pos, now);
            let a = visit.unwrap();
            assert_eq!(a.opening(pos, now), i as f32 * 0.25);
            assert_eq!(a.ready(pos, now), i == 4);
        }
        let a = visit.unwrap();
        assert_eq!(a.opening(Sun.downwind(), t(1010)), 0.);
        assert_eq!(a.opening(pos, t(1500)), 0.);
        assert!(Approach::sample(visit, Bell.root(), t(1010)).is_none());
    }

    #[test]
    fn only_a_completed_visit_overwrites_the_donor() {
        let mut p = Plot::default();
        fly(&mut p, Sun);
        p.apply(Lead(Bell), 2).unwrap();
        assert_eq!(p.apply(Save(Bell, Honey), 2), None);
        assert_eq!(p.apply(Recall(Bell), 2), Some(0));
        assert_eq!(p.last, Some(Sun));
        fly(&mut p, Wild);
        assert_eq!(p.cross(), None);
        assert_eq!(p.apply(Lead(Bell), 2), None);
        for _ in 0..REST {
            p.tick();
        }
        fly(&mut p, Bell);
        assert_eq!(p.cross(), Some(Marsh));
        assert_eq!(p.apply(Save(Bell, Honey), 2), None);
        assert_eq!(p.apply(Save(Bell, Marsh), 0), None);
        assert_eq!(p.apply(Save(Bell, Marsh), 1), Some(1));
        assert_eq!(p.apply(Save(Bell, Marsh), 1), None);
        p.apply(Sow(Marsh), 0).unwrap();
        for _ in 0..2 {
            assert_eq!(p.harvest(1, 4), Some(2));
            assert_eq!(p.harvest(1, 5), None);
            p.picked();
        }
        assert_eq!(p.harvest(1, 0), None);
    }

    #[test]
    fn a_short_route_yields_two_honey_crops_or_immediate_food() {
        let mut p = Plot::default();
        fly(&mut p, Bell);
        fly(&mut p, Sun);
        let mut ordinary = p;
        ordinary.picked();
        assert!(ordinary.cross().is_none());
        assert_eq!(p.apply(Save(Sun, Honey), 1), None);
        assert_eq!(p.apply(Save(Sun, Honey), 2), Some(1));
        assert_eq!(p.apply(Sow(Marsh), 1), None);
        p.apply(Sow(Honey), 1).unwrap();
        assert_eq!(p.harvest(1, 0), None);
        for _ in 0..2 {
            assert_eq!(p.harvest(2, 0), Some(5));
            assert_eq!(p.harvest(2, 2), Some(4));
            assert_eq!(p.harvest(2, 4), None);
            p.picked();
        }
        assert_eq!(p.harvest(2, 0), Some(3));
    }
}
