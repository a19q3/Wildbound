//! The optical scale, the distant figure and the journal use the same
//! active-room clock. Opening a chart never starts a contact.
use super::Pulse;
use crate::msg::orun::voyage::Port;
use common::uuid::Uuid;
use serde::{Deserialize, Serialize};

/// A survey watch is one default game day. It stops with the pump clock
/// even when the keeper changes the lighting or leaves a home asleep.
pub const WATCH: i64 = 1_800_000;
pub const METRES_PER_TOOTH: f32 = 24.;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wake {
    pub from: Port,
    pub encounter: i64,
    pub ms: i64,
    pub revision: i64,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Survey {
    pub observer: Option<Uuid>,
    pub sight_ms: Option<i64>,
    pub answer_ms: Option<i64>,
    pub wake: Option<Wake>,
}

/// A slow, reversible crossing. One tooth is 24 m east along the outer
/// shelf. Nell's old engraving is zero. Interpolate in thousandths of a
/// tooth with integer room time so replays agree even on long-lived homes.
pub fn marks(ms: i64) -> i32 {
    let t = ms.rem_euclid(4 * WATCH);
    let points = [3000, 5000, 3000, 1000, 3000];
    let i = (t / WATCH) as usize;
    let u = t % WATCH;
    let ease = u * u * (3 * WATCH - 2 * u) / (WATCH * WATCH);
    (points[i] + (points[i + 1] - points[i]) * ease / WATCH) as i32
}

impl Pulse {
    pub fn can_fit_vane(self) -> bool {
        self.survey.wake.is_some() || (self.sight.is_some() && self.notes > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_course_round_trips_and_the_roof_stays_fixed() {
        assert_eq!([0, 1, 2, 3, 4].map(|n| marks(n * WATCH)), [
            3000, 5000, 3000, 1000, 3000
        ]);
        assert_eq!(marks(WATCH / 2), 4000);
        assert_eq!(marks(5 * WATCH / 2), 2000);
        for i in 0..4 * WATCH / 1000 {
            let t = i * 1000;
            assert_eq!(marks(t), marks(t + 4 * WATCH));
            assert!((marks(t + 1000) - marks(t)).abs() <= 2);
        }
        assert!((1000..=5000).contains(&marks(i64::MAX)));
    }

    #[test]
    fn a_return_is_an_independent_bearing_but_never_completes_the_pulse() {
        let mut p = Pulse::default();
        p.sight = Some(2);
        assert!(!p.can_fit_vane());
        p.notes = 1;
        assert!(p.can_fit_vane() && !p.answered());
        p.sight = None;
        assert!(!p.can_fit_vane());
        p.notes = 0;
        for from in [Port::Pelagos, Port::Mordane] {
            p.survey.wake = Some(Wake {
                from,
                encounter: 1,
                ms: 90000,
                revision: 4,
            });
            assert!(p.can_fit_vane() && !p.answered());
        }
    }
}
