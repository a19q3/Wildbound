//! One clay-lined takeoff at the door. A late discharge can leave the
//! seven-cell circuit only in exchange for one measure of spring spill.
use super::super::BEAT_MS;
use crate::uuid::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Setting {
    #[default]
    Bare,
    Low,
    Lift,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Sink {
    Bed,
    Cistern,
    Header { unit: Uuid, head: u8 },
}

impl Sink {
    // The buried tee runs one metre south, east to the destination
    // column, then north or south to the receiving socket.
    pub fn end(self) -> (i32, i32) {
        match self {
            Self::Bed => (116, 398),
            Self::Cistern => (117, 402),
            Self::Header { .. } => (121, 388),
        }
    }

    pub fn metres(self) -> i32 {
        let (x, y) = self.end();
        1 + x - 107 + (y - 396).abs()
    }

    pub fn head(self) -> u8 {
        match self {
            Self::Bed => 0,
            Self::Cistern => 1,
            Self::Header { head, .. } => head,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub start: i64,
    pub sink: Sink,
    pub round: u64,
}

impl Run {
    pub fn arrival(self) -> i64 {
        self.start + (i64::from(self.sink.metres()) + 3) / 4 + i64::from(self.sink.head())
    }

    // After one priming stroke each metre of head costs one more stroke.
    pub fn work(self) -> i64 { 1 + i64::from(self.sink.head()) }

    pub fn progress(self, ms: i64) -> f32 {
        let elapsed = ms - self.start * BEAT_MS;
        (elapsed as f32 / ((self.arrival() - self.start) * BEAT_MS) as f32).clamp(0., 1.)
    }
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum State {
    #[default]
    Idle,
    NeedSpring,
    Reserved,
    NeedTank,
    NeedSocket,
    Full,
    Stalled,
    Spent,
    Ready,
    Moving,
    Received,
    Overflow,
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Branch {
    pub setting: Setting,
    pub state: State,
    /// Never capture a discharge that preceded the installation.
    pub changed: i64,
    pub last: Option<Run>,
    pub taken: u64,
    pub delivered: u64,
    pub overflow: u64,
    /// Total committed shaft work, including the current stroke.
    pub strokes: i64,
}

impl Branch {
    pub fn valid(self, cycle: i64) -> bool {
        if self.changed < 0 || self.changed / 3 > cycle {
            return false;
        }
        let moving = self.state == State::Moving;
        if self
            .delivered
            .checked_add(self.overflow)
            .and_then(|n| n.checked_add(u64::from(moving)))
            != Some(self.taken)
        {
            return false;
        }
        let Some(r) = self.last else {
            return self.taken == 0
                && self.strokes == 0
                && !matches!(self.state, State::Received | State::Overflow);
        };
        r.start >= 3
            && r.start % 3 == 0
            && r.start <= i64::MAX / BEAT_MS
            && r.start / 3 <= cycle
            && self.taken > 0
            && (r.work()..=r.start + r.work()).contains(&self.strokes)
            && (!moving
                || self.setting
                    == if r.sink == Sink::Bed {
                        Setting::Low
                    } else {
                        Setting::Lift
                    })
            && match r.sink {
                Sink::Header { unit, head } => !unit.is_nil() && (1..=2).contains(&head),
                _ => true,
            }
    }

    pub fn driving(self, beat: i64) -> bool {
        self.last
            .is_some_and(|r| (r.start..r.start + r.work()).contains(&beat))
    }

    pub fn wheel_ms(self, ms: i64) -> i64 {
        let remaining = self.last.map_or(0, |r| {
            (r.work() * BEAT_MS - (ms - r.start * BEAT_MS)).clamp(0, r.work() * BEAT_MS)
        });
        ms - self.strokes * BEAT_MS + remaining
    }

    pub fn set(&mut self, setting: Setting, beat: i64) {
        self.changed = beat;
        if self.state == State::Moving {
            self.finish(false);
        }
        self.setting = setting;
        self.state = State::Idle;
    }

    /// Only the room can supply a funded destination. The release is a
    /// unique beat even if a presence change asks for a second heartbeat.
    pub fn start(&mut self, beat: i64, round: u64, target: Result<Sink, State>) {
        if beat <= self.changed
            || self.setting == Setting::Bare
            || self.state == State::Moving
            || self.last.is_some_and(|r| r.start >= beat)
        {
            return;
        }
        if self.last.is_some_and(|r| r.round >= round) {
            self.state = State::Spent;
            return;
        }
        match target {
            Err(why) => self.state = why,
            Ok(sink) => {
                let run = Run {
                    start: beat,
                    sink,
                    round,
                };
                self.taken += 1;
                self.strokes += run.work();
                self.last = Some(run);
                self.state = State::Moving;
            },
        }
    }

    pub fn finish(&mut self, accepted: bool) {
        if self.state != State::Moving {
            return;
        }
        if accepted {
            self.delivered += 1;
            self.state = State::Received;
        } else {
            self.overflow += 1;
            self.state = State::Overflow;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lift_costs_real_strokes_and_one_spill_per_drying_round() {
        let mut b = Branch::default();
        b.set(Setting::Lift, 0);
        let sink = Sink::Header {
            unit: Uuid::from_u128(7),
            head: 2,
        };
        b.start(6, 0, Ok(sink));
        let run = b.last.unwrap();
        assert_eq!((run.arrival(), run.work()), (14, 3));
        assert_eq!(b.wheel_ms(6000), b.wheel_ms(8999));
        assert_eq!(b.wheel_ms(9500), 6500);
        assert!(b.valid(2));
        b.start(6, 0, Ok(sink));
        b.finish(true);
        b.finish(true);
        b.set(Setting::Bare, 14);
        b.set(Setting::Low, 14);
        b.start(15, 0, Ok(Sink::Bed));
        assert_eq!(b.state, State::Spent);
        b.start(18, 1, Err(State::Reserved));
        assert_eq!(b.taken, 1);
        b.start(24, 1, Ok(Sink::Bed));
        b.set(Setting::Lift, 24);
        assert_eq!((b.taken, b.delivered, b.overflow), (2, 1, 1));
        assert!(b.valid(8));
        b.overflow = 0;
        assert!(!b.valid(8));
    }
}
