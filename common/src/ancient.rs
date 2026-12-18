//! One learned association on one Ancient. The owner chooses the cue and
//! supplies a monotone identifier for resolved opportunities. Clocks,
//! resources and permission to act stay with the observing system.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory<C> {
    last: Option<i64>,
    cue: Option<C>,
    strength: u8,
    misses: u8,
}

impl<C> Default for Memory<C> {
    fn default() -> Self {
        Self {
            last: None,
            cue: None,
            strength: 0,
            misses: 0,
        }
    }
}

impl<C: Copy + Eq> Memory<C> {
    pub const THRESHOLD: u8 = 3;

    pub fn cue(self) -> Option<C> { self.cue }

    pub fn strength(self) -> u8 { self.strength }

    pub fn misses(self) -> u8 { self.misses }

    pub fn familiar(self) -> bool { self.strength == Self::THRESHOLD }

    pub fn valid(self, through: i64) -> bool {
        self.last.is_none_or(|s| s <= through)
            && self.strength <= Self::THRESHOLD
            && self.misses < 2
            && if self.cue.is_some() {
                self.last.is_some() && self.strength > 0
            } else {
                self.strength == 0 && self.misses == 0
            }
    }

    /// For older persistent observations. Never give an old observation
    /// credit again when the first active sample repeats it.
    pub fn restore(last: i64, cue: C, strength: u8, misses: u8) -> Self {
        Self {
            last: Some(last),
            cue: Some(cue),
            strength,
            misses,
        }
    }

    /// Some confirms an outcome, None resolves a failed opportunity.
    /// Absence, a blocked prediction or an in-flight job makes no call.
    /// Retain the watermark after forgetting to reject delayed replays.
    pub fn resolve(&mut self, serial: i64, result: Option<C>) -> bool {
        if self.last.is_some_and(|s| serial <= s) {
            return false;
        }
        self.last = Some(serial);
        match result {
            Some(cue) => {
                self.strength = if self.cue == Some(cue) {
                    self.strength.saturating_add(1).min(Self::THRESHOLD)
                } else {
                    1
                };
                self.cue = Some(cue);
                self.misses = 0;
            },
            None if self.cue.is_some() && self.misses == 0 => self.misses = 1,
            None => {
                self.cue = None;
                self.strength = 0;
                self.misses = 0;
            },
        }
        true
    }
}

/// A compact reading for the journal. The owning simulation keeps the
/// evidence and is the only place that can apply a learned response.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    pub trust: u8,
    pub support: u8,
    pub intake: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cues_do_not_share_credit_and_replayed_evidence_cannot_restore_a_lost_habit() {
        let mut a = Memory::default();
        for n in 1..=3 {
            assert!(a.resolve(n, Some("west")));
            assert!(!a.resolve(n, Some("east")));
        }
        assert!(a.familiar());
        assert!(a.resolve(5, Some("south")));
        assert_eq!(a.strength(), 1);
        assert!(a.resolve(7, None));
        assert_eq!(a.misses(), 1);
        assert!(a.resolve(8, None));
        assert_eq!(a.cue(), None);
        assert!(!a.resolve(6, Some("south")));
        assert!(a.valid(8));
        assert!(!a.valid(7));
    }
}
