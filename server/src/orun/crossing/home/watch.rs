//! Use the shared room ledger for the alarm, the intervention and its receipt.
use super::*;
use common::orun::watch::Cause;
use common_net::msg::orun::{
    dew::{Decision, Talk},
    nursery::Care,
    pump::{Control, Operate},
};

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn a_daytime_draw_survives_the_publisher_and_spends_one_unit() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, mut s, mut d) = stable::founder(&mut h)?;
    let day = d.individual;
    let kit = Talk {
        id: Uuid::new_v4(),
        individual: day,
        sequence: d.sequence,
        epoch: s.epoch,
        install: Some(true),
        care: None,
    };
    (s, d) = db.handle_carrier(s, h.admin, kit, true)?.1.unwrap();
    (s, d) = stable::issue(&mut db, s, d, h.guest, day, None)?;
    assert!(d.working);
    for _ in 0..1500 {
        if let Some(next) = db.run_carrier(s, std::time::Duration::from_millis(200), false, None)? {
            (s, d) = next;
        }
        if d.cistern >= Some(2) {
            break;
        }
    }
    let stock = d.cistern.unwrap();
    assert!(stock >= 2);
    (s, _) = stable::issue(&mut db, s, d, h.guest, day, Some(Care::Harvest))?;
    assert_eq!(s.jug.watered, 1);
    db.heartbeat(true, 2)?;
    let alarm = db.pump.watch.current.unwrap();
    assert_eq!((alarm.cause, alarm.initial), (Cause::Bed, 1));
    db.close(3)?;
    drop(db);

    let (mut db, s, d) = pollen::open(&mut h)?;
    assert_eq!(db.pump.watch.current, Some(alarm));
    let call = Talk {
        id: Uuid::new_v4(),
        sequence: d.sequence,
        epoch: s.epoch,
        install: None,
        care: Some(Care::release(d.cistern, d.sleeping, &s).unwrap()),
        ..kit
    };
    assert!(db.handle_carrier(s, h.guest, call, true)?.1.is_none());
    assert!(db.handle_carrier(s, h.admin, call, false)?.1.is_none());
    let stale = Talk {
        care: Some(Care::Release {
            stored: stock - 1,
            watered: 1,
        }),
        ..call
    };
    assert!(db.handle_carrier(s, h.admin, stale, true)?.1.is_none());
    let (receipt, next) = db.handle_carrier(s, h.admin, call, true)?;
    let (wet, d) = next.unwrap();
    assert_eq!(receipt.result, Decision::Watered);
    assert_eq!(
        (wet.revision, wet.jug.watered, d.cistern),
        (s.revision + 1, 2, Some(stock - 1))
    );
    db.heartbeat(true, 4)?;
    let clear = db.pump.watch.last.unwrap();
    assert_eq!(
        (clear.notice.number, clear.revision),
        (alarm.number, wet.revision)
    );
    assert!(db.pump.watch.current.is_none());
    db.close(5)?;
    drop(db);

    let (mut db, s, d) = pollen::open(&mut h)?;
    assert_eq!(db.pump.watch.last, Some(clear));
    let (again, change) = db.handle_carrier(s, h.admin, call, false)?;
    assert!(again.replay && change.is_none());
    assert_eq!(again.result, receipt.result);
    assert_eq!((s.jug.watered, d.cistern), (2, Some(stock - 1)));
    let count: i64 =
        h.db.query_one(
            "SELECT count(*) FROM orun_edits WHERE campaign=$1 AND resource='orun.001.tap'",
            &[&h.profile.campaign],
        )?
        .get(0);
    assert_eq!(count, 1);
    db.close(6)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn the_plate_exposes_a_bank_before_migration_and_bracing_recovers_it() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, mut s, _) = pollen::open(&mut h)?;
    assert_eq!(db.pump.watch, Default::default());
    let now = Instant::now();
    for (i, control) in [Control::Transfer, Control::Brace].into_iter().enumerate() {
        let op = Operate {
            epoch: s.epoch,
            expected: s.revision,
            control,
        };
        s = db.operate(h.admin, op, now)?.unwrap().0;
        db.heartbeat(true, i as i64 + 2)?;
        let watch = db.pump.watch;
        if i == 0 {
            let alert = watch.current.unwrap();
            assert_eq!((alert.cause, alert.remaining), (Cause::Bank, 6));
        } else {
            assert!(watch.current.is_none());
            assert_eq!(watch.last.unwrap().notice.cause, Cause::Bank);
        }
    }
    db.close(4)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn a_recalled_flight_leaves_the_bell_observation_open() -> Result<()> {
    use common_net::msg::orun::{
        pollen::{Bloom::*, FLIGHT, Task::*},
        terrace::Tend,
    };
    let mut h = Home::new()?;
    let (mut db, mut s, mut d) = stable::founder(&mut h)?;
    let day = d.individual;
    for care in [Care::Terrace(Tend::Spread(true)), Care::Flower(Lead(Sun))] {
        (s, d) = stable::issue(&mut db, s, d, h.guest, day, Some(care))?;
    }
    for _ in 0..FLIGHT {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    }
    db.heartbeat(true, 2)?;
    let hood = db.pump.watch.current.unwrap();
    assert_eq!(hood.cause, Cause::Hood);
    for action in [Lead(Wild), Recall(Wild), Lead(Wild)] {
        (s, d) = stable::issue(&mut db, s, d, h.guest, day, Some(Care::Flower(action)))?;
        db.heartbeat(true, 3)?;
        assert_eq!(db.pump.watch.current, Some(hood));
    }
    for _ in 0..FLIGHT {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    }
    assert_eq!(d.family.unwrap().plot.last, Some(Wild));
    assert!(d.family.unwrap().plot.terrace.shade);
    db.heartbeat(true, 4)?;
    assert!(db.pump.watch.current.is_none());
    assert_eq!(db.pump.watch.last.unwrap().notice.number, hood.number);
    db.close(5)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn a_full_rinse_exposes_the_ridge_that_is_still_in_the_doorway() -> Result<()> {
    use common::orun::{
        gallery,
        sill::{SILL, Task},
    };
    let mut h = Home::new()?;
    let (mut db, mut s, _) = pollen::open(&mut h)?;
    let edit = |db: &mut Ledger, s: Snapshot, intent| -> Result<Snapshot> {
        let cmd = Command {
            id: Uuid::new_v4(),
            expected: s.revision,
            intent,
        };
        let next = db.execute(h.admin, s.epoch, cmd, None)?.0;
        assert_eq!(next.revision, s.revision + 1);
        Ok(next)
    };
    let start = Instant::now();
    s = edit(
        &mut db,
        s,
        Intent::Gallery(gallery::Edit {
            index: SILL,
            dig: true,
        }),
    )?;
    s = edit(&mut db, s, Intent::SetSluice { diverted: true })?;
    db.heartbeat_at(true, 2, start + Duration::from_secs(12))?;
    let wash = db.pump.watch.current.unwrap();
    assert_eq!((wash.cause, wash.initial), (Cause::Wash, 3));
    let rake = Intent::TendSill {
        epoch: s.epoch,
        event: db.pump.joint.events,
        task: Task::Rake,
    };
    s = edit(&mut db, s, rake)?;
    db.heartbeat_at(true, 3, start + Duration::from_secs(13))?;
    assert_eq!(db.pump.watch.current, Some(wash));
    s = edit(&mut db, s, Intent::SetSluice { diverted: false })?;
    db.heartbeat_at(true, 4, start + Duration::from_secs(60))?;
    assert_eq!(db.pump.watch.last.unwrap().notice.number, wash.number);
    let ridge = db.pump.watch.current.unwrap();
    assert_eq!((ridge.cause, ridge.number), (Cause::Ridge, wash.number + 1));
    let scatter = Intent::TendSill {
        epoch: s.epoch,
        event: db.pump.joint.events,
        task: Task::Scatter,
    };
    edit(&mut db, s, scatter)?;
    db.heartbeat_at(true, 5, start + Duration::from_secs(61))?;
    assert!(db.pump.watch.current.is_none());
    assert_eq!(db.pump.watch.last.unwrap().notice.number, ridge.number);
    db.close(6)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn the_gardener_can_bank_dew_for_the_night_without_wetting_the_beds_twice() -> Result<()> {
    use common_net::msg::orun::terrace::{PER_ROW, STRIDE, Tend};
    let mut h = Home::new()?;
    let (mut db, mut s, mut d) = stable::founder(&mut h)?;
    let kit = Talk {
        id: Uuid::new_v4(),
        individual: d.individual,
        sequence: d.sequence,
        epoch: s.epoch,
        install: Some(true),
        care: None,
    };
    (s, _) = db.handle_carrier(s, h.admin, kit, true)?.1.unwrap();
    // Dusk dries both rows. Beadwalker collects a drop per finished stride.
    (s, _) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    for _ in 0..STRIDE * PER_ROW {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    }
    assert_eq!(
        (d.family.unwrap().plot.terrace.beads, d.cistern),
        (2, Some(0))
    );
    let store = Talk {
        id: Uuid::new_v4(),
        sequence: d.sequence,
        install: None,
        care: Some(Care::Terrace(Tend::Store(0))),
        ..kit
    };
    assert!(db.handle_carrier(s, h.admin, store, true)?.1.is_none());
    assert!(db.handle_carrier(s, h.guest, store, false)?.1.is_none());
    (s, d) = db.handle_carrier(s, h.guest, store, true)?.1.unwrap();
    assert_eq!(
        (
            d.family.unwrap().plot.terrace.beads,
            d.cistern,
            s.jug.watered
        ),
        (0, Some(1), 0)
    );
    assert!(
        stable::issue(
            &mut db,
            s,
            d,
            h.guest,
            d.individual,
            Some(Care::Terrace(Tend::Decant))
        )
        .is_err()
    );
    db.heartbeat(true, 2)?;
    assert_eq!(db.pump.watch.current.unwrap().remaining, 2);
    db.close(3)?;
    drop(db);

    let (mut db, s, d) = pollen::open(&mut h)?;
    assert_eq!(d.cistern, Some(1));
    let (receipt, change) = db.handle_carrier(s, h.guest, store, false)?;
    assert!(receipt.replay && change.is_none());
    let (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    assert_eq!((d.cistern, s.jug.watered), (Some(0), 1));
    db.heartbeat(true, 4)?;
    let alert = db.pump.watch.current.unwrap();
    assert_eq!((alert.initial, alert.remaining), (2, 1));
    let (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    assert_eq!((d.cistern, s.jug.watered), (Some(0), 1));
    db.close(5)
}
