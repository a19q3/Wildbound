//! The wild roster stays with RTSim. The family keeps the invitations and
//! the runners that have already crossed into the keeper's care.
use super::{Carrier, Ledger, MOISTURE, Result, Snapshot, Talk, Uuid, jug};
use common_net::msg::orun::{
    nursery::Care,
    pump::Pulse,
    spray::{END, FIRE, Impact, Lane, Run},
    wild::{self, BREATH, Call, Gesture, OPEN, POUR, ROUND, Runner, SETTLE, STARTLE, Signal},
};

impl Ledger {
    pub(in crate::orun) fn set_lane(&mut self, lane: Lane) { self.dew.lane = lane; }
}

impl Carrier {
    pub(super) fn encounter(
        &mut self,
        campaign: &str,
        pulse: Pulse,
        actor: Uuid,
        request: Talk,
        s: &Snapshot,
        call: Call,
    ) -> Option<&'static str> {
        let shoal = &mut self.nest.as_mut()?.shoal;
        if request.id.is_nil()
            || request.install.is_some()
            || request.epoch != s.epoch
            || request.sequence != self.sequence
            || !shoal.allows(call, pulse.colony, pulse.plate, actor)
        {
            return None;
        }
        let i = usize::from(call.slot);
        if call.jet() {
            let owned = call.gesture == Gesture::Screen;
            let id = if owned {
                shoal.roost[i]?.id
            } else {
                wild::identity(campaign, call.slot)
            };
            if request.individual != id
                || (owned && shoal.wheel.learned && s.jug.watered + s.jug.carried >= jug::ROWS)
            {
                return None;
            }
            self.lane = Lane::default();
            shoal.wheel.run = Some(Run {
                caller: actor,
                call,
                age: 0,
                impact: None,
            });
        } else if call.gesture == Gesture::Send {
            let runner = shoal.roost[i].as_mut()?;
            if request.individual != runner.id || s.jug.watered + s.jug.carried >= jug::ROWS {
                return None;
            }
            runner.trip = 1;
        } else {
            if request.individual != wild::identity(campaign, call.slot) {
                return None;
            }
            shoal.signals[i] = match call.gesture {
                Gesture::Whistle => Signal::Listening {
                    south: call.south,
                    left: BREATH + OPEN,
                },
                Gesture::Flinch => Signal::Hidden(STARTLE),
                Gesture::Bond => {
                    let seat = shoal.roost.iter_mut().find(|p| p.is_none())?;
                    *seat = Some(Runner {
                        id: request.individual,
                        keeper: actor,
                        origin: call.slot,
                        south: call.south,
                        drops: 0,
                        full: self.night,
                        settling: SETTLE,
                        trip: 0,
                    });
                    Signal::Quiet
                },
                Gesture::Send | Gesture::Screen | Gesture::Lure => unreachable!(),
            };
        }
        self.sequence += 1;
        Some(call.event())
    }

    pub(super) fn runners_active(&self) -> bool { self.nest.is_some_and(|n| n.shoal.active()) }

    pub(super) fn has_runners(&self) -> bool {
        self.nest
            .is_some_and(|n| n.shoal.roost.iter().any(Option::is_some))
    }

    pub(super) fn condense(&mut self) {
        if let Some(n) = &mut self.nest {
            for i in 0..wild::COUNT {
                if !n.shoal.at_wheel(i as u8, true)
                    && let Some(runner) = n.shoal.roost[i].as_mut()
                    && runner.trip == 0
                {
                    runner.full = true;
                }
            }
        }
    }

    /// Use the same clock as the carrier. Only one durable water effect
    /// can be emitted on a tick. Others wait at the lip with the pouch full.
    pub(super) fn run_ledge(&mut self, s: &mut Snapshot, busy: bool) -> Option<&'static str> {
        let shoal = &mut self.nest.as_mut()?.shoal;
        for signal in &mut shoal.signals {
            signal.tick();
        }
        let mut event = None;
        if let Some(mut run) = shoal.wheel.run {
            // Never publish a shot without its water edit. Pause one tick
            // before impact if a different garden job won this tick.
            if !busy || (run.age + 1 != FIRE && run.age + 1 != END) {
                run.age += 1;
            }
            let i = usize::from(run.call.slot);
            if run.age == FIRE && run.impact.is_none() {
                let hit = self.lane.hit();
                let impact = if !hit {
                    if self.lane.blocked() {
                        Impact::Boots
                    } else {
                        Impact::Miss
                    }
                } else if run.owned() && shoal.wheel.learned {
                    if s.jug.watered + s.jug.carried < jug::ROWS {
                        Impact::Bed
                    } else {
                        Impact::Reserved
                    }
                } else {
                    Impact::Reverse
                };
                if run.owned() {
                    let runner = shoal.roost[i].as_mut().expect("validated spray runner");
                    runner.full = impact == Impact::Reserved;
                    if impact == Impact::Bed {
                        s.jug.watered += 1;
                        self.wet = MOISTURE;
                        runner.drops = runner.drops.saturating_add(1);
                    }
                }
                shoal.wheel.learned |= impact == Impact::Reverse;
                shoal.wheel.last = Some(impact);
                run.impact = Some(impact);
                self.sequence += 1;
                event = Some(match impact {
                    Impact::Boots => "wet_boot",
                    Impact::Miss => "jet_miss",
                    Impact::Reverse => "reverse",
                    Impact::Bed => "screen_drop",
                    Impact::Reserved => "keep_drop",
                });
            }
            if run.age == END {
                if !run.owned() {
                    shoal.signals[i] = if run.impact == Some(Impact::Reverse) {
                        Signal::Listening {
                            south: run.call.south,
                            left: OPEN,
                        }
                    } else {
                        Signal::Hidden(STARTLE)
                    };
                }
                self.sequence += 1;
                shoal.wheel.run = None;
                event = Some("jet_return");
            } else {
                shoal.wheel.run = Some(run);
            }
        }
        for runner in shoal.roost.iter_mut().flatten() {
            runner.settling = runner.settling.saturating_sub(1);
            if runner.trip == 0 {
                continue;
            }
            if runner.trip == POUR {
                if busy || event.is_some() {
                    continue;
                }
                if s.jug.watered + s.jug.carried < jug::ROWS {
                    s.jug.watered += 1;
                    self.wet = MOISTURE;
                    runner.full = false;
                    runner.drops = runner.drops.saturating_add(1);
                    event = Some("dew_drop");
                } else {
                    event = Some("dew_back");
                }
            }
            runner.trip = (runner.trip + 1) % ROUND;
        }
        event
    }
}

