//! One writer and one room clock. Only defer a prefix proven to have
//! no effects. In particular, a splash or pour is due on the exact same
//! tick as in the live simulation, even if nobody is near either end.
use super::{Action::*, Carrier, Ledger, Result, Snapshot};
use common_net::msg::orun::dew::Dew;
use rtsim::rule::orun::proximity::{Band, Interest};
use serde::{Deserialize, Serialize};
use std::time::Duration;

const HZ: u64 = 30;
const DT: f32 = 1. / HZ as f32;
const MAX_SLEEP: u64 = 210 * HZ;

#[derive(Debug, Default, Copy, Clone, Serialize, Deserialize)]
pub(super) struct Clock {
    interest: Interest,
    pub(super) blocked: bool,
    authority: u64,
    tick: u64,
    fraction: u64,
    // Save the input at the last resolved pose. When a keeper edits the
    // road, only the prefix BEFORE that edit uses these inputs.
    pub(super) input: Option<Snapshot>,
    resolved: u64,
    wake: u64,
}

impl Clock {
    pub(super) fn valid(self) -> bool {
        self.fraction < 1_000_000_000
            && self.resolved <= self.tick
            && self.tick < u64::MAX - MAX_SLEEP
            && self.authority < u64::MAX
            && (self.resolved == self.tick
                || (self.input.is_some()
                    && self.tick < self.wake
                    && self.wake - self.resolved <= MAX_SLEEP))
    }
}

impl Carrier {
    /// Preview on a private copy. Stop before a phase change or any edit
    /// to the common water balance. No preview ever acquires a receipt.
    fn horizon(mut self, mut state: Snapshot, night: bool) -> u64 {
        let cap = match self.clock.interest.band {
            Band::Live => return 1,
            Band::Nearby => HZ / 5,
            Band::Distant => HZ,
            Band::Scheduled => MAX_SLEEP,
        };
        let action = (self.action, self.second_action());
        for n in 1..cap {
            if self.step(&mut state, DT, night).is_some() || (self.action, self.second_action()) != action {
                return n;
            }
        }
        cap
    }

    pub(super) fn settle(&mut self) -> Result<()> {
        if self.clock.tick != self.clock.resolved {
            let mut old = self.clock.input.ok_or("missing carrier clock input")?;
            let action = (self.action, self.second_action());
            for _ in self.clock.resolved..self.clock.tick {
                if self.step(&mut old, DT, self.night).is_some() || (self.action, self.second_action()) != action {
                    return Err("carrier prefix crossed an unscheduled event".into());
                }
            }
            self.clock.resolved = self.clock.tick;
        }
        self.clock.wake = 0;
        Ok(())
    }

    pub(super) fn promote(&mut self) -> Result<()> {
        self.settle()?;
        if self.clock.interest.band != Band::Live {
            self.clock.authority += 1;
        }
        self.clock.interest = Interest::default();
        Ok(())
    }

    /// Publish the new epoch only after the previous schedule is settled.
    /// A sleeping pose is stationary. During travel wake conservatively
    /// before the actor can enter a nearer player's band.
    pub(super) fn scheduled_step(
        &mut self,
        state: &mut Snapshot,
        night: bool,
        nearest: Option<f32>,
    ) -> Result<Option<&'static str>> {
        let motion = if self.night {
            matches!(self.second_action(), Some(Haul | Return))
        } else { matches!(self.action, Haul | Return) };
        let nearest = if self.clock.blocked || self.pump.stalled() || self.runners_active() || self.short_run() || self.nest.is_some_and(|n| n.grove.active() || n.lane.running(night)) {
            Some(0.)
        } else {
            nearest
        };
        let distance = nearest.map(|d| {
            if motion {
                d - (self.clock.tick - self.clock.resolved) as f32 * DT * 8.
            } else {
                d
            }
        });
        let mut interest = self.clock.interest;
        let transfer = interest.update(distance, self.clock.tick, HZ);
        let interrupt = transfer || self.night != night || self.clock.input != Some(*state);
        if interrupt {
            self.settle()?;
            self.clock.authority += u64::from(transfer);
            self.clock.input = Some(*state);
            let route = self.route(*state, night);
            let shift = usize::from(night && self.second_action().is_some());
            self.clock.blocked = self.routes.blocked(shift)
                || !self.routes.get(shift, route).is_some_and(|r| r.clear(*state));
        }
        self.clock.interest = interest;
        if self.clock.wake == 0 {
            let delay = if interrupt {
                1
            } else {
                self.clone().horizon(*state, night)
            };
            self.clock.wake = self.clock.tick + delay;
        }
        if self.clock.tick + 1 < self.clock.wake {
            self.clock.tick += 1;
            return Ok(None);
        }
        self.settle()?;
        self.clock.tick += 1;
        self.clock.resolved = self.clock.tick;
        let route = self.route(*state, night);
        let event = self.step(state, DT, night);
        if route != self.route(*state, night) {
            self.clock.input = None;
        }
        Ok(event)
    }
}

