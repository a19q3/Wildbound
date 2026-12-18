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

// Old saves can contain a scheduled hold without contact or a pending
// automatic prime. Keep committed water, fittings and real contact intact.
fn decode_sill(data: &str) -> Result<Seam> {
    let mut saved: serde_json::Value = serde_json::from_str(data)?;
    let mut pending = false;
    if let Some(root) = saved.as_object_mut() {
        let legacy = root.remove("knows_intake");
        let relations = root.remove("memory");
        pending = legacy.is_some_and(|flag| flag == true)
            || relations.is_some_and(|v| v["intake"]["cue"] == "Flowing");
        if let Some(step) = root.get_mut("step").and_then(|v| v.as_object_mut()) {
            step.remove("habit");
            step.remove("walked_day");
            if step.get("last").is_some_and(|w| w["early"] == true) {
                step.remove("last");
            }
        }
    }
    let mut sill: Seam = serde_json::from_value(saved)?;
    // A legacy pending prime at a previously used intake had no source tag.
    // Require a fresh call in this ambiguous case. Running siphons stay live.
    if pending && sill.bank.siphon == sill::Siphon::Filling {
        sill.bank.siphon = sill::Siphon::Empty;
    }
    Ok(sill)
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
    let sill = decode_sill(data)?;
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
    fn retired_fields_cannot_schedule_spills_or_prime_an_intake() -> Result<()> {
        use serde_json::json;
        let mut seam = Seam::new(0, 0, true, true, 6);
        seam.advance(12);
        let mut old = serde_json::to_value(seam)?;
        old["step"]["habit"] = json!({"mornings":3});
        old["step"]["walked_day"] = json!(9);
        old["step"]["last"] = json!({"crest":38,"direction":"East","early":true,"crossed":false});
        old["bank"]["siphon"] = json!("Filling");
        old["knows_intake"] = json!(true);
        assert_eq!(decode_sill(&old.to_string())?, seam);
        old["knows_intake"] = json!(false);
        old["memory"] = json!({"intake":{"cue":"Flowing"}});
        assert_eq!(decode_sill(&old.to_string())?, seam);
        old["step"]["last"]["early"] = json!(false);
        old["bank"]["siphon"] = json!("Running");
        let restored = decode_sill(&old.to_string())?;
        assert_eq!(restored.bank.siphon, sill::Siphon::Running);
        assert_eq!(restored.step.last.unwrap().crest, 38);
        let clean = serde_json::to_value(restored)?;
        assert!(clean.get("memory").is_none() && clean.get("knows_intake").is_none());
        assert!(clean["step"].get("habit").is_none());
        assert!(clean["step"]["last"].get("early").is_none());
        old["unexpected"] = json!(true);
        assert!(decode_sill(&old.to_string()).is_err());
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
