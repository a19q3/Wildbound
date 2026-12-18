//! Learned responses belong to a particular body and site. Resolving a
//! physical outcome is the caller's job. A prediction never supplies matter.
use common::ancient::{Memory, Reading};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Support {
    Stone,
    Brace,
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Relations {
    care: Memory<Outcome>,
    support: Memory<Support>,
    intake: Memory<Outcome>,
    under_strain: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
enum Outcome {
    Helped,
    Flowing,
}

impl Relations {
    pub fn valid(self, event: i64) -> bool {
        self.care.valid(event)
            && self.support.valid(event)
            && self.intake.valid(event)
            && self.care.cue().is_none_or(|v| v == Outcome::Helped)
            && self.intake.cue().is_none_or(|v| v == Outcome::Flowing)
    }

    pub fn reading(self) -> Reading {
        Reading {
            trust: self.care.strength(),
            support: self.support.strength(),
            intake: self.intake.strength(),
        }
    }

    pub fn care(&mut self, event: i64, helped: bool) {
        self.care.resolve(event, helped.then_some(Outcome::Helped));
    }

    pub fn primed(&mut self, event: i64) { self.intake.resolve(event, Some(Outcome::Flowing)); }

    pub fn recognises_intake(self) -> bool { self.intake.cue().is_some() }

    /// A load must actually bear down, then be relieved with water flowing.
    /// A demolished site discards the pending comparison. Repeated healthy
    /// samples and a prop placed then removed between pulses earn nothing.
    pub fn bearing(
        &mut self,
        event: i64,
        exposed: bool,
        flowing: bool,
        strained: bool,
        support: Support,
    ) {
        if !exposed {
            self.under_strain = false;
        } else if strained {
            self.under_strain = true;
        } else if self.under_strain && flowing {
            self.support.resolve(event, Some(support));
            self.under_strain = false;
        }
    }

    pub fn settles_early(self, support: Support) -> bool {
        self.care.familiar()
            && self.care.misses() == 0
            && self.support.familiar()
            && self.support.cue() == Some(support)
    }
}

#[test]
fn only_resolved_care_and_a_matching_support_calm_this_site() {
    use Support::*;
    let mut a = Relations::default();
    let b = a;
    for n in 1..=3 {
        a.bearing(2 * n - 1, true, true, true, Stone);
        a.bearing(2 * n, true, false, false, Brace);
        assert_eq!(a.reading().support, n as u8 - 1);
        a.bearing(2 * n, true, true, false, Brace);
        a.bearing(2 * n, true, true, false, Brace);
        a.care(2 * n, true);
    }
    assert!(a.settles_early(Brace));
    assert!(!a.settles_early(Stone));
    assert!(!b.settles_early(Brace));
    a.care(7, false);
    assert!(!a.settles_early(Brace));
    a.care(8, false);
    assert_eq!(a.reading().trust, 0);
    assert!(a.valid(8));
}
