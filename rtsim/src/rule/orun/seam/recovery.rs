//! Spring Cut is a single organ. Its physical response runs even when nobody
//! is watching. A candidate edit is not an outcome or a personal entitlement.
use super::{Seam, Siphon, Work};
use common::orun::sill::{
    FEED, LIMIT, Wash,
    recovery::{Incident, Outcome},
};

impl Seam {
    fn bearing(self) -> u8 { self.trial.load(self.load) }

    pub(super) fn valid_restoration(self) -> bool {
        self.restoration.valid(self.revision, self.supplied)
            && match self.restoration.open {
                None => self.pending == Work::default() && self.proven == Work::default(),
                Some(i) => {
                    self.pending.valid(i.revision, self.revision)
                        && self.proven.valid(i.revision, self.revision)
                        && self.pending.support == 0
                        && (self.proven.support == 0 || self.bearing() <= LIMIT)
                        && (self.pending.siphon == 0 || self.bank.siphon != Siphon::Empty)
                },
            }
    }

    pub(super) fn measure_edit(&mut self, old: Self) {
        if self.restoration.open.is_none() {
            return;
        }
        // Removing the last load path before resolution invalidates the prop.
        // Sharing a socket with an already effective prop adds no relief.
        if self.bearing() > LIMIT {
            self.proven.support = 0;
        } else if old.bearing() > LIMIT {
            self.proven.support = self.revision;
        }
        if old.mineral >= 4 && self.mineral < 4 && self.proven.dredge == 0 {
            self.pending.dredge = self.revision;
        }
        if self.bank.siphon == Siphon::Empty {
            self.pending.siphon = 0;
        } else if old.bank.siphon == Siphon::Empty && self.proven.siphon == 0 {
            self.pending.siphon = self.revision;
        }
    }

