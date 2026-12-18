//! The tee exchanges a delayed parcel for the otherwise unused third
//! measure at D. The two crop measures still belong to the sluice and reeds.
use super::{CAPACITY, Carrier, Result, Snapshot, jug, record_edit};
use common::orun::step::{
    Step,
    branch::{Setting, Sink, State},
};
use world::orun::water;

impl Carrier {
    fn receiver(&self, mode: Setting, s: Snapshot) -> std::result::Result<Sink, State> {
        match mode {
            Setting::Bare => Err(State::Idle),
            Setting::Low if s.jug.watered != 0 => Err(State::Full),
            Setting::Low if s.jug.carried >= jug::ROWS || s.jug.remaining() == 0 => {
                Err(State::Reserved)
            },
            Setting::Low => Ok(Sink::Bed),
            Setting::Lift if self.pump.stalled() => Err(State::Stalled),
            Setting::Lift => {
                if let Some(tank) = s.tank {
                    if !tank.plan.connected() {
                        return Err(State::NeedSocket);
                    }
                    if !tank.needs_pump() {
                        return Err(State::Full);
                    }
                    Ok(Sink::Header {
                        unit: tank.id,
                        head: tank.plan.head() as u8,
                    })
                } else {
                    match self.cistern {
                        None => Err(State::NeedTank),
                        Some(n) if n >= CAPACITY => Err(State::Full),
                        Some(_) => Ok(Sink::Cistern),
                    }
                }
            },
        }
    }

