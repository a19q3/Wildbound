//! Listed world, real native streams, no administrator in the player roster.
use super::*;
use crate::orun::worker::Job;
use common::comp::{ForceUpdate, Vel};
use common_net::msg::orun::Berth;

fn load_ports(t: &mut Trial) {
    let rail = crate::orun::voyage::key();
    let mut dock = district::generate(rail, Default::default()).unwrap();
    district::restore(rail, &mut dock, t.room.overlay());
    t.room.restore_plate(rail, &mut dock);
    t.state.insert_chunk(rail, Arc::new(dock));
    for station in [
        Station::Ferry,
        Station::Latch,
        Station::Nursery,
        Station::Whistle,
        Station::Ore,
        Station::Jetty,
    ] {
        let key = station.pos().xy().as_::<i32>().wpos_to_cpos();
        let mut chunk = if world::mordane::contains(key) {
            world::mordane::generate(key)
        } else {
            world::pelagos::generate(key)
        };
        t.room.restore_plate(key, &mut chunk);
        t.state.insert_chunk(key, Arc::new(chunk));
    }
}

fn input(t: &Trial, p: &Peer, crew: &[Uuid], action: Action) -> Result<Request> {
    let pos = action.station(p.chart.port).pos();
    let ecs = t.state.ecs();
    ecs.write_storage::<Pos>().get_mut(p.entity).unwrap().0 = pos;
    let actor = ecs.read_storage::<Player>().get(p.entity).unwrap().uuid();
    let req = Request {
        epoch: p.snapshot.unwrap().epoch,
        sequence: p.chart.sequence,
        action,
        package: voyage::package(),
    };
    p.game.send(ClientGeneral::OrunVoyage(req))?;
    let mut clients = ecs.write_storage::<Client>();
    let client = clients.get_mut(p.entity).unwrap();
    let ClientGeneral::OrunVoyage(recv) = wait_for("sail", || client.recv(2).unwrap()) else {
        panic!("wrong stream")
    };
    assert_eq!(recv, req);
    assert!(
        t.room
            .voyage(actor, pos, &t.state.terrain(), crew, &[], recv),
        "{action:?}"
    );
    Ok(req)
}

fn publish(t: &mut Trial, others: &mut [&mut Peer], edits: i64) {
    let expected = t.snapshot().revision + edits;
    wait_for("crew publication", || {
        t.room.drain(&t.state, 10);
        t.state.apply_terrain_changes(|_, _| {});
        t.room.publish(&t.state, 10);
        (t.snapshot().revision == expected && t.room.0.as_ref()?.live()).then_some(())
    });
    t.state.ecs_mut().insert(std::mem::take(&mut t.room));
    crate::orun::constrain_keepers(t.state.ecs());
    t.room = t.state.ecs_mut().remove::<Room>().unwrap();
    for p in [&mut t.a, &mut t.b]
        .into_iter()
        .chain(others.iter_mut().map(|p| &mut **p))
    {
        p.synced(&t.room);
        let id = t
            .state
            .ecs()
            .read_storage::<Player>()
            .get(p.entity)
            .unwrap()
            .uuid();
        let r = t.room.0.as_ref().unwrap();
        assert!(t.room.admitted(id));
        assert_eq!(&p.chart, r.fleet.view(&r.chart, id).as_ref());
    }
}

fn forecast(t: &mut Trial, crew: &[Uuid]) -> Result<()> {
    let r = t.room.0.as_mut().unwrap();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    r.pulse = Instant::now() + Duration::from_secs(61);
    r.jobs.send(Job::Heartbeat {
        caravan: None,
        weather: None,
        feet: Default::default(),
        crew: crew.to_vec(),
        connection: None,
        present: crew.to_vec(),
        tick: 10,
        sent: r.pulse,
    })?;
    r.jobs.send(Job::Flush(tx))?;
    rx.recv_timeout(Duration::from_secs(5))?;
    t.room.drain(&t.state, 10);
    Ok(())
}

