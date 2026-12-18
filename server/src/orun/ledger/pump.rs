//! The room observes the two valve gestures. The client supplies no times.
use super::{Ledger, Result, Snapshot, Uuid, record_edit, snapshot};
use common_net::msg::orun::pump::{BEAT_MS, Control, Operate, Plate, Pulse, Stage, Stage::*};
use std::time::Instant;

const STAGES: [(&str, Stage); 7] = [
    ("running", Running),
    ("still", Still),
    ("dipped", Dipped),
    ("open", Open),
    ("early", Early),
    ("late", Late),
    ("echo", Echo),
];

pub(super) fn load(tx: &mut postgres::Transaction<'_>, id: &str) -> Result<Pulse> {
    let row = tx.query_one(
        "SELECT pulse_ms,pump_since,pump_stage,pump_notes,tank_full,tank_braced,
         (SELECT revision FROM orun_edits WHERE campaign=$1 AND resource='orun.g.sight'),
         EXISTS(SELECT FROM orun_jug WHERE campaign=$1 AND (completed OR watered=2))
         FROM orun_rooms WHERE campaign=$1",
        &[&id],
    )?;
    let name = row.get::<_, &str>(2);
    let stage = STAGES
        .iter()
        .find(|(s, _)| *s == name)
        .ok_or("unknown pump stage")?
        .1;
    let pulse = Pulse {
        ms: row.get(0),
        since: row.get(1),
        stage,
        notes: row.get(3),
        plate: Plate { full: row.get(4), braced: row.get(5) },
        colony:Default::default(),
        joint:Default::default(),
        watch: Default::default(),
        sight: row.get(6),
        irrigated: row.get(7),
    };
    if pulse.since < 0 || pulse.ms < pulse.since || pulse.notes < 0 {
        return Err("invalid pump reading".into());
    }
    Ok(pulse)
}

fn advance(mut pump: Pulse, restart: bool) -> Option<Pulse> {
    pump.stage = match pump.stage {
        Running if restart => return None,
        Echo if pump.warm() => {
            pump.notes = pump.notes.checked_add(1)?;
            Running
        },
        _ if restart => Running,
        Running => Still,
        Still => Dipped,
        Dipped | Early | Late => Open,
        Open if pump.elapsed() < BEAT_MS - 350 => Early,
        Open if pump.elapsed() > BEAT_MS + 350 => Late,
        Open => Echo,
        Echo => return None,
    };
    pump.since = pump.ms;
    Some(pump)
}

impl Ledger {
    pub(super) fn pump_time(&self, sent: Instant) -> i64 {
        self.pump.ms.saturating_add(
            self.active_at
                .map_or(0, |t| sent.saturating_duration_since(t).as_millis() as i64),
        )
    }