    /// Return a new carrier only on delivery. Never mutate the published
    /// carrier before the room, receipt, balance and sump commit together.
    pub(in crate::orun::ledger) fn takeoff(
        &self,
        tx: &mut postgres::Transaction<'_>,
        id: &str,
        step: &mut Step,
        beat: i64,
        powered: bool,
        s: &mut Snapshot,
    ) -> Result<Option<Self>> {
        let b = &mut step.branch;
        if b.setting == Setting::Bare {
            return Ok(None);
        }
        let target = self.receiver(b.setting, *s);
        if b.state != State::Moving {
            let feed = water::spring(s.diverted);
            let target = if !powered {
                Err(State::Stalled)
            } else if feed.spill == 0 || feed.crops as i32 != s.crop_flow {
                Err(State::NeedSpring)
            } else {
                target
            };
            let used = b.last.is_some_and(|r| r.round >= self.water_round);
            if step.last.is_some_and(|w| beat == w.crest + 1) {
                b.start(beat, self.water_round, target);
            } else if !matches!(b.state, State::Received | State::Overflow)
                || b.last.is_some_and(|r| beat >= r.arrival() + 4)
            {
                b.state = if used {
                    State::Spent
                } else {
                    target.err().unwrap_or(State::Ready)
                };
            }
            return Ok(None);
        }
        let run = b.last.ok_or("missing branch parcel")?;
        // The spring has already paid. Closing D cannot claw it back.
        // A broken drive before the last stroke dumps to the outfall.
        if !powered && b.driving(beat) {
            b.finish(false);
            return Ok(None);
        }
        if beat < run.arrival() {
            return Ok(None);
        }
        // Work, other players and an automatic night refill all have
        // priority. A replacement tank cannot inherit a former unit's order.
        if target != Ok(run.sink) {
            b.finish(false);
            return Ok(None);
        }
        let mut next = self.clone();
        next.settle()?;
        let before = s.jug;
        let (resource, event) = match run.sink {
            Sink::Bed => {
                s.jug.watered += 1;
                next.wet = super::MOISTURE;
                next.branch_wet = true;
                ("orun.a.return.low", "gravity")
            },
            Sink::Header { .. } => {
                let tank = s.tank.as_mut().ok_or("return header missing")?;
                tank.pumped = tank.pumped.checked_add(1).ok_or("return meter full")?;
                tank.store(1);
                ("orun.a.return.header", "outlet")
            },
            Sink::Cistern => {
                if !next.receive_draw()? {
                    return Err("return tank unavailable".into());
                }
                ("orun.a.return.cistern", "release")
            },
        };
        let actor: String = tx
            .query_one(
                "SELECT host FROM orun_rooms WHERE campaign=$1 AND epoch=$2 AND revision=$3 FOR \
                 UPDATE",
                &[&id, &s.epoch, &s.revision],
            )?
            .get(0);
        s.revision = record_edit(
            tx,
            id,
            &actor,
            s.epoch,
            s.revision,
            resource,
            &format!("takeoff:{}", run.start),
        )?;
        next.project_water(tx, id, *s, before, self.cistern, event)?;
        b.finish(true);
        Ok(Some(next))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orun::ledger::Ledger;
    use common::{
        orun::{
            Profile,
            step::{Direction, Wait},
            tank::{Plan, Tank},
        },
        uuid::Uuid,
    };

    #[test]
    #[ignore = "requires a disposable ORUN_TEST_DATABASE"]
    fn only_a_dry_garden_renews_the_spill_and_only_the_ordered_tank_can_collect() -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|v| v.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let profile = Profile::new(format!("branch-edges-{host}"));
        let (mut db, mut s) = Ledger::open(&dsn, &profile, host)?;
        s.epoch = db.heartbeat(true, 1)?.0;
        let mut tx = db.db.transaction()?;
        let id = &db.id;
        let mut c = db.dew.clone();
        let mut step = Step::default();
        let release = |crest| {
            Some(Wait {
                crest,
                direction: Direction::East,
                early: false,
                crossed: true,
            })
        };
        step.branch.set(Setting::Low, 0);
        step.last = release(2);
        c.takeoff(&mut tx, id, &mut step, 3, true, &mut s)?;
        assert_eq!(step.branch.state, State::NeedSpring);
        s.diverted = true;
        s.crop_flow = 2;
        s.jug.carried = 2;
        step.last = release(5);
        c.takeoff(&mut tx, id, &mut step, 6, true, &mut s)?;
        assert_eq!(step.branch.state, State::Reserved);
        assert_eq!(step.branch.taken, 0);
        s.jug.carried = 0;
        step.last = release(8);
        c.takeoff(&mut tx, id, &mut step, 9, true, &mut s)?;
        assert_eq!(step.branch.state, State::Moving);
        s.jug.carried = 2;
        assert!(
            c.takeoff(&mut tx, id, &mut step, 12, true, &mut s)?
                .is_none()
        );
        assert_eq!(step.branch.state, State::Overflow);
        assert_eq!((s.jug.carried, s.jug.watered), (2, 0));
        s.jug.carried = 0;
        step.last = release(14);
        c.takeoff(&mut tx, id, &mut step, 15, true, &mut s)?;
        assert_eq!(step.branch.state, State::Spent);

        let dry = |c: &mut Carrier, s: &mut Snapshot| {
            c.owner = Some(host);
            s.jug.watered = 1;
            c.wet = 0.;
            assert_eq!(c.garden(s, 1. / 30., false, true), Some("dry"));
        };
        dry(&mut c, &mut s);
        step.branch.set(Setting::Lift, 16);
        let plan = Plan::new(water::native(vek::Vec3::new(121, 387, 25)), 0);
        s.tank = Some(Tank::new(Uuid::new_v4(), plan, true));
        step.last = release(17);
        c.takeoff(&mut tx, id, &mut step, 18, true, &mut s)?;
        assert_eq!(step.branch.state, State::Moving);
        s.tank.as_mut().unwrap().id = Uuid::new_v4();
        c.takeoff(&mut tx, id, &mut step, 26, true, &mut s)?;
        assert_eq!(step.branch.overflow, 2);
        assert_eq!(s.tank.unwrap().water, 0);

        dry(&mut c, &mut s);
        s.tank = None;
        c.cistern = Some(0);
        step.last = release(29);
        c.takeoff(&mut tx, id, &mut step, 30, true, &mut s)?;
        c.takeoff(&mut tx, id, &mut step, 31, false, &mut s)?;
        assert_eq!(step.branch.overflow, 3);
        assert_eq!(c.cistern, Some(0));

        dry(&mut c, &mut s);
        step.last = release(38);
        c.takeoff(&mut tx, id, &mut step, 39, true, &mut s)?;
        s.diverted = false;
        s.crop_flow = 0;
        let next = c
            .takeoff(&mut tx, id, &mut step, 45, true, &mut s)?
            .unwrap();
        assert_eq!(next.cistern, Some(1));
        assert_eq!(
            (
                step.branch.taken,
                step.branch.delivered,
                step.branch.overflow
            ),
            (4, 1, 3)
        );
        // The branch works before anyone has befriended the carrier. Its
        // own row has to be able to dry even if the tee has been packed.
        c = next;
        dry(&mut c, &mut s);
        c.owner = None;
        c.cistern = None;
        s.diverted = true;
        s.crop_flow = 2;
        step.branch.set(Setting::Low, 46);
        step.last = release(47);
        c.takeoff(&mut tx, id, &mut step, 48, true, &mut s)?;
        let mut first = c
            .takeoff(&mut tx, id, &mut step, 51, true, &mut s)?
            .unwrap();
        step.branch.set(Setting::Bare, 52);
        assert_eq!(s.jug.watered, 1);
        first.wet = 0.;
        assert_eq!(first.garden(&mut s, 1. / 30., false, true), Some("dry"));
        assert_eq!(first.water_round, c.water_round + 1);
        assert!(!first.branch_wet);
        tx.rollback()?;
        Ok(())
    }
}
