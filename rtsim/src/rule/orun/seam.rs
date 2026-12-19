//! A single living joint on the sill of the Spring Cut wash pocket.
//! A cycle is three room beats. Only a committed change of exposure
//! counts as a strike. Neither a camera nor an unrelated dig can hurt it.
mod recovery;
use common::orun::sill::recovery::{Register, Work};
use common::orun::sill::{self, Bank, Seal, Siphon, Task};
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
    pub restoration: Register,
    pending: Work,
    proven: Work,
    pub events: i64,
    #[serde(default)]
    pub bank: Bank,
    #[serde(default)]
    pub step: common::orun::step::Step,
    #[serde(default)]
    pub trial: common::orun::warning::Trial,
    #[serde(default)]
    pub clutch: common::orun::clutch::Clutch,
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
            restoration: Register::default(),
            pending: Work::default(),
            proven: Work::default(),
            events: 0,
            bank: Bank::default(),
            step: Default::default(),
            trial: Default::default(),
            clutch: Default::default(),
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
            && self.valid_restoration()
            && self.clutch.valid()
            && self.step.valid(cycle)
            && (self.trial.rack.head != common::orun::sounding::Head::Traced || self.clutch.taught())
            && self.trial.last_ms >= 0
            && self.trial.last_ms / sill::CYCLE_MS <= cycle
            && (!self.bank.ridge || self.bank.seal == Seal::Bare)
            && !matches!(self.bank.seal, Seal::Wet(0 | 5..))
            && (self.bank.siphon == Siphon::Empty || (exposed && rinsed))
    }

    pub fn edit(&mut self, revision: i64, exposed: bool, rinsed: bool, load: u8) {
        self.cut(revision, exposed, rinsed, load, 5);
    }

    pub fn cut(&mut self, revision: i64, exposed: bool, rinsed: bool, load: u8, shock: u8) {
        if revision <= self.revision
            || (self.exposed, self.rinsed, self.load) == (exposed, rinsed, load)
        {
            return;
        }
        let old = *self;
        if !self.exposed && exposed && !self.clutch.taught() {
            self.irritation = (self.irritation + shock.min(5)).min(9);
        }
        self.revision = revision;
        self.exposed = exposed;
        self.rinsed = rinsed;
        if !exposed || !rinsed {
            self.bank.siphon = Siphon::Empty;
        }
        if rinsed && self.bank.seal == Seal::Drying {
            self.bank.seal = Seal::Bare;
        }
        self.load = load;
        self.measure_edit(old);
        self.last_warning = self.last_warning.max(self.irritation);
        self.events += 1;
    }

    pub fn can_clear(self, event: i64, mineral: u8) -> bool {
        self.exposed && self.events == event && mineral > 0 && mineral == self.mineral
    }

    pub fn clear(&mut self, revision: i64) {
        let old = *self;
        self.mineral = 0;
        self.revision = revision;
        self.measure_edit(old);
        self.events += 1;
    }

    pub fn west(
        mut self,
        revision: i64,
        event: i64,
        ms: i64,
        task: Task,
        actor: common::uuid::Uuid,
    ) -> Option<Self> {
        if revision <= self.revision || self.events != event || ms < self.trial.last_ms {
            return None;
        }
        // Finish any pending rinse with the old fitting before changing it.
        self.advance(ms / sill::CYCLE_MS);
        let old = self;
        let done = if task.at_rack() {
            self.trial.rack.fit(task, self.clutch.taught())
        } else if task.at_nest() {
            self.clutch.tend(actor, task)
        } else {
            self.trial.strike(ms, task)
        };
        if !done {
            return None;
        }
        self.revision = revision;
        self.measure_edit(old);
        self.events += 1;
        Some(self)
    }

    pub fn tended(
        mut self,
        revision: i64,
        event: i64,
        task: Task,
        jug: common::orun::jug::Jug,
    ) -> Option<Self> {
        if revision <= self.revision || event != self.events {
            return None;
        }
        let raw = sill::Wash::split(
            self.rinsed,
            self.mineral,
            self.flex,
            self.trial.load(self.load),
        );
        let flow = self.trial.wash(self.bank.wash(raw));
        if task == Task::Scatter {
            if !self.bank.ridge {
                return None;
            }
        } else if task == Task::Patch {
            if !self.exposed || !self.bank.needs_patch(flow) {
                return None;
            }
        } else if !self.exposed
            || self.bank.task(self.rinsed, self.mineral, flow, jug) != Some(task)
        {
            return None;
        }
        let old = self;
        match task {
            Task::Knock
            | Task::Strut
            | Task::Groove
            | Task::LiftEggs
            | Task::NestEggs
            | Task::ReturnEggs
            | Task::FitFlume
            | Task::CastHead
            | Task::TraceHead
            | Task::Shore
            | Task::Unshore
            | Task::PackFlume => return None,
            Task::Scatter => self.bank.ridge = false,
            Task::Prime => self.bank.siphon = Siphon::Filling,
            Task::Rake => {
                self.mineral -= 2;
                self.bank.ridge = true;
            },
            Task::Press | Task::Haul | Task::Patch => {
                self.bank.ridge = false;
                self.bank.seal = Seal::Wet(4);
            },
        }
        self.revision = revision;
        self.measure_edit(old);
        self.events += 1;
        Some(self)
    }

    fn pulse(&mut self, present: bool, returned: u8) {
        let before = self.bank;
        if self.bank.siphon == Siphon::Filling {
            self.bank.siphon = Siphon::Running;
        }
        self.bank.seal = match self.bank.seal {
            Seal::Wet(_) if !self.rinsed && present => Seal::Drying,
            Seal::Drying if !self.rinsed && present => Seal::Set,
            Seal::Wet(1) if self.rinsed => Seal::Bare,
            Seal::Wet(n) if self.rinsed => Seal::Wet(n - 1),
            other => other,
        };
        if self.bank != before {
            self.events += 1;
        }
        let strained = self.trial.load(self.load) > sill::LIMIT;
        if self.rinsed {
            // Even a blocked vent gets surface wash. Internal circulation
            // resumes as the deposit thins. Load has to be relieved first.
            // Recovered vent water does useful work only while the joint leaks.
            self.mineral = self.mineral.saturating_sub(2 + returned);
            if self.mineral == 0 && !strained {
                self.irritation = self.irritation.saturating_sub(1 + returned);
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

    /// Flow continues during bounded absence, including wet clay erosion.
    /// Never add irritation or dry crust. Do not advance the bowl,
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
            let raw =
                sill::Wash::split(old.rinsed, old.mineral, old.flex, old.trial.load(old.load));
            let bank = old.bank.wash(raw);
            let flow = old.trial.wash(bank);
            if present {
                self.clutch.cycle(
                    old.exposed,
                    old.rinsed,
                    bank.vent,
                    old.trial.cut == common::orun::warning::Cut::Groove,
                );
            }
            self.pulse(present, raw.vent - flow.vent);
            self.observe_restoration(old, raw, flow);
            let n = if *self == old { count } else { 1 };
            if old.rinsed {
                self.supplied += u64::from(sill::FEED) * n;
                self.rinsed_units += u64::from(flow.through) * n;
                self.vented += u64::from(flow.vent) * n;
            }
            count -= n;
        }
    }

    /// One occupied pulse, on a copy. This keeps the forecast sensitive to
    /// the same siphon priming, seal wear and flex dwell as the real vent.
    pub fn next_vent(mut self) -> u8 {
        self.run(1, true);
        let raw = sill::Wash::split(self.rinsed, self.mineral, self.flex, self.trial.load(self.load));
        self.trial.wash(self.bank.wash(raw)).vent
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
    fn forecasting_never_primes_the_siphon_or_advances_the_joint() {
        let mut seam = Seam::new(0, 0, true, true, 6);
        seam.bank.siphon = Siphon::Filling;
        let untouched = seam;
        assert_eq!(seam.next_vent(), 0);
        assert_eq!(seam, untouched);
        for cycle in 1..=20 {
            let forecast = seam.next_vent();
            seam.advance(cycle);
            let flow = sill::Wash::split(seam.rinsed, seam.mineral, seam.flex, seam.load);
            assert_eq!(forecast, seam.bank.wash(flow).vent);
        }
        assert!(seam.flex && seam.next_vent() > 0);
    }

    #[test]
    fn the_ore_heel_and_the_groove_share_one_socket() {
        let fit = |mut seam: Seam, task: Task| {
            for (ms, action) in [
                (0, Task::Knock),
                (1000, Task::Knock),
                (2000, Task::Knock),
                (4000, task),
            ] {
                seam = seam
                    .west(
                        seam.revision + 1,
                        seam.events,
                        ms,
                        action,
                        common::uuid::Uuid::from_u128(1),
                    )
                    .unwrap();
            }
            seam
        };
        let loaded = Seam::new(0, 0, true, true, 6);
        let mut prop = fit(loaded, Task::Strut);
        let mut bypass = fit(loaded, Task::Groove);
        let mut bare = loaded;
        for s in [&mut prop, &mut bypass, &mut bare] {
            s.advance(10);
            assert_eq!(s.supplied, 30);
            assert_eq!(s.rinsed_units + s.vented, 30);
            assert!(s.valid(10, 4, true, true, 6));
        }
        assert_eq!(prop.irritation, 0);
        assert!(!prop.flex);
        assert!(bypass.flex && bare.flex);
        assert!(prop.rinsed_units > bypass.rinsed_units && bypass.rinsed_units > bare.rinsed_units);
        assert_eq!(bare.vented - bypass.vented, 9);
        let old = bypass.vented;
        bypass.rinse_away(3000);
        assert_eq!(bypass.vented - old, 1);
        let mut dry = fit(Seam::new(0, 0, true, false, 2), Task::Groove);
        dry.advance(6);
        assert_eq!((dry.supplied, dry.rinsed_units, dry.vented), (0, 0, 0));
    }

    #[test]
    fn protect_the_wild_clutch_without_minting_flow_or_advancing_it_away() {
        use common::orun::clutch::{Nest, Route};
        let mut seam = Seam::new(0, 0, true, false, 2);
        let keeper = common::uuid::Uuid::from_u128(3);
        for (ms, task) in [
            (0, Task::Knock),
            (1000, Task::Knock),
            (2000, Task::Knock),
            (4000, Task::Groove),
        ] {
            seam = seam
                .west(seam.revision + 1, seam.events, ms, task, keeper)
                .unwrap();
        }
        seam.advance(2);
        let saved = seam.clutch;
        assert_eq!(saved.sheltered, 1);
        seam.edit(5, true, true, 2);
        seam.rinse_away(8 * 3600 * 1000);
        assert_eq!(seam.clutch, saved);
        assert_eq!(seam.supplied, seam.rinsed_units + seam.vented);
        let supply = seam.supplied;
        seam.edit(6, true, false, 2);
        seam.advance(4);
        assert_eq!(seam.clutch.nest, Nest::Family(Route::Groove));
        assert_eq!(seam.supplied, supply);
    }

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

#[cfg(test)]
mod bank_tests {
    use super::*;
    use common::orun::jug::Jug;

    #[test]
    fn a_dried_intake_requires_a_new_manual_prime_even_after_reload() {
        let mut s = Seam::new(0, 0, true, true, 6);
        s.advance(1);
        assert_eq!(s.bank.siphon, Siphon::Empty);
        s = s.tended(1, s.events, Task::Prime, Jug::default()).unwrap();
        let mut interrupted = s;
        interrupted.edit(2, true, false, 6);
        interrupted.edit(3, true, true, 6);
        interrupted.advance(4);
        assert_eq!(interrupted.bank.siphon, Siphon::Empty);

        s.advance(2);
        s.edit(2, true, false, 6);
        s.edit(3, true, true, 6);
        s = rmp_serde::from_slice(&rmp_serde::to_vec_named(&s).unwrap()).unwrap();
        s.rinse_away(30_000);
        assert_eq!(s.bank.siphon, Siphon::Empty);
        let vented = s.vented;
        s.advance(12);
        assert_eq!(s.bank.siphon, Siphon::Empty);
        assert!(s.vented > vented);
        s = s.tended(12, s.events, Task::Prime, Jug::default()).unwrap();
        assert_eq!(s.bank.siphon, Siphon::Filling);
        s.advance(13);
        assert_eq!(s.bank.siphon, Siphon::Running);
        assert_eq!(s.supplied, s.rinsed_units + s.vented);
    }

    #[test]
    fn returned_flow_relaxes_the_joint_earlier_without_extra_supply() {
        let mut plain = Seam::new(0, 0, false, true, 2);
        plain.edit(1, true, false, 2);
        plain.advance(4);
        plain.edit(2, true, true, 2);
        let mut repaired = plain;
        repaired.bank.seal = Seal::Set;
        repaired = repaired
            .tended(3, repaired.events, Task::Prime, Jug::default())
            .unwrap();
        repaired.advance(10);
        plain.advance(10);
        assert!(repaired.recovered && !plain.recovered);
        assert_eq!(repaired.supplied, plain.supplied);
        assert!(repaired.vented < plain.vented);
        assert_eq!(repaired.supplied, repaired.rinsed_units + repaired.vented);
    }

    #[test]
    fn water_and_mud_are_spent_even_when_the_patch_washes_off() {
        let mut s = Seam::new(0, 0, true, false, 2);
        s.advance(2);
        let empty = Jug::default();
        let dry = sill::Wash::default();
        let task = |s: Seam, jug| s.bank.task(s.rinsed, s.mineral, dry, jug);
        assert_eq!(task(s, empty), Some(Task::Rake));
        assert_eq!(s.tended(1, s.events + 1, Task::Rake, empty), None);
        s = s.tended(1, s.events, Task::Rake, empty).unwrap();
        assert_eq!(s.tended(2, s.events, Task::Rake, empty), None);
        assert_eq!(task(s, empty), None);
        let full = Jug {
            carried: 2,
            ..empty
        };
        assert_eq!(task(s, full), Some(Task::Haul));
        assert_eq!(s.tended(2, s.events, Task::Haul, empty), None);
        s = s.tended(2, s.events, Task::Haul, full).unwrap();
        s.advance(3);
        s.edit(3, true, true, 2);
        assert_eq!(s.bank, Bank::default());
        s.edit(4, true, false, 2);
        s.advance(5);
        s = s.tended(5, s.events, Task::Rake, empty).unwrap();
        s.edit(6, true, true, 2);
        s = s.tended(7, s.events, Task::Press, empty).unwrap();
        s.advance(9);
        assert_eq!(s.bank, Bank::default());
        assert_eq!(s.supplied, 12);
        assert_eq!(s.supplied, s.rinsed_units + s.vented);
    }
}
