//! The host maintains the drive, a guest owns the irrigation animal, and
//! only the room can spend the shared pantry or the sealed spare.
use super::*;
use common::orun::{
    crew::Order,
    work::{Edit, Tile},
};
use common_net::msg::orun::{
    dew::{Action, Decision, Dew, Talk, Wait},
    nursery::Care,
    pump::{Control, Operate},
};

pub(super) fn command(db: &mut Ledger, host: Uuid, s: Snapshot, intent: Intent) -> Result<Snapshot> {
    let (next, _) = db.execute(
        host,
        s.epoch,
        Command {
            id: Uuid::new_v4(),
            expected: s.revision,
            intent,
        },
        None,
    )?;
    assert_eq!(next.revision, s.revision + 1);
    Ok(next)
}

pub(super) fn plate(db: &mut Ledger, host: Uuid, s: Snapshot, control: Control) -> Result<Snapshot> {
    let op = Operate {
        epoch: s.epoch,
        expected: s.revision,
        control,
    };
    let (next, _) = db.operate(host, op, Instant::now())?.unwrap();
    assert!(db.operate(host, op, Instant::now())?.is_none());
    Ok(next)
}

fn request(s: Snapshot, d: Dew, care: Care) -> Talk {
    Talk {
        id: Uuid::new_v4(),
        individual: d.individual,
        epoch: s.epoch,
        sequence: d.sequence,
        install: None,
        care: Some(care),
    }
}

