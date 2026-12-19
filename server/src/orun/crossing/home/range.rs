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
                at: -Vec3::unit_x() * 0.8,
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
    encounter(false)?;
    encounter(true)
}

fn encounter(rescue: bool) -> Result<()> {
    use crate::{
        orun::{range::tick, worker::Job},
        state_ext::StateExt,
    };
    use common::comp::{Agent, Body, CharacterState, Health, Vel, quadruped_small};
    use common_net::msg::orun::RangeSign;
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
    // The first observer surveys the habitat. Keep the initial fork
    // independent of the randomly allocated account sort order.
    let mut observers = [(h.admin, t.a.entity), (h.guest, t.b.entity)];
    observers.sort_by_key(|(id, _)| *id);
    for (seat, (_, e)) in observers.into_iter().enumerate() {
        let ecs = t.state.ecs();
        ecs.write_storage::<Pos>()
            .insert(e, Pos(Port::Orun.landing(1 - seat)))?;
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
    for e in [t.a.entity, t.b.entity] {
        let uid = t
            .state
            .ecs()
            .write_resource::<common::uid::IdMaps>()
            .allocate(e);
        t.state
            .ecs()
            .write_storage::<common::uid::Uid>()
            .insert(e, uid)?;
    }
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
    assert_eq!(first.len(), 8);
    let (moltbag, at) = first
        .iter()
        .copied()
        .find(|(e, _)| {
            matches!(
                t.state.ecs().read_storage::<Body>().get(*e),
                Some(Body::QuadrupedSmall(b)) if b.species == quadruped_small::Species::Moltbag
            )
        })
        .expect("wild Moltbag on the bank");
    let mut beat = 12;
    if rescue {
        let hunter = first
            .iter()
            .find(|(e, _)| {
                matches!(
                    t.state.ecs().read_storage::<Body>().get(*e),
                    Some(Body::QuadrupedSmall(b)) if b.species == quadruped_small::Species::Fox
                )
            })
            .unwrap()
            .0;
        // Put the native fox by the fork, then wait for hunger and the AI
        // to choose its prey. No goal or ledger state is assigned here.
        let guest = t.b.entity;
        let uid = t
            .state
            .read_component_copied::<common::uid::Uid>(guest)
            .unwrap();
        t.state
            .ecs()
            .write_storage::<Pos>()
            .insert(hunter, Pos(at + Vec3::unit_y() * 2.))?;
        let target = |t: &Trial| {
            t.state
                .ecs()
                .read_storage::<Agent>()
                .get(hunter)
                .unwrap()
                .target
                .map(|s| s.target)
        };
        while target(&t) != Some(moltbag) && beat < 44 {
            beat += 1;
            advance(&mut t, beat)?;
        }
        assert_eq!(target(&t), Some(moltbag));
        t.state
            .ecs()
            .write_storage::<Pos>()
            .insert(guest, Pos(at + Vec3::unit_x() * 6.))?;
        beat += 1;
        advance(&mut t, beat)?;
        assert_eq!(target(&t), None, "fork at {at:?}");
        let husk = (
            &t.state.ecs().entities(),
            &t.state.ecs().read_storage::<Body>(),
        )
            .join()
            .find(|(_, b)| **b == Body::Object(common::comp::object::Body::MoltHusk))
            .expect("decoy appears on the server")
            .0;
        assert!(!t.room.range_member(husk));
        t.state
            .ecs()
            .write_storage::<Health>()
            .get_mut(hunter)
            .unwrap()
            .change_by(common::comp::HealthChange {
                amount: -1000.,
                by: Some(common::combat::DamageContributor::Solo(uid)),
                cause: Some(common::DamageSource::Attack(
                    common::combat::AttackSource::Projectile,
                )),
                time: common::resources::Time(beat as f64),
                precise: false,
                instance: 11,
            });
        t.state.ecs_mut().insert(std::mem::take(&mut t.room));
        crate::orun::range::last_hit(&t.state, hunter);
        t.room = t.state.ecs_mut().remove::<Room>().unwrap();
        t.state.delete_entity_recorded(hunter)?;
        beat += 1;
        advance(&mut t, beat)?;
        assert!(!t.state.ecs().is_alive(husk));
    }
    let mut idle = common::states::idle::Data::default();
    idle.is_sneaking = true;
    t.state
        .ecs()
        .write_storage::<CharacterState>()
        .insert(t.b.entity, CharacterState::Idle(idle))?;
    t.state
        .ecs()
        .write_storage::<Pos>()
        .insert(t.b.entity, Pos(at))?;
    for _ in 0..if rescue { 2 } else { 8 } {
        beat += 1;
        advance(&mut t, beat)?;
    }
    let remaining = actors(&t);
    assert_eq!(first.len() - remaining.len(), usize::from(rescue));
    assert!(remaining.iter().all(|p| first.contains(p)));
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
    assert!(t.state.ecs().is_alive(moltbag));
    assert!(herd.animals.iter().any(|a| a.guild.body == quadruped_small::Species::Moltbag && a.keeper == Some(h.guest)));
    let mut intervention = None;
    let note = wait_for("private bond note", || {
        while let Some(msg) = t.b.game.try_recv::<ServerGeneral>().unwrap() {
            if let ServerGeneral::OrunRange(note) = msg {
                match note.sign {
                    RangeSign::Bond => return Some(note),
                    RangeSign::Intervention => intervention = Some(note.individual),
                    RangeSign::Shed => {},
                }
                continue;
            }
            t.b.receive(msg);
        }
        None
    });
    assert_eq!(intervention, rescue.then_some(note.individual));
    assert!(!note.individual.is_nil());
    while let Some(msg) = t.a.game.try_recv::<ServerGeneral>().unwrap() {
        if let ServerGeneral::OrunRange(note) = msg {
            assert_eq!(note.sign, RangeSign::Shed);
        }
    }
    use crate::events::ServerEvent;
    use common::{
        comp::{Alignment, CharacterActivity, controller::PetOrder},
        event::SetPetOrderEvent,
    };
    let keeper = t.b.entity;
    assert_eq!(
        t.state.read_component_copied::<Alignment>(moltbag),
        Some(Alignment::Owned(
            t.state.read_component_copied(keeper).unwrap()
        ))
    );
    let order = |t: &Trial, from, command| {
        let ev = SetPetOrderEvent(from, moltbag, command);
        SetPetOrderEvent::handle(std::iter::once(ev), specs::SystemData::fetch(t.state.ecs()));
        t.state
            .ecs()
            .read_storage::<CharacterActivity>()
            .get(moltbag)
            .unwrap()
            .range_order
            .unwrap()
    };
    assert_eq!(order(&t, t.a.entity, PetOrder::Hold), PetOrder::Follow);
    assert_eq!(order(&t, keeper, PetOrder::Hold), PetOrder::Hold);
    t.state
        .ecs()
        .write_storage::<Pos>()
        .insert(keeper, Pos(at + Vec3::unit_y() * 8.))?;
    advance(&mut t, beat + 1)?;
    assert_eq!(
        t.state
            .ecs()
            .read_storage::<Agent>()
            .get(moltbag)
            .unwrap()
            .stay_pos
            .unwrap()
            .0,
        at
    );
    assert_eq!(order(&t, keeper, PetOrder::Guard), PetOrder::Guard);
    t.state
        .ecs()
        .write_storage::<Pos>()
        .insert(keeper, Pos(at + Vec3::unit_y() * 50.))?;
    assert_eq!(order(&t, keeper, PetOrder::Recall), PetOrder::Guard);
    t.state
        .ecs()
        .write_storage::<Pos>()
        .insert(keeper, Pos(at + Vec3::unit_y() * 7.))?;
    assert_eq!(order(&t, keeper, PetOrder::Recall), PetOrder::Recall);
    advance(&mut t, beat + 2)?;
    t.state
        .ecs()
        .write_storage::<Pos>()
        .insert(keeper, Pos(at))?;
    advance(&mut t, beat + 3)?;
    assert_eq!(
        t.state
            .ecs()
            .read_storage::<CharacterActivity>()
            .get(moltbag)
            .unwrap()
            .range_order,
        Some(PetOrder::Follow)
    );
    t.stop();
    Ok(())
}
