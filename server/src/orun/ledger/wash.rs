//! The north lip of D has one cell over the wash pocket. Only the matching
//! stop board, exposure and connected pillars affect the three-beat cycle.
use super::{Ledger, Result, Snapshot};
use common::orun::{gallery, sill};
use common_net::msg::orun::pump::{Joint, SILL};
use rtsim::rule::orun::seam::Seam;
use vek::Vec3;
use world::orun::water;

use sill::CYCLE_MS as CYCLE;

pub(super) fn inputs(s: Snapshot) -> Result<(bool, bool)> {
    let p = gallery::cell(SILL).ok_or("missing D sill")? + Vec3::unit_y() - Vec3::unit_z();
    let wet = water::updates(gallery::key(), s.diverted)
        .find(|(pos, _)| *pos == p)
        .ok_or("disconnected D wash pocket")?
        .1
        .kind()
        .is_liquid();
    let flow = water::spring(s.diverted);
    let branch = if wet { u32::from(sill::FEED) } else { 0 };
    if flow.wash < branch
        || flow.wash + flow.crops + flow.spill != water::INFLOW
        || flow.crops as i32 != s.crop_flow
    {
        return Err("Spring Cut supply disagrees with the connected wash".into());
    }
    Ok((gallery::is_open(s.gallery, SILL), wet))
}

pub(super) fn read(raw: Option<&str>, ms: i64, s: Snapshot) -> Result<Seam> {
    let (open, wet) = inputs(s)?;
    let cycle = ms / CYCLE;
    let Some(data) = raw else {
        // Old excavations start at rest. Never replay a historic injury.
        return Ok(Seam::new(
            cycle,
            s.revision,
            open,
            wet,
            sill::rib_load(s.gallery),
        ));
    };
    let sill: Seam = serde_json::from_str(data)?;
    if sill.trial.last_ms > ms
        || !sill.valid(cycle, s.revision, open, wet, sill::rib_load(s.gallery))
    {
        return Err("D wash state disagrees with committed terrain or pulse".into());
    }
    Ok(sill)
}

pub(super) fn view(c: Seam) -> Joint {
    Joint {
        bank: c.bank,
        step: c.step,
        trial: c.trial,
        clutch: c.clutch,
        supplied: c.supplied,
        rinsed_units: c.rinsed_units,
        vented: c.vented,
        load: c.trial.load(c.load),
        away_cycles: c.away_cycles,
        last_warning: c.last_warning,
        exposed: c.exposed,
        rinsed: c.rinsed,
        mineral: c.mineral,
        irritation: c.irritation,
        flex: c.flex,
        recovered: c.recovered,
        events: c.events,
    }
}