fn stalled(h: &mut Home, hungry: bool) -> Result<(Ledger, Snapshot, Dew)> {
    let (mut db, mut s, mut d) = stable::founder(h)?;
    let day = d.individual;
    (s, d) = stable::issue(&mut db, s, d, h.guest, day, None)?;
    assert!(d.working);
    s = plate(&mut db, h.admin, s, Control::Transfer)?;
    d = db.resumed_garden()?.1;
    assert_eq!(d.service.unwrap().wait, Wait::Tilted);
    s = plate(&mut db, h.admin, s, Control::Brace)?;
    d = db.resumed_garden()?.1;
    assert_eq!(d.service.unwrap().wait, Wait::Yard);
    s = command(&mut db, h.admin, s, Intent::Crew {
        epoch: s.epoch,
        order: Order::Pitch(point(121, 382)),
    })?;
    if hungry {
        let mist = d.family.unwrap().veilmist;
        s = stable::issue(&mut db, s, d, h.guest, mist, Some(Care::Shade))?.0;
        (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
        (s, d) = stable::issue(&mut db, s, d, h.guest, mist, Some(Care::Bond))?;
        assert_eq!((d.family.unwrap().pods, s.jug.watered), (0, 0));
    }
    (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    assert_eq!(d.service.unwrap().wait, Wait::Dispatch);
    let worker = s.yard.unwrap().worker;
    let order = request(s, d, Care::Repair(worker));
    assert!(db.handle_carrier(s, h.guest, order, true)?.1.is_none());
    assert!(
        db.handle_carrier(s, h.admin, request(s, d, Care::Repair(day)), true)?
            .1
            .is_none()
    );
    (s, d) = db.handle_carrier(s, h.admin, order, true)?.1.unwrap();
    assert!(db.handle_carrier(s, h.admin, order, false)?.0.replay);
    Ok((db, s, d))
}

fn point(x: i32, y: i32) -> Vec3<i32> { orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24) }

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn cycle_releases_once_then_the_host_can_repair_with_the_sealed_meal() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, mut s, mut d) = stalled(&mut h, true)?;
    let worker = s.yard.unwrap().worker;
    let rev = s.revision;
    assert_eq!(d.service.unwrap().wait, Wait::Cycle(30));
    for _ in 0..149 {
        (s, _) = db
            .run_carrier(s, Duration::from_millis(200), false, None)?
            .unwrap();
    }
    (s, d) = db
        .run_carrier(s, Duration::from_millis(167), false, None)?
        .unwrap();
    // Beadwalker collects both rows of dew while the pump order waits.
    // No other write, especially an early release, may slip into this window.
    let changes = h.db.query(
        "SELECT resource FROM orun_edits WHERE campaign=$1 AND revision>$2 ORDER BY revision",
        &[&h.profile.campaign, &rev],
    )?;
    let events = changes.iter().map(|r| r.get::<_, &str>(0)).collect::<Vec<_>>();
    assert_eq!(events, ["orun.026.bead"; 2]);
    assert_eq!(s.revision, rev + 2);
    let before_release = s.revision;
    assert_eq!(d.service.unwrap().wait, Wait::Cycle(1));
    (s, d) = db
        .run_carrier(s, Duration::from_millis(33), false, None)?
        .unwrap();
    assert_eq!(s.revision, before_release + 1);
    assert_eq!(d.service.unwrap().wait, Wait::Released);
    let use_spare = request(s, d, Care::Ration(worker));
    assert!(db.handle_carrier(s, h.guest, use_spare, true)?.1.is_none());
    assert!(db.handle_carrier(s, h.admin, use_spare, false)?.1.is_none());
    // Force the official builder checkpoint to reject this publisher.
    // The retry must still find the sealed meal and no previous receipt.
    let fence = "UPDATE wb_assignment SET epoch=epoch+$2 WHERE asset=$1::text::uuid";
    let key = worker.to_string();
    assert_eq!(h.db.execute(fence, &[&key, &100_i64])?, 1);
    assert!(db.handle_carrier(s, h.admin, use_spare, true).is_err());
    assert_eq!(db.resumed_garden()?, (s, d));
    assert_eq!(h.db.execute(fence, &[&key, &-100_i64])?, 1);
    let (reply, result) = db.handle_carrier(s, h.admin, use_spare, true)?;
    assert!(!reply.replay);
    assert_eq!(reply.result, Decision::RationUsed);
    (s, d) = result.unwrap();
    assert!(d.service.is_none() && d.working);
    assert_eq!(d.family.unwrap().pods, 0);
    db.close(2)?;
    drop(db);
    let instance = h.reserve()?;
    let (mut db, _) = Ledger::hosted(&h.dsn, &h.profile, h.admin, instance)?;
    db.heartbeat(true, 1)?;
    let (mut after, _) = db.resumed_garden()?;
    assert_eq!(after.revision, s.revision);
    let retry = db.handle_carrier(after, h.admin, use_spare, false)?.0;
    assert!(retry.replay && retry.revision == reply.revision);
    for _ in 0..1800 {
        (after, d) = db.dew_tick(after, 0.1, false, None)?.unwrap();
        if d.deliveries == 2 {
            break;
        }
    }
    assert_eq!(
        (after.jug.watered, d.deliveries, d.owner),
        (2, 2, Some(h.guest))
    );
    after = plate(&mut db, h.admin, after, Control::Brace)?;
    after = plate(&mut db, h.admin, after, Control::Transfer)?;
    d = db.resumed_garden()?.1;
    assert!(!d.service.unwrap().ration);
    assert!(
        db.handle_carrier(
            after,
            h.admin,
            request(after, d, Care::Ration(worker)),
            true
        )?
        .1
        .is_none()
    );
    let count: i64 =
        h.db.query_one(
            "SELECT count(*) FROM orun_edits WHERE campaign=$1
        AND resource IN ('orun.001.release_repair','orun.001.ration')",
            &[&h.profile.campaign],
        )?
        .get(0);
    assert_eq!(count, 2);
    db.close(2)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn hand_water_and_harvest_wake_the_order_without_touching_the_spare() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, mut s, _) = stalled(&mut h, true)?;
    s = command(&mut db, h.admin, s, Intent::DrawWater)?;
    let (mut s, mut d) = db.dew_tick(s, 31., false, None)?.unwrap();
    assert_eq!(d.service.unwrap().wait, Wait::Jug);
    s = command(&mut db, h.admin, s, Intent::WaterHerbs)?;
    (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    assert_eq!(d.service.unwrap().wait, Wait::Crop);
    let harvest = request(s, d, Care::Harvest);
    assert!(db.handle_carrier(s, h.resident, harvest, true)?.1.is_none());
    (s, d) = db.handle_carrier(s, h.admin, harvest, true)?.1.unwrap();
    assert_eq!(d.family.unwrap().pods, 3);
    (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    assert_eq!((d.family.unwrap().pods, s.jug.watered), (2, 1));
    assert!(d.service.is_none());
    assert!(db.handle_carrier(s, h.admin, harvest, false)?.0.replay);
    (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    assert_eq!(d.action, Action::Return);
    assert_eq!(d.family.unwrap().pods, 2);
    plate(&mut db, h.admin, s, Control::Brace)?;
    assert!(db.resumed_garden()?.1.service.unwrap().ration);
    db.close(2)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn busy_builder_holds_construction_and_spends_no_pod_until_cancel() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, mut s, _) = stalled(&mut h, false)?;
    s = command(
        &mut db,
        h.admin,
        s,
        Intent::Work(Edit {
            pos: point(124, 384) - Vec3::unit_z(),
            tile: Tile::Cut,
        }),
    )?;
    s = command(&mut db, h.admin, s, Intent::Crew {
        epoch: s.epoch,
        order: Order::Brace(point(124, 385)),
    })?;
    let held = s.yard.unwrap().job.unwrap();
    let (s, d) = db.dew_tick(s, 31., false, None)?.unwrap();
    assert_eq!(
        (d.service.unwrap().wait, d.family.unwrap().pods),
        (Wait::Builder, 1)
    );
    assert_eq!(s.yard.unwrap().job, Some(held));
    let s = command(&mut db, h.admin, s, Intent::Crew {
        epoch: s.epoch,
        order: Order::Cancel,
    })?;
    let (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    assert!(d.service.is_none());
    assert_eq!((d.family.unwrap().pods, s.fill), (0, 2));
    db.close(2)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn interrupted_cycle_uses_only_the_remaining_wait_during_absence() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, s, _) = stalled(&mut h, true)?;
    let (_, d) = db.dew_tick(s, 12., false, None)?.unwrap();
    assert_eq!(d.service.unwrap().wait, Wait::Cycle(18));
    db.close(2)?;
    drop(db);
    let id = h.profile.campaign.clone();
    let mut tx = h.db.transaction()?;
    let (absence, start, _) = crate::orun::ledger::dew::away::age(&mut tx, &id, 3600)?;
    tx.commit()?;
    let instance = h.reserve()?;
    let (mut db, after) = Ledger::hosted(&h.dsn, &h.profile, h.admin, instance)?;
    assert_eq!(after.revision, s.revision + 1);
    assert_eq!(db.heartbeat(false, 1)?.1, Phase::Suspended);
    let (now, d) = db.resumed_garden()?;
    assert_eq!(now, after);
    assert_eq!(d.service.unwrap().wait, Wait::Released);
    let due: i64 =
        h.db.query_one(
            "SELECT due_ms FROM orun_absence_events
        JOIN orun_edits USING(campaign,revision) WHERE campaign=$1 AND absence=$2
        AND resource='orun.001.release_repair'",
            &[&id, &absence],
        )?
        .get(0);
    assert_eq!(due - start, 18_000);
    assert!(d.service.unwrap().ration);
    assert_eq!(d.family.unwrap().pods, 0);
    db.close(2)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn a_pump_order_cannot_release_committed_parents_or_use_their_meal() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, mut s, d) = stalled(&mut h, true)?;
    let day = d.individual;
    let mist = d.family.unwrap().veilmist;
    for intent in [Intent::DrawWater, Intent::WaterHerbs] {
        s = command(&mut db, h.admin, s, intent)?;
    }
    let (s, d) = stable::issue(&mut db, s, d, h.admin, day, Some(Care::Harvest))?;
    let (s, d) = stable::issue(&mut db, s, d, h.guest, day, Some(Care::Pair([day, mist])))?;
    let egg = d.family.unwrap().egg.unwrap();
    let (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    assert_eq!(d.family.unwrap().pods, 0);
    assert!(d.service.is_none());
    let s = plate(&mut db, h.admin, s, Control::Brace)?;
    let s = plate(&mut db, h.admin, s, Control::Transfer)?;
    let (_, d) = db.resumed_garden()?;
    let (s, _) = stable::issue(
        &mut db,
        s,
        d,
        h.admin,
        day,
        Some(Care::Repair(s.yard.unwrap().worker)),
    )?;
    let (after, d) = db.dew_tick(s, 31., false, None)?.unwrap();
    assert_eq!(s.revision, after.revision);
    assert_eq!(d.service.unwrap().wait, Wait::Water);
    assert_eq!(d.family.unwrap().egg, Some(egg));
    let held: i64 =
        h.db.query_one(
            "SELECT count(*) FROM orun_nursery_parents WHERE campaign=$1",
            &[&h.profile.campaign],
        )?
        .get(0);
    assert_eq!(held, 2);
    db.close(2)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn both_peers_see_one_repair_only_after_the_host_reaches_the_tap() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, _, _) = stalled(&mut h, true)?;
    db.close(2)?;
    drop(db);
    let mut wire = Wire::listen()?;
    let mut state = State::server(
        State::pools(GameMode::Server),
        MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
        Arc::new(TerrainChunk::water(0)),
        |_| {},
    );
    state.ecs_mut().register::<Client>();
    state.ecs_mut().register::<Presence>();
    crate::events::register_event_busses(state.ecs_mut());
    let instance = h.reserve()?;
    let mut room = Room::hosted(h.profile.clone(), instance, h.dsn.clone()).unwrap();
    regenerate(&mut state, &room);
    let mut host = wire.join(&mut state, &room, h.admin, true)?;
    // The first lease restores the full tank to a generated, empty plate.
    // Apply queued terrain writes before testing publication, as in a tick.
    wait_for("plate restored", || {
        room.drain(&state, 9);
        state.apply_terrain_changes(|_, _| {});
        room.publish(&state, 9);
        room.0.as_ref()?.live().then_some(())
    });
    let mut guest = wire.join(&mut state, &room, h.guest, false)?;
    // Joining changes the roster. Await the new lease before issuing work.
    sync(&mut room, &state, "active");
    for peer in [&mut host, &mut guest] {
        peer.synced(&room);
    }
    let s = host.snapshot.unwrap();
    let d = host.dew.unwrap();
    assert_eq!(guest.dew, Some(d));
    assert!(d.service.unwrap().ration);
    let tap = orun::feet(Vec3::new(117, 401, 24));
    let req = request(s, d, Care::Ration(s.yard.unwrap().worker));
    let target = common_net::msg::orun::dew::tap();
    assert!(common_net::msg::orun::dew::by_tap(tap));
    assert!(
        state
            .terrain()
            .contains_key_real(world::orun_cistern::key())
    );
    assert_eq!(
        state
            .terrain()
            .ray(tap + Vec3::unit_z(), target)
            .until(Block::is_solid)
            .cast()
            .1
            .unwrap(),
        None
    );
    assert_eq!(d.family.unwrap().pods, 0);
    for (actor, pos, expected) in [
        (h.guest, tap, Decision::Declined),
        (h.admin, orun::feet(orun::SITES[0].1), Decision::Declined),
        (h.admin, tap, Decision::RationUsed),
    ] {
        let peer = if actor == h.admin {
            &mut host
        } else {
            &mut guest
        };
        state
            .ecs()
            .write_storage::<Pos>()
            .get_mut(peer.entity)
            .unwrap()
            .0 = pos;
        peer.game.send(ClientGeneral::OrunDew(req))?;
        let mut clients = state.ecs().write_storage::<Client>();
        let c = clients.get_mut(peer.entity).unwrap();
        let ClientGeneral::OrunDew(received) = wait_for("tap request", || c.recv(2).unwrap())
        else {
            panic!("wrong request")
        };
        drop(clients);
        assert_eq!(received, req);
        assert!(room.0.as_ref().unwrap().carrier_replies.is_empty());
        room.talk(peer.entity, actor, pos, &state.terrain(), received, &[]);
        let reply = wait_for("tap receipt", || {
            room.drain(&state, 11);
            room.0
                .as_ref()?
                .carrier_replies
                .first()
                .map(|(_, _, reply)| *reply)
        });
        assert_eq!(reply.result, expected);
        room.publish(&state, 11);
        let from = peer.events.borrow().len();
        while !peer.events.borrow()[from..]
            .iter()
            .any(|e| e.get("dew_receipt").is_some())
        {
            peer.next();
        }
        assert_eq!(
            peer.events.borrow().last().unwrap()["dew_receipt"],
            json!(reply)
        );
    }
    for peer in [&mut host, &mut guest] {
        peer.synced(&room);
        assert_eq!(peer.snapshot.unwrap().revision, s.revision + 1);
        assert!(peer.dew.unwrap().service.is_none());
    }
    assert_eq!(host.dew, guest.dew);
    room.stop(12);
    host.disconnect(&mut state);
    guest.disconnect(&mut state);
    Ok(())
}
