use super::*;
use common_net::msg::orun::{
    dew::{Decision, Talk},
    nursery::Care,
    temper::{self, Task},
};

fn request(db: &Ledger, s: Snapshot, asset: Uuid, task: Task) -> Talk {
    Talk {
        id: Uuid::new_v4(),
        epoch: s.epoch,
        sequence: db.voyage_carrier(s).unwrap().sequence,
        install: None,
        individual: asset,
        care: Some(Care::Temper(task)),
    }
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn the_next_double_tap_wins_a_smith_and_only_the_smith_can_leave() -> Result<()> {
    let mut h = Home::new()?;
    let (a, b, c) = (h.admin, h.guest, h.resident);
    let crew = [a, b, c];
    let asset = temper::identity(&h.profile.campaign);
    let (mut db, mut s, d) = stable::founder(&mut h)?;
    let now = Instant::now();
    for (player, action) in [
        (a, OpenMordane),
        (a, Pack(Kit::Pot)),
        (b, Pack(Kit::Sling(d.individual))),
        (c, Pack(Kit::Pot)),
    ] {
        assert!(op(&mut db, &mut s, &crew, player, now, action)?);
    }
    let at = beat(&mut db, 2, now + Duration::from_secs(61), 3)?;
    for action in [Depart, Chip, Finish(Vent)] {
        assert!(op(&mut db, &mut s, &crew, a, at, action)?);
    }
    let strike = db.chart.strike.unwrap();
    let bond = Task::Bond {
        voyage: strike.voyage,
        revision: strike.finish.unwrap().revision,
    };
    let call = request(&db, s, asset, bond);
    assert_eq!(
        db.handle_carrier(s, a, call, true)?.0.result,
        Decision::Declined
    );
    let at = beat(&mut db, 3, at, 1)?;
    assert_eq!(
        db.handle_carrier(s, a, call, true)?.0.result,
        Decision::Declined
    );
    let _at = beat(&mut db, 4, at, 3)?;
    for (player, try_call) in [
        (b, call),
        (a, Talk {
            individual: d.individual,
            ..call
        }),
        (a, Talk { care: None, ..call }),
    ] {
        assert_eq!(
            db.handle_carrier(s, player, try_call, true)?.0.result,
            Decision::Declined
        );
    }
    let (ack, changed) = db.handle_carrier(s, c, call, true)?;
    assert_eq!(ack.result, Decision::Captured);
    let (next, d) = changed.unwrap();
    s = next;
    let kiln = d.family.unwrap().kiln;
    assert_eq!(kiln.smith.unwrap().keeper, c);
    assert_eq!(kiln.smith.unwrap().aboard, Some(strike.voyage));
    assert_eq!(
        db.handle_carrier(s, a, call, true)?.0.result,
        Decision::Declined
    );
    let mut other = stable::target(c)?;
    stable::request(&mut h, asset, &other)?;
    assert!(db.move_pulse()?.is_none());
    db.close(5)?;
    drop(db);
    let (mut db, mut s) = resume(&mut h)?;
    assert!(db.handle_carrier(s, c, call, false)?.0.replay);
    let at = beat(&mut db, 2, Instant::now(), 3)?;
    assert!(op(&mut db, &mut s, &crew, a, at, Return)?);
    assert!(
        db.voyage_carrier(s)
            .unwrap()
            .family
            .unwrap()
            .kiln
            .smith
            .unwrap()
            .aboard
            .is_none()
    );
    expose(&mut db, &mut s, a, 0)?;
    let edit = |db: &mut Ledger, s: &mut Snapshot, intent| -> Result<()> {
        *s = db
            .execute(
                a,
                s.epoch,
                Command {
                    id: Uuid::new_v4(),
                    expected: s.revision,
                    intent,
                },
                None,
            )?
            .0;
        Ok(())
    };
    edit(&mut db, &mut s, Intent::SetSluice { diverted: true })?;
    db.heartbeat_at(true, 3, at + Duration::from_secs(12))?;
    let before = db.pump.joint.events;
    let rake = Intent::TendSill {
        epoch: s.epoch,
        event: before,
        task: orun::sill::Task::Rake,
    };
    edit(&mut db, &mut s, rake)?;
    let joint = db.pump.joint;
    assert!(joint.bank.ridge);
    let fire = request(&db, s, asset, Task::Fire {
        event: joint.events,
    });
    let stale = request(&db, s, asset, Task::Fire { event: before });
    for (who, t) in [(a, fire), (c, stale)] {
        assert_eq!(
            db.handle_carrier(s, who, t, true)?.0.result,
            Decision::Declined
        );
        assert!(db.pump.joint.bank.ridge);
    }
    let (ack, changed) = db.handle_carrier(s, c, fire, true)?;
    assert_eq!(ack.result, Decision::Tended);
    let (s, d) = changed.unwrap();
    assert!(!db.pump.joint.bank.ridge);
    let fired = d.family.unwrap().kiln;
    assert!(fired.spare);
    assert_eq!(fired.smith.unwrap().forged, 1);
    assert!(db.handle_carrier(s, c, fire, false)?.0.replay);
    assert_eq!(
        db.handle_carrier(
            s,
            c,
            Talk {
                id: fire.id,
                ..stale
            },
            true
        )?
        .0
        .result,
        Decision::Declined
    );
    db.close(4)?;
    drop(db);
    let (mut db, s) = resume(&mut h)?;
    assert!(!db.pump.joint.bank.ridge);
    assert_eq!(db.voyage_carrier(s).unwrap().family.unwrap().kiln, fired);
    stable::request(&mut h, asset, &other)?;
    let (_, gone) = db.move_pulse()?.unwrap();
    let left = gone.family.unwrap().kiln;
    assert!(left.taken && left.spare && left.smith.is_none());
    db.close(2)?;
    drop(db);
    let (mut visitor, _, _) = pollen::open(&mut other)?;
    let (_, arrived) = visitor.move_pulse()?.unwrap();
    let abroad = arrived.family.unwrap().kiln;
    assert_eq!(abroad.smith, fired.smith);
    assert!(!abroad.spare && !abroad.taken);
    let (mut db, s) = resume(&mut h)?;
    assert_eq!(db.voyage_carrier(s).unwrap().family.unwrap().kiln, left);

    // The seal is real pump stock. Repair after the smith has emigrated.
    use common::orun::crew::Order;
    use common_net::msg::orun::pump::Control;
    let d = db.voyage_carrier(s).unwrap();
    let (s, _) = stable::issue(&mut db, s, d, b, d.individual, None)?;
    let s = jobs::plate(&mut db, a, s, Control::Transfer)?;
    let s = jobs::plate(&mut db, a, s, Control::Brace)?;
    let s = jobs::command(&mut db, a, s, Intent::Crew {
        epoch: s.epoch,
        order: Order::Pitch(orun::world(vek::Vec2::new(121, 382)).with_z(orun::SEA + 24)),
    })?;
    let d = db.voyage_carrier(s).unwrap();
    let pods = d.family.unwrap().pods;
    assert!(pods > 0);
    let order = Care::Repair(s.yard.unwrap().worker);
    let (s, _) = stable::issue(&mut db, s, d, a, d.individual, Some(order))?;
    let (_, repaired) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    assert!(repaired.service.is_none());
    let family = repaired.family.unwrap();
    assert!(!family.kiln.spare && family.kiln.taken);
    assert_eq!(family.pods, pods);
    db.close(2)?;
    drop(db);
    h.db.execute(
        "DELETE FROM orun_edits WHERE campaign=$1 AND resource='orun.083.tempertoe'",
        &[&h.profile.campaign],
    )?;
    assert!(
        resume(&mut h)
            .err()
            .unwrap()
            .to_string()
            .contains("kiln disagrees")
    );
    Ok(())
}
