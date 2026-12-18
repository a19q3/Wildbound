//! One parcel from the three-cell ledge runs over the fixed doorstep.
//! Only completed support traces enter the room. No keeper IDs are saved.
pub mod branch;
use super::BEARING_LIMIT;
use crate::ancient::Memory;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Direction {
    East,
    West,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Morning {
    pub day: i64,
    pub hour: u8,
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
    pub morning: Option<Morning>,
    pub runner: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Wait {
    /// Third beat that would have discharged.
    pub crest: i64,
    pub direction: Direction,
    pub early: bool,
    pub crossed: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Habit {
    pub last: Morning,
    pub direction: Direction,
    pub mornings: u8,
    pub misses: u8,
    /// An empty prediction can happen only once each morning.
    pub tried: i64,
}

impl Habit {
    // Preserve the original footprint data on disk and on the wire.
    fn memory(self) -> Memory<(Direction, u8)> {
        Memory::restore(
            self.last.day,
            (self.direction, self.last.hour),
            self.mornings,
            self.misses,
        )
    }
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Step {
    #[serde(default)]
    pub branch: branch::Branch,
    pub last: Option<Wait>,
    pub habit: Option<Habit>,
    pub cleared: bool,
    /// A short trip by a real resident. The colony keeps its reservation.
    pub walk_crest: Option<i64>,
    pub walked_day: Option<i64>,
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
            && self.habit.is_none_or(|h| {
                (4..12).contains(&h.last.hour) && h.memory().valid(h.tried) && h.last.day <= h.tried
            })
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

    fn remember(&mut self, morning: Morning, direction: Direction) {
        let mut memory = self.habit.map(Habit::memory).unwrap_or_default();
        if !memory.resolve(morning.day, Some((direction, morning.hour))) {
            return;
        }
        self.habit = Some(Habit {
            last: morning,
            direction,
            mornings: memory.strength(),
            misses: 0,
            tried: morning.day,
        });
    }

    /// Evaluate at the committed heartbeat. The stair keeps no independent
    /// timer. A skipped sample can miss a hold but never borrows another beat.
    pub fn observe(&mut self, beat: i64, support: u8, responsive: bool, feet: Feet) {
        let crest = beat / 3 * 3 + 2;
        if responsive
            && feet.runner
            && feet.visitors
            && (self.walk_crest.is_none()
                || feet
                    .morning
                    .is_some_and(|m| self.walked_day.is_none_or(|day| m.day > day)))
            && self.walk_crest.is_none_or(|t| beat > t + 5)
        {
            self.walk_crest = Some(crest + 3);
            self.walked_day = feet.morning.map(|m| m.day);
        }

        if let Some(mut w) = self.last {
            // The support can change after the warning and before discharge.
            // An aborted prediction is neither a success nor an empty morning.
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
                if let Some(m) = feet.morning {
                    self.remember(m, w.direction);
                }
                self.last = Some(w);
            }
            if w.early && !w.crossed && beat > w.crest + 2 {
                if let Some(h) = &mut self.habit {
                    let mut memory = h.memory();
                    memory.resolve(h.tried, None);
                    h.misses = memory.misses();
                    if memory.cue().is_none() {
                        self.habit = None;
                    }
                }
                // Account for this empty crossing just once.
                w.early = false;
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
            || (feet.load > 0 && feet.paused.is_none())
        {
            return;
        }
        let expected = self.habit.as_mut().and_then(|h| {
            let m = feet.morning?;
            if !h.memory().familiar() || m.day <= h.tried || m.hour != h.last.hour {
                return None;
            }
            h.tried = m.day;
            Some(h.direction)
        });
        let Some(direction) = feet.paused.or(expected) else {
            return;
        };
        let crossed = feet.paused == Some(direction) && feet.crossed == Some(direction);
        if crossed && let Some(m) = feet.morning {
            self.remember(m, direction);
        }
        self.last = Some(Wait {
            crest,
            direction,
            early: feet.paused.is_none(),
            crossed,
        });
        self.cleared = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::*;

    fn feet(day: i64) -> Feet {
        Feet {
            morning: Some(Morning { day, hour: 7 }),
            clear: true,
            ..Default::default()
        }
    }
    fn cross(s: &mut Step, crest: i64, day: i64, dir: Direction) {
        let sample = feet(day);
        s.observe(crest - 1, 2, true, Feet {
            load: 2,
            paused: Some(dir),
            clear: false,
            ..sample
        });
        assert_eq!(s.flow(crest, true, false), Flow::Waiting);
        s.observe(crest + 1, 2, true, Feet {
            crossed: Some(dir),
            ..sample
        });
        assert_eq!(s.flow(crest + 1, true, false), Flow::Release);
        s.observe(crest + 2, 2, true, sample);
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
        s.observe(12, 2, true, feet(1));
        s.observe(13, 2, true, f);
        assert_eq!(s.last.unwrap().crest, 14);
        assert!(s.habit.is_none());
    }

    #[test]
    fn a_short_completed_crossing_counts_and_a_blocked_prediction_does_not() {
        let mut step = Step::default();
        for day in 1..=3 {
            let t = day * 6 + 1;
            step.observe(t, 2, true, Feet {
                paused: Some(East),
                crossed: Some(East),
                load: 2,
                ..feet(day)
            });
            step.observe(t + 3, 2, true, feet(day));
        }
        assert_eq!(step.habit.unwrap().mornings, 3);
        step.observe(25, 2, true, feet(4));
        assert!(step.last.unwrap().early);
        step.observe(26, 2, false, Feet {
            crossed: Some(East),
            ..feet(4)
        });
        assert_eq!(step.flow(26, true, false), Flow::Crest);
        let h = step.habit.unwrap();
        assert_eq!((h.last.day, h.misses), (3, 0));
    }

    #[test]
    fn three_distinct_mornings_one_empty_tread_and_two_misses() {
        let mut s = Step::default();
        for k in 0..4 {
            cross(&mut s, 2 + 6 * k, 1, East);
        }
        assert_eq!(s.habit.unwrap().mornings, 1);
        cross(&mut s, 32, 2, West);
        assert_eq!(s.habit.unwrap().mornings, 1);
        cross(&mut s, 62, 3, West);
        cross(&mut s, 92, 4, West);
        assert_eq!(s.habit.unwrap().mornings, 3);
        s.observe(121, 2, true, Feet { load: 2, ..feet(5) });
        s.observe(122, 6, true, feet(5));
        assert_eq!(s.last.unwrap().crest, 92);
        s.observe(124, 2, true, feet(5));
        assert!(s.last.unwrap().early);
        assert_eq!(s.flow(125, true, false), Flow::Waiting);
        s.observe(128, 2, true, feet(5));
        s.observe(130, 2, true, feet(5));
        assert_eq!(s.habit.unwrap().misses, 1);
        assert_eq!(s.last.unwrap().crest, 125);
        s.observe(151, 2, true, feet(6));
        s.observe(155, 2, true, feet(6));
        assert!(s.habit.is_none());
        s.observe(181, 2, true, feet(7));
        assert_eq!(s.flow(182, true, false), Flow::Crest);
    }
}