/// A stale habitat snapshot must never put an emigrated founder back on a bank.
pub(in crate::orun::ledger) fn verify(
    tx: &mut postgres::Transaction<'_>,
    id: &str,
    captured: u8,
) -> Result<()> {
    let mut mask = 0;
    for row in tx.query(
        "SELECT carrier_request FROM orun_edits WHERE campaign=$1 AND resource='orun.001.ledge'",
        &[&id],
    )? {
        let t: Talk = serde_json::from_str(
            row.get::<_, Option<&str>>(0)
                .ok_or("missing capture order")?,
        )?;
        let Some(Care::Wild(c)) = t.care else {
            return Err("missing ledge receipt".into());
        };
        if c.gesture != Gesture::Bond
            || usize::from(c.slot) >= wild::COUNT
            || t.individual != wild::identity(id, c.slot)
            || mask & (1 << c.slot) != 0
        {
            return Err("invalid ledge founder".into());
        }
        mask |= 1 << c.slot;
    }
    // A complete rollback of a source room could lose both the receipt
    // and the subtraction. The permanent issuer record survives travel.
    if id.starts_with(crate::orun::home::PREFIX) {
        let mut issued = 0;
        for row in tx.query(
            "SELECT asset::text, lineage->>'slot' FROM wb_origin WHERE issuer=$1 AND kind='ledge'",
            &[&id],
        )? {
            let slot: u8 = row
                .get::<_, Option<&str>>(1)
                .ok_or("missing founder slot")?
                .parse()?;
            if usize::from(slot) >= wild::COUNT
                || row.get::<_, &str>(0) != wild::identity(id, slot).to_string()
            {
                return Err("invalid registered founder".into());
            }
            issued |= 1 << slot;
        }
        if issued != captured {
            return Err("wild population disagrees with registry".into());
        }
    }
    if mask != captured {
        return Err("wild population disagrees with captures".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beds() -> Snapshot {
        Snapshot {
            yard: None,
            tank: None,
            epoch: 1,
            revision: 0,
            felled: false,
            fill: 0,
            bricks: None,
            shingles: None,
            joinery: Default::default(),
            logs: 0,
            arch: None,
            first_arch: None,
            arch_run: None,
            planked: false,
            gallery: 0,
            jug: jug::Jug::default(),
            diverted: false,
            crop_flow: 0,
            route_mm: None,
        }
    }

    #[test]
    fn a_busy_worker_defers_the_shot_and_a_reserved_row_keeps_the_drop() {
        use common_net::msg::orun::spray::mark;
        let mut dew = Carrier::default();
        let mut n = super::super::nursery::Nest::default();
        let caller = Uuid::new_v4();
        let id = Uuid::new_v4();
        let mut s = beds();
        let call = Call {
            slot: 0,
            south: false,
            gesture: Gesture::Screen,
        };
        n.shoal.roost[0] = Some(Runner {
            id,
            keeper: caller,
            origin: 5,
            south: false,
            drops: 0,
            full: true,
            settling: 0,
            trip: 0,
        });
        n.shoal.wheel.learned = true;
        n.shoal.wheel.run = Some(Run {
            caller,
            call,
            age: FIRE - 1,
            impact: None,
        });
        assert!(n.shoal.valid());
        assert!(!n.shoal.allows(
            Call {
                gesture: Gesture::Send,
                ..call
            },
            Pulse::default().colony,
            Default::default(),
            caller
        ));
        dew.nest = Some(n);
        dew.lane = Lane::sample(
            caller,
            std::iter::once((caller, mark() + vek::Vec3::unit_y())),
        );
        assert_eq!(dew.run_ledge(&mut s, true), None);
        assert_eq!(dew.nest.unwrap().shoal, n.shoal);
        s.jug.carried = 2;
        assert_eq!(dew.run_ledge(&mut s, false), Some("keep_drop"));
        assert_eq!(s.jug.watered, 0);
        assert!(dew.nest.unwrap().shoal.roost[0].unwrap().full);
        // A real miss spends the pouch and a dusk in mid-trip cannot refill it.
        dew.nest = Some(n);
        dew.lane = Lane::sample(caller, std::iter::once((caller, mark())));
        assert_eq!(dew.run_ledge(&mut s, false), Some("wet_boot"));
        dew.condense();
        let result = dew.nest.unwrap().shoal;
        assert!(result.valid() && !result.roost[0].unwrap().full);
        assert_eq!(s.jug.carried, 2);
    }

    #[test]
    fn the_jug_and_other_workers_get_their_water_first() {
        let mut s = beds();
        let mut dew = Carrier::default();
        let mut n = super::super::nursery::Nest::default();
        for i in 0..2 {
            n.shoal.roost[i] = Some(Runner {
                id: Uuid::new_v4(),
                keeper: Uuid::new_v4(),
                origin: i as u8,
                south: false,
                drops: 0,
                full: true,
                settling: 0,
                trip: POUR,
            });
        }
        dew.nest = Some(n);
        assert_eq!(dew.run_ledge(&mut s, true), None);
        s.jug.carried = 1;
        assert_eq!(dew.run_ledge(&mut s, false), Some("dew_drop"));
        assert_eq!(dew.run_ledge(&mut s, false), Some("dew_back"));
        assert_eq!((s.jug.carried, s.jug.watered), (1, 1));
        let seats = dew.nest.unwrap().shoal.roost;
        assert!(!seats[0].unwrap().full);
        assert!(seats[1].unwrap().full);
        assert_eq!(dew.trip_owner("dew_back"), seats[1].map(|r| r.keeper));
        for _ in 0..ROUND {
            assert_eq!(dew.run_ledge(&mut s, false), None);
        }
        dew.condense();
        assert!(
            dew.nest
                .unwrap()
                .shoal
                .roost
                .iter()
                .flatten()
                .all(|r| r.ready())
        );
    }
}