impl Ledger {
    pub(super) fn sill_at(&self, ms: i64) -> Seam {
        let mut next = self.sill;
        next.advance(ms / CYCLE);
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::{
        orun::{Command, Intent, Outcome, Profile},
        terrain::CoordinateConversions,
        uuid::Uuid,
        vol::ReadVol,
    };
    use std::time::{Duration, Instant};

    #[test]
    fn live_sills_only_accept_physical_contact() -> Result<()> {
        use serde_json::json;
        let mut saved = serde_json::to_value(Seam::new(0, 0, true, true, 6))?;
        saved["step"]["last"] = json!({"crest":2,"direction":"West","crossed":true});
        let physical = serde_json::from_value::<Seam>(saved.clone())?;
        assert!(physical.step.last.unwrap().crossed);
        for (path, key) in [("/step/last", "early"), ("/step", "habit"), ("", "memory")] {
            let mut extra = saved.clone();
            extra.pointer_mut(path).unwrap()[key] = json!(true);
            assert!(serde_json::from_value::<Seam>(extra).is_err(), "{path}/{key}");
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires a disposable ORUN_TEST_DATABASE"]
    fn retire_cues_from_dormant_worlds_without_touching_manual_flow() -> Result<()> {
        use serde_json::{Value, json};
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|name| name.starts_with("wildbound_test"))
        );
        let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
        let mut tx = db.transaction()?;
        tx.batch_execute(
            "CREATE TEMP TABLE orun_rooms(campaign text PRIMARY KEY, spring_sill text, habitat \
             text) ON COMMIT DROP",
        )?;
        let mut seam = Seam::new(0, 0, true, true, 6);
        seam.advance(12);
        let current = serde_json::to_value(seam)?;
        let mut old = current.clone();
        old["step"]["habit"] = json!({"mornings":3});
        old["step"]["walked_day"] = json!(9);
        old["step"]["last"] = json!({"crest":38,"direction":"East","early":true,"crossed":false});
        old["bank"]["siphon"] = json!("Filling");
        old["knows_intake"] = json!(true);
        let mut second = old.clone();
        second["knows_intake"] = json!(false);
        second["memory"] = json!({"intake":{"cue":"Flowing"}});
        let mut active = second.clone();
        active["bank"]["siphon"] = json!("Running");
        active["step"]["last"]["early"] = json!(false);
        let mut manual = current.clone();
        manual["bank"]["siphon"] = json!("Filling");
        let mut unrelated = manual.clone();
        unrelated["memory"] = json!({"intake":{"cue":"Dry"}});
        for (id, value) in [
            ("first", old),
            ("second", second),
            ("live", active),
            ("manual", unrelated),
            ("current", manual.clone()),
        ] {
            tx.execute(
                "INSERT INTO orun_rooms(campaign,spring_sill) VALUES ($1,$2)",
                &[&id, &value.to_string()],
            )?;
        }
        let mut migrating = rtsim::rule::orun::Colony::new(0);
        migrating.advance(9, super::super::ecology::supply(
            common_net::msg::orun::pump::Plate { full: true, braced: false },
        )?);
        assert!(migrating.flight.is_some());
        let colony = serde_json::to_value(migrating)?;
        assert!(colony.get("last_arrival").is_none());
        let mut old_colony = colony.clone();
        old_colony["last_arrival"] = json!(1);
        tx.execute(
            "INSERT INTO orun_rooms(campaign,habitat) VALUES ('upgraded',$1)",
            &[&old_colony.to_string()],
        )?;
        old_colony["routes"] = json!([{"cue":0,"strength":3},null]);
        tx.execute(
            "INSERT INTO orun_rooms(campaign,habitat) VALUES ('away',$1)",
            &[&old_colony.to_string()],
        )?;
        let migration = include_str!("../retire_cues.sql");
        tx.batch_execute(migration)?;
        let load = |tx: &mut postgres::Transaction<'_>, id: &str| -> Result<Value> {
            let row = tx.query_one("SELECT spring_sill FROM orun_rooms WHERE campaign=$1", &[
                &id,
            ])?;
            let value: Value = serde_json::from_str(row.get(0))?;
            // No runtime decoder has to know the retired keys.
            assert_eq!(
                serde_json::to_value(serde_json::from_value::<Seam>(value.clone())?)?,
                value
            );
            Ok(value)
        };
        assert_eq!(load(&mut tx, "first")?, current);
        assert_eq!(load(&mut tx, "second")?, current);
        assert_eq!(load(&mut tx, "manual")?, manual);
        assert_eq!(load(&mut tx, "current")?, manual);
        let mut live = current;
        live["bank"]["siphon"] = json!("Running");
        live["step"]["last"] = json!({"crest":38,"direction":"East","crossed":false});
        assert_eq!(load(&mut tx, "live")?, live);
        for id in ["away", "upgraded"] {
            let row = tx.query_one("SELECT habitat FROM orun_rooms WHERE campaign=$1", &[&id])?;
            assert_eq!(serde_json::from_str::<Value>(row.get(0))?, colony);
        }
        for result in tx.simple_query(migration)? {
            if let postgres::SimpleQueryMessage::CommandComplete(changed) = result {
                assert_eq!(changed, 0);
            }
        }
        tx.rollback()?;
        Ok(())
    }