impl Ledger {
    #[cfg(test)]
    pub(in crate::orun) fn schedule_sample(&self) -> crate::orun::worker::Sample {
        let c = self.dew.clock;
        (c.tick, c.resolved, c.interest.band as usize, c.authority, self.dew.next_event)
    }

    /// Called only by the same FIFO worker as manual watering and edits.
    /// A schedule transfer does not consume a player-visible edit revision.
    pub(in crate::orun) fn run_carrier(
        &mut self,
        mut state: Snapshot,
        dt: Duration,
        night: bool,
        nearest: Option<f32>,
    ) -> Result<Option<(Snapshot, Dew)>> {
        if self.route_dirty {
            self.prepare_routes(state, None)?;
        }
        let nanos =
            self.dew.clock.fraction + dt.min(Duration::from_millis(200)).as_nanos() as u64 * HZ;
        self.dew.clock.fraction = nanos % 1_000_000_000;
        let mut published = None;
        for _ in 0..nanos / 1_000_000_000 {
            let mut next = self.dew.clone();
            let before = state.jug;
            let event = next.scheduled_step(&mut state, night, nearest)?;
            if next.clock.tick != next.clock.resolved {
                self.dew = next;
                continue;
            }
            let Some(changed) = self.commit_carrier(state, before, next, event, None)? else {
                return Err("carrier lost the room lease".into());
            };
            state = changed.0;
            published = Some(changed);
        }
        Ok(published)
    }

