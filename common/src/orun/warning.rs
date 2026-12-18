//! The west gallery post. A player copies three knocks, then leaves the
//! fourth beat to the shell. The old fitting stays in service during a test.
use super::{
    BEAT_MS, gallery,
    sill::{Task, Wash},
};
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub const EARLY: i64 = BEAT_MS - 425;
pub const LATE: i64 = BEAT_MS + 425;
pub const RETURN: i64 = BEAT_MS * 2;
pub const PATTERN: i64 = BEAT_MS * 4;

pub fn post() -> Vec3<i32> { gallery::cell(12).unwrap() + Vec3::unit_y() }

pub fn target() -> Vec3<f32> { post().as_::<f32>() + Vec3::broadcast(0.5) }

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cut {
    #[default]
    Uncut,
    Strut,
    Groove,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Knock {
    #[default]
    Idle,
    One,
    Two,
    Three,
    Fast,
    Fourth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Listen,
    Wait,
    Tap,
    Quiet,
    Answer,
    Fast,
    Slow,
    Fourth,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    pub cut: Cut,
    #[serde(default)]
    pub rack: super::sounding::Rack,
    pub knock: Knock,
    pub last_ms: i64,
}

impl Trial {
    pub fn cue(self, ms: i64) -> Cue {
        let age = ms.saturating_sub(self.last_ms);
        match self.knock {
            Knock::One | Knock::Two if age < EARLY => Cue::Wait,
            Knock::One | Knock::Two if age <= LATE => Cue::Tap,
            Knock::One | Knock::Two => Cue::Slow,
            Knock::Three if age < RETURN => Cue::Quiet,
            Knock::Three => Cue::Answer,
            Knock::Fast if age < PATTERN => Cue::Fast,
            Knock::Fourth if age < PATTERN => Cue::Fourth,
            _ => Cue::Listen,
        }
    }

    pub fn task(self, ms: i64, sneak: bool) -> Task {
        if self.cue(ms) == Cue::Answer {
            if sneak { Task::Groove } else { Task::Strut }
        } else {
            Task::Knock
        }
    }

    pub fn strike(&mut self, ms: i64, task: Task) -> bool {
        if ms < self.last_ms {
            return false;
        }
        let cue = self.cue(ms);
        if cue == Cue::Answer {
            // An in-flight fourth knock must never choose a cut.
            self.cut = match task {
                Task::Strut => Cut::Strut,
                Task::Groove => Cut::Groove,
                _ => return false,
            };
            self.knock = Knock::Idle;
        } else if task == Task::Knock {
            self.knock = match cue {
                Cue::Wait => Knock::Fast,
                Cue::Tap if self.knock == Knock::One => Knock::Two,
                Cue::Tap => Knock::Three,
                Cue::Quiet => Knock::Fourth,
                _ => Knock::One,
            };
        } else {
            return false;
        }
        self.last_ms = ms;
        true
    }

    // Bear one unit on the iron heel, or catch one unit of residual
    // side flow downstream of the clay patch and the siphon.
    pub fn load(self, weight: u8) -> u8 {
        // Timber and iron share one heel. Two props never double the bearing.
        weight.saturating_sub(u8::from(self.cut == Cut::Strut || self.rack.shored))
    }

    pub fn wash(self, mut flow: Wash) -> Wash {
        if self.cut == Cut::Groove && flow.vent > 0 {
            flow.vent -= 1;
            flow.through += 1;
        }
        flow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respect_the_fourth_beat_and_never_commit_an_unseen_cut() {
        let mut t = Trial::default();
        assert!(!t.strike(0, Task::Strut));
        for (time, cue) in [(10, Cue::Wait), (200, Cue::Fast), (210, Cue::Wait)] {
            assert!(t.strike(time, Task::Knock));
            assert_eq!(t.cue(time), cue);
        }
        assert_eq!(t.cue(1700), Cue::Slow);
        for time in [2000, 3000, 4000, 5000] {
            assert!(t.strike(time, Task::Knock));
        }
        assert_eq!(t.cue(5100), Cue::Fourth);
        for time in [6000, 6000 + EARLY, 6000 + EARLY + LATE] {
            assert!(t.strike(time, Task::Knock));
        }
        assert_eq!(t.cue(9999), Cue::Quiet);
        assert!(!t.strike(9999, Task::Groove));
        assert_eq!(t.cue(10000), Cue::Answer);
        assert!(!t.strike(10001, Task::Knock));
        assert!(t.strike(11000, Task::Strut));
        assert_eq!(t.load(6), 5);
        assert!(!t.strike(11000, Task::Groove));
        assert!(!t.strike(10999, Task::Knock));
        assert!(t.strike(12000, Task::Knock));
        assert_eq!(t.load(6), 5);
    }
}