    pub(in crate::orun) fn operate(
        &mut self,
        host: Uuid,
        request: Operate,
        sent: Instant,
    ) -> Result<Option<(Snapshot, Pulse)>> {
        if self.active_at.is_none() || self.chart.port != common_net::msg::orun::voyage::Port::Orun {
            return Ok(None);
        }
        let mut next = Pulse { ms: self.pump_time(sent), ..self.pump };
        match request.control {
            Control::Sight if next.sight.is_some() => return Ok(None),
            Control::Sight => {},
            Control::Transfer => next.plate.full = !next.plate.full,
            Control::Brace => next.plate.braced = !next.plate.braced,
            Control::Bowl | Control::Restart => {
                let Some(changed) = advance(next, request.control == Control::Restart)
                    else { return Ok(None) };
                next = changed;
            },
        }
        let colony = self.colony_at(next.ms)?;
        let sill = self.sill_at(next.ms);
        next.joint = super::wash::view(sill);
        super::ecology::supply(next.plate)?;
        next.colony = super::ecology::view(colony);
        let mut tx = crate::orun::home::write(&mut self.db, &self.id, self.home.as_ref())?;
        let actor = host.to_string();
        let id = &self.id;
        if tx
            .query_opt(
                "SELECT 1 FROM orun_rooms WHERE campaign=$1 AND epoch=$2 AND publisher=$3
             AND host=$4 AND revision=$5 AND state='active'
             AND heartbeat>now()-interval '8 s' FOR UPDATE",
                &[
                    id,
                    &request.epoch,
                    &self.publisher.to_string(),
                    &actor,
                    &request.expected,
                ],
            )?
            .is_none()
        {
            return Ok(None);
        }
        let stage = STAGES.iter().find(|(_, s)| *s == next.stage).unwrap().0;
        let action = match request.control {
            Control::Transfer if next.plate.full => "fill",
            Control::Transfer => "drain",
            Control::Brace if next.plate.braced => "brace",
            Control::Brace => "unbrace",
            _ if next.notes > self.pump.notes => "record",
            _ => stage,
        };
        let resource = if request.control == Control::Sight {
            "orun.g.sight".to_string()
        } else {
            format!("orun.a.pump.{action}")
        };
        let revision = record_edit(
            &mut tx,
            id,
            &actor,
            request.epoch,
            request.expected,
            &resource,
            &Uuid::new_v4().to_string(),
        )?;
        if request.control == Control::Sight {
            next.sight = Some(revision);
        }
        if next.plate != self.pump.plate {
            let k = world::orun_plate::key();
            tx.execute(
                "INSERT INTO orun_chunks(campaign,x,y,revision) VALUES($1,$2,$3,$4)
                 ON CONFLICT(campaign,x,y) DO UPDATE SET revision=excluded.revision",
                &[id, &k.x, &k.y, &revision],
            )?;
        }
        tx.execute(
            "UPDATE orun_rooms SET pulse_ms=$2,pump_since=$5,pump_stage=$3,pump_notes=$4,
             tank_full=$6,tank_braced=$7,habitat=$8,spring_sill=$9
             WHERE campaign=$1",
            &[id, &next.ms, &stage, &next.notes, &next.since, &next.plate.full, &next.plate.braced, &serde_json::to_string(&colony)?, &serde_json::to_string(&sill)?],
        )?;
        let mut carrier = None;
        if next.plate.tilted() != self.pump.plate.tilted() {
            let mut dew = self.dew.clone();
            if dew.plate_changed(next.plate.tilted())? {
                tx.execute("UPDATE orun_rooms SET dew=$2 WHERE campaign=$1",
                    &[id, &serde_json::to_string(&dew)?])?;
                dew.checkpoint(&mut tx, id)?;
                carrier = Some(dew);
            }
        }
        let state = snapshot(&mut tx, id)?;
        tx.commit()?;
        if let Some(dew) = carrier { self.dew = dew; }
        self.colony = colony;
        self.sill = sill;
        self.pump = next;
        self.active_at = Some(sent);
        Ok(Some((state, next)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::orun::Profile;
    use std::time::Duration;

    #[test]
    fn roof_notch_is_reachable_on_the_generated_ring_floor() {
        use common::{terrain::CoordinateConversions, vol::ReadVol};
        use common_net::msg::orun::pump::{aligned, ring};
        use vek::Vec3;

        let p = ring();
        let q = p.floor().as_::<i32>();
        let key = q.xy().wpos_to_cpos();
        let floor = world::orun::generate(key, Default::default()).unwrap();
        let local = q - key.cpos_to_wpos().with_z(0);
        assert!(floor.get(local - Vec3::unit_z()).unwrap().is_solid());
        assert!(!floor.get(local).unwrap().is_solid());
        assert!(!floor.get(local + Vec3::unit_z()).unwrap().is_solid());
        assert!(aligned(p));
        for d in [Vec3::unit_x(), Vec3::unit_z(), Vec3::unit_y() * 2.] {
            assert!(!aligned(p + d));
            assert!(!aligned(p - d));
        }
    }

    #[test]
    #[ignore = "requires a disposable ORUN_TEST_DATABASE"]
    fn the_heart_answers_in_either_order_even_after_the_herbs_dry() -> Result<()> {
        use common::orun::{Command, Intent, jug::Jug};
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(dsn.parse::<postgres::Config>()?.get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test")));
        for climb_first in [false, true] {
            let host = Uuid::new_v4();
            let profile = Profile::new(format!("sight-{host}"));
            let (mut db, mut s) = Ledger::open(&dsn, &profile, host)?;
            let t = Instant::now();
            let (epoch, _) = db.heartbeat_at(true, 1, t)?;
            let sight = |db: &mut Ledger, state: Snapshot, now| -> Result<Snapshot> {
                let req = Operate { control: Control::Sight, expected: state.revision, epoch };
                assert!(db.operate(Uuid::new_v4(), req, now)?.is_none());
                let (next, p) = db.operate(host, req, now)?.unwrap();
                assert_eq!(p.sight, Some(next.revision));
                assert!(db.operate(host, Operate { expected: next.revision, ..req }, now)?.is_none());
                Ok(next)
            };
            if climb_first { s = sight(&mut db, s, t)?; }
            for ms in [50, 100, 200, 1200, 2800] {
                let req = Operate { control: Control::Bowl, epoch, expected: s.revision };
                s = db.operate(host, req, t + Duration::from_millis(ms))?.unwrap().0;
            }
            assert_eq!(db.pump.notes, 1);
            assert!(!db.pump.answered());
            for intent in [Intent::DrawWater, Intent::WaterHerbs] {
                s = db.execute(host, epoch, Command {
                    id: Uuid::new_v4(), expected: s.revision, intent,
                }, None)?.0;
            }
            assert_eq!(s.jug.watered, 2);
            db.heartbeat_at(true, 2, t + Duration::from_secs(3))?;
            assert_eq!(db.pump.answered(), climb_first);
            if !climb_first { s = sight(&mut db, s, t + Duration::from_secs(4))?; }
            assert!(db.pump.answered());
            let mark = db.pump.sight;
            // Write the same dry state used by a new round without waiting for dusk.
            let mut tx = db.db.transaction()?;
            super::super::save_jug(&mut tx, &db.id, s.revision, Jug::default())?;
            tx.commit()?;
            db.close(3)?;
            drop(db);
            let (db, s) = Ledger::open(&dsn, &profile, host)?;
            assert_eq!(s.jug.watered, 0);
            assert_eq!(db.pump.sight, mark);
            assert!(db.pump.answered());
        }
        Ok(())
    }

    #[test]
    fn third_tap_one_beat_and_delayed_response() {
        let bowl = Pulse {
            stage: Dipped,
            ..Pulse::default()
        };
        for tap in 1..=9 {
            let sample = Pulse {
                ms: (tap - 1) * BEAT_MS,
                ..bowl
            };
            assert_eq!(sample.ripple(), tap % 3 == 0);
        }
        let open = advance(bowl, false).unwrap();
        for (ms, expected) in [
            (649, Early),
            (650, Echo),
            (1000, Echo),
            (1350, Echo),
            (1351, Late),
        ] {
            let closed = advance(Pulse { ms, ..open }, false).unwrap();
            assert_eq!(closed.stage, expected);
            assert_eq!(closed.notes, 0);
            if expected != Echo {
                assert_eq!(advance(closed, false).unwrap().stage, Open);
            } else {
                assert!(
                    advance(
                        Pulse {
                            ms: ms + 1499,
                            ..closed
                        },
                        false
                    )
                    .is_none()
                );
                let warm = Pulse {
                    ms: ms + 1500,
                    ..closed
                };
                assert!(warm.warm());
                let recorded = advance(warm, false).unwrap();
                assert_eq!((recorded.stage, recorded.notes), (Running, 1));
            }
        }
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
    fn open_valve_keeps_its_active_time_through_grace_and_restart() -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|s| s.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let profile = Profile::new(format!("pump-{host}"));
        let (mut db, _) = Ledger::open(&dsn, &profile, host)?;
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let (epoch, _) = db.heartbeat_at(true, 1, t)?;
        let action = |epoch, expected| Operate {
            epoch,
            expected,
            control: Control::Bowl,
        };
        assert!(db.operate(Uuid::new_v4(), action(epoch, 0), t)?.is_none());
        for (n, stage) in [Still, Dipped, Open].into_iter().enumerate() {
            let req = action(epoch, n as i64);
            let (_, sample) = db.operate(host, req, at(n as u64 * 500))?.unwrap();
            assert_eq!(sample.stage, stage);
            assert!(db.operate(host, req, at(n as u64 * 500))?.is_none());
        }
        db.heartbeat_at(false, 2, at(1400))?;
        assert!(db.operate(host, action(epoch, 3), at(2000))?.is_none());
        db.heartbeat_at(true, 3, at(21000))?;
        assert_eq!(db.pump.elapsed(), 400);
        db.close(4)?;
        drop(db);
        let (mut db, state) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!(state.revision, 3);
        assert_eq!((db.pump.stage, db.pump.elapsed()), (Open, 400));
        let (fresh, _) = db.heartbeat_at(true, 5, at(31000))?;
        assert!(db.operate(host, action(epoch, 3), at(31600))?.is_none());
        let (_, echo) = db.operate(host, action(fresh, 3), at(31600))?.unwrap();
        assert_eq!(echo.stage, Echo);
        let record = action(fresh, 4);
        assert!(db.operate(host, record, at(32000))?.is_none());
        let (after, note) = db.operate(host, record, at(33100))?.unwrap();
        assert_eq!(
            (after.revision, after.jug, after.logs, note.notes),
            (5, state.jug, 0, 1)
        );
        assert!(db.operate(host, record, at(33500))?.is_none());
        Ok(())
    }
}