    pub(super) fn observe_restoration(&mut self, old: Self, raw: Wash, flow: Wash) {
        let supplied = old.supplied + if old.rinsed { u64::from(FEED) } else { 0 };
        let Some(mut start) = self.restoration.open else {
            // One real danger beat before flex leaves time for prevention.
            if old.exposed && (!old.rinsed || old.bearing() > LIMIT) && self.irritation >= 6 {
                self.restoration.open = Some(Incident {
                    number: self.restoration.next(),
                    revision: old.revision,
                    supplied,
                    through: flow.through,
                    load: old.bearing(),
                    mineral: self.mineral,
                    irritation: self.irritation,
                    dry: !old.rinsed,
                    injured: self.flex,
                });
            }
            return;
        };
        start.injured |= self.flex;
        self.restoration.open = Some(start);

        // Compare the actual outlet with the same pulse without the work.
        // Dredging that silts over again before the first rinse has no effect.
        if self.pending.dredge > 0 {
            if old.rinsed {
                let blocked = Wash::split(true, 4, old.flex, old.bearing());
                if flow.through > old.trial.wash(old.bank.wash(blocked)).through {
                    self.proven.dredge = self.pending.dredge;
                }
                self.pending.dredge = 0;
            } else if self.mineral >= 4 {
                self.pending.dredge = 0;
            }
        }
        if self.pending.siphon > 0 && old.bank.siphon == Siphon::Running {
            let mut plain = old.bank;
            plain.siphon = Siphon::Empty;
            if flow.through > old.trial.wash(plain.wash(raw)).through {
                self.proven.siphon = self.pending.siphon;
                self.pending.siphon = 0;
            }
        }

        // The pulse *after* the last relaxing beat must also pass at full
        // pressure. A bypass can drive a wheel while the body is still hurt.
        if old.flex
            || old.irritation > 2
            || old.bearing() > LIMIT
            || old.mineral > 0
            || flow.through != FEED
        {
            return;
        }
        let lessons = &mut self.restoration.lessons;
        let before = lessons.count();
        let work = std::mem::take(&mut self.proven);
        if lessons.support == 0 {
            lessons.support = work.support;
        }
        if lessons.dredge == 0 {
            lessons.dredge = work.dredge;
        }
        if lessons.siphon == 0 {
            lessons.siphon = work.siphon;
        }
        self.restoration.last = Some(Outcome {
            start,
            revision: old.revision,
            supplied,
            work,
            new_marks: lessons.count() - before,
        });
        self.pending = Work::default();
        self.restoration.open = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::orun::{jug::Jug, sill::Task};

    #[test]
    fn the_last_loaded_pillar_and_one_full_resolving_pulse_count() {
        let mut s = Seam::new(0, 0, false, true, 2);
        s.edit(1, true, true, 6);
        s.advance(2);
        let injury = s.restoration.open.unwrap();
        assert!(injury.injured);
        s.edit(2, true, true, 3);
        s.advance(9);
        assert!(!s.flex && s.restoration.last.is_none());
        s.edit(3, true, true, 6);
        s.advance(15);
        assert_eq!(s.restoration.open, Some(injury));
        s.edit(4, true, true, 3);
        let mut batched = s;
        batched.advance(120);
        for cycle in 16..=120 {
            s.advance(cycle);
            assert!(s.valid(cycle, 4, true, true, 3));
        }
        assert_eq!(batched, s);
        let done = s.restoration.last.unwrap();
        assert_eq!(done.work.support, 4);
        assert_eq!(done.new_marks, 1);
        assert_eq!(s.restoration.lessons.support, 4);
        assert!(s.restoration.open.is_none());
        s.edit(5, true, true, 6);
        s.advance(130);
        s.edit(6, true, true, 3);
        s.rinse_away(120_000);
        let repeated = s.restoration.last.unwrap();
        assert_eq!((repeated.start.number, repeated.new_marks), (2, 0));
        assert_eq!(repeated.work.support, 6);
        assert_eq!(s.restoration.lessons.support, 4);
        assert!(s.valid(130, 6, true, true, 3));
    }

    #[test]
    fn prevention_requires_a_real_deficit_and_preserves_normal_water_rules() {
        let mut s = Seam::new(0, 0, false, true, 2);
        s.advance(300);
        assert_eq!(s.restoration.next(), 1);
        s.edit(1, true, true, 6);
        s.advance(301);
        assert!(s.restoration.open.is_some());
        s.edit(2, true, true, 3);
        s.advance(306);
        let avoided = s.restoration.last.unwrap();
        assert!(!avoided.start.injured);
        assert_eq!(avoided.work.support, 2);
        assert_eq!(s.supplied, 306 * 3);
        assert_eq!(s.vented, 1);
        assert!(s.valid(306, 2, true, true, 3));
        s.restoration.last.as_mut().unwrap().work.support = 3;
        assert!(!s.valid(306, 2, true, true, 3));
    }

    #[test]
    fn the_valve_alone_earns_nothing_and_only_delivered_siphon_water_counts() {
        let mut s = Seam::new(0, 0, false, true, 2);
        s.edit(1, true, false, 3);
        s.advance(6);
        s.clear(2);
        s.edit(3, true, true, 3);
        let mut plain = s;
        plain.advance(40);
        assert_eq!(plain.restoration.lessons.count(), 1);
        assert_eq!(plain.restoration.lessons.dredge, 2);
        let primed = s.tended(4, s.events, Task::Prime, Jug::default()).unwrap();
        let mut interrupted = primed;
        interrupted.advance(7);
        interrupted.edit(5, true, false, 3);
        interrupted.advance(14);
        interrupted.edit(6, true, true, 3);
        interrupted.advance(40);
        assert_eq!(interrupted.restoration.lessons.siphon, 0);
        let mut working = primed;
        working.advance(40);
        assert_eq!(working.restoration.lessons.siphon, 4);
        assert_eq!(working.restoration.lessons.dredge, 2);
        assert_eq!(working.restoration.last.unwrap().new_marks, 2);
        assert_eq!(working.supplied, plain.supplied);
        assert!(working.vented < plain.vented);
        let first = working.restoration.last.unwrap();
        working.edit(5, true, false, 3);
        working.advance(50);
        working.edit(6, true, true, 3);
        working.advance(80);
        assert_eq!(
            working.restoration.last.unwrap().start.number,
            first.start.number + 1
        );
        assert_eq!(working.restoration.last.unwrap().work, Work::default());
        assert_eq!(working.restoration.lessons.count(), 2);
    }
}