    #[test]
    fn old_sills_load_without_a_fitting_and_preserve_their_water() -> Result<()> {
        let mut seam = Seam::new(0, 0, true, true, 6);
        seam.advance(12);
        let mut old = serde_json::to_value(seam)?;
        old["trial"].as_object_mut().unwrap().remove("rack");
        assert_eq!(serde_json::from_value::<Seam>(old.clone())?, seam);
        old.as_object_mut().unwrap().remove("trial");
        old.as_object_mut().unwrap().remove("clutch");
        old.as_object_mut().unwrap().remove("step");
        // Upgrades retain all old readings without replaying old spills
        // into a wild nest which did not exist at the time.
        assert!(seam.clutch.fled);
        let upgraded = serde_json::from_value::<Seam>(old)?;
        assert_eq!(upgraded.clutch, Default::default());
        assert_eq!(upgraded.step, Default::default());
        seam.clutch = Default::default();
        assert_eq!(upgraded, seam);
        Ok(())
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE"]
    fn the_third_knock_survives_recovery_between_heartbeats() -> Result<()> {
        use common::orun::{sill::Task, warning::Cue};
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|s| s.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let profile = Profile::new(format!("post-{host}"));
        let (mut db, mut s) = Ledger::open(&dsn, &profile, host)?;
        s.epoch = db.heartbeat_at(true, 1, Instant::now())?.0;
        // Advance the elapsed time between commands without publishing a
        // heartbeat. The final tap also crosses a three-second wash boundary.
        for delay in [1430, 1000, 1000] {
            db.active_at = Some(Instant::now() - Duration::from_millis(delay));
            let command = Command {
                id: Uuid::new_v4(),
                expected: s.revision,
                intent: Intent::TendSill {
                    epoch: s.epoch,
                    event: db.pump.joint.events,
                    task: Task::Knock,
                },
            };
            let (next, ack) = db.execute(host, s.epoch, command, None)?;
            assert_eq!(ack.outcome, Outcome::SillTended);
            s = next;
        }
        let p = db.pump;
        assert_eq!(p.joint.trial.cue(p.ms), Cue::Quiet);
        assert_eq!(p.joint.supplied, 3);
        let publisher = db.publisher;
        drop(db);
        let (db, _) = Ledger::recover(&dsn, &profile, host, publisher)?;
        assert_eq!(db.pump.ms, p.ms);
        assert_eq!(db.pump.joint, p.joint);
        assert_eq!(db.pump.joint.trial.cue(p.ms + 2000), Cue::Answer);
        Ok(())
    }

    #[test]
    fn compare_return_flows() -> Result<()> {
        let mut runs = Vec::new();
        for close in [0, 2, 4, 6, 9, 25] {
            let mut sill = Seam::new(0, 0, false, true, 2);
            let mut replay = Vec::new();
            sill.edit(1, true, true, 2);
            if close > 0 {
                sill.edit(2, true, false, 2);
            }
            for cycle in 0..=24 {
                sill.advance(cycle);
                if cycle == close && close > 0 {
                    sill.edit(3, true, true, 2);
                }
                replay.push(view(sill));
            }
            assert_eq!(sill.flex, close == 25);
            assert_eq!(sill.recovered, (2..25).contains(&close));
            assert_eq!(sill.mineral, if close == 25 { 6 } else { 0 });
            runs.push(serde_json::json!({"close":close,"samples":replay}));
        }
        if let Some(root) = std::env::var_os("ORUN_WASH_DIR") {
            let dir = std::path::Path::new(&root);
            std::fs::create_dir_all(dir)?;
            std::fs::write(dir.join("wash.json"), serde_json::to_vec(&runs)?)?;
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE"]
    fn twelve_hours_away_only_credit_eight_hours_of_wash_once() -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|s| s.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let profile = Profile::new(format!("suspended-{host}"));
        let open = || Ledger::open(&dsn, &profile, host);
        let (mut db, mut s) = open()?;
        let start = Instant::now();
        s.epoch = db.heartbeat_at(true, 1, start)?.0;
        let commit = |db: &mut Ledger, s: Snapshot, intent| -> Result<Snapshot> {
            Ok(db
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
                .0)
        };
        s = commit(
            &mut db,
            s,
            Intent::Gallery(gallery::Edit {
                index: SILL,
                dig: true,
            }),
        )?;
        s = commit(&mut db, s, Intent::SetSluice { diverted: true })?;
        db.heartbeat_at(true, 2, start + Duration::from_secs(6))?;
        let injured = db.pump.joint;
        assert!(injured.flex);
        let suspend = |mut db: Ledger| -> Result<()> {
            db.close(42)?;
            // Move the entire checkpoint, including the consumed interval.
            // Backdating only the room cannot grant more production.
            let mut tx = db.db.transaction()?;
            super::super::dew::away::age(&mut tx, &profile.campaign, 12 * 3600)?;
            tx.commit()?;
            Ok(())
        };
        suspend(db)?;
        let (mut db, mut dry) = open()?;
        assert_eq!(dry.revision, s.revision);
        dry.epoch = db.heartbeat(true, 3)?.0;
        assert_eq!(db.pump.joint, injured);
        let wet = commit(&mut db, dry, Intent::SetSluice { diverted: false })?;
        suspend(db)?;
        let (mut db, restored) = open()?;
        let phase = db.pump.ms;
        db.heartbeat(true, 4)?;
        let recovered = db.pump.joint;
        assert_eq!(restored.revision, wet.revision);
        assert_eq!(
            (
                recovered.away_cycles,
                recovered.events,
                recovered.last_warning
            ),
            (9600, injured.events + 2, injured.irritation)
        );
        assert_eq!(db.pump.ms, phase);
        assert_eq!(recovered.supplied - injured.supplied, 9600 * 3);
        assert_eq!(
            recovered.supplied,
            recovered.rinsed_units + recovered.vented
        );
        assert!(recovered.recovered && !recovered.flex);
        assert_eq!((recovered.irritation, recovered.mineral), (0, 0));
        db.heartbeat(true, 5)?;
        assert_eq!(db.pump.joint, recovered);
        let row = db.db.query_one(
            "SELECT spring_away IS NULL FROM orun_rooms WHERE campaign=$1",
            &[&profile.campaign],
        )?;
        assert!(row.get::<_, bool>(0));
        db.close(6)?;
        Ok(())
    }

    #[test]
    fn the_sill_looks_at_the_actual_wash_voxel() {
        let key = gallery::key();
        let p = gallery::cell(SILL).unwrap() + Vec3::unit_y() - Vec3::unit_z();
        let local = p - key.cpos_to_wpos().with_z(0);
        for diverted in [false, true] {
            let overlay = world::orun::Overlay {
                diverted,
                ..Default::default()
            };
            let c = world::orun::generate(key, overlay).unwrap();
            let wet = c.get(local).unwrap().kind().is_liquid();
            assert_eq!(wet, !diverted);
            assert!(
                water::updates(key, diverted).any(|(v, b)| v == p && b.kind().is_liquid() == wet)
            );
        }
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE"]
    fn one_strike_replays_once_then_the_same_joint_recovers() -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|s| s.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let profile = Profile::new(format!("sill-{host}"));
        let (mut db, mut s) = Ledger::open(&dsn, &profile, host)?;
        let start = Instant::now();
        s.epoch = db.heartbeat_at(true, 1, start)?.0;
        let cmd = |s: Snapshot, intent| Command {
            id: Uuid::new_v4(),
            expected: s.revision,
            intent,
        };
        let dig = |index| Intent::Gallery(gallery::Edit { index, dig: true });
        let other = cmd(s, dig(19));
        s = db.execute(host, s.epoch, other, None)?.0;
        assert_eq!(db.pump.joint.events, 0);
        let strike = cmd(s, dig(SILL));
        s = db.execute(host, s.epoch, strike, None)?.0;
        assert_eq!((db.pump.joint.events, db.pump.joint.irritation), (1, 5));
        assert!(db.execute(host, s.epoch, strike, None)?.1.replay);
        assert_eq!(db.pump.joint.events, 1);
        s = db
            .execute(
                host,
                s.epoch,
                cmd(s, Intent::SetSluice { diverted: true }),
                None,
            )?
            .0;
        db.heartbeat_at(true, 2, start + Duration::from_secs(18))?;
        let dry = db.pump.joint;
        assert_eq!(
            (dry.mineral, dry.irritation, dry.flex, dry.rinsed),
            (6, 9, true, false)
        );
        let revision = s.revision;
        let publisher = db.publisher;
        drop(db);
        let (mut db, mut s) = Ledger::recover(&dsn, &profile, host, publisher)?;
        s.epoch = db
            .heartbeat_at(true, 3, start + Duration::from_secs(900))?
            .0;
        assert_eq!(db.pump.joint, dry);
        assert_eq!(s.revision, revision);
        assert!(db.execute(host, s.epoch, strike, None)?.1.replay);
        s = db
            .execute(
                host,
                s.epoch,
                cmd(s, Intent::SetSluice { diverted: false }),
                None,
            )?
            .0;
        for (t, expected) in [
            (906, (2, 9, true)),
            (909, (0, 8, true)),
            (930, (0, 1, true)),
            (933, (0, 0, false)),
        ] {
            db.heartbeat_at(true, t, start + Duration::from_secs(t as u64))?;
            let j = db.pump.joint;
            assert_eq!((j.mineral, j.irritation, j.flex), expected);
        }
        let recovered = db.pump.joint;
        assert!(recovered.recovered);
        assert_eq!(recovered.events, 5);
        let patch = cmd(
            s,
            Intent::Gallery(gallery::Edit {
                index: SILL,
                dig: false,
            }),
        );
        let (_, ack) = db.execute(host, s.epoch, patch, None)?;
        assert_eq!(ack.outcome, Outcome::Backfilled);
        assert!(!db.pump.joint.exposed);
        assert!(db.pump.joint.recovered);
        db.close(934)?;
        drop(db);
        let (db, _) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!(db.pump.joint.events, 6);
        assert!(db.pump.joint.recovered);
        println!(
            "Spring Cut one strike, 18s dry, interrupted, recovered after 33s rinse, event={}",
            db.pump.joint.events
        );
        Ok(())
    }
}
