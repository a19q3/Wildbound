//! Seed terrace. Only completed work changes the water or pod balances.
use super::pollen::{Bloom, Plot, Seed};
use common::orun::{
    self,
    jug::{Jug, ROWS},
};
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub const HOLES: u8 = 3;
pub const ANKLE: u8 = 4;
pub const STRIDE: u8 = 60;
pub const PER_ROW: u8 = 2;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Spot {
    Track(u8),
    Hood,
    Basin,
    Screen,
}

impl Spot {
    pub fn feet(self) -> Vec3<f32> {
        let (x, y) = match self {
            Self::Track(i) => (115 - i32::from(i), 394),
            Self::Hood => (121, 391),
            Self::Basin => (119, 394),
            Self::Screen => (116, 391),
        };
        orun::feet(Vec3::new(x, y, 24))
    }

    pub fn near(self, p: Vec3<f32>) -> bool {
        let d = p - self.feet();
        match self {
            Self::Track(i) => {
                i < HOLES && d.x.abs() <= 0.50 && d.y.abs() < 1.13 && d.z.abs() < 0.75
            },
            Self::Basin | Self::Screen => d.magnitude_squared() <= 0.85 * 0.85,
            Self::Hood => d.magnitude_squared() <= 1.23 * 1.23,
        }
    }

    pub fn at(p: Vec3<f32>) -> Option<Self> {
        (0..HOLES)
            .map(Self::Track)
            .chain([Self::Hood, Self::Basin, Self::Screen])
            .find(|s| s.near(p))
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tend {
    Stamp(u8),
    Fill(u8),
    Plant(u8, Seed),
    Spread(bool),
    Decant,
    /// Spend condensate on the fixed bay instead of the nearest dry row.
    Store(u8),
    Turn(bool),
}

impl Tend {
    pub fn spot(self) -> Spot {
        match self {
            Self::Stamp(i) | Self::Fill(i) | Self::Plant(i, _) => Spot::Track(i),
            Self::Spread(_) => Spot::Hood,
            Self::Turn(_) => Spot::Screen,
            Self::Decant | Self::Store(_) => Spot::Basin,
        }
    }

    pub fn event(self) -> &'static str {
        match self {
            Self::Stamp(_) => "stamp",
            Self::Fill(_) => "fill",
            Self::Plant(..) => "plant",
            Self::Spread(true) => "spread",
            Self::Spread(false) => "fold",
            Self::Decant => "decant",
            Self::Store(_) => "store",
            Self::Turn(true) => "shield",
            Self::Turn(false) => "air",
        }
    }

    pub fn species(self) -> &'static str {
        match self {
            Self::Spread(_) => "013",
            Self::Turn(_) => "003",
            Self::Decant | Self::Store(_) => "026",
            _ => "004",
        }
    }
}

#[derive(Debug, Default, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Terrace {
    pub holes: u8,
    pub plants: u8,
    pub shade: bool,
    /// Only water actually lost by a drying row can condense on the trail.
    pub mist: u8,
    pub beads: u8,
    /// Progress to the next droplet on the active room clock.
    pub step: u8,
}

impl Terrace {
    pub fn valid(self) -> bool {
        self.holes <= HOLES
            && self.plants <= self.holes
            && self.beads <= ANKLE
            && self.mist <= ROWS as u8
            && self.step < STRIDE
            && (self.step == 0 || self.walking())
    }

    pub fn walking(self) -> bool { self.mist > 0 && self.beads < ANKLE }

    pub fn dry(&mut self, wet: i16) {
        // One drop per row. Uncollected drops dissipate at the next drying.
        self.mist = wet.clamp(0, ROWS) as u8;
        self.step = 0;
    }

    pub fn tick(&mut self) -> bool {
        if !self.walking() {
            return false;
        }
        self.step += 1;
        if self.step < STRIDE {
            return false;
        }
        self.step = 0;
        self.mist -= 1;
        self.beads += 1;
        true
    }

    pub fn blocks(self, p: Vec3<i32>) -> bool {
        let q = orun::local(p.xy());
        q.y == 394 && (116 - i32::from(self.holes)..=115).contains(&q.x)
    }
}

impl Plot {
    pub fn tend(self, spot: Spot, pods: u8, jug: Jug, cistern: Option<u8>, sneak: bool) -> Option<Tend> {
        let t = self.terrace;
        match spot {
            Spot::Track(i) if sneak => {
                (i < HOLES && i + 1 == t.holes && i >= t.plants).then_some(Tend::Fill(i))
            },
            Spot::Track(i) if i == t.holes && i < HOLES && pods > 0 => Some(Tend::Stamp(i)),
            Spot::Track(i) if i < t.holes && i == t.plants => {
                let seed = self.seed?;
                if self.crop.is_some() && (t.plants == 0 || self.crop != Some((seed, 2))) {
                    return None;
                }
                Some(Tend::Plant(i, seed))
            },
            Spot::Screen if self.flight.is_none() => Some(Tend::Turn(!self.screen.closed)),
            Spot::Hood if !self.flight.is_some_and(|(b, _)| b == Bloom::Bell) => {
                Some(Tend::Spread(!t.shade))
            },
            Spot::Basin if sneak => cistern
                .filter(|&stored| stored < orun::tank::CAPACITY && t.beads >= PER_ROW)
                .map(Tend::Store),
            Spot::Basin
                if t.beads >= PER_ROW
                    && jug.watered + jug.carried < ROWS
                    && jug.remaining() > 0 =>
            {
                Some(Tend::Decant)
            },
            _ => None,
        }
    }

