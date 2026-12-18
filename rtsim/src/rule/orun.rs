//! Pump-house catchment. The campaign worker commits the clock, supply and
//! transfers together. Native RTSim owns only the loaded projection.
pub mod director;
pub mod habitat;
pub mod proximity;
pub mod range;
pub mod seam;
use crate::{RtState, Rule, RuleError, event::OnTick};
use serde::{Deserialize, Serialize};

/// Six founders. Slot n always identifies the same animal in this campaign.
/// The independently tracked carrier never occupies a colony slot.
pub const FOUNDERS: u8 = 0b11_1111;
const SHORTAGE: u8 = 9;
const RECOVERY: u8 = 18;
const TRAVEL: i64 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Supply {
    pub wet: [u8; 2],
    pub forage: [u8; 2],
    pub shelter: [u8; 2],
    pub route: bool,
}

impl Supply {
    pub fn capacity(self, i: usize) -> u8 {
        self.wet[i]
            .saturating_mul(2)
            .min(self.forage[i])
            .min(self.shelter[i])
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Transit {
    pub event: i64,
    pub slots: u8,
    pub destination: usize,
    pub due: i64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Colony {
    pub rules: u8,
    pub beat: i64,
    pub cursor: i64,
    pub residents: [u8; 2],
    /// Founders removed by a durable capture, even after they travel away.
    #[serde(default, skip_serializing_if = "untouched")]
    pub captured: u8,
    pub flight: Option<Transit>,
    pub pressure: [u8; 2],
    pub overflow: [u8; 3],
    pub last_arrival: Option<usize>,
    /// One learned passage for each destination. Only landings count.
    #[serde(default)]
    pub routes: [common::ancient::Memory<usize>; 2],
    pub notes: u8,
}

fn untouched(mask: &u8) -> bool { *mask == 0 }

impl Colony {
    pub fn capture(&mut self, slot: u8, south: bool) -> bool {
        let Some(bit) = 1u8.checked_shl(u32::from(slot)) else { return false };
        let bank = &mut self.residents[usize::from(south)];
        if *bank & bit == 0 { return false; }
        *bank &= !bit;
        self.captured |= bit;
        debug_assert!(self.valid());
        true
    }

    pub fn new(beat: i64) -> Self {
        Self {
            rules: 1,
            beat,
            cursor: 0,
            residents: [FOUNDERS, 0],
            captured: 0,
            flight: None,
            pressure: [0; 2],
            overflow: [0; 3],
            last_arrival: None,
            routes: Default::default(),
            notes: 0,
        }
    }

    pub fn valid(self) -> bool {
        let [a, b] = self.residents;
        let moving = self.flight.map_or(0, |t| t.slots);
        self.rules == 1
            && self.beat >= 0
            && self.cursor >= 0
            && self.routes.iter().enumerate().all(|(i, route)| {
                route.valid(self.cursor) && route.cue().is_none_or(|destination| destination == i)
            })
            && a & b == 0
            && (a | b) & moving == 0
            && (a | b | moving) & self.captured == 0
            && a | b | moving | self.captured == FOUNDERS
            && self.flight.is_none_or(|t| {
                t.slots != 0
                    && t.destination < 2
                    && t.event == self.cursor
                    && t.due >= 0
                    && t.slots.count_ones() <= 2
            })
            && self.overflow.iter().all(|v| *v <= 3)
    }

    fn dwell(self, from: usize) -> u8 {
        // Familiar ground shortens the decision by one cycle. Travel,
        // capacity and a connected route are still required.
        let path = self.routes[1 - from];
        let saved = if path.familiar() && path.misses() == 0 { 3 } else { 0 };
        [SHORTAGE, RECOVERY][from] - saved
    }

    /// One pulse samples committed water. Group movement is only considered
    /// on the third beat. A stalled transfer keeps its destination reservation.
    fn sample(&mut self, supply: Supply, until: i64) {
        let elapsed = (until - self.beat).min(255) as u8;
        for beat in (until - 3).max(self.beat)..until {
            self.overflow[(beat % 3) as usize] = supply.wet[1];
        }
        self.beat = until;
        let mut excess = [0; 2];
        for (i, slots) in self.residents.iter().enumerate() {
            excess[i] = (slots.count_ones() as u8).saturating_sub(supply.capacity(i));
            self.pressure[i] = if excess[i] > 0 {
                self.pressure[i].saturating_add(elapsed)
            } else {
                0
            };
        }
        if self.beat % 3 != 0 || !supply.route {
            return;
        }
        if let Some(t) = self.flight {
            if self.beat >= t.due {
                let dest = t.destination;
                let fits = |i: usize| {
                    self.residents[i].count_ones() + t.slots.count_ones()
                        <= u32::from(supply.capacity(i))
                };
                let next = if fits(dest) {
                    dest
                } else if fits(1 - dest) {
                    1 - dest
                } else {
                    return;
                };
                self.routes[dest].resolve(t.event, (next == dest).then_some(dest));
                self.residents[next] |= t.slots;
                self.last_arrival = Some(next);
                self.notes |= 1 << next;
                self.flight = None;
                self.cursor += 1;
            }
            return;
        }
        for from in 0..2 {
            if self.pressure[from] < self.dwell(from) {
                continue;
            }
            let dest = 1 - from;
            let free = supply
                .capacity(dest)
                .saturating_sub(self.residents[dest].count_ones() as u8);
            let n = 2.min(excess[from]).min(free);
            if n == 0 {
                continue;
            }
            let mut slots = 0;
            for _ in 0..n {
                let slot = 1u8 << self.residents[from].trailing_zeros();
                slots |= slot;
                self.residents[from] ^= slot;
            }
            self.pressure[from] = 0;
            self.cursor += 1;
            self.flight = Some(Transit {
                event: self.cursor,
                slots,
                destination: dest,
                due: self.beat + TRAVEL,
            });
            return;
        }
    }

    /// Only active pump time enters this schedule. No wall-clock catch-up.
    pub fn advance(&mut self, target: i64, supply: Supply) {
        while self.beat < target {
            // A plate edit ends the current interval. Between edits, only
            // a dwell threshold or an arrival can change the distribution.
            let delay = if let Some(flight) = self.flight {
                flight.due - self.beat
            } else {
                (0..2)
                    .filter(|&i| {
                        self.residents[i].count_ones() > u32::from(supply.capacity(i))
                            && self.residents[1 - i].count_ones()
                                < u32::from(supply.capacity(1 - i))
                    })
                    .map(|i| i64::from(self.dwell(i).saturating_sub(self.pressure[i])))
                    .min()
                    .unwrap_or(target - self.beat)
            };
            let due = (self.beat + delay.max(1) + 2) / 3 * 3;
            self.sample(
                supply,
                if supply.route {
                    due.min(target)
                } else {
                    target
                },
            );
        }
        debug_assert!(self.valid());
    }
}

/// A projection only. No inventory, births or movement can be created here.
/// Changing observers never grants a second reservation for an animal.
#[derive(Default)]
pub struct Catchment {
    nearest: Option<f32>,
    loaded: bool,
    represented: u8,
    visible: u8,
}

impl Catchment {
    fn refresh(&mut self) {
        let close = self.nearest.is_some_and(|d| d < 80.);
        self.represented = if close && self.loaded {
            self.visible
        } else {
            0
        };
    }
}

impl Rule for Catchment {
    fn start(state: &mut RtState) -> Result<Self, RuleError> {
        state.bind::<Self, OnTick>(|ctx| ctx.rule.refresh());
        Ok(Self::default())
    }
}

impl RtState {
    /// Feed the committed room snapshot to the native rule, using player
    /// positions only. Drop stale reservations immediately on unload.
    pub fn observe_orun(&self, nearest: Option<f32>, loaded: bool, visible: u8) -> u8 {
        let mut rule = self.rule_mut::<Catchment>();
        rule.visible = visible;
        rule.loaded = loaded;
        rule.nearest = nearest;
        if !loaded || nearest.is_none() {
            rule.refresh();
        }
        rule.represented & visible
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    fn flow(south: bool) -> Supply {
        Supply {
            wet: if south { [0, 3] } else { [3, 0] },
            forage: [6, 6],
            shelter: [6, 6],
            route: true,
        }
    }

    #[test]
    fn learned_passage_only_changes_the_departure_and_a_diversion_weakens_it() {
        let mut c = Colony::new(0);
        c.advance(9, flow(true));
        assert_eq!(c.routes[1].strength(), 0);
        let closed = Supply { route: false, ..flow(true) };
        c.advance(15, closed);
        assert_eq!(c.routes[1].strength(), 0);
        c.advance(42, flow(true));
        assert_eq!(c.residents, [0, FOUNDERS]);
        assert_eq!(c.routes.map(|m| m.strength()), [0, 3]);
        let bytes = rmp_serde::to_vec_named(&c).unwrap();
        let mut restored: Colony = rmp_serde::from_slice(&bytes).unwrap();
        c.advance(105, flow(false));
        for beat in 43..=105 { restored.advance(beat, flow(false)); }
        assert_eq!(restored, c);
        assert_eq!(c.residents, [FOUNDERS, 0]);
        c.advance(110, flow(true));
        assert!(c.flight.is_none());
        c.advance(111, flow(true));
        assert_eq!(c.flight.unwrap().due, 114);
        c.advance(114, flow(false));
        assert_eq!(c.residents, [FOUNDERS, 0]);
        assert_eq!(c.routes[1].misses(), 1);
        assert_eq!(c.dwell(0), SHORTAGE);
        assert!(c.valid());
    }

    #[test]
    fn a_capture_never_reappears_on_the_next_transfer() {
        let mut c = Colony::new(0);
        assert!(!c.capture(6, false));
        assert!(!c.capture(3, true));
        c.advance(9, flow(true));
        assert!(c.flight.is_some());
        assert!(!c.capture(0, false));
        assert!(c.capture(3, false));
        assert!(!c.capture(3, false));
        c.advance(60, flow(true));
        assert_eq!(c.residents, [0, FOUNDERS ^ 8]);
        assert!(c.capture(1, true));
        c.advance(150, flow(false));
        assert_eq!(c.residents, [FOUNDERS ^ 10, 0]);
        assert_eq!(c.captured, 10);
        assert!(c.valid());
        c.residents[0] |= 8;
        assert!(!c.valid());
    }

    #[test]
    fn commute_is_conservative_and_has_hysteresis() {
        let mut c = Colony::new(0);
        let mut limits = flow(true);
        limits.forage[1] = 3;
        limits.shelter[1] = 1;
        c.advance(8, limits);
        assert_eq!(c.residents[0], FOUNDERS);
        c.advance(9, limits);
        let t = c.flight.unwrap();
        assert_eq!(t.slots.count_ones(), 1);
        c.advance(18, Supply {
            route: false,
            ..limits
        });
        assert_eq!(c.flight, Some(t));
        c.advance(24, limits);
        assert_eq!(c.residents[1].count_ones(), 1);
        assert!(c.flight.is_none());
        c.advance(41, flow(false));
        assert!(c.flight.is_none());
        c.advance(45, flow(false));
        assert_eq!(c.residents, [FOUNDERS, 0]);
        assert_eq!((c.cursor, c.notes), (4, 3));
    }

    #[test]
    fn schedules_match_fixed_steps_when_inputs_change_between_pulses() {
        let mut scheduled = Colony::new(0);
        let mut fixed = scheduled;
        for i in 0..256 {
            let mut supply = flow((i * 137) % 19 < 10);
            supply.route = i % 7 != 0;
            supply.forage[0] = ((i * 5) % 7) as u8;
            let end = fixed.beat + 1 + i * 97 % 51;
            scheduled.advance(end, supply);
            while fixed.beat < end {
                fixed.sample(supply, fixed.beat + 1);
            }
            assert_eq!(scheduled, fixed);
        }
    }

    #[test]
    fn same_slots_after_visibility_switch_restart_and_mixed_rate() {
        let mut timing = Vec::new();
        let mut recovery = 0;
        for mode in 0..4 {
            let mut c = Colony::new(0);
            let mut control = Colony::new(0);
            let mut reference = c;
            let mut actors = Catchment::default();
            let mut previous = 0;
            let mut peak = 0;
            for end in [
                2, 8, 9, 10, 12, 17, 24, 31, 36, 42, 51, 52, 54, 55, 66, 75, 90, 102, 114,
            ] {
                let start = Instant::now();
                let input = flow(end <= 36);
                c.advance(end, input);
                timing.push(start.elapsed().as_nanos());
                assert!(c.valid());
                for _ in previous..end {
                    reference.sample(input, reference.beat + 1);
                }
                control.advance(end, flow(false));
                previous = end;
                if mode == 3 && end == 10 {
                    assert!(c.flight.is_some());
                    let bytes = rmp_serde::to_vec_named(&c).unwrap();
                    let start = Instant::now();
                    c = rmp_serde::from_slice(&bytes).unwrap();
                    recovery = start.elapsed().as_nanos();
                }
                actors.loaded = mode != 1;
                actors.nearest = match mode {
                    1 => None,
                    2 if end % 2 == 0 => Some(181.),
                    _ => Some(12.),
                };
                actors.visible = c.residents[0] | c.residents[1];
                actors.refresh();
                let reserved = actors.represented;
                peak = peak.max(reserved.count_ones());
                let unallocated = actors.visible & !reserved;
                assert_eq!(
                    reserved.count_ones()
                        + unallocated.count_ones()
                        + c.flight.map_or(0, |t| t.slots.count_ones()),
                    6
                );
                assert_eq!(control.residents, [FOUNDERS, 0]);
                assert_eq!(control.cursor, 0);
                assert_eq!(c, reference);
                if end == 36 {
                    assert_eq!(c.residents, [0, FOUNDERS]);
                }
            }
            assert_eq!(c.residents, [FOUNDERS, 0]);
            assert_eq!((c.cursor, c.notes), (12, 3));
            println!(
                "mode={mode} peak_live={peak} cursor={} state_bytes={}",
                c.cursor,
                rmp_serde::to_vec_named(&c).unwrap().len()
            );
        }
        timing.sort();
        println!(
            "RTSim rule ns p95={} p99={} decode_ns={recovery}",
            timing[timing.len() * 95 / 100],
            timing[timing.len() * 99 / 100]
        );
    }
}
