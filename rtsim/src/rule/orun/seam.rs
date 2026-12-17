//! A single living joint on the sill of the Spring Cut wash pocket.
//! A cycle is three room beats. Only a committed change of exposure
//! counts as a strike. Neither a camera nor an unrelated dig can hurt it.
use common::orun::sill;
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Eq, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seam {
    rules: u8,
    cycle: i64,
    revision: i64,
    pub exposed: bool,
    pub rinsed: bool,
    pub load: u8,
    pub last_warning: u8,
    pub away_cycles: u32,
    pub supplied: u64,
    pub rinsed_units: u64,
    pub vented: u64,
    away_ms: u16,
    pub mineral: u8,
    pub irritation: u8,
    pub flex: bool,
    dwell: u8,
    pub recovered: bool,
    pub events: i64,
}

impl Seam {
    pub fn new(cycle: i64, revision: i64, exposed: bool, rinsed: bool, load: u8) -> Self {
        Self {
            rules: 1,
            cycle,
            revision,
            exposed,
            rinsed,
            load,
            last_warning: 0,
            away_cycles: 0,
            supplied: 0,
            rinsed_units: 0,
            vented: 0,
            away_ms: 0,
            mineral: 0,
            irritation: 0,
            flex: false,
            dwell: 0,
            recovered: false,
            events: 0,
        }
    }

    pub fn valid(self, cycle: i64, revision: i64, exposed: bool, rinsed: bool, load: u8) -> bool {
        self.rules == 1
            && self.cycle == cycle
            && (0..=revision).contains(&self.revision)
            && (self.exposed, self.rinsed, self.load) == (exposed, rinsed, load)
            && i64::from(self.away_ms) < sill::CYCLE_MS
            && self.rinsed_units.checked_add(self.vented) == Some(self.supplied)
            && self.supplied % u64::from(sill::FEED) == 0
            && self.last_warning >= self.irritation
            && self.last_warning <= 9
            && self.mineral <= 6
            && self.irritation <= 9
            && self.dwell <= 2
            && self.events >= 0
    }

    pub fn edit(&mut self, revision: i64, exposed: bool, rinsed: bool, load: u8) {
        if revision <= self.revision
            || (self.exposed, self.rinsed, self.load) == (exposed, rinsed, load)
        {
            return;
        }
        if !self.exposed && exposed {
            self.irritation = (self.irritation + 5).min(9);
        }
        self.revision = revision;
        self.exposed = exposed;
        self.rinsed = rinsed;
        self.load = load;
        self.last_warning = self.last_warning.max(self.irritation);
        self.events += 1;
    }

    pub fn can_clear(self, event: i64, mineral: u8) -> bool {
        self.exposed && self.events == event && mineral > 0 && mineral == self.mineral
    }

    pub fn clear(&mut self, revision: i64) {
        self.mineral = 0;
        self.revision = revision;
        self.events += 1;
    }

    fn pulse(&mut self, present: bool) {
        let strained = self.load > sill::LIMIT;
        if self.rinsed {
            // Even a blocked vent gets surface wash. Internal circulation
            // resumes as the deposit thins. Load has to be relieved first.
            self.mineral = self.mineral.saturating_sub(2);
            if self.mineral == 0 && !strained {
                self.irritation = self.irritation.saturating_sub(1);
            }
        } else if present && self.exposed {
            self.mineral = (self.mineral + 1).min(6);
        }
        if present && self.exposed && (!self.rinsed || strained) {
            self.irritation = (self.irritation + 1).min(9);
            self.last_warning = self.last_warning.max(self.irritation);
        }
        let change = if self.flex {
            self.irritation <= 2 && self.rinsed && !strained
        } else {
            present && self.irritation >= 6
        };
        self.dwell = if change { self.dwell + 1 } else { 0 };
        if self.dwell >= if self.flex { 3 } else { 2 } {
            self.recovered |= self.flex;
            self.flex = !self.flex;
            self.dwell = 0;
            self.events += 1;
        }
    }

    /// Grace and bounded absence can only heal. Do not advance the bowl,
    /// colony, or the active clock. Carry incomplete wash cycles over.
    pub fn rinse_away(&mut self, elapsed_ms: u32) {
        self.away_cycles = 0;
        if !self.rinsed {
            return;
        }
        let eligible = u64::from(elapsed_ms) + u64::from(self.away_ms);
        self.away_cycles = (eligible / sill::CYCLE_MS as u64) as u32;
        self.away_ms = (eligible % sill::CYCLE_MS as u64) as u16;
        self.run(u64::from(self.away_cycles), false);
    }

    // Meter the outgoing wash at the start of each cycle. Once both pose
    // and chemistry settle, all remaining cycles have the same split.
    fn run(&mut self, mut count: u64, present: bool) {
        while count > 0 {
            let old = *self;
            let flow = sill::Wash::split(old.rinsed, old.mineral, old.flex, old.load);
            self.pulse(present);
            let n = if *self == old { count } else { 1 };
            if old.rinsed {
                self.supplied += u64::from(sill::FEED) * n;
                self.rinsed_units += u64::from(flow.through) * n;
                self.vented += u64::from(flow.vent) * n;
            }
            count -= n;
        }
    }

    pub fn advance(&mut self, cycle: i64) {
        if cycle > self.cycle {
            self.run((cycle - self.cycle) as u64, true);
            self.cycle = cycle;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overload_needs_support_and_cannot_injure_an_absent_keeper() {
        let mut c = Seam::new(0, 0, false, true, 2);
        c.edit(1, true, true, 6);
        c.rinse_away(5999);
        assert_eq!((c.irritation, c.supplied, c.vented), (5, 3, 1));
        c.rinse_away(1);
        assert_eq!((c.away_cycles, c.supplied, c.vented), (1, 6, 2));
        c.advance(2);
        assert_eq!((c.flex, c.irritation), (true, 7));
        c.rinse_away(30000);
        assert_eq!((c.flex, c.irritation), (true, 7));
        c.edit(2, true, true, 3);
        c.advance(7);
        assert!(c.flex);
        c.advance(9);
        assert!(c.recovered && !c.flex);
        assert_eq!(c.rinsed_units + c.vented, c.supplied);
        assert!(c.valid(9, 2, true, true, 3));
        c.vented += 1;
        assert!(!c.valid(9, 2, true, true, 3));
    }

    #[test]
    fn exposure_and_recovery_are_identical_across_schedule_and_reload() {
        let mut c = Seam::new(0, 0, false, true, 2);
        c.edit(1, true, true, 2);
        c.edit(1, true, true, 2);
        assert_eq!(c.irritation, 5);
        c.edit(2, true, false, 2);
        let mut reference = c;
        for until in [1, 2, 6, 7, 8, 15, 16, 17, 500] {
            for _ in reference.cycle..until {
                reference.run(1, true);
                reference.cycle += 1;
            }
            c.advance(until);
            assert_eq!(c, reference);
            if until == 1 {
                assert!(!c.flex);
            }
            if until == 6 {
                assert_eq!((c.mineral, c.irritation, c.flex), (6, 9, true));
                c = rmp_serde::from_slice(&rmp_serde::to_vec_named(&c).unwrap()).unwrap();
                c.edit(3, true, true, 2);
                reference.edit(3, true, true, 2);
            }
            if until == 16 {
                assert!(c.flex);
            }
            if until == 17 {
                assert!(!c.flex && c.recovered);
            }
        }
        assert_eq!((c.mineral, c.irritation, c.events), (0, 0, 5));
    }
}
