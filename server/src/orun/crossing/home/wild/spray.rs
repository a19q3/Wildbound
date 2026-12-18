//! Two post-admission peers share the apron. Sample real ECS positions
//! through publish and reload the ledger on both sides of a water edit.
use super::*;
use common_net::msg::orun::spray::{self, END, FIRE, Impact, Lane};

fn place(t: &mut Trial, host: bool, feet: Vec3<f32>) {
    let entity = if host { t.a.entity } else { t.b.entity };
    t.state
        .ecs()
        .write_storage::<Pos>()
        .get_mut(entity)
        .unwrap()
        .0 = feet;
}

fn tick(t: &mut Trial, frames: u16) {
    for _ in 0..frames {
        t.room.advance_dew(Duration::from_millis(200), false);
        flush(t);
        t.sync();
    }
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn dodge_the_runner_and_turn_the_wheel() -> Result<()> {
    let (mut h, _wire, mut t) = pump_trial(Home::new()?)?;
    assert!(!t.snapshot().felled && !t.snapshot().planked);
    assert!(live(&t).owner.is_none());
    let id = h.profile.campaign.clone();
    t.load(world::orun_plate::key());
    let c = &mut t.room.0.as_mut().unwrap().pump.colony;
    c.live = c.banks[0];
    let mut frames = Vec::new();
    let observe = |t: &Trial| (t.room.0.as_ref().unwrap().pump, live(t), t.snapshot().jug);
    #[track_caller]
    fn run(t: &Trial) -> spray::Run {
        let room = t.room.0.as_ref().unwrap();
        live(t).family.unwrap().shoal.wheel.run.unwrap_or_else(|| {
            panic!(
                "runner missing {:?} {:?} {:?}",
                room.carrier_replies,
                room.pump.colony,
                live(t).family.unwrap().shoal
            )
        })
    }
    let centre = spray::mark();
    let side = centre + Vec3::unit_y() * 1.5;
    let lure = |t: &Trial| order(&id, t.snapshot(), live(t), Gesture::Lure);
    let far = lure(&t);
    send(&mut t, h.guest, false, side, far);
    flush(&mut t);
    assert_eq!(
        t.room.0.as_ref().unwrap().carrier_replies[0].2.result,
        Decision::Declined
    );
    t.sync();
    let c = &mut t.room.0.as_mut().unwrap().pump.colony;
    c.live = c.banks[0];
    let first = lure(&t);
    let rival = lure(&t);
    send(&mut t, h.guest, false, centre, first);
    send(&mut t, h.admin, true, centre, rival);
    flush(&mut t);
    assert_eq!(run(&t).caller, h.guest);
    assert_eq!(
        t.room.0.as_ref().unwrap().carrier_replies[1].2.result,
        Decision::Declined
    );
    // Guest dodges, but the other keeper's boots are in the stream.
    place(&mut t, false, side);
    t.sync();
    tick(&mut t, 20);
    assert_eq!(run(&t).age, 120);
    frames.push(observe(&t));
    tick(&mut t, 4);
    assert_eq!(run(&t).impact, Some(Impact::Boots));
    frames.push(observe(&t));
    tick(&mut t, (END + STARTLE - 144) / 6);
    assert_eq!(live(&t).family.unwrap().shoal.signals[5], Signal::Quiet);
    assert!(!live(&t).family.unwrap().shoal.wheel.learned);
    t.sync();
    let c = &mut t.room.0.as_mut().unwrap().pump.colony;
    c.live = c.banks[0];
    let second = lure(&t);
    send(&mut t, h.guest, false, centre, second);
    flush(&mut t);
    assert_eq!(
        t.room.0.as_ref().unwrap().carrier_replies[0].2.result,
        Decision::Dispatched
    );
    place(&mut t, true, centre + Vec3::unit_x() * 3.);
    place(&mut t, false, side);
    t.sync();
    tick(&mut t, 24);
    assert_eq!(run(&t).impact, Some(Impact::Reverse));
    frames.push(observe(&t));
    tick(&mut t, 10);
    frames.push(observe(&t));
    tick(&mut t, (END - 204) / 6);
    assert!(live(&t).family.unwrap().shoal.signals[5].open(false));
    let c = &mut t.room.0.as_mut().unwrap().pump.colony;
    c.live = c.banks[0];
    let bond = order(&id, t.snapshot(), live(&t), Gesture::Bond);
    send(&mut t, h.guest, false, pump::bank(5, false), bond);
    flush(&mut t);
    assert_eq!(
        live(&t).family.unwrap().shoal.roost[0].unwrap().keeper,
        h.guest
    );
    t.sync();
    t.stop();
    let (mut db, mut s, mut d) = pollen::open(&mut h)?;
    assert!(d.family.unwrap().shoal.wheel.learned);
    assert!(db.handle_carrier(s, h.guest, second, false)?.0.replay);
    for _ in 0..100 {
        (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    }
    let aim = order(&id, s, d, Gesture::Screen);
    assert!(db.handle_carrier(s, h.admin, aim, true)?.1.is_none());
    (s, _) = db.handle_carrier(s, h.guest, aim, true)?.1.unwrap();
    for _ in 1..FIRE {
        (s, _) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    }
    db.close(11)?;
    drop(db);
    let (mut db, mut s, d) = pollen::open(&mut h)?;
    assert!(d.family.unwrap().shoal.roost[0].unwrap().full);
    assert_eq!(d.family.unwrap().shoal.wheel.run.unwrap().age, FIRE - 1);
    assert_eq!(s.jug.watered, 0);
    db.set_lane(Lane::sample(h.guest, std::iter::once((h.guest, side))));
    let mut d = d;
    for _ in 0..10 {
        (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    }
    assert_eq!(d.family.unwrap().shoal.wheel.last, Some(Impact::Bed));
    assert_eq!(s.jug.watered, 1);
    frames.push((db.pump, d, s.jug));
    db.close(12)?;
    drop(db);
    let (mut db, mut s, mut d) = pollen::open(&mut h)?;
    assert!(db.handle_carrier(s, h.guest, aim, true)?.0.replay);
    for _ in 0..END {
        (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    }
    let r = d.family.unwrap().shoal.roost[0].unwrap();
    assert_eq!((s.jug.watered, r.full, r.drops), (1, false, 1));
    frames.push((db.pump, d, s.jug));
    if let Some(dir) = std::env::var_os("ORUN_WILD_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("boot.ron"),
            ron::to_string(&frames)?,
        )?;
    }
    Ok(())
}
