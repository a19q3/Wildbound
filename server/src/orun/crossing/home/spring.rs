//! Exercise all three leads at the existing spring, then return to the blind.
use super::*;
use common_net::msg::orun::{
    dew::{Decision, Dew, Talk},
    nursery::Care,
    spring::{
        self,
        Find::{self, *},
        SWIM,
    },
};

fn order(s: Snapshot, d: Dew, find: Find) -> Talk {
    Talk {
        id: Uuid::new_v4(),
        epoch: s.epoch,
        sequence: d.sequence,
        individual: d.individual,
        install: None,
        care: Some(Care::Survey(find)),
    }
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn only_the_loaded_approach_marks_the_spring_for_both_peers() -> Result<()> {
    let (h, _wire, mut t) = garden_trial()?;
    assert_eq!(spring::SOURCE, district::water::NIGHT_WATER);
    t.load(world::orun_nursery::garden_key());
    for place in [
        Listen(0),
        Listen(1),
        Listen(2),
        Listen(3),
        Wake,
        Polish,
        Align,
        Chart,
    ] {
        assert_eq!(Find::at(place.point()), Some(place));
        assert!(
            place.supported(|p| t.state.get_block(p)),
            "{place:?} missing native support"
        );
    }
    // A real wall in the optical path or an empty channel invalidates
    // the relevant route without changing what the other helper observes.
    let wall = spring::bearing(0.5).floor().as_::<i32>();
    let rock = t
        .state
        .get_block(spring::bank().floor().as_::<i32>() - Vec3::unit_z())
        .unwrap();
    let blocked = |p| {
        if p == wall {
            Some(rock)
        } else {
            t.state.get_block(p)
        }
    };
    assert!(!Align.supported(blocked));
    assert!(Wake.supported(blocked));
    let dry = |p| {
        if p == spring::source().floor().as_::<i32>() - Vec3::unit_z() {
            Some(Block::empty())
        } else {
            t.state.get_block(p)
        }
    };
    assert!(!Wake.supported(dry));
    assert!(!Chart.supported(dry));
    assert!(Listen(0).supported(dry));
    let first = Listen(0);
    let mut visit = |place: Find, pos: Vec3<f32>, expected| {
        let d = t.room.0.as_ref().unwrap().dew.unwrap();
        t.state
            .ecs()
            .write_storage::<Pos>()
            .get_mut(t.b.entity)
            .unwrap()
            .0 = pos;
        let call = order(t.snapshot(), d, place);
        t.b.game.send(ClientGeneral::OrunDew(call)).unwrap();
        let mut clients = t.state.ecs().write_storage::<Client>();
        let client = clients.get_mut(t.b.entity).unwrap();
        let ClientGeneral::OrunDew(received) = wait_for("survey", || client.recv(2).unwrap())
        else {
            panic!("missing survey")
        };
        drop(clients);
        t.room
            .talk(t.b.entity, h.guest, pos, &t.state.terrain(), received, &[
                pos,
            ]);
        let reply = wait_for("survey result", || {
            t.room.drain(&t.state, 14);
            t.room
                .0
                .as_ref()?
                .carrier_replies
                .first()
                .map(|(_, _, r)| *r)
        });
        assert_eq!(reply.result, expected, "{place:?}");
        t.sync();
        if expected == Decision::Surveyed {
            let after = t.room.0.as_ref().unwrap().dew.unwrap();
            for peer in [&mut t.a, &mut t.b] {
                while peer.dew != Some(after) {
                    peer.next();
                }
            }
        }
    };
    visit(first, spring::bank(), Decision::Declined);
    visit(Chart, spring::bank(), Decision::Declined);
    for job in [Listen(0), Listen(1), Listen(2), Listen(3), Chart] {
        visit(job, job.point(), Decision::Surveyed);
    }
    assert!(t.a.dew.unwrap().family.unwrap().survey.charted);
    assert_eq!(t.b.dew.unwrap().family.unwrap().pods, 1);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn survey_survives_dawn_and_restarts_then_changes_the_nursery_cost() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, mut s, mut d) = stable::founder(&mut h)?;
    let g = h.guest;
    let day = d.individual;
    let mist = d.family.unwrap().veilmist;
    let see = |d: Dew| (d.family.unwrap().survey, d.sleeping);
    let mut frames = vec![see(d)];
    let visit = |db: &mut Ledger, s: Snapshot, d: Dew, job| {
        stable::issue(db, s, d, g, day, Some(Care::Survey(job)))
    };
    assert!(visit(&mut db, s, d, Wake).is_err());
    assert!(stable::issue(&mut db, s, d, g, mist, Some(Care::Lash)).is_err());
    (s, d) = stable::issue(&mut db, s, d, g, day, Some(Care::Harvest))?;
    let earth = s.fill;
    assert_eq!(d.family.unwrap().pods, 4);
    for i in 0..spring::FINISH {
        (s, d) = visit(&mut db, s, d, Listen(i))?;
        frames.push(see(d));
    }
    (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    (s, d) = visit(&mut db, s, d, Wake)?;
    for _ in 0..SWIM / 2 {
        (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    }
    frames.push(see(d));
    let halfway = see(d).0;
    (_, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    assert_eq!(see(d).0, halfway);
    db.close(2)?;
    drop(db);
    let (mut db, mut s, mut d) = pollen::open(&mut h)?;
    assert_eq!(see(d).0, halfway);
    for _ in SWIM / 2..SWIM {
        (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    }
    assert_eq!(see(d).0.clues(), 2);
    frames.push(see(d));
    (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    let wipe = order(s, d, Polish);
    assert!(db.handle_carrier(s, h.admin, wipe, true)?.1.is_none());
    (s, d) = db.handle_carrier(s, g, wipe, true)?.1.unwrap();
    assert_eq!(d.family.unwrap().pods, 3);
    frames.push(see(d));
    (s, d) = visit(&mut db, s, d, Align)?;
    frames.push(see(d));
    assert_eq!(see(d).0.clues(), 3);
    (s, d) = visit(&mut db, s, d, Chart)?;
    frames.push(see(d));
    assert_eq!(s.jug.watered, 0);
    db.close(3)?;
    drop(db);
    let (mut db, mut s, mut d) = pollen::open(&mut h)?;
    let (receipt, update) = db.handle_carrier(s, g, wipe, false)?;
    assert!(receipt.replay && update.is_none());
    assert_eq!(d.family.unwrap().pods, 3);
    assert!(see(d).0.charted);
    (s, d) = stable::issue(&mut db, s, d, g, mist, Some(Care::Lash))?;
    assert_eq!((s.fill, d.family.unwrap().pods), (earth, 2));
    assert!(d.family.unwrap().shaded);
    assert!(stable::issue(&mut db, s, d, g, mist, Some(Care::Shade)).is_err());
    (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    let (_, d) = stable::issue(&mut db, s, d, g, mist, Some(Care::Bond))?;
    assert_eq!(d.family.unwrap().keeper, Some(g));
    db.close(4)?;
    if let Some(dir) = std::env::var_os("ORUN_SPRING_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("survey.ron"),
            ron::to_string(&frames)?,
        )?;
    }
    Ok(())
}