    pub(super) fn checkpoint_transfer(&mut self, state: Snapshot, next: &Carrier) -> Result<()> {
        if self.dew.clock.authority != next.clock.authority {
            let mut tx = crate::orun::home::write(&mut self.db, &self.id, self.home.as_ref())?;
            let rows = tx.execute(
                "UPDATE orun_rooms SET dew=$5 WHERE campaign=$1 AND epoch=$2 AND publisher=$3
                 AND revision=$4 AND state='active' AND heartbeat>now()-interval '8 s'",
                &[
                    &self.id,
                    &state.epoch,
                    &self.publisher.to_string(),
                    &state.revision,
                    &serde_json::to_string(&next)?,
                ],
            )?;
            if rows != 1 {
                return Err("stale carrier transfer".into());
            }
            next.checkpoint(&mut tx, &self.id)?;
            tx.commit()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orun::ledger::dew::Road;
    use common::{
        orun::{Command, Intent, Profile, jug},
        terrain::Block,
        uuid::Uuid,
    };
    use std::collections::HashMap;

    fn trial() -> Snapshot {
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
    fn two_fittings_share_one_delivery_and_keep_the_hand_jug_reserved() {
        use common::orun::tank::{self, Plan, Tank};
        use common_net::msg::orun::dew::Talk;
        let mut s = trial();
        let plan = Plan::new(tank::header() + vek::Vec3::unit_y() + vek::Vec3::unit_z(), 0);
        let owner = Uuid::new_v4();
        s.tank = Some(Tank::new(Uuid::new_v4(), plan, false));
        let mut c = Carrier {
            owner: Some(owner),
            learned_irrigation: true,
            ..Default::default()
        };
        let install = |c: &Carrier, fit| Talk {
            id: Uuid::new_v4(),
            individual: c.individual,
            epoch: 1,
            sequence: c.sequence,
            install: Some(fit),
            care: None,
        };
        assert_eq!(c.talk(owner, install(&c, true), s), None);
        s.joinery.elbows = Some(1);
        assert_eq!(c.talk(owner, install(&c, true), s), Some("install"));
        assert_eq!(s.joinery.free_elbows(true, true), 0);
        assert_eq!(c.talk(owner, install(&c, false), s), Some("pack"));
        assert_eq!(c.talk(owner, install(&c, true), s), Some("install"));

        // Two units already stored. Split one returning pouch between tanks.
        let t = s.tank.as_mut().unwrap();
        t.lifted = 2;
        t.water = 2;
        s.jug.watered = 2;
        c.action = Pour;
        c.pouch = 2;
        c.working = true;
        for _ in 0..2 { assert_eq!(c.step(&mut s, 1., false), None); }
        assert_eq!(c.step(&mut s, 1., false), Some("store"));
        let t = s.tank.unwrap();
        assert_eq!((t.water, t.pumped, c.cistern, c.pouch), (3, 1, Some(1), 0));
        assert!(t.valid());

        use common_net::msg::orun::nursery::Care;
        let mut manual = s;
        manual.jug.watered = 0;
        assert!(Care::release(c.cistern, false, &manual).is_some());
        manual.diverted = true;
        manual.crop_flow = 2;
        assert!(Care::can_skim(Some(0), true, false, &manual));
        manual.joinery.elbows = None;
        assert!(Care::release(c.cistern, false, &manual).is_none());
        assert!(!Care::can_skim(Some(0), true, false, &manual));

        // One metre only reaches the lower row. The trough covers the upper.
        let mut reserved = s;
        reserved.jug.watered = 0;
        reserved.jug.carried = 1;
        assert_eq!(c.night_water(&mut reserved), Some("outlet"));
        assert_eq!((reserved.jug.watered, reserved.jug.carried, c.cistern), (1, 1, Some(1)));
        s.jug.watered = 0;
        assert_eq!(c.night_water(&mut s), Some("outlet"));
        assert_eq!((s.jug.watered, c.cistern), (2, Some(0)));
        let t = s.tank.unwrap();
        assert_eq!((t.used, t.water), (1, 2));
        assert!(t.valid());
    }

    #[test]
    fn high_outlet_charges_lift_time_and_honours_both_reservations() {
        use common::orun::tank::{self, Plan, Tank};
        use vek::Vec3;

        let mut s = trial();
        let high = Plan::new(tank::header() + Vec3::unit_y() + Vec3::unit_z() * 2, 0);
        assert_eq!(high.rows(), 2);
        s.tank = Some(Tank::new(Uuid::new_v4(), high, true));
        let mut c = Carrier {
            action: Pour,
            pouch: 2,
            owner: Some(Uuid::new_v4()),
            learned_irrigation: true,
            working: true,
            ..Default::default()
        };
        s.jug.watered = 2;
        for _ in 0..5 {
            assert_eq!(c.step(&mut s, 1., false), None);
        }
        assert_eq!(s.tank.unwrap().water, 0);
        assert_eq!(c.step(&mut s, 1., false), Some("store"));
        let t = s.tank.as_mut().unwrap();
        assert_eq!((t.pumped, t.water, c.pouch), (2, 2, 0));
        t.can = 2;
        t.lifted = 2;
        assert!(t.valid() && !t.needs_pump());
        s.jug.watered = 1;
        s.jug.carried = 1;
        assert_eq!(c.step(&mut s, DT, true), Some("outlet"));
        let t = s.tank.unwrap();
        assert_eq!((t.used, t.water, t.can), (1, 1, 2));
        assert_eq!((s.jug.carried, s.jug.watered), (1, 1));
        assert!(t.valid());
        assert_eq!(c.step(&mut s, DT, true), None);
        assert_eq!(s.tank, Some(t));
    }

    #[test]
    fn voyage_reed_uses_the_second_unit_without_spending_hand_water() {
        for (flow, carried, screen, expected, saved) in [
            (1, 0, true, 0, 0),
            (2, 0, false, 1, 0),
            (2, 0, true, 2, 0),
            (2, 1, true, 1, 1),
            (2, 2, true, 0, 0),
        ] {
            let mut s = trial();
            s.diverted = true;
            s.crop_flow = flow;
            s.tank = None;
            s.jug = Default::default();
            s.jug.carried = carried;
            let mut c = Carrier { reed_filter: screen, cistern: Some(0), ..Default::default() };
            c.night_water(&mut s);
            c.night_water(&mut s);
            assert_eq!((s.jug.carried, s.jug.watered, c.cistern), (carried, expected, Some(saved)));
        }
    }

    #[test]
    fn every_night_withdrawal_respects_the_jug_and_measured_reserve() {
        for carried in 0..=2 {
            for stored in 0..=4 {
                for diverted in [false, true] {
                    let mut s = trial();
                    s.jug.carried = carried;
                    s.diverted = diverted;
                    s.crop_flow = if diverted { 2 } else { 0 };
                    let mut c = Carrier {
                        owner: Some(Uuid::new_v4()),
                        action: Home,
                        cistern: Some(stored),
                        ..Default::default()
                    };
                    let lower = i16::from(diverted && carried < 2);
                    c.step(&mut s, DT, true);
                    let expected = (i16::from(stored) + lower).min(2 - carried);
                    assert_eq!((s.jug.carried, s.jug.watered), (carried, expected));
                    let remaining = c.cistern.unwrap();
                    assert_eq!(i16::from(stored - remaining) + lower, expected);
                    assert!(c.step(&mut s, DT, true).is_none());
                    assert_eq!(c.cistern, Some(remaining));
                    let mut chunk =
                        world::orun::generate(world::orun_cistern::key(), Default::default())
                            .unwrap();
                    world::orun_cistern::restore(&mut chunk, c.cistern);
                    use common::{terrain::CoordinateConversions, vol::ReadVol};
                    let origin = world::orun_cistern::key().cpos_to_wpos().with_z(0);
                    let n = world::orun_cistern::cells(c.cistern)
                        .filter(|(p, _)| chunk.get(*p - origin).unwrap().kind().is_liquid())
                        .count();
                    assert_eq!(n, usize::from(remaining));
                }
            }
        }
    }

    #[test]
    fn compare_live_unloaded_and_two_alternating_observers() -> Result<()> {
        let founder = Carrier::default();
        let owner = Uuid::new_v4();
        for mode in 0..4 {
            let mut state = trial();
            let mut bands = [0u32; 4];
            let (mut timed, mut live) = (founder.clone(), founder.clone());
            let mut updates = 0;
            let mut timings = Vec::new();
            for t in 0..21600 {
                match t {
                    // Edit during travel from the pool. Take the tread away
                    // during the next journey, then fix it after the splash.
                    340 | 11300 => {
                        state.felled = true;
                        state.planked = true;
                        state.revision += 1;
                    },
                    9000 => {
                        state.planked = false;
                        state.revision += 1;
                    },
                    15100 => {
                        state.diverted = true;
                        state.crop_flow = 2;
                        state.revision += 1;
                    },
                    _ => {},
                }
                let mut reference = state;
                let night = (480..590).contains(&t) || (15000..16000).contains(&t);
                let nearest = match mode {
                    0 => Some(12.),
                    1 | 3 => None,
                    _ => {
                        let ds = match t / 150 % 5 {
                            0 => [12., 250.],
                            1 => [75., 62.],
                            2 => [220., 120.],
                            3 => [240., 450.],
                            _ => [200., 11.],
                        };
                        ds.into_iter().min_by(f32::total_cmp)
                    },
                };
                let expected = live.step(&mut reference, DT, night);
                let start = std::time::Instant::now();
                let event = timed.scheduled_step(&mut state, night, nearest)?;
                timings.push(start.elapsed().as_nanos());
                assert_eq!((state, event), (reference, expected), "mode={mode} t={t}");
                assert_eq!(timed.sequence, live.sequence);
                assert_eq!(timed.pouch, live.pouch);
                assert_eq!(timed.clock.tick, t + 1);
                assert!(timed.clock.valid());
                bands[timed.clock.interest.band as usize] += 1;
                if event.is_some() {
                    state.revision += 1;
                }
                if timed.clock.tick == timed.clock.resolved {
                    updates += 1;
                    assert_eq!(timed.view(state), live.view(state), "mode={mode} t={t}");
                }
                if t == 400 && mode == 3 {
                    assert_eq!((timed.action, timed.pouch), (Haul, 2));
                    assert!(timed.clock.tick > timed.clock.resolved);
                    timed = serde_json::from_str(&serde_json::to_string(&timed)?)?;
                }
                if live.action == Offer {
                    timed.promote()?;
                    for animal in [&mut live, &mut timed] {
                        animal.owner = Some(owner);
                        animal.learned_irrigation = true;
                        animal.working = true;
                        animal.start(Home);
                    }
                }
            }
            timed.settle()?;
            assert_eq!(timed.view(state), live.view(state));
            assert!(timed.deliveries >= 2 && timed.spills > 0);
            assert_eq!(timed.owner, Some(owner));
            match mode {
                0 => assert_eq!(updates, 21600),
                2 => assert!(bands.into_iter().all(|n| n > 0)),
                _ => assert!(bands[Band::Scheduled as usize] > 0),
            }
            timings.sort_unstable();
            println!(
                "carrier mode={mode} poses={updates}/21600 bands={bands:?} transfers={} \
                 deliveries={} spills={} p95_ns={} p99_ns={} max_ns={}",
                timed.clock.authority,
                timed.deliveries,
                timed.spills,
                timings[20520],
                timings[21384],
                timings.last().unwrap()
            );
        }
        Ok(())
    }

    #[test]
    fn blocked_headroom_pauses_an_unloaded_carrier_with_its_water() -> Result<()> {
        let road = Road::get(false).unwrap();
        let mut s = trial();
        let mut c = Carrier {
            action: Haul,
            pouch: 2,
            cursor: 15.,
            ..Carrier::default()
        };
        c.scheduled_step(&mut s, false, None)?;
        let head = road.0[16].map(|v| v.floor() as i32) + vek::Vec3::unit_z();
        let wall = HashMap::from([(head, world::orun::gallery::block(0, false))]);
        assert!(!road.passable(&wall));
        assert!(!road.passable(&HashMap::from([(
            head - vek::Vec3::unit_z() * 2,
            Block::empty()
        )])));
        c.clock.blocked = !road.passable(&wall);
        let waiting = c.cursor;
        for _ in 0..180 {
            c.scheduled_step(&mut s, false, None)?;
        }
        assert_eq!((c.cursor, c.pouch, c.action), (waiting, 2, Haul));
        s.revision += 1;
        c.scheduled_step(&mut s, false, None)?;
        assert!(c.cursor > waiting && c.pouch == 2);
        Ok(())
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE"]
    fn recover_the_unloaded_leg_and_deliver_once() -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|s| s.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let profile = Profile::new(format!("handover-{host}"));
        let (mut db, mut s) = Ledger::open(&dsn, &profile, host)?;
        s.epoch = db.heartbeat(true, 1)?.0;
        let id = db.dew.individual;
        for intent in [Intent::FellOrchardTree, Intent::SetPlank { fitted: true }] {
            s = db
                .execute(
                    host,
                    s.epoch,
                    Command {
                        id: Uuid::new_v4(),
                        expected: s.revision,
                        intent,
                    },
                    None,
                )?
                .0;
        }
        for _ in 0..75 {
            db.run_carrier(s, Duration::from_millis(200), false, None)?;
        }
        assert_eq!((db.dew.pouch, db.dew.action), (2, Haul));
        assert_eq!(db.dew.clock.interest.band, Band::Scheduled);
        assert!(db.dew.clock.tick > db.dew.clock.resolved);
        let mut expected = db.dew.clone();
        expected.settle()?;
        let saved = serde_json::to_string(&db.dew)?;
        db.heartbeat(true, 2)?;
        let publisher = db.publisher;
        drop(db);
        let start = std::time::Instant::now();
        let (mut db, mut s) = Ledger::recover(&dsn, &profile, host, publisher)?;
        s.epoch = db.heartbeat(true, 3)?.0;
        assert_eq!(serde_json::to_string(&db.dew)?, saved);
        let elapsed = start.elapsed();
        let old = db.dew.view(s).unwrap().pos;
        assert!(!db.still_near(s, old)?);
        let mut reference = s;
        expected.step(&mut reference, DT, false);
        let (_, resumed) = db
            .run_carrier(s, Duration::from_millis(34), false, Some(3.))?
            .unwrap();
        assert_eq!(resumed, expected.view(s).unwrap());
        assert_eq!(db.dew.clock.authority, expected.clock.authority + 1);
        assert_eq!(resumed.individual, id);
        for k in 0..400 {
            if let Some((next, _)) = db.run_carrier(
                s,
                Duration::from_millis(200),
                false,
                (k % 60 > 40).then_some(12.),
            )? {
                s = next;
            }
        }
        assert_eq!((db.dew.deliveries, s.jug.watered, db.dew.pouch), (1, 2, 0));
        let count: i64 = db
            .db
            .query_one(
                "SELECT count(*) FROM orun_edits WHERE campaign=$1 AND resource='orun.001.pour'",
                &[&profile.campaign],
            )?
            .get(0);
        assert_eq!(count, 1);
        println!(
            "carrier recovery_us={} bytes={} pours={count}",
            elapsed.as_micros(),
            saved.len()
        );
        db.close(4)?;
        Ok(())
    }
}
