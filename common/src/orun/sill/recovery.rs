//! Public Spring Cut observations. Edit revisions identify work, never a
//! player.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Incident {
    pub number: i64,
    pub revision: i64,
    pub supplied: u64,
    pub through: u8,
    pub load: u8,
    pub mineral: u8,
    pub irritation: u8,
    pub dry: bool,
    pub injured: bool,
}

/// At most one effective intervention per method and incident. Zero denotes
/// no such edit. The server can join a revision to its committed work.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Work {
    pub support: i64,
    pub dredge: i64,
    pub siphon: i64,
}

impl Work {
    pub fn count(self) -> u8 {
        u8::from(self.support > 0) + u8::from(self.dredge > 0) + u8::from(self.siphon > 0)
    }

    pub fn valid(self, from: i64, to: i64) -> bool {
        [self.support, self.dredge, self.siphon]
            .into_iter()
            .all(|r| r == 0 || (r > from && r <= to))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outcome {
    pub start: Incident,
    pub revision: i64,
    pub supplied: u64,
    pub work: Work,
    pub new_marks: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Register {
    pub open: Option<Incident>,
    pub last: Option<Outcome>,
    /// First successful edit of each kind, fixed for the life of this body.
    pub lessons: Work,
}

impl Register {
    pub fn next(self) -> i64 { self.last.map_or(1, |r| r.start.number + 1) }

    pub fn valid(self, revision: i64, supplied: u64) -> bool {
        let baseline = |i: Incident| {
            (1..i64::MAX).contains(&i.number)
                && (0..=revision).contains(&i.revision)
                && i.supplied <= supplied
                && i.supplied % u64::from(super::FEED) == 0
                && i.through <= super::FEED
                && i.mineral <= 6
                && i.load <= 6
                && (6..=9).contains(&i.irritation)
                && (i.dry || i.load > super::LIMIT)
                && (!i.dry || i.through == 0)
        };
        let valid_last = match self.last {
            None => self.lessons == Work::default(),
            Some(r) => {
                let consistent = |edit: i64, first: i64| edit == 0 || (first > 0 && first <= edit);
                baseline(r.start)
                    && (r.start.revision..=revision).contains(&r.revision)
                    && r.supplied > r.start.supplied
                    && r.supplied <= supplied
                    && r.supplied % u64::from(super::FEED) == 0
                    && r.work.valid(r.start.revision, r.revision)
                    && self.lessons.valid(0, r.revision)
                    && consistent(r.work.support, self.lessons.support)
                    && consistent(r.work.dredge, self.lessons.dredge)
                    && consistent(r.work.siphon, self.lessons.siphon)
                    && r.new_marks <= r.work.count()
            },
        };
        valid_last
            && self.open.is_none_or(|i| {
                baseline(i)
                    && i.number == self.next()
                    && self
                        .last
                        .is_none_or(|r| i.revision >= r.revision && i.supplied >= r.supplied)
            })
    }
}