fn request(db: &Ledger, actor: Uuid, action: Action) -> Request {
    Request {
        epoch: db.home.as_ref().unwrap().generation,
        sequence: db.fleet.view(&db.chart, actor).sequence,
        action,
        package: voyage::package(),
    }
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn two_crews_sail_while_a_neighbor_builds_and_recover_both_cargoes() -> Result<()> {
    use common::orun::work::Tile::*;
    let [miner, mate] = [(); 2].map(|_| Uuid::new_v4());
    let (mut h, mut wire, mut t) = workshop_with(&[miner, mate])?;
    let crew = [h.resident, h.guest, miner, mate];
    let mut c = wire.join(&mut t.state, &t.room, miner, false)?;
    let mut d = wire.join(&mut t.state, &t.room, mate, false)?;
    load_ports(&mut t);
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    for (x, y) in [(124, 382), (124, 383), (124, 384), (123, 384)] {
        t.stand(true, cell(122, y));
        t.submit(
            true,
            work(cell(x, y) - Vec3::unit_z(), Cut),
            Outcome::Excavated,
        );
    }
    for p in [&mut t.a, &mut t.b, &mut c, &mut d] {
        p.synced(&t.room);
        assert_eq!(p.board.unwrap().pelagos, Berth::Open);
        t.state
            .ecs()
            .write_storage::<Vel>()
            .insert(p.entity, Vel::zero())
            .unwrap();
        t.state
            .ecs()
            .write_storage::<ForceUpdate>()
            .insert(p.entity, ForceUpdate::default())
            .unwrap();
    }
    let home = t
        .state
        .ecs()
        .read_storage::<Pos>()
        .get(t.a.entity)
        .unwrap()
        .0;
    input(&t, &t.b, &crew, Open)?;
    publish(&mut t, &mut [&mut c, &mut d], 1);
    assert!(t.a.chart.passage.is_none() && c.chart.passage.is_none());
    assert_eq!(d.board.unwrap().pelagos, Berth::Recruiting);
    input(&t, &d, &crew, Open)?;
    publish(&mut t, &mut [&mut c, &mut d], 1);
    assert_eq!(d.chart.passage.as_ref().unwrap().crew.len(), 2);
    input(&t, &c, &crew, OpenMordane)?;
    publish(&mut t, &mut [&mut c, &mut d], 1);
    // Both captains act from the same published frame. The first commit
    // must not invalidate the independent command queued right behind it.
    input(&t, &t.b, &crew, Pack(Kit::Pot))?;
    input(&t, &c, &crew, Pack(Kit::Pot))?;
    publish(&mut t, &mut [&mut c, &mut d], 2);
    input(&t, &d, &crew, Pack(Kit::Pot))?;
    publish(&mut t, &mut [&mut c, &mut d], 1);
    assert_eq!(cases(&mut h)?, (3, 3, 0));
    forecast(&mut t, &crew)?;
    input(&t, &c, &crew, Depart)?;
    input(&t, &t.b, &crew, Depart)?;
    publish(&mut t, &mut [&mut c, &mut d], 2);
    assert_eq!(cases(&mut h)?, (3, 0, 2));
    assert_eq!(t.snapshot().fill, 2);
    assert_eq!(t.a.board.unwrap().mordane, Berth::Away);
    assert_eq!(t.a.board.unwrap().pelagos, Berth::Away);
    {
        let positions = t.state.ecs().read_storage::<Pos>();
        for (p, port, berth) in [
            (&t.a, Port::Orun, home),
            (&t.b, Port::Pelagos, Port::Pelagos.landing(0)),
            (&d, Port::Pelagos, Port::Pelagos.landing(1)),
            (&c, Port::Mordane, Port::Mordane.landing(0)),
        ] {
            assert_eq!(p.chart.port, port);
            assert_eq!(positions.get(p.entity).unwrap().0, berth);
        }
    }
    t.stand(true, cell(122, 385));
    t.submit(true, work(cell(124, 385), Footing), Outcome::Founded);
    assert_eq!(t.snapshot().fill, 0);
    input(&t, &t.b, &crew, Latch)?;
    input(&t, &c, &crew, Chip)?;
    publish(&mut t, &mut [&mut c, &mut d], 2);
    input(&t, &d, &crew, Sample)?;
    input(&t, &c, &crew, Finish(voyage::furnace::Choice::Mine))?;
    publish(&mut t, &mut [&mut c, &mut d], 2);
    let pot = d.chart.sample.unwrap();
    assert!(c.chart.sample.is_none() && t.a.chart.sample.is_none());
    let old = Request {
        epoch: c.snapshot.unwrap().epoch,
        sequence: c.chart.sequence,
        action: Return,
        package: voyage::package(),
    };
    t.stop();
    let (mut db, s) = resume(&mut h)?;
    assert_eq!(s.fill, 0);
    assert_eq!(db.fleet.view(&db.chart, mate).sample, Some(pot));
    assert!(
        db.fleet
            .view(&db.chart, miner)
            .strike
            .unwrap()
            .finish
            .is_some()
    );
    let now = Instant::now();
    assert!(db.sail(miner, &crew, now, Some(old))?.is_none());
    let mine = request(&db, miner, Return);
    // No unseated caller can spend the captain's return.
    assert!(db.sail(h.resident, &crew, now, Some(mine))?.is_none());
    assert!(
        db.sail(mate, &crew, now, Some(request(&db, mate, Return)))?
            .is_none()
    );
    let delta = request(&db, mate, Return);
    assert!(db.sail(miner, &crew, now, Some(mine))?.is_some());
    assert!(db.chart.tools.collar && !db.chart.filter);
    assert_eq!(db.fleet.position(&db.chart, mate).0, Port::Pelagos);
    assert!(db.sail(miner, &crew, now, Some(mine))?.is_none());
    // The remaining passenger takes the boat after its captain disconnects.
    assert!(db.sail(mate, &[miner, mate], now, Some(delta))?.is_some());
    assert!(db.chart.tools.collar && db.chart.filter && db.fleet.boats.is_empty());
    assert_eq!(cases(&mut h)?, (3, 0, 0));
    db.close(12)?;
    drop(db);
    let (mut db, s) = resume(&mut h)?;
    assert_eq!(s.fill, 0);
    assert!(db.chart.tools.collar && db.chart.filter && db.fleet.boats.is_empty());
    let legs = h.db.query_one(
        "SELECT count(*),sum(fare) FROM orun_passages WHERE campaign=$1",
        &[&h.profile.campaign],
    )?;
    assert_eq!((legs.get::<_, i64>(0), legs.get::<_, i64>(1)), (4, 2));
    db.close(13)
}

fn list_home(h: &mut Home) -> Result<()> {
    let id = &h.profile.campaign;
    h.db.execute(
        "INSERT INTO wb_world(campaign,issuer,title,endpoint)
        VALUES($1,'https://studio.example.test',$1,'studio.invalid:24114')\
         ",
        &[id],
    )?;
    for p in [h.guest, h.resident] {
        h.db.execute(
            "INSERT INTO wb_world_resident(campaign,player) VALUES($1,$2::text::uuid)",
            &[id, &p.to_string()],
        )?;
    }
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn recover_a_sealed_fleet_manifest_and_keep_the_late_packet_and_sling() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, _, dew) = stable::founder(&mut h)?;
    db.close(2)?;
    drop(db);
    list_home(&mut h)?;
    let (mut db, _) = resume(&mut h)?;
    let crew = [h.resident, h.guest];
    let now = Instant::now();
    for (actor, action) in [
        (h.resident, Open),
        (h.guest, Open),
        (h.resident, Pack(Kit::Pot)),
        (h.guest, Pack(Kit::Sling(dew.individual))),
    ] {
        let req = request(&db, actor, action);
        assert!(db.sail(actor, &crew, now, Some(req))?.is_some(), "{action:?}");
    }
    let at = now + Duration::from_secs(61);
    db.heartbeat_at(true, 2, at)?;
    let req = request(&db, h.resident, Depart);
    assert!(db.sail(h.resident, &crew, at, Some(req))?.is_some());
    let sealed = db.fleet.view(&db.chart, h.guest).passage.clone().unwrap();
    db.close(3)?;
    drop(db);
    // Reopening the world cannot duplicate the departure or its cargo.
    for _ in 0..2 {
        let (mut db, s) = resume(&mut h)?;
        assert_eq!(s.fill, 0);
        assert_eq!(db.fleet.boats.len(), 1);
        assert!(db.chart.passage.is_none());
        assert_eq!(
            db.fleet.view(&db.chart, h.guest).passage.as_ref(),
            Some(&sealed)
        );
        assert!(db.fleet.carrier_away());
        assert_eq!(db.fleet.position(&db.chart, h.resident).0, Port::Pelagos);
        assert_eq!(cases(&mut h)?, (2, 0, 2));
        db.close(4)?;
    }
    let (mut db, _) = resume(&mut h)?;
    let late = Instant::now() + Duration::from_millis((sealed.closes() + voyage::PACKET) as u64);
    db.heartbeat_at(true, 5, late)?;
    let ret = request(&db, h.guest, Return);
    let (s, _) = db
        .sail(h.guest, &[h.guest], late, Some(ret))?
        .unwrap();
    assert_eq!(s.fill, 0);
    assert!(db.fleet.boats.is_empty() && !db.fleet.carrier_away());
    assert_eq!(cases(&mut h)?, (2, 0, 0));
    assert_eq!(
        h.db.query_one("SELECT count(*) FROM orun_passages WHERE campaign=$1", &[
            &h.profile.campaign
        ])?
        .get::<_, i64>(0),
        2
    );
    db.close(6)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn bank_releases_only_my_kit_and_a_failed_departure_never_splits_the_fare() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, _, _) = stable::founder(&mut h)?;
    db.close(2)?;
    drop(db);
    list_home(&mut h)?;
    let (mut db, _) = resume(&mut h)?;
    let crew = [h.resident, h.guest];
    let now = Instant::now();
    let act = |db: &mut Ledger, actor, action| {
        let req = request(db, actor, action);
        db.sail(actor, &crew, now, Some(req))
    };
    assert!(act(&mut db, h.resident, Open)?.is_some());
    let stale = request(&db, h.resident, Cancel);
    assert!(act(&mut db, h.guest, Open)?.is_some());
    assert!(act(&mut db, h.resident, OpenMordane)?.is_none());
    assert!(act(&mut db, h.guest, Cancel)?.is_none());
    assert!(db.sail(h.resident, &crew, now, Some(stale))?.is_none());
    for actor in crew {
        assert!(act(&mut db, actor, Pack(Kit::Pot))?.is_some());
    }
    assert_eq!(cases(&mut h)?, (2, 2, 0));
    assert!(act(&mut db, h.guest, Pack(Kit::Bank))?.is_some());
    assert_eq!(cases(&mut h)?, (2, 1, 0));
    assert!(act(&mut db, h.guest, OpenMordane)?.is_some());
    assert!(act(&mut db, h.guest, Pack(Kit::Pot))?.is_some());
    let at = now + Duration::from_secs(61);
    db.heartbeat_at(true, 3, at)?;
    let a = request(&db, h.resident, Depart);
    let b = request(&db, h.guest, Depart);
    db.interrupt_settlement = true;
    assert!(db.sail(h.resident, &crew, at, Some(a)).is_err());
    assert_eq!(cases(&mut h)?, (2, 2, 0));
    assert!(db.sail(h.guest, &crew, at, Some(b))?.is_some());
    assert!(db.sail(h.resident, &crew, at, Some(a))?.is_none());
    assert_eq!(cases(&mut h)?, (2, 1, 0));
    db.close(4)?;
    drop(db);
    let (mut db, s) = resume(&mut h)?;
    assert_eq!(s.fill, 0);
    assert_eq!(cases(&mut h)?, (2, 0, 0));
    assert!(db.fleet.ticket(h.resident).is_none());
    assert_eq!(db.fleet.position(&db.chart, h.guest).0, Port::Mordane);
    let ret = request(&db, h.guest, Return);
    assert!(
        db.sail(h.guest, &crew, Instant::now(), Some(ret))?
            .is_some()
    );
    db.close(5)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and loopback TCP"]
