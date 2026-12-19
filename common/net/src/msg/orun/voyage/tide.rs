//! Passage-driven swell at the home quay. The tide is common to both fleets.
//! Losing support spills the lift without resetting the passage clock.
use super::{CONTACT, Chart, INTERVAL};
use crate::msg::orun::pump::Pulse;
use common::{
    orun,
    terrain::{Block, SpriteKind},
};
use vek::{Vec2, Vec3};

pub const TRAVEL_MS: i64 = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tide {
    Low,
    Rising(i64),
    High,
    Falling(i64),
}

impl Chart {
    pub fn tide(&self, now: i64) -> Tide {
        let Some(first) = self.first else {
            return Tide::Low;
        };
        let elapsed = now.saturating_sub(first);
        if elapsed < -TRAVEL_MS {
            return Tide::Low;
        }
        let phase = elapsed.rem_euclid(INTERVAL);
        if phase < CONTACT {
            Tide::High
        } else if phase < CONTACT + TRAVEL_MS {
            Tide::Falling(phase - CONTACT)
        } else if phase >= INTERVAL - TRAVEL_MS {
            Tide::Rising(phase - (INTERVAL - TRAVEL_MS))
        } else {
            Tide::Low
        }
    }

    /// The four-cell stilling basin floods to grade even if an overloaded
    /// plate has cut the lift off. No water is placed on either exit.
    pub fn basin(&self, ms: i64) -> [(Vec3<i32>, Block); 4] {
        let block = if self.tide(ms).level() >= 0.5 {
            Block::water(SpriteKind::Empty)
        } else {
            Block::empty()
        };
        [105, 106, 107, 108].map(|x| (orun::world(Vec2::new(x, 407)).with_z(orun::SEA + 23), block))
    }

    pub fn lift(&self, pulse: &Pulse) -> f32 {
        if pulse.lift_ready() {
            self.tide(pulse.ms).level()
        } else {
            0.0
        }
    }
}

impl Tide {
    pub fn level(self) -> f32 {
        match self {
            Self::Low => 0.0,
            Self::Rising(ms) => ms as f32 / TRAVEL_MS as f32,
            Self::High => 1.0,
            Self::Falling(ms) => 1.0 - ms as f32 / TRAVEL_MS as f32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ports_share_the_crest_even_after_the_departure_window_rolls() {
        let first = 3 * INTERVAL;
        let mut chart = Chart::default();
        assert_eq!(chart.tide(first), Tide::Low);
        chart.first = Some(first);
        assert_eq!(chart.tide(first - INTERVAL), Tide::Low);
        for i in [0, 1, 1000] {
            let opens = first + i * INTERVAL;
            assert_eq!(chart.window(opens), (1 + i, opens));
            assert_eq!(chart.tide(opens - TRAVEL_MS - 1), Tide::Low);
            assert_eq!(chart.tide(opens - 2500).level(), 0.5);
            assert_eq!(chart.tide(opens), Tide::High);
            let close = opens + CONTACT;
            assert_eq!(chart.window(close), (2 + i, opens + INTERVAL));
            assert_eq!(chart.tide(close - 1), Tide::High);
            assert_eq!(chart.tide(close), Tide::Falling(0));
            assert_eq!(chart.tide(close + 2500).level(), 0.5);
            assert_eq!(chart.tide(close + TRAVEL_MS), Tide::Low);
        }
    }

    #[test]
    fn pressure_recovery_tracks_the_current_wave_without_an_unlock() {
        let chart = Chart {
            first: Some(7000),
            ..Chart::default()
        };
        let mut p = Pulse {
            ms: 4500,
            ..Pulse::default()
        };
        assert_eq!(chart.lift(&p), 0.);
        p.joint.rinsed = true;
        assert!(p.refuge().is_none());
        assert_eq!(chart.lift(&p), 0.5);
        p.plate.full = true;
        assert_eq!(chart.lift(&p), 0.);
        p.plate.braced = true;
        p.ms += 2500;
        assert_eq!(chart.lift(&p), 1.);
        p.joint.flex = true;
        assert_eq!(chart.lift(&p), 0.);
    }
}
