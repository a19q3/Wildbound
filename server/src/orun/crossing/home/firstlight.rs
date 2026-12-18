use super::*;
use common_net::msg::orun::{
    dew::{Decision, Dew, Talk},
    firstlight::{BANK, BED, Fatigue, HOME, LIFT, Order, Relay, TIP},
    nursery::{Care, Young},
    terrace::{STRIDE, Tend},
};

fn child(d: Dew) -> Young { d.family.unwrap().child.unwrap() }
fn beads(d: Dew) -> u8 { d.family.unwrap().plot.terrace.beads }
fn order(s: Snapshot, d: Dew) -> Care {
    Care::FirstLight(Order {
        beads: beads(d),
        watered: s.jug.watered,
    })
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn short_walk_has_a_supported_approach_on_the_live_nursery_apron() -> Result<()> {
    let (_home, _wire, mut t) = garden_trial()?;
    let key = world::orun_nursery::bench_key();
    t.load(key);
    for leg in 1..HOME {
        let r = Relay {
            leg,
            ..Default::default()
        };
        let (feet, yaw, _) = r.pose();
        if (BED..=TIP).contains(&leg) {
            let nose = feet + Vec3::new(-yaw.sin(), yaw.cos(), 0.) * 0.74;
            assert!(t.state.get_block(nose.floor().as_::<i32>()).is_some_and(|b| !b.is_solid()));
        }
        let p = feet.floor().as_::<i32>();
        assert_eq!(p.xy().wpos_to_cpos(), key);
        assert!(
            t.state
                .get_block(p - Vec3::unit_z())
                .is_some_and(|b| b.is_solid()),
            "no floor at {p:?}"
        );
        for h in 0..2 {
            assert!(
                t.state
                    .get_block(p + Vec3::unit_z() * h)
                    .is_some_and(|b| !b.is_solid() && !b.kind().is_liquid()),
                "blocked at {p:?}, tick {leg}"
            );
        }
    }
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires ORUN_TEST_DATABASE and a 90 second incubation"]
fn one_morning_bead_and_one_taught_night_haul_compete_for_the_next_day() -> Result<()> {
    let mut h = Home::new()?;
    let g = h.guest;
    let (mut db, _, job) = stable::clutch(&mut h, g)?;
    db.close(2)?;
    drop(db);
    std::thread::sleep(std::time::Duration::from_secs(91));
    let (mut db, mut s, mut d) = pollen::open(&mut h)?;
    let birth = child(d).birth;
    let id = birth.id;
    assert_eq!(birth.egg.job, job);
    assert!(birth.nocturnal() && !child(d).taught);
    let issue = |db: &mut Ledger, s, d, c| stable::issue(db, s, d, g, id, Some(c));
    for _ in 0..STRIDE {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    }
    assert_eq!((beads(d), s.jug.watered), (1, 0));
    let mut frames = vec![(s, d)];
    let start = Talk {
        id: Uuid::new_v4(),
        epoch: s.epoch,
        sequence: d.sequence,
        individual: id,
        install: None,
        care: Some(order(s, d)),
    };
    assert!(db.handle_carrier(s, h.admin, start, true)?.1.is_none());
    assert!(
        issue(
            &mut db,
            s,
            d,
            Care::FirstLight(Order {
                beads: 2,
                watered: 0
            })
        )
        .is_err()
    );
    let (ok, change) = db.handle_carrier(s, g, start, true)?;
    assert_eq!(ok.result, Decision::Dispatched);
    (s, d) = change.unwrap();
    assert!(issue(&mut db, s, d, Care::Teach).is_err());
    assert!(db.handle_carrier(s, g, start, false)?.0.replay);
    let loaded = LIFT + 27;
    for leg in 2..=loaded {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
        assert_eq!(child(d).relay.leg, leg);
        if leg == BANK + 14 || leg == loaded {
            frames.push((s, d));
        }
    }
    db.close(2)?;
    drop(db);
    let (mut db, mut s, mut d) = pollen::open(&mut h)?;
    assert_eq!(child(d).relay.leg, loaded);
    assert_eq!(child(d).birth, birth);
    for leg in loaded + 1..=HOME {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
        assert_eq!(s.jug.watered, i16::from(leg > TIP));
        if leg == BED + 14 || leg == HOME {
            frames.push((s, d));
        }
    }
    let y = child(d);
    assert!(!y.taught && !y.assigned && !y.relay.active());
    assert_eq!(
        (beads(d), y.relay.rows, y.deliveries, d.family.unwrap().pods),
        (0, 1, 0, 1)
    );
    assert!(issue(&mut db, s, d, order(s, d)).is_err());
    (s, d) = issue(&mut db, s, d, Care::Teach)?;
    for _ in 0..2400 {
        (s, d) = db.dew_tick(s, 0.1, true, None)?.unwrap();
        let y = child(d);
        if y.pouch == 2 && frames.len() == 5 {
            frames.push((s, d));
        }
        if y.deliveries == 1 {
            break;
        }
    }
    assert_eq!(
        (s.jug.watered, child(d).deliveries, d.family.unwrap().pods),
        (2, 1, 0)
    );
    (s, _) = issue(&mut db, s, d, Care::Rest)?;
    (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    assert_eq!(child(d).relay.fatigue, Fatigue::NightHaul);
    frames.push((s, d));
    // A dry morning with an available bead still requires a rested carrier.
    (s, d) = db.dew_tick(s, 500., false, None)?.unwrap();
    assert_eq!(s.jug.watered, 0);
    assert!(beads(d) > 0);
    assert!(issue(&mut db, s, d, order(s, d)).is_err());
    (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    for _ in 0..STRIDE {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    }
    assert_eq!(beads(d), 2);
    (s, d) = issue(&mut db, s, d, order(s, d))?;
    assert!(
        stable::issue(
            &mut db,
            s,
            d,
            g,
            d.individual,
            Some(Care::Terrace(Tend::Decant))
        )
        .is_err()
    );
    let water = |db: &mut Ledger, mut s: Snapshot| -> Result<Snapshot> {
        for intent in [Intent::DrawWater, Intent::WaterHerbs] {
            s = db
                .execute(
                    h.admin,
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
        Ok(s)
    };
    // The second drying row is still being collected when the jug gets
    // there first. Neither that bead nor the reserved bead may be lost.
    assert_eq!(d.family.unwrap().plot.terrace.mist, 1);
    let available = beads(d) + d.family.unwrap().plot.terrace.mist;
    s = water(&mut db, s)?;
    for _ in 1..HOME {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    }
    assert_eq!(
        (beads(d), s.jug.watered, child(d).relay.rows),
        (available, 2, 1)
    );
    assert_eq!(child(d).birth, birth);
    let count: i64 =
        h.db.query_one(
            "SELECT count(*) FROM orun_companion_work WHERE individual=$1::text::uuid",
            &[&id.to_string()],
        )?
        .get(0);
    assert_eq!(count, 4);
    // Interrupt before tipping at dusk and again with a transfer.
    (s, _) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    (s, _) = issue(&mut db, s, d, order(s, d))?;
    (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    assert!(!child(d).relay.active());
    assert_eq!(beads(d), available);
    (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    (s, _) = issue(&mut db, s, d, order(s, d))?;
    for _ in 1..=LIFT {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    }
    assert!(child(d).relay.carried());
    let mut dest = stable::target(g)?;
    stable::request(&mut h, id, &dest)?;
    let (_, left) = db.move_pulse()?.unwrap();
    assert!(left.family.unwrap().child.is_none());
    assert_eq!(beads(left), beads(d));
    db.close(3)?;
    let (mut to, _, _) = pollen::open(&mut dest)?;
    let (_, d) = to.move_pulse()?.unwrap();
    assert_eq!(
        (child(d).birth, child(d).relay.rows, child(d).relay.fatigue),
        (birth, 1, Fatigue::MorningRun)
    );
    assert!(child(d).taught && !child(d).relay.active());
    to.close(4)?;
    if let Some(dir) = std::env::var_os("ORUN_LIGHT_DIR") {
        assert_eq!(frames.len(), 7);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("relay.ron"),
            ron::to_string(&frames)?,
        )?;
    }
    Ok(())
}