fn two_captains_keep_their_seats_through_32_64_and_128_arrivals() -> Result<()> {
    use common::orun::work::Tile::Cut;
    let (mut h, mut wire, mut t) = public_workshop()?;
    load_ports(&mut t);
    for y in [382, 383] {
        let p = |x| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
        t.stand(true, p(122));
        t.submit(true, work(p(124) - Vec3::unit_z(), Cut), Outcome::Excavated);
    }
    let ids = crowd::enroll(&mut h, &mut t.room, &t.state)?;
    let mut present = vec![h.resident, h.guest];
    let mut extra = Vec::new();
    for target in [32, 64, 128] {
        while present.len() < target {
            let id = ids[extra.len()];
            extra.push(wire.join(&mut t.state, &t.room, id, false)?);
            present.push(id);
            if present.len() % 16 == 0 {
                t.room.drain(&t.state, 41);
            }
        }
        sync(&mut t.room, &t.state, "active");
        assert_eq!(t.room.0.as_ref().unwrap().present.len(), target);
        let peers = &mut extra.iter_mut().collect::<Vec<_>>();
        publish(&mut t, peers, 0);
        match target {
            32 => {
                input(&t, &t.a, &present, Open)?;
                publish(&mut t, peers, 1);
                input(&t, &t.b, &present, OpenMordane)?;
                publish(&mut t, peers, 1);
            },
            64 => {
                for p in [&t.a, &t.b] {
                    input(&t, p, &present, Pack(Kit::Pot))?;
                }
                publish(&mut t, peers, 2);
            },
            _ => {
                forecast(&mut t, &present)?;
                for action in [Depart, Return] {
                    for p in [&t.a, &t.b] {
                        input(&t, p, &present, action)?;
                    }
                    publish(&mut t, peers, 2);
                    assert!(
                        peers
                            .iter()
                            .all(|p| p.chart.port == Port::Orun && p.chart.passage.is_none())
                    );
                    if action == Depart {
                        assert_eq!(
                            (t.a.chart.port, t.b.chart.port),
                            (Port::Pelagos, Port::Mordane)
                        );
                    } else {
                        assert_eq!((t.a.chart.port, t.b.chart.port), (Port::Orun, Port::Orun));
                    }
                }
            },
        }
        assert!(
            peers
                .iter()
                .all(|p| p.chart.port == Port::Orun && p.chart.passage.is_none())
        );
        if target < 128 {
            for captain in [&t.a, &t.b] {
                assert_eq!(captain.chart.passage.as_ref().unwrap().crew.len(), 1);
            }
        }
    }
    assert_eq!(cases(&mut h)?, (2, 0, 0));
    // Release the world lease before tearing down 128 independent TCP stacks.
    t.room.stop(60);
    assert_eq!(h.phase(), "idle");
    for p in extra {
        p.disconnect(&mut t.state);
    }
    t.stop();
    Ok(())
}
