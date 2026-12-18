//! Exercise room state, not a second planting simulation.
use super::*;
use common_net::msg::orun::{
    dew::{Decision, Dew, Talk},
    nursery::Care,
    pollen::{
        Bloom::*,
        FLIGHT, Plot,
        Seed::*,
        Task::{self, *},
    },
};

fn order(s: Snapshot, d: Dew, task: Task) -> Talk {
    Talk {
        id: Uuid::new_v4(),
        sequence: d.sequence,
        epoch: s.epoch,
        individual: d.individual,
        install: None,
        care: Some(Care::Flower(task)),
    }
}

fn open(h: &mut Home) -> Result<(Ledger, Snapshot, Dew)> {
    let id = h.reserve()?;
    let (mut db, _) = Ledger::hosted(&h.dsn, &h.profile, h.admin, id)?;
    db.heartbeat(true, 1)?;
    let (s, d) = db.resumed_garden()?;
    Ok((db, s, d))
}

fn fly(db: &mut Ledger, mut s: Snapshot, ticks: u8) -> Result<(Snapshot, Dew)> {
    let mut last = None;
    for _ in 0..ticks {
        let (next, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
        last = Some(d);
        s = next;
    }
    Ok((s, last.unwrap()))
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn an_interrupted_cross_spends_the_wet_row_once_and_feeds_the_nursery() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, mut s, mut d) = stable::founder(&mut h)?;
    let g = h.guest;
    let day = d.individual;
    let plot = |d: Dew| d.family.unwrap().plot;
    let mut trace = vec![plot(d)];
    assert_eq!(s.jug.watered, 2);
    let call = order(s, d, Lead(Sun));
    assert!(db.handle_carrier(s, h.admin, call, true)?.1.is_none());
    (s, _) = db.handle_carrier(s, g, call, true)?.1.unwrap();
    (s, d) = fly(&mut db, s, FLIGHT)?;
    trace.push(plot(d));
    (s, _) = stable::issue(&mut db, s, d, g, day, Some(Care::Flower(Lead(Bell))))?;
    (_, d) = fly(&mut db, s, FLIGHT / 2)?;
    let halfway = plot(d);
    assert_eq!(halfway.flight, Some((Bell, FLIGHT / 2)));
    trace.push(halfway);
    db.close(2)?;
    drop(db);
    let (mut db, mut s, mut d) = open(&mut h)?;
    assert_eq!(plot(d), halfway);
    (s, d) = fly(&mut db, s, FLIGHT / 2)?;
    trace.push(plot(d));
    assert_eq!(plot(d).cross(), Some(Honey));
    assert_eq!(plot(d).donor, Some(Sun));
    let forged = order(s, d, Save(Bell, Marsh));
    assert!(db.handle_carrier(s, g, forged, true)?.1.is_none());
    let seed = order(s, d, Save(Bell, Honey));
    (s, d) = db.handle_carrier(s, g, seed, true)?.1.unwrap();
    assert_eq!((s.jug.watered, d.family.unwrap().pods), (1, 1));
    trace.push(plot(d));
    db.close(3)?;
    drop(db);
    let (mut db, mut s, mut d) = open(&mut h)?;
    let (receipt, update) = db.handle_carrier(s, g, seed, false)?;
    assert!(receipt.replay && update.is_none());
    assert_eq!(receipt.result, Decision::Pollination);
    assert_eq!(s.jug.watered, 1);
    (s, d) = stable::issue(&mut db, s, d, g, day, Some(Care::Flower(Sow(Honey))))?;
    assert_eq!(plot(d).seed, None);
    assert_eq!(plot(d).crop, Some((Honey, 2)));
    trace.push(plot(d));
    let sow = order(s, d, Sow(Honey));
    assert!(db.handle_carrier(s, g, sow, true)?.1.is_none());
    for intent in [Intent::DrawWater, Intent::WaterHerbs] {
        let cmd = Command {
            id: Uuid::new_v4(),
            expected: s.revision,
            intent,
        };
        s = db.execute(h.admin, s.epoch, cmd, None)?.0;
    }
    assert_eq!(s.jug.watered, 2);
    (s, d) = stable::issue(&mut db, s, d, g, day, Some(Care::Harvest))?;
    assert_eq!((d.family.unwrap().pods, s.jug.watered), (6, 1));
    assert_eq!(plot(d).crop, Some((Honey, 1)));
    trace.push(plot(d));
    assert_eq!(d.individual, day);
    db.close(4)?;
    if let Some(dir) = std::env::var_os("ORUN_POLLEN_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("flight.ron"),
            ron::to_string(&trace)?,
        )?;
    }
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn a_visitor_leads_the_pollinator_on_both_native_streams() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, _, _) = stable::founder(&mut h)?;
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
    let mut room = Room::hosted(h.profile.clone(), h.reserve()?, h.dsn.clone()).unwrap();
    regenerate(&mut state, &room);
    let host = wire.join(&mut state, &room, h.admin, true)?;
    sync(&mut room, &state, "active");
    let guest = wire.join(&mut state, &room, h.guest, false)?;
    sync(&mut room, &state, "active");
    let mut t = Trial {
        state,
        room,
        a: host,
        b: guest,
    };
    for b in [Sun, Bell, Wild] {
        let key = b.root().xy().as_::<i32>().wpos_to_cpos();
        t.load(key);
        let p = b.downwind().map(|v| v.floor() as i32);
        assert!(t.state.get_block(p - Vec3::unit_z()).unwrap().is_solid());
        assert!(!t.state.get_block(p).unwrap().is_solid());
    }
    use common_net::msg::orun::terrace::{HOLES, Spot};
    for station in (0..HOLES).map(Spot::Track).chain([Spot::Hood, Spot::Basin]) {
        let pos = station.feet();
        t.load(pos.xy().as_::<i32>().wpos_to_cpos());
        let p = pos.map(|v| v.floor() as i32);
        assert_eq!(Spot::at(pos), Some(station));
        assert!(
            t.state.get_block(p - Vec3::unit_z()).unwrap().is_solid(),
            "{station:?}"
        );
        for dz in 0..=1 {
            assert!(
                !t.state
                    .get_block(p + Vec3::unit_z() * dz)
                    .unwrap()
                    .is_solid(),
                "{station:?}"
            );
        }
    }
    let pos = Sun.downwind();
    t.state
        .ecs()
        .write_storage::<Pos>()
        .get_mut(t.b.entity)
        .unwrap()
        .0 = pos;
    let r = t.room.0.as_ref().unwrap();
    let d = r.dew.unwrap();
    for (wait, result) in [(false, Decision::Declined), (true, Decision::Pollination)] {
        if wait {
            let start = Instant::now();
            wait_for("hold still", || {
                t.room.drain(&t.state, 10);
                (start.elapsed() >= Duration::from_millis(1050)).then_some(())
            });
        }
        let call = order(t.snapshot(), d, Lead(Sun));
        t.b.game.send(ClientGeneral::OrunDew(call))?;
        let mut clients = t.state.ecs().write_storage::<Client>();
        let client = clients.get_mut(t.b.entity).unwrap();
        let ClientGeneral::OrunDew(received) = wait_for("lead", || client.recv(2).unwrap()) else {
            panic!("missing lead")
        };
        drop(clients);
        t.room
            .talk(t.b.entity, h.guest, pos, &t.state.terrain(), received, &[
                pos,
            ]);
        let reply = wait_for("pollen receipt", || {
            t.room.drain(&t.state, 11);
            t.room
                .0
                .as_ref()?
                .carrier_replies
                .first()
                .map(|(_, _, r)| *r)
        });
        assert_eq!(reply.result, result);
        t.sync();
    }
    let landed = wait_for("first landing", || {
        t.room.advance_dew(Duration::from_millis(100), false);
        t.room.drain(&t.state, 12);
        t.room
            .0
            .as_ref()?
            .dew
            .filter(|d| d.family.unwrap().plot.last == Some(Sun))
    });
    t.sync();
    for peer in [&mut t.a, &mut t.b] {
        while peer.dew != Some(landed) {
            peer.next();
        }
        assert_eq!(peer.dew.unwrap().family.unwrap().plot, Plot {
            last: Some(Sun),
            ..Default::default()
        });
    }
    // Use the same guest and the real room's line of sight. Both peers
    // must see the emptied pantry and the new hole in one update.
    let stamp = common_net::msg::orun::terrace::Tend::Stamp(0);
    let pos = stamp.spot().feet();
    t.state
        .ecs()
        .write_storage::<Pos>()
        .get_mut(t.b.entity)
        .unwrap()
        .0 = pos;
    let call = Talk {
        care: Some(Care::Terrace(stamp)),
        ..order(t.snapshot(), landed, Lead(Sun))
    };
    t.b.game.send(ClientGeneral::OrunDew(call))?;
    let mut clients = t.state.ecs().write_storage::<Client>();
    let client = clients.get_mut(t.b.entity).unwrap();
    let ClientGeneral::OrunDew(received) = wait_for("stamp", || client.recv(2).unwrap()) else {
        panic!("missing stamp")
    };
    drop(clients);
    t.room
        .talk(t.b.entity, h.guest, pos, &t.state.terrain(), received, &[
            pos,
        ]);
    let reply = wait_for("terrace receipt", || {
        t.room.drain(&t.state, 13);
        t.room
            .0
            .as_ref()?
            .carrier_replies
            .first()
            .map(|(_, _, r)| *r)
    });
    assert_eq!(reply.result, Decision::Tended);
    t.sync();
    for peer in [&mut t.a, &mut t.b] {
        while peer.dew == Some(landed) {
            peer.next();
        }
        let family = peer.dew.unwrap().family.unwrap();
        assert_eq!((family.plot.terrace.holes, family.pods), (1, 0));
    }
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn seed_terrace_uses_real_pods_condensation_and_receipts() -> Result<()> {
    use Care::Terrace;
    use common_net::msg::orun::terrace::{STRIDE, Tend::*};
    let mut h = Home::new()?;
    let (mut db, mut s, mut d) = stable::founder(&mut h)?;
    let g = h.guest;
    let day = d.individual;
    let plot = |d: Dew| d.family.unwrap().plot;
    let mut trace = vec![plot(d)];
    let tend = |db: &mut Ledger, s: Snapshot, d: Dew, action| {
        stable::issue(db, s, d, g, day, Some(action))
    };
    (s, d) = tend(&mut db, s, d, Care::Harvest)?;
    assert_eq!((d.family.unwrap().pods, s.jug.watered), (4, 1));
    for i in 0..3 {
        (s, d) = tend(&mut db, s, d, Terrace(Stamp(i)))?;
    }
    trace.push(plot(d));
    assert_eq!(d.family.unwrap().pods, 1);
    let refill = |db: &mut Ledger, mut s: Snapshot| -> Result<Snapshot> {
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
    for i in 0..2 {
        if i > 0 {
            s = refill(&mut db, s)?;
            (s, d) = fly(&mut db, s, 60)?;
        }
        for b in [Wild, Sun] {
            (s, _) = tend(&mut db, s, d, Care::Flower(Lead(b)))?;
            (s, d) = fly(&mut db, s, FLIGHT + 60)?;
        }
        (s, d) = tend(&mut db, s, d, Care::Flower(Save(Sun, Marsh)))?;
        (s, d) = tend(&mut db, s, d, Terrace(Plant(i, Marsh)))?;
    }
    trace.push(plot(d));
    assert_eq!(plot(d).harvest(1, 1), Some(3));
    s = refill(&mut db, s)?;
    (s, d) = tend(&mut db, s, d, Terrace(Spread(true)))?;
    trace.push(plot(d));
    let before = d.dry_in;
    assert!(before > 350);
    (s, d) = db.dew_tick(s, 10., false, None)?.unwrap();
    assert_eq!(d.dry_in, before - 10);
    assert!(tend(&mut db, s, d, Care::Flower(Lead(Bell))).is_err());
    (s, d) = tend(&mut db, s, d, Terrace(Spread(false)))?;
    assert_eq!(d.dry_in, (before - 10).div_ceil(2));
    assert_eq!(s.jug.watered, 2);
    (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    assert_eq!((plot(d).terrace.mist, s.jug.watered), (2, 0));
    trace.push(plot(d));
    (_, d) = fly(&mut db, s, STRIDE)?;
    trace.push(plot(d));
    assert_eq!(plot(d).terrace.beads, 1);
    db.close(2)?;
    drop(db);
    let (mut db, mut s, d) = open(&mut h)?;
    assert_eq!((plot(d).terrace.beads, plot(d).terrace.mist), (1, 1));
    assert!(tend(&mut db, s, d, Terrace(Decant)).is_err());
    let mut ready;
    (s, ready) = fly(&mut db, s, STRIDE)?;
    trace.push(plot(ready));
    let spend = Talk {
        care: Some(Terrace(Decant)),
        ..order(s, ready, Lead(Bell))
    };
    assert_eq!(
        db.handle_carrier(s, h.admin, spend, true)?.0.result,
        Decision::Declined
    );
    (s, ready) = db.handle_carrier(s, g, spend, true)?.1.unwrap();
    trace.push(plot(ready));
    assert_eq!((s.jug.watered, plot(ready).terrace.beads), (1, 0));
    let (receipt, update) = db.handle_carrier(s, g, spend, false)?;
    assert!(receipt.replay && update.is_none());
    assert_eq!(receipt.result, Decision::Tended);
    let (s, d) = tend(&mut db, s, ready, Care::Harvest)?;
    assert_eq!((s.jug.watered, d.family.unwrap().pods), (0, 4));
    db.close(3)?;
    if let Some(dir) = std::env::var_os("ORUN_TERRACE_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("garden.ron"),
            ron::to_string(&trace)?,
        )?;
    }
    Ok(())
}