    pub fn work(&mut self, job: Tend, pods: &mut u8, jug: &mut Jug, cistern: &mut Option<u8>) -> Option<()> {
        let sneak = matches!(job, Tend::Fill(_) | Tend::Store(_));
        if self.tend(job.spot(), *pods, *jug, *cistern, sneak) != Some(job) {
            return None;
        }
        match job {
            Tend::Stamp(_) => {
                self.terrace.holes += 1;
                *pods -= 1;
            },
            Tend::Fill(_) => self.terrace.holes -= 1,
            Tend::Plant(_, seed) => {
                self.seed = None;
                self.crop = Some((seed, 2));
                self.terrace.plants += 1;
            },
            Tend::Turn(closed) => self.screen.closed = closed,
            Tend::Spread(on) => self.terrace.shade = on,
            Tend::Store(stored) => {
                self.terrace.beads -= PER_ROW;
                *cistern = Some(stored + 1);
            },
            Tend::Decant => {
                self.terrace.beads -= PER_ROW;
                jug.watered += 1;
            },
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::pollen::{Seed::Marsh, Task},
        *,
    };
    use Tend::*;

    #[test]
    fn planted_tracks_boost_two_picks_then_the_trail_can_reopen() {
        let mut plot = Plot::default();
        let mut food = 3;
        let mut jug = Jug {
            watered: 1,
            ..Default::default()
        };
        for i in 0..HOLES {
            assert_eq!(plot.work(Stamp(i + 1), &mut food, &mut jug, &mut None), None);
            plot.work(Stamp(i), &mut food, &mut jug, &mut None).unwrap();
            plot.seed = Some(Marsh);
            plot.work(Plant(i, Marsh), &mut food, &mut jug, &mut None).unwrap();
            assert!(plot.valid());
            assert!(plot.work(Fill(i), &mut food, &mut jug, &mut None).is_none());
        }
        assert_eq!(food, 0);
        assert_eq!(plot.harvest(1, 0), Some(4));
        plot.picked();
        assert_eq!(plot.harvest(1, 3), Some(3));
        plot.picked();
        assert_eq!(plot.harvest(1, 0), None);
        assert_eq!(plot.terrace.plants, 0);
        for i in (0..HOLES).rev() {
            plot.work(Fill(i), &mut food, &mut jug, &mut None).unwrap();
        }
        assert_eq!(plot.terrace, Terrace::default());
        assert_eq!(food, 0);
    }

    #[test]
    fn the_hood_excludes_an_incoming_wing_in_both_orders() {
        let mut plot = Plot::default();
        let mut food = 0;
        let mut jug = Jug::default();
        plot.work(Spread(true), &mut food, &mut jug, &mut None).unwrap();
        assert_eq!(plot.apply(Task::Lead(Bloom::Bell), 0), None);
        plot.work(Spread(false), &mut food, &mut jug, &mut None).unwrap();
        plot.apply(Task::Lead(Bloom::Bell), 0).unwrap();
        assert_eq!(plot.work(Spread(true), &mut food, &mut jug, &mut None), None);
    }

    #[test]
    fn a_reserved_row_can_still_send_dew_to_storage_without_falling_back_to_watering() {
        let mut plot = Plot::default();
        let mut food = 0;
        let mut jug = Jug { carried: 2, ..Default::default() };
        let mut tank = Some(orun::tank::CAPACITY - 1);
        plot.terrace.beads = ANKLE;
        assert_eq!(plot.tend(Spot::Basin, 0, jug, tank, false), None);
        assert_eq!(plot.work(Store(0), &mut food, &mut jug, &mut tank), None);
        let job = plot.tend(Spot::Basin, 0, jug, tank, true).unwrap();
        plot.work(job, &mut food, &mut jug, &mut tank).unwrap();
        assert_eq!(tank, Some(orun::tank::CAPACITY));
        assert_eq!(plot.work(job, &mut food, &mut jug, &mut tank), None);
        assert_eq!((jug.carried, jug.watered, plot.terrace.beads), (2, 0, ANKLE - PER_ROW));
        for bay in [None, tank] {
            assert_eq!(plot.tend(Spot::Basin, 0, Jug::default(), bay, true), None);
            assert_eq!(plot.tend(Spot::Basin, 0, Jug::default(), bay, false), Some(Decant));
        }
    }

    #[test]
    fn every_bead_spends_a_drying_row_and_respects_carried_water() {
        let mut plot = Plot::default();
        let mut food = 0;
        let mut jug = Jug {
            carried: 1,
            watered: 1,
            ..Default::default()
        };
        for _ in 0..3 {
            plot.terrace.dry(2);
            for _ in 0..2 * STRIDE {
                plot.terrace.tick();
            }
        }
        assert_eq!((plot.terrace.beads, plot.terrace.mist), (4, 2));
        assert!(plot.work(Decant, &mut food, &mut jug, &mut None).is_none());
        jug.watered = 0;
        plot.work(Decant, &mut food, &mut jug, &mut None).unwrap();
        assert_eq!((plot.terrace.beads, jug.watered, jug.carried), (2, 1, 1));
        assert!(plot.work(Decant, &mut food, &mut jug, &mut None).is_none());
        for _ in 0..3 * STRIDE {
            plot.terrace.tick();
        }
        assert_eq!((plot.terrace.beads, plot.terrace.mist), (4, 0));
    }
}
