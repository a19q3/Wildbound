use super::*;
use crate::orun::range::Batch;
use common_net::msg::orun::voyage::Port;
use rtsim::rule::orun::range::{Patch, Sighting, Survey, Visitor};

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn a_shared_range_replays_neither_the_meal_nor_the_loss_after_restart() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, s, _) = stable::founder(&mut h)?;
    let key = Vec2::new(1, 2);
    let make = |cursor, frame| Batch {
        port: Port::Orun,
        sent: Instant::now(),
        frames: vec![(key, cursor, frame)],
    };
    let mut frame = Survey {
        visitors: [h.guest, h.admin]
            .into_iter()
            .map(|id| Visitor {
                id,
                at: Vec3::zero(),
                quiet: true,
            })
            .collect(),
        patches: [0., 14., 28.]
            .into_iter()
            .map(|x| Patch {
                at: Vec3::unit_x() * x,
                food: 9,
                moisture: 5,
                shelter: 5,
                rain: false,
                cover: rtsim::rule::orun::range::Cover::Open,
            })
            .collect(),
        ..Default::default()
    };
    let mut herd = db.range(s.epoch, make(None, frame.clone()))?.remove(0).1;
    let count = herd.animals.len();
    frame.seen = herd
        .animals
        .iter()
        .map(|a| Sighting {
            id: a.id,
            at: a.at,
            health: 1.,
        })
        .collect();
    frame.trace(|a, b| Some(a.distance(b).round() as u16));
    for _ in 0..7 {
        let beat = Some(herd.beat);
        herd = db.range(s.epoch, make(beat, frame.clone()))?.remove(0).1;
        let replay = db.range(s.epoch, make(beat, frame.clone()))?.remove(0).1;
        assert_eq!(replay, herd);
    }
    assert!(herd.meals > 0);
    let keeper = h.guest.min(h.admin);
    assert_eq!(herd.animals[0].keeper, Some(keeper));
    assert_eq!(
        herd.animals
            .iter()
            .filter(|a| a.keeper == Some(keeper))
            .count(),
        1
    );
    frame.seen[2].health = 0.;
    herd = db
        .range(s.epoch, make(Some(herd.beat), frame.clone()))?
        .remove(0)
        .1;
    assert_eq!((herd.losses, herd.animals.len()), (1, count - 1));
    db.close(2)?;
    drop(db);
    let (mut db, s, _) = pollen::open(&mut h)?;
    assert!(db.range(s.epoch + 1, make(None, frame.clone()))?.is_empty());
    assert_eq!(
        db.range(s.epoch, make(None, frame.clone()))?.remove(0).1,
        herd
    );
    let next = db.range(s.epoch, make(Some(herd.beat), frame))?.remove(0).1;
    assert_eq!(next.losses, 1);
    assert_eq!(next.animals[0].keeper, Some(keeper));
    db.close(3)?;
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn two_connected_keepers_share_native_actors_and_a_guest_can_win_trust() -> Result<()> {
    use crate::orun::{range::tick, worker::Job};
    use common::comp::{Agent, Body, CharacterState, Health, Vel, quadruped_small};
    let (mut h, _wire, mut t) = garden_trial()?;
    t.state.ecs_mut().register::<common::rtsim::ActorId>();
    t.state.ecs_mut().insert(common::region::RegionMap::new());
    t.state
        .ecs_mut()
        .insert(crate::sys::sentinel::DeletedEntities::default());
    let berth = Port::Orun.berth().xy().as_::<i32>().wpos_to_cpos();
    for dx in -2..=2 {
        for dy in -2..=2 {
            t.load(berth + Vec2::new(dx, dy));
        }
    }
    for (seat, e) in [t.a.entity, t.b.entity].into_iter().enumerate() {
        let ecs = t.state.ecs();
        ecs.write_storage::<Pos>()
            .insert(e, Pos(Port::Orun.landing(seat)))?;
        ecs.write_storage::<Vel>().insert(e, Vel(Vec3::zero()))?;
        ecs.write_storage::<Health>().insert(
            e,
            Health::new(Body::QuadrupedSmall(quadruped_small::Body::random())),
        )?;
        ecs.write_storage::<CharacterState>()
            .insert(e, CharacterState::default())?;
    }
    let advance = |t: &mut Trial, beat| -> Result<()> {
        let run = |t: &mut Trial, dt| {
            t.state.ecs_mut().insert(std::mem::take(&mut t.room));
            tick(&mut t.state, dt);
            t.room = t.state.ecs_mut().remove::<Room>().unwrap();
        };
        run(t, Duration::from_secs(1));
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        t.room.0.as_ref().unwrap().jobs.send(Job::Flush(tx))?;
        rx.recv_timeout(Duration::from_secs(3))?;
        t.room.drain(&t.state, beat);
        t.room.publish(&t.state, beat);
        run(t, Duration::ZERO);
        Ok(())
    };
    advance(&mut t, 12)?;
    let actors = |t: &Trial| {
        let ecs = t.state.ecs();
        (
            &ecs.entities(),
            &ecs.read_storage::<Agent>(),
            &ecs.read_storage::<Pos>(),
        )
            .join()
            .filter(|(e, _, _)| t.room.range_member(*e))
            .map(|(e, _, p)| (e, p.0))
            .collect::<Vec<_>>()
    };
    let first = actors(&t);
    assert_eq!(first.len(), 7);
    let mut idle = common::states::idle::Data::default();
    idle.is_sneaking = true;
    t.state
        .ecs()
        .write_storage::<CharacterState>()
        .insert(t.b.entity, CharacterState::Idle(idle))?;
    t.state
        .ecs()
        .write_storage::<Pos>()
        .insert(t.b.entity, Pos(first[0].1))?;
    for beat in 13..=20 {
        advance(&mut t, beat)?;
    }
    assert_eq!(first, actors(&t));
    let row =
        h.db.query_one("SELECT herd FROM orun_range WHERE campaign=$1", &[&h
            .profile
            .campaign])?;
    let herd: rtsim::rule::orun::range::Herd = serde_json::from_str(row.get(0))?;
    assert_eq!(
        herd.animals
            .iter()
            .filter(|a| a.keeper == Some(h.guest))
            .count(),
        1
    );
    assert!(herd.animals.iter().all(|a| a.keeper != Some(h.admin)));
    t.stop();
    Ok(())
}
