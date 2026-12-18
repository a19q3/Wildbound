//! One parcel from the three-cell ledge runs over the fixed doorstep.
//! A hold requires actual contact in the current sample.
pub mod branch;
use super::BEARING_LIMIT;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Direction {
    East,
    West,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Feet {
    /// Peak simultaneous weight on the lip during the sample, including parked
    /// loads.
    pub load: u8,
    pub paused: Option<Direction>,
    pub crossed: Option<Direction>,
    pub clear: bool,
    pub visitors: bool,
    /// Opposite directions in one sample still contribute their weight.
    pub opposed: bool,
    pub runner: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wait {
    /// Third beat that would have discharged.
    pub crest: i64,
    pub direction: Direction,
    pub crossed: bool,
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    #[serde(default)]
    pub branch: branch::Branch,
    pub last: Option<Wait>,
    pub cleared: bool,
    /// A short trip by a real resident. The colony keeps its reservation.
    pub walk_crest: Option<i64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flow {
    #[default]
    Low,
    Crest,
    Waiting,
    Release,
    Backwater,
}

impl Flow {
    pub fn wet(self) -> bool { matches!(self, Self::Crest | Self::Release | Self::Backwater) }
}

impl Step {
    pub fn valid(self, cycle: i64) -> bool {
        self.branch.valid(cycle)
            && self
                .last
                .is_none_or(|w| w.crest >= 2 && w.crest % 3 == 2 && w.crest / 3 <= cycle)
            && self
                .walk_crest
                .is_none_or(|t| t >= 5 && t % 3 == 2 && t / 3 <= cycle + 2)
    }

    /// Stopping the wheel cannot destroy a parcel already held upstream.
    /// Overload bypasses the hold and keeps the tread wet a second beat.
    pub fn flow(self, beat: i64, running: bool, overload: bool) -> Flow {
        if overload && running && beat % 3 != 1 {
            return Flow::Backwater;
        }
        if let Some(w) = self.last {
            if beat == w.crest {
                return Flow::Waiting;
            }
            if beat == w.crest + 1 {
                return Flow::Release;
            }
        }
        if running && beat % 3 == 2 && !self.branch.driving(beat) {
            Flow::Crest
        } else {
            Flow::Low
        }
    }

    /// Evaluate at the committed heartbeat. The stair keeps no independent
    /// timer. A skipped sample can miss a hold but never borrows another beat.
    pub fn observe(&mut self, beat: i64, support: u8, responsive: bool, feet: Feet) {
        let crest = beat / 3 * 3 + 2;
        if responsive
            && feet.runner
            && feet.visitors
            && self.walk_crest.is_none_or(|t| beat >= t + 180)
        {
            // Space out the resident's visits on the active simulation clock.
            self.walk_crest = Some(crest + 3);
        }

        if let Some(mut w) = self.last {
            // The support can change after the warning and before discharge.
            if beat <= w.crest && (!responsive || support.saturating_add(feet.load) > BEARING_LIMIT)
            {
                self.last = None;
                return;
            }
            if !w.crossed
                && (w.crest - 1..=w.crest + 2).contains(&beat)
                && feet.crossed == Some(w.direction)
            {
                w.crossed = true;
                self.last = Some(w);
            }
            if feet.clear && beat > w.crest + 1 {
                self.cleared = true;
            }
            if !self.cleared || crest < w.crest + 6 {
                return;
            }
        }
        if !responsive
            || beat % 3 == 0
            || support.saturating_add(feet.load) > BEARING_LIMIT
            || feet.load == 0
            || feet.opposed
        {
            return;
        }
        let Some(direction) = feet.paused else {
            return;
        };
        self.last = Some(Wait {
            crest,
            direction,
            crossed: feet.crossed == Some(direction),
        });
        self.cleared = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::*;

    fn clear() -> Feet {
        Feet { clear: true, ..Default::default() }
    }

    #[test]
    fn wait_has_one_parcel_and_must_recover_and_clear() {
        let mut s = Step::default();
        let f = Feet {
            load: 2,
            paused: Some(East),
            ..Default::default()
        };
        s.observe(1, 4, true, f);
        s.observe(2, 2, false, f);
        assert_eq!(s.flow(2, true, false), Flow::Crest);
        s.observe(4, 3, true, f);
        assert_eq!(s.flow(5, true, false), Flow::Waiting);
        assert_eq!(s.flow(5, true, true), Flow::Backwater);
        assert_eq!(s.flow(6, false, false), Flow::Release);
        assert_eq!(s.flow(7, true, false), Flow::Low);
        for t in 5..=11 {
            s.observe(t, 2, true, f);
        }
        assert_eq!(s.last.unwrap().crest, 5);
        s.observe(12, 2, true, clear());
        s.observe(13, 2, true, f);
        assert_eq!(s.last.unwrap().crest, 14);
    }

    #[test]
    fn repeated_crossings_never_hold_an_empty_or_unloaded_step() {
        let mut s = Step::default();
        for k in 0..32 {
            let t = k * 6 + 1;
            s.observe(t, 2, true, Feet {
                paused: Some(East),
                crossed: Some(East),
                load: 2,
                ..Default::default()
            });
            assert_eq!(s.flow(t + 1, true, false), Flow::Waiting);
            s.observe(t + 3, 2, true, clear());
        }
        let previous = s;
        for beat in 193..1024 {
            s.observe(beat, 2, true, Feet {
                paused: (beat % 2 == 0).then_some(East),
                ..clear()
            });
            assert_eq!(s, previous);
            if beat % 3 == 2 {
                assert_eq!(s.flow(beat, true, false), Flow::Crest);
            }
        }
    }
}
