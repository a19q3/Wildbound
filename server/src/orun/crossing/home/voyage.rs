//! Real campaign writers. Advance only the active-room clock.
use super::*;
use common_net::msg::orun::voyage::{
    self, Action, Action::*, Chart, Kit, Port, Request, Site, Station, TreadPlan, Walk,
};

fn four_seats(h: &mut Home) -> Result<[Uuid; 4]> {
    let fourth = Uuid::new_v4();
    h.db.execute(
        "INSERT INTO wb_player(id,network,account_lock) \
         VALUES($1::text::uuid,'testnet',uuid_send($1::text::uuid))",
        &[&fourth.to_string()],
    )?;
    h.db.execute(
        "INSERT INTO wb_member(campaign,player,seat,role) VALUES($1,$2::text::uuid,3,'visitor')",
        &[&h.profile.campaign, &fourth.to_string()],
    )?;
    Ok([h.admin, h.guest, h.resident, fourth])
}

fn op(
    db: &mut Ledger,
    s: &mut Snapshot,
    crew: &[Uuid],
    actor: Uuid,
    at: Instant,
    action: Action,
) -> Result<bool> {
    let req = Request {
        epoch: s.epoch,
        sequence: db.chart.sequence,
        package: voyage::package(),
        action,
    };
    let Some((next, chart)) = db.sail(actor, crew, at, Some(req))? else {
        return Ok(false);
    };
    assert_eq!(next.revision, s.revision + 1);
    assert_eq!(chart.sequence, req.sequence + 1);
    assert!(db.sail(actor, crew, at, Some(req))?.is_none());
    *s = next;
    Ok(true)
}

fn resume(h: &mut Home) -> Result<(Ledger, Snapshot)> {
    let instance = h.reserve()?;
    let (mut db, _) = Ledger::hosted(&h.dsn, &h.profile, h.admin, instance)?;
    db.heartbeat(true, 1)?;
    let s = db.resumed_garden()?.0;
    Ok((db, s))
}

fn cases(h: &mut Home) -> Result<(i64, i64, i64)> {
    let r = h.db.query_one(
        "SELECT count(*),count(held),count(*) FILTER(WHERE place='pelagos')
        FROM orun_kits WHERE campaign=$1",
        &[&h.profile.campaign],
    )?;
    Ok((r.get(0), r.get(1), r.get(2)))
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn four_cargo_cases_one_animal_and_one_fare_survive_a_missed_last_boat() -> Result<()> {
    let mut h = Home::new()?;
    let crew = four_seats(&mut h)?;
    let (mut db, mut s, d) = stable::founder(&mut h)?;
    assert_eq!(s.fill, 1);
    let now = Instant::now();
    assert!(!op(&mut db, &mut s, &crew, h.guest, now, Open)?);
    assert!(op(&mut db, &mut s, &crew, h.admin, now, Open)?);
    assert!(!op(
        &mut db,
        &mut s,
        &crew,
        h.admin,
        now,
        Pack(Kit::Sling(d.individual))
    )?);
    for p in crew {
        let kit = if p == h.guest {
            Kit::Sling(d.individual)
        } else {
            Kit::Pot
        };
        assert!(op(&mut db, &mut s, &crew, p, now, Pack(kit))?);
    }
    assert_eq!(cases(&mut h)?, (4, 4, 0));
    assert!(!op(&mut db, &mut s, &crew, h.admin, now, Depart)?);
    let at = now + Duration::from_secs(61);
    db.heartbeat_at(true, 2, at)?;
    assert!(!op(&mut db, &mut s, &crew[..3], h.admin, at, Depart)?);
    assert!(!op(&mut db, &mut s, &crew, h.resident, at, Depart)?);
    assert!(op(&mut db, &mut s, &crew, h.admin, at, Depart)?);
    assert_eq!(cases(&mut h)?, (4, 0, 4));
    assert_eq!(s.fill, 0);
    let manifest = db.chart.passage.clone().unwrap();
    assert_eq!(manifest.pet(), Some(d.individual));
    let dest = stable::target(h.guest)?;
    let ticket = stable::request(&mut h, d.individual, &dest)?;
    assert!(db.move_pulse()?.is_none());
    let denied: String =
        h.db.query_one(
            "SELECT reason FROM wb_transfer WHERE ticket=$1::text::uuid",
            &[&ticket],
        )?
        .get(0);
    assert_eq!(denied, "unavailable");
    assert!(!op(&mut db, &mut s, &crew, h.guest, at, Sample)?);
    assert!(op(&mut db, &mut s, &crew, h.admin, at, Latch)?);
    let at = at + Duration::from_secs(46);
    db.heartbeat_at(true, 3, at)?;
    assert!(!op(&mut db, &mut s, &crew, h.guest, at, Sample)?);
    assert!(op(&mut db, &mut s, &crew, h.resident, at, Latch)?);
    assert!(op(&mut db, &mut s, &crew, h.guest, at, Sample)?);
    assert!(!op(&mut db, &mut s, &crew, h.admin, at, Sample)?);
    assert!(!op(&mut db, &mut s, &crew, h.guest, at, Return)?);
    let serial = manifest.seat(h.guest).unwrap().cargo.unwrap();
    assert_eq!(db.chart.sample, Some(serial));
    let close = now + Duration::from_secs(1261);
    db.heartbeat_at(true, 4, close)?;
    assert!(!op(&mut db, &mut s, &crew, h.admin, close, Return)?);
    db.close(5)?;
    drop(db);
    let (mut db, mut s) = resume(&mut h)?;
    assert_eq!(db.chart.passage.as_ref(), Some(&manifest));
    assert_eq!(db.chart.port, Port::Pelagos);
    assert_eq!(db.chart.sample, Some(serial));
    assert_eq!(db.resumed_garden()?.1.individual, d.individual);
    let packet = Instant::now() + Duration::from_secs(31);
    db.heartbeat_at(true, 2, packet)?;
    assert!(op(
        &mut db,
        &mut s,
        &[h.resident],
        h.resident,
        packet,
        Return
    )?);
    assert_eq!(db.chart.port, Port::Orun);
    assert!(db.chart.filter && db.chart.passage.is_none());
    let wake = db.pump.survey.wake.unwrap();
    assert_eq!((wake.from, wake.encounter), (Port::Pelagos, manifest.encounter));
    assert_eq!((wake.revision, wake.ms), (s.revision, db.pump.ms));
    assert!(db.pump.can_fit_vane() && db.pump.sight.is_none());
    let mut slots = crew.map(|p| db.chart.index(p).unwrap());
    slots.sort_unstable();
    assert_eq!(slots, [0, 1, 2, 3]);
    assert_eq!(cases(&mut h)?, (4, 0, 0));
    let legs = h.db.query(
        "SELECT fare,sample_case FROM orun_passages WHERE campaign=$1 ORDER BY revision",
        &[&h.profile.campaign],
    )?;
    assert_eq!(legs.len(), 2);
    assert_eq!(legs[0].get::<_, i32>(0), 1);
    assert_eq!(legs[1].get::<_, i32>(0), 0);
    assert_eq!(legs[1].get::<_, String>(1), serial.to_string());
    db.close(3)?;
    drop(db);
    let (mut db, s) = resume(&mut h)?;
    assert!(db.chart.filter);
    assert_eq!(db.pump.survey.wake, Some(wake));
    assert_eq!(s.fill, 0);
    db.close(2)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn an_uncommitted_crossing_does_not_survive_a_missing_keeper_or_publisher() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, mut s, d) = stable::founder(&mut h)?;
    let crew = [h.admin, h.guest];
    let now = Instant::now();
    let req = Request {
        epoch: s.epoch,
        sequence: 0,
        action: Open,
        package: [0; 32],
    };
    assert!(db.sail(h.admin, &crew, now, Some(req))?.is_none());
    for pass in 0..2 {
        assert!(op(&mut db, &mut s, &crew, h.admin, now, Open)?);
        assert!(op(
            &mut db,
            &mut s,
            &crew,
            h.guest,
            now,
            Pack(Kit::Sling(d.individual))
        )?);
        if pass == 0 {
            assert!(db.reconcile_crew(h.admin, &[h.admin], now)?);
            assert_eq!(cases(&mut h)?, (1, 0, 0));
            s = db.resumed_garden()?.0;
        }
    }
    db.close(2)?;
    drop(db);
    let (mut db, mut s) = resume(&mut h)?;
    assert!(db.chart.passage.is_none());
    assert_eq!(cases(&mut h)?, (1, 0, 0));
    assert_eq!(s.fill, 1);
    let now = Instant::now();
    assert!(op(&mut db, &mut s, &crew, h.admin, now, Open)?);
    assert!(op(&mut db, &mut s, &crew, h.guest, now, Pack(Kit::Bank))?);
    assert!(op(&mut db, &mut s, &crew, h.admin, now, Pack(Kit::Pot))?);
    let at = now + Duration::from_secs(61);
    db.heartbeat_at(true, 2, at)?;
    assert!(op(&mut db, &mut s, &[h.admin], h.admin, at, Depart)?);
    assert!(!db.chart.allowed(h.guest));
    assert_eq!(cases(&mut h)?, (2, 0, 1));
    assert!(op(&mut db, &mut s, &[h.admin], h.admin, at, Return)?);
    assert!(!db.chart.filter);
    assert!(db.chart.allowed(h.guest));
    db.close(3)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn two_and_four_sockets_round_trip_when_the_home_chunks_unload() -> Result<()> {
    for count in [2, 4] {
        sockets(count, None)?;
    }
    Ok(())
}

fn materials(db: &mut Ledger, s: &mut Snapshot, host: Uuid) -> Result<()> {
    let recover = Intent::SetPlank { fitted: false };
    let dig = (125..128).map(|x| {
        Intent::Work(orun::work::Edit {
            pos: orun::world(Vec2::new(x, 383)).with_z(163),
            tile: orun::work::Tile::Cut,
        })
    });
    for intent in std::iter::once(recover).chain(dig) {
        *s = db
            .execute(
                host,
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
    assert_eq!((s.fill, s.logs), (3, 1));
    Ok(())
}

// Start at a real first landfall. Both time jumps use the publisher's
// normal heartbeat. No chart, stock balance or receipt is fabricated.
fn second_contact(db: &mut Ledger, s: &mut Snapshot, host: Uuid) -> Result<Instant> {
    let now = Instant::now();
    assert_eq!(db.dusk_rows(*s, 0), 1);
    assert_eq!(db.dusk_rows(*s, 1), 2);
    for action in [Open, Pack(Kit::Pot)] {
        assert!(op(db, s, &[host], host, now, action)?);
    }
    let at = now + Duration::from_secs(61);
    db.heartbeat_at(true, 2, at)?;
    assert!(!op(db, s, &[host], host, at, LoadDeck(true))?);
    for action in [Depart, Latch, Sample, Return] {
        assert!(op(db, s, &[host], host, at, action)?);
    }
    assert_eq!(db.dusk_rows(*s, 0), 2);
    assert_eq!(db.chart.screen.unwrap().encounter, 1);
    assert_eq!(db.chart.plan.unwrap().author, host);
    materials(db, s, host)?;
    let next = at + Duration::from_secs(1500);
    db.heartbeat_at(true, 3, next)?;
    Ok(next)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn a_missed_boat_settles_only_the_cargo_actually_recovered() -> Result<()> {
    for end in [Site::Salvaged, Site::Installed, Site::Empty] {
        let mut h = Home::new()?;
        let crew = four_seats(&mut h)?;
        let (mut db, mut s, d) = stable::founder(&mut h)?;
        let at = second_contact(&mut db, &mut s, h.admin)?;
        let source = db.chart.screen;
        let plan = db.chart.plan;
        assert!(op(&mut db, &mut s, &crew, h.admin, at, Open)?);
        assert!(!op(&mut db, &mut s, &crew, h.guest, at, LoadDeck(true))?);
        for keeper in crew {
            let kit = if keeper == h.guest {
                Kit::Sling(d.individual)
            } else {
                Kit::Pot
            };
            assert!(op(&mut db, &mut s, &crew, keeper, at, Pack(kit))?);
        }
        for action in [LoadDeck(true), LoadDeck(false), LoadDeck(true)] {
            assert!(op(&mut db, &mut s, &crew, h.admin, at, action)?);
            assert_eq!((s.fill, s.logs), (3, 1));
        }
        db.interrupt_settlement = true;
        assert!(op(&mut db, &mut s, &crew, h.admin, at, Depart).is_err());
        assert_eq!(db.resumed_garden()?.0.fill, 3);
        assert!(op(&mut db, &mut s, &crew, h.admin, at, Depart)?);
        assert_eq!((s.fill, s.logs), (0, 0));
        assert_eq!(db.chart.walk(), Walk::Flooded);
        assert_eq!(db.chart.passage.as_ref().unwrap().deck, plan);
        let hold = |h: &mut Home| -> Result<i64> {
            Ok(h.db
                .query_one(
                    "SELECT passage_hold FROM orun_stock WHERE campaign=$1 AND item='fill'",
                    &[&h.profile.campaign],
                )?
                .get(0))
        };
        assert_eq!(hold(&mut h)?, 2);
        let aboard = &crew[1..];
        assert!(!op(&mut db, &mut s, aboard, h.admin, at, FitDeck(true))?);
        if end != Site::Empty {
            for install in [true, false] {
                if !install && end == Site::Installed {
                    break;
                }
                db.interrupt_settlement = true;
                assert!(op(&mut db, &mut s, aboard, h.guest, at, FitDeck(install)).is_err());
                assert!(op(&mut db, &mut s, aboard, h.guest, at, FitDeck(install))?);
                assert!(!op(
                    &mut db,
                    &mut s,
                    aboard,
                    h.resident,
                    at,
                    FitDeck(install)
                )?);
            }
        }
        assert_eq!(db.chart.site, end);
        assert!(op(&mut db, &mut s, aboard, h.guest, at, Latch)?);
        assert!(op(&mut db, &mut s, aboard, h.resident, at, Sample)?);
        let closing = at + Duration::from_secs(1200);
        db.heartbeat_at(true, 4, closing)?;
        assert!(!op(
            &mut db,
            &mut s,
            aboard,
            h.guest,
            closing,
            FitDeck(end == Site::Empty)
        )?);
        assert!(!op(&mut db, &mut s, aboard, h.resident, closing, Return)?);
        let chart = db.chart.clone();
        db.close(5)?;
        drop(db);
        let (mut db, mut s) = resume(&mut h)?;
        assert_eq!(db.chart, chart);
        assert_eq!(cases(&mut h)?, (4, 0, 4));
        let packet = Instant::now() + Duration::from_secs(31);
        db.heartbeat_at(true, 2, packet)?;
        db.interrupt_settlement = true;
        assert!(op(&mut db, &mut s, &[h.resident], h.resident, packet, Return).is_err());
        assert_eq!(hold(&mut h)?, 2);
        assert_eq!(cases(&mut h)?, (4, 0, 4));
        assert!(op(
            &mut db,
            &mut s,
            &[h.resident],
            h.resident,
            packet,
            Return
        )?);
        assert!(!op(
            &mut db,
            &mut s,
            &[h.resident],
            h.resident,
            packet,
            Return
        )?);
        assert_eq!(hold(&mut h)?, 0);
        assert_eq!(cases(&mut h)?, (4, 0, 0));
        assert_eq!(db.chart.returning.len(), 4);
        assert_eq!(db.chart.site, Site::Empty);
        assert_eq!(db.chart.walk(), Walk::Original);
        assert_eq!(db.resumed_garden()?.1.individual, d.individual);
        db.close(3)?;
        drop(db);
        let (mut db, s) = resume(&mut h)?;
        let (stock, receipt) = match end {
            Site::Empty => ((2, 1), "unused"),
            Site::Installed => ((0, 0), "left"),
            Site::Salvaged => ((2, 1), "salvaged"),
        };
        assert_eq!((s.fill, s.logs), stock);
        assert_eq!(db.chart.plan, plan);
        assert_eq!(db.chart.screen, source);
        assert_eq!(db.dusk_rows(s, 0), 2);
        let legs = h.db.query(
            "SELECT deck,fare FROM orun_passages WHERE campaign=$1 ORDER BY revision",
            &[&h.profile.campaign],
        )?;
        assert_eq!(legs.len(), 4);
        assert_eq!(legs[2].get::<_, &str>(0), "packed");
        assert_eq!(legs[3].get::<_, &str>(0), receipt);
        assert_eq!(legs.iter().map(|r| r.get::<_, i32>(1)).sum::<i32>(), 2);
        db.close(2)?;
    }
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn an_unknown_landing_cannot_resume() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, mut s, _) = stable::founder(&mut h)?;
    let host = h.admin;
    let start = Instant::now();
    assert!(op(&mut db, &mut s, &[host], host, start, Open)?);
    let at = start + Duration::from_secs(61);
    db.heartbeat_at(true, 2, at)?;
    for action in [Pack(Kit::Pot), Depart, Latch, Sample] {
        assert!(op(&mut db, &mut s, &[host], host, at, action)?);
    }
    let mut old = db.chart.clone();
    db.close(3)?;
    drop(db);
    old.passage.as_mut().unwrap().packages[1] = [0;32];
    let data = serde_json::to_value(old)?;
    h.db.execute("UPDATE orun_rooms SET chart=$2 WHERE campaign=$1", &[
        &h.profile.campaign,
        &data.to_string(),
    ])?;
    h.db.execute("UPDATE orun_passages SET manifest=$2 WHERE campaign=$1", &[
        &h.profile.campaign,
        &data["passage"].to_string(),
    ])?;
    assert!(resume(&mut h).is_err());
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn three_sockets_share_a_fish_run_across_the_chunk_seam() -> Result<()> { sockets(3, None) }

mod span;
mod fleet;
pub(super) use fleet::shared_board;

fn sockets(count: usize, choice: Option<voyage::furnace::Choice>) -> Result<()> {
    socket_trial(count, choice, false)
}

fn socket_trial(count: usize, choice: Option<voyage::furnace::Choice>, workshop: bool) -> Result<()> {
    use voyage::furnace::Choice;
    let furnace = choice.is_some();
    use common::comp::{ForceUpdate, Vel};
    let mut h = Home::new()?;
    let crew = &four_seats(&mut h)?[..count];
    let (mut db, mut s, _) = stable::founder(&mut h)?;
    let mut crossing = None;
    if count == 3 {
        let at = second_contact(&mut db, &mut s, h.admin)?;
        db.heartbeat_at(true, 4, at + Duration::from_millis(voyage::INTERVAL as u64))?;
        db.close(5)?;
    } else if count == 4 {
        let at = second_contact(&mut db, &mut s, h.admin)?;
        if workshop { crossing = Some(span::supply(&mut db, &mut s, h.admin, at)?); }
        db.close(10)?;
    } else {
        let at = Instant::now();
        assert!(op(&mut db, &mut s, &[h.admin], h.admin, at, Open)?);
        assert!(op(&mut db, &mut s, &[h.admin], h.admin, at, Cancel)?);
        db.heartbeat_at(true, 2, at + Duration::from_secs(61))?;
        db.close(3)?;
    }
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
    let board = crate::orun::voyage::key();
    let mut dock = district::generate(board, Default::default()).unwrap();
    district::restore(board, &mut dock, room.overlay());
    room.restore_plate(board, &mut dock);
    state.insert_chunk(board, Arc::new(dock));
    let host = wire.join(&mut state, &room, h.admin, true)?;
    wait_for("pump ready", || {
        room.drain(&state, 9);
        state.apply_terrain_changes(|_, _| {});
        room.publish(&state, 9);
        room.0.as_ref()?.live().then_some(())
    });
    let mut peers = vec![host];
    for &id in &crew[1..] {
        peers.push(wire.join(&mut state, &room, id, false)?);
    }
    sync(&mut room, &state, "active");
    for p in &mut peers {
        p.synced(&room);
        assert_ne!(p.chart, Chart::default());
        state
            .ecs()
            .write_storage::<Vel>()
            .insert(p.entity, Vel::zero())
            .unwrap();
        state
            .ecs()
            .write_storage::<ForceUpdate>()
            .insert(p.entity, ForceUpdate::default())
            .unwrap();
    }
    let mut steps = vec![(0, if furnace { OpenMordane } else { Open })];
    for idx in 0..count {
        steps.push((idx, Pack(Kit::Pot)));
    }
    if let Some(choice) = choice {
        steps.extend([(0, Depart), (0, Chip), (1, Finish(choice)), (0, Return)]);
    } else if count == 3 {
        steps.extend([
            (0, Depart),
            (0, Latch),
            (1, SetIntake(voyage::Branch::Fish)),
            (2, Sample),
            (0, Return),
        ]);
    } else if count == 4 {
        steps.extend([
            (0, crossing.map_or(LoadDeck(true), LoadSpan)),
            (0, Depart),
            (1, FitDeck(true)),
            (0, FollowInk),
            (2, ReadInk),
            (1, EastLatch),
            (3, Sample),
            (2, FitDeck(false)),
            (0, Return),
        ]);
    } else {
        steps.extend([(0, Depart), (0, Latch), (1, Scrape(voyage::SaltUse::Study)), (0, Sample), (0, Return)]);
    }
    let mine_keys = || world::mordane::face_cells(voyage::furnace::Face::Crust)
        .map(|(p, _)| p.xy().wpos_to_cpos()).collect::<std::collections::HashSet<_>>();
    let mut snapshots = Vec::new();
    for (idx, action) in steps {
        if matches!(action, Finish(Choice::Vent)) || action == Return && choice == Some(Choice::Vent) {
            // A voyage can move the clock between two heartbeat samples.
            // Get a fresh anchor before advancing to the double strike.
            for anchor in [true, false] {
                let r = room.0.as_mut().unwrap();
                r.scripted_pulse = true;
                let (tx, rx) = std::sync::mpsc::sync_channel(1);
                r.pulse += if anchor { Duration::from_secs(3) } else {
                    Duration::from_millis((2300 - r.pump.ms).rem_euclid(3000) as u64)
                };
                r.jobs.send(crate::orun::worker::Job::Heartbeat {
                    caravan: None,
                    weather: None,
                    feet: Default::default(),
                    crew: crew.to_vec(), connection: r.connection, present: Vec::new(), tick: 10, sent: r.pulse,
                }).unwrap();
                r.jobs.send(crate::orun::worker::Job::Flush(tx)).unwrap();
                rx.recv_timeout(Duration::from_secs(5))?;
                room.drain(&state, 10);
                state.apply_terrain_changes(|_, _| {});
                room.publish(&state, 10);
            }
            let r = room.0.as_ref().unwrap();
            assert_eq!(voyage::furnace::beat(r.pump.ms), 3);
            if action == Return {
                use common_net::msg::orun::{dew::Talk, nursery::Care, temper};
                let p = &mut peers[1];
                let dew = r.dew.unwrap();
                let task = dew.family.unwrap().kiln.bond(&r.chart, r.pump.ms, crew[1]).unwrap();
                let request = Talk {
                    id: Uuid::new_v4(), individual: temper::identity(&h.profile.campaign),
                    epoch: r.state.epoch, sequence: dew.sequence,
                    install: None, care: Some(Care::Temper(task)),
                };
                p.game.send(ClientGeneral::OrunDew(request))?;
                let mut clients = state.ecs().write_storage::<Client>();
                let c = clients.get_mut(p.entity).unwrap();
                let ClientGeneral::OrunDew(req) = wait_for("vent invitation", || c.recv(2).unwrap())
                else { panic!("wrong stream") };
                drop(clients);
                assert_eq!(request, req);
                room.talk(p.entity, crew[1], Station::Vent.pos(), &state.terrain(), req, &[]);
                wait_for("invitation", || {
                    room.drain(&state, 11);
                    state.apply_terrain_changes(|_, _| {});
                    room.publish(&state, 11);
                    room.0.as_ref()?.dew?.family?.kiln.smith
                });
                for peer in &mut peers {
                    peer.synced(&room);
                    let smith = peer.dew.unwrap().family.unwrap().kiln.smith.unwrap();
                    assert_eq!(smith.id, request.individual);
                    assert_eq!(smith.aboard, peer.chart.passage.as_ref().map(|p|p.id));
                }
            }
        }
        if action == ReadInk {
            // Follow the same active clock as a live publisher. No sleep or
            // mock survey. The receivers remain on opposite sides of the gap.
            let r = room.0.as_mut().unwrap();
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            r.pulse = Instant::now() + Duration::from_millis(voyage::TRAIL_MS as u64 + 500);
            r.jobs.send(crate::orun::worker::Job::Heartbeat {
                caravan: None,
                weather: None,
                feet: Default::default(),
                crew: crew.to_vec(), connection: r.connection, present: Vec::new(), tick: 10, sent: r.pulse,
            }).unwrap();
            r.jobs.send(crate::orun::worker::Job::Flush(tx)).unwrap();
            rx.recv_timeout(Duration::from_secs(5))?;
            room.drain(&state, 10);
            state.apply_terrain_changes(|_, _| {});
            room.publish(&state, 10);
        }
        let (p, actor) = (&mut peers[idx], crew[idx]);
        let pos = action.station(p.chart.port).pos();
        state
            .ecs()
            .write_storage::<Pos>()
            .get_mut(p.entity)
            .unwrap()
            .0 = pos;
        let request = Request {
            epoch: p.snapshot.unwrap().epoch,
            sequence: p.chart.sequence,
            action,
            package: voyage::package(),
        };
        p.game.send(ClientGeneral::OrunVoyage(request))?;
        let mut clients = state.ecs().write_storage::<Client>();
        let c = clients.get_mut(p.entity).unwrap();
        let ClientGeneral::OrunVoyage(req) = wait_for("passage request", || c.recv(2).unwrap())
        else {
            panic!("wrong stream")
        };
        drop(clients);
        assert_eq!(request, req);
        if action == Open {
            room.voyage(actor, orun::trunk(), &state.terrain(), crew, &[], req);
            let mut bad = req;
            bad.package = [0; 32];
            room.voyage(actor, pos, &state.terrain(), crew, &[], bad);
        }
        assert!(room.admitted(actor));
        assert!(room.0.as_ref().unwrap().live());
        assert_eq!(
            room.0.as_ref().unwrap().chart.at(pos),
            Some(action.station(p.chart.port))
        );
        assert!(
            !state
                .terrain()
                .get((pos + Vec3::unit_z()).as_::<i32>())
                .unwrap()
                .is_solid()
        );
        if matches!(action, FollowInk | ReadInk | EastLatch) {
            let opposite = if action == FollowInk { Station::East } else { Station::Pier };
            assert!(!room.voyage(actor, opposite.pos(), &state.terrain(), crew, &[], req));
            let key = opposite.pos().xy().as_::<i32>().wpos_to_cpos();
            let far = state.terrain().get_key_arc_real(key).unwrap().clone();
            assert!(state.remove_chunk(key));
            assert!(!room.voyage(actor, pos, &state.terrain(), crew, &[], req));
            state.insert_chunk(key, far);
        }
        if matches!(action, Chip | Finish(_)) {
            assert!(!room.voyage(actor, Station::Jetty.pos(), &state.terrain(), crew, &[], req));
            let q = pos.floor().as_::<i32>() + Vec3::new(0,3,1);
            let seam = *state.terrain().get(q).unwrap();
            state.set_block(q, common::terrain::Block::empty());
            state.apply_terrain_changes(|_, _| {});
            assert!(!room.voyage(actor, pos, &state.terrain(), crew, &[], req));
            state.set_block(q, seam);
            state.apply_terrain_changes(|_, _| {});
        }
        if let Scrape(_) = action {
            assert!(!room.voyage(actor, Station::Latch.pos(), &state.terrain(), crew, &[], req));
            let q = voyage::delta(7, 22).as_::<i32>() - Vec3::unit_z();
            let water = *state.terrain().get(q).unwrap();
            state.set_block(q, common::terrain::Block::empty());
            state.apply_terrain_changes(|_, _| {});
            assert!(!room.voyage(actor, pos, &state.terrain(), crew, &[], req));
            state.set_block(q, water);
            state.apply_terrain_changes(|_, _| {});
        }
        if matches!(action, FitDeck(_)) {
            assert!(!room.voyage(
                actor,
                pos,
                &state.terrain(),
                crew,
                &[if workshop {voyage::delta(15, 19)+Vec3::unit_z()} else {voyage::delta(15, 18)}],
                req
            ));
            if workshop && action == FitDeck(true) {
                let bed = voyage::Crossing::centre() - Vec3::unit_z() * 4;
                let sand = *state.terrain().get(bed).unwrap();
                state.set_block(bed, common::terrain::Block::empty());
                state.apply_terrain_changes(|_, _| {});
                assert!(!room.voyage(actor, pos, &state.terrain(), crew, &[], req));
                state.set_block(bed, sand);
                state.apply_terrain_changes(|_, _| {});
            }
            let key = TreadPlan::cells().last().unwrap().xy().wpos_to_cpos();
            let far = state.terrain().get_key_arc_real(key).unwrap().clone();
            assert!(state.remove_chunk(key));
            assert!(!room.voyage(actor, pos, &state.terrain(), crew, &[], req));
            state.insert_chunk(key, far);
        }
        assert!(room.voyage(actor, pos, &state.terrain(), crew, &[], req));
        wait_for(&format!("{action:?}"), || {
            room.drain(&state, 11);
            state.apply_terrain_changes(|_, _| {});
            room.publish(&state, 11);
            let r = room.0.as_ref()?;
            (r.live() && r.chart.sequence == req.sequence + 1).then_some(())
        });
        if workshop && matches!(action, Depart | FitDeck(_)) {
            snapshots.push(room.0.as_ref().unwrap().chart.clone());
        }
        if action == Depart {
            for k in seam().into_iter().chain([board]) {
                state.remove_chunk(k);
            }
            let keys = if furnace {
                let mut keys = mine_keys();
                keys.insert(Station::Jetty.pos().xy().as_::<i32>().wpos_to_cpos());
                keys
            } else {
                [Station::Ferry.pos(), Station::Latch.pos(), Station::Nursery.pos(), voyage::delta(16, 8)]
                    .map(|pos| pos.xy().as_::<i32>().wpos_to_cpos()).into_iter().collect()
            };
            for k in keys {
                let mut chunk = if furnace { world::mordane::generate(k) } else { world::pelagos::generate(k) };
                assert!(room.tracks(k));
                room.restore_plate(k, &mut chunk);
                state.insert_chunk(k, Arc::new(chunk));
            }
            room.publish(&state, 12);
        }
        if matches!(action, Depart | Return) {
            state.ecs_mut().insert(room);
            crate::orun::constrain_keepers(state.ecs());
            room = state.ecs_mut().remove::<Room>().unwrap();
            let chart = &room.0.as_ref().unwrap().chart;
            let positions = state.ecs().read_storage::<Pos>();
            for (p, id) in peers.iter().zip(crew) {
                let berth = chart.port.landing(chart.index(*id).unwrap());
                assert_eq!(positions.get(p.entity).unwrap().0, berth);
            }
        }
        for p in &mut peers {
            p.synced(&room);
            assert_eq!(p.chart, room.0.as_ref().unwrap().chart);
            if p.chart.port == Port::Mordane {
                for key in mine_keys() {
                    let chunk = SerializedTerrainChunk::via_heuristic(state.terrain().get_key_real(key).unwrap(), false);
                    p.transfer(&state, ServerGeneral::TerrainChunkUpdate { key, chunk: Ok(chunk) });
                }
                for (cell, b) in world::mordane::face_cells(p.chart.face()) {
                    assert_eq!(p.view.get(cell).unwrap().kind(), b.kind(), "{cell:?}");
                }
            }
            if p.chart.port == Port::Pelagos {
                let mut posts = vec![Station::Latch.pos(), Station::Nursery.pos()];
                if count == 3 {
                    posts.extend([Station::Intake.pos(), voyage::delta(16, 8)]);
                }
                for pos in posts {
                    let key = pos.xy().as_::<i32>().wpos_to_cpos();
                    let chunk = SerializedTerrainChunk::via_heuristic(
                        state.terrain().get_key_real(key).unwrap(),
                        false,
                    );
                    p.transfer(&state, ServerGeneral::TerrainChunkUpdate {
                        key,
                        chunk: Ok(chunk),
                    });
                }
                let flow = p.chart.flowing(room.0.as_ref().unwrap().pump.ms);
                for (cell, b) in world::pelagos::channel(flow, p.chart.sample.is_some()) {
                    assert_eq!(p.view.get(cell).unwrap().kind(), b.kind());
                }
                if count == 3 {
                    let intake = if matches!(action, Depart | Latch) {
                        voyage::Intake::Exposed
                    } else {
                        voyage::Intake::Set(voyage::Branch::Fish)
                    };
                    assert_eq!(p.chart.intake(), intake);
                    for (cell, b) in world::pelagos::intake_cells(intake) {
                        assert_eq!(p.view.get(cell).unwrap().kind(), b.kind(), "{cell:?}");
                    }
                }
                if count == 4 {
                    let bridged = matches!(action, FitDeck(true) | FollowInk | ReadInk | EastLatch | Sample);
                    if let Some(span) = crossing {
                        assert_eq!(p.chart.installed_span(), bridged.then_some(span));
                        for e in span.layout().unwrap().parts {
                            assert_eq!(p.view.get(e.pos).unwrap().is_solid(), bridged, "{action:?} {e:?}");
                        }
                        continue;
                    }
                    for cell in TreadPlan::cells().into_iter().chain([TreadPlan::pier()]) {
                        assert_eq!(p.view.get(cell).unwrap().is_solid(), bridged);
                    }
                }
            }
        }
    }
    if choice == Some(Choice::Vent) {
        for p in &peers {
            let smith = p.dew.unwrap().family.unwrap().kiln.smith.unwrap();
            assert!(p.chart.tools.timing && smith.aboard.is_none() && smith.keeper == crew[1]);
        }
    } else if furnace {
        assert!(peers.iter().all(|p| p.chart.tools.collar && !p.chart.filter && p.chart.first_landing.is_none()));
    } else {
        assert!(peers.iter().all(|p| p.chart.filter));
    }
    if count == 2 && !furnace {
        for p in &peers {
            let lesson = p.chart.lesson.unwrap();
            assert_eq!((lesson.keeper, lesson.choice), (crew[1], voyage::SaltUse::Study));
            assert_eq!(lesson.voyage, p.chart.screen.unwrap().voyage);
        }
    }
    if count == 4 {
        for p in &peers {
            let ink = p.chart.ink.unwrap();
            assert_eq!((ink.west, ink.reading.unwrap().east), (crew[0], crew[2]));
        }
    }
    if count == 3 {
        for peer in &peers {
            let mark = peer.chart.sounding.unwrap();
            assert_eq!((mark.keeper, mark.result), (crew[1], voyage::Yield::Shoal));
            assert!(peer.chart.fish_run(4));
        }
    }
    if workshop && let Some(dir) = std::env::var_os("ORUN_VOYAGE_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(std::path::Path::new(&dir).join("span.ron"), ron::to_string(&snapshots)?)?;
    }
    assert_eq!(cases(&mut h)?, (count as i64, 0, 0));
    room.stop(12);
    for p in peers {
        p.disconnect(&mut state);
    }
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn solo_approval_expires_on_grace_and_a_torn_departure_costs_nothing() -> Result<()> {
    let mut h = Home::new()?;
    let host = h.admin;
    h.profile = common_net::msg::orun_profile(common_net::msg::orun::solo_campaign(host));
    let (mut db, mut s) = Ledger::open(&h.dsn, &h.profile, host)?;
    let start = Instant::now();
    s.epoch = db.heartbeat_at(true, 1, start)?.0;
    let dig = orun::work::Edit {
        pos: orun::world(Vec2::new(124, 383)).with_z(163),
        tile: orun::work::Tile::Cut,
    };
    s = db
        .execute(
            host,
            s.epoch,
            Command {
                id: Uuid::new_v4(),
                expected: s.revision,
                intent: Intent::Work(dig),
            },
            None,
        )?
        .0;
    assert_eq!(s.fill, 1);
    let at = |sec| start + Duration::from_secs(sec);
    assert!(op(&mut db, &mut s, &[host], host, start, Open)?);
    assert!(op(&mut db, &mut s, &[host], host, start, Pack(Kit::Pot))?);
    db.heartbeat_at(false, 2, at(20))?;
    assert!(db.reconcile_crew(host, &[], at(20))?);
    let frozen = db.pump.ms;
    db.heartbeat_at(false, 3, at(200))?;
    assert_eq!(db.pump.ms, frozen);
    s = db.resumed_garden()?.0;
    assert!(!op(&mut db, &mut s, &[host], host, at(200), Open)?);
    db.heartbeat_at(true, 4, at(201))?;
    assert_eq!(db.pump.ms, frozen);
    assert!(op(&mut db, &mut s, &[host], host, at(201), Open)?);
    assert!(op(&mut db, &mut s, &[host], host, at(201), Pack(Kit::Pot))?);
    assert!(!op(&mut db, &mut s, &[host], host, at(201), Depart)?);
    db.heartbeat_at(true, 5, at(242))?;
    db.interrupt_settlement = true;
    assert!(op(&mut db, &mut s, &[host], host, at(242), Depart).is_err());
    assert!(db.pump.survey.wake.is_none());
    assert_eq!(cases(&mut h)?, (1, 1, 0));
    assert_eq!(db.resumed_garden()?.0.fill, 1);
    drop(db);
    let (mut db, mut s) = Ledger::open(&h.dsn, &h.profile, host)?;
    s.epoch = db.heartbeat(true, 6)?.0;
    let now = Instant::now();
    assert!(db.chart.passage.is_none());
    assert_eq!(cases(&mut h)?, (1, 0, 0));
    for action in [Open, Pack(Kit::Pot), Depart, Latch, Sample, Return] {
        assert!(
            op(&mut db, &mut s, &[host], host, now, action)?,
            "{action:?}"
        );
    }
    assert!(db.chart.filter);
    assert_eq!(db.pump.survey.wake.unwrap().encounter, 1);
    assert_eq!(s.fill, 0);
    assert_eq!(cases(&mut h)?, (1, 0, 0));
    for intent in [Intent::FellOrchardTree, Intent::SetPlank { fitted: true }] {
        s = db
            .execute(
                host,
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
    materials(&mut db, &mut s, host)?;
    let next = now + Duration::from_secs(1500);
    db.heartbeat_at(true, 7, next)?;
    for action in [
        Open,
        Pack(Kit::Pot),
        LoadDeck(true),
        Depart,
        FitDeck(true),
        Latch,
        Sample,
        FitDeck(false),
        Return,
    ] {
        assert!(
            op(&mut db, &mut s, &[host], host, next, action)?,
            "{action:?}"
        );
    }
    assert_eq!((s.fill, s.logs), (2, 1));
    assert_eq!(db.chart.screen.unwrap().encounter, 1);
    assert_eq!(db.pump.survey.wake.unwrap().encounter, 2);
    assert_eq!(cases(&mut h)?, (1, 0, 0));
    db.close(8)
}

#[test]
fn destination_prediction_moves_each_body_once_then_allows_walking() {
    use common::comp::Vel;
    for seat in 0..4 {
        let mut p = Pos(Port::Orun.landing(seat));
        let mut v = Vel(Vec3::unit_z());
        for port in [Port::Pelagos, Port::Orun] {
            assert!(port.constrain(seat, &mut p, &mut v));
            assert_eq!(p.0, port.landing(seat));
            assert_eq!(v.0, Vec3::zero());
            p.0.y += 0.25;
            assert!(!port.constrain(seat, &mut p, &mut v));
        }
    }
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn the_twin_arch_valve_belongs_to_the_tide_and_the_return_carries_its_effect() -> Result<()> {
    use voyage::{Branch::*, Intake, Yield};
    for (branch, rescue) in [(Fish, true), (Draw, true), (Draw, false)] {
        let mut h = Home::new()?;
        let host = h.admin;
        let crew = [host, h.guest];
        let (mut db, mut s, _) = stable::founder(&mut h)?;
        let at = second_contact(&mut db, &mut s, host)?;
        let first = db.chart.screen;
        let d = db.resumed_garden()?.1;
        let install = common_net::msg::orun::dew::Talk {
            id: Uuid::new_v4(),
            individual: d.individual,
            epoch: s.epoch,
            sequence: d.sequence,
            install: Some(true),
            care: None,
        };
        s = db.handle_carrier(s, host, install, true)?.1.unwrap().0;
        assert_eq!(db.resumed_garden()?.1.cistern, Some(0));
        let sail = |db: &mut Ledger, s: &mut Snapshot, at| -> Result<()> {
            for (who, a) in [
                (host, Open),
                (host, Pack(Kit::Pot)),
                (crew[1], Pack(Kit::Pot)),
                (host, Depart),
            ] {
                assert!(op(db, s, &crew, who, at, a)?);
            }
            Ok(())
        };
        // A missed flood still uncovers the old masonry at the next ebb.
        let at = at + Duration::from_millis(voyage::INTERVAL as u64);
        db.heartbeat_at(true, 4, at)?;
        sail(&mut db, &mut s, at)?;
        assert_eq!(db.chart.intake(), Intake::Exposed);
        let set = SetIntake(branch);
        assert!(!op(&mut db, &mut s, &crew, host, at, set)?);
        assert!(op(&mut db, &mut s, &crew, host, at, Latch)?);
        let until = db.chart.latch_until.unwrap();
        db.interrupt_settlement = true;
        assert!(op(&mut db, &mut s, &crew, host, at, set).is_err());
        assert!(db.chart.sounding.is_none());
        assert!(op(&mut db, &mut s, &crew, h.guest, at, set)?);
        let mark = db.chart.sounding.unwrap();
        assert_eq!(
            (mark.encounter, mark.keeper, mark.result),
            (3, h.guest, Yield::Aboard)
        );
        assert_eq!(
            db.chart.latch_until,
            Some(until + if branch == Fish { voyage::FLOW } else { 0 })
        );
        db.close(5)?;
        drop(db);
        let (mut db, mut s) = resume(&mut h)?;
        assert_eq!(db.chart.sounding, Some(mark));
        assert_eq!(db.chart.intake(), Intake::Set(branch));
        let at = Instant::now();
        for choice in [Fish, Draw] {
            assert!(!op(&mut db, &mut s, &crew, host, at, SetIntake(choice))?);
        }
        if rescue {
            assert!(op(&mut db, &mut s, &crew, host, at, Sample)?);
        }
        db.interrupt_settlement = true;
        assert!(op(&mut db, &mut s, &crew, host, at, Return).is_err());
        assert_eq!(db.resumed_garden()?.1.cistern, Some(0));
        assert!(op(&mut db, &mut s, &crew, host, at, Return)?);
        let expected = if !rescue {
            Yield::Lost
        } else if branch == Fish {
            Yield::Shoal
        } else {
            Yield::Stored
        };
        assert_eq!(db.chart.sounding.unwrap().result, expected);
        assert_eq!(db.chart.screen, first);
        db.close(2)?;
        drop(db);
        let (mut db, mut s) = resume(&mut h)?;
        let units = u8::from(expected == Yield::Stored);
        assert_eq!(db.resumed_garden()?.1.cistern, Some(units));
        let now = Instant::now();
        sail(&mut db, &mut s, now)?;
        assert!(op(&mut db, &mut s, &crew, host, now, Latch)?);
        assert!(!op(&mut db, &mut s, &crew, host, now, set)?);
        assert!(op(&mut db, &mut s, &crew, host, now, Sample)?);
        assert!(op(&mut db, &mut s, &crew, host, now, Return)?);
        assert_eq!(db.resumed_garden()?.1.cistern, Some(units));
        let flood = now + Duration::from_millis(voyage::INTERVAL as u64);
        db.heartbeat_at(true, 2, flood)?;
        sail(&mut db, &mut s, flood)?;
        assert_eq!(db.chart.intake(), Intake::Hidden);
        assert!(op(&mut db, &mut s, &crew, h.guest, flood, FollowInk)?);
        let flood = flood + Duration::from_millis(voyage::TRAIL_MS as u64);
        assert!(op(&mut db, &mut s, &crew, host, flood, ReadInk)?);
        assert!(op(&mut db, &mut s, &crew, h.guest, flood, EastLatch)?);
        let line = db.chart.ink.unwrap().reading.unwrap();
        let window = if branch == Fish { 2 * voyage::FLOW } else { voyage::FLOW };
        assert_eq!(db.chart.latch_until, Some(line.active_ms + window));
        assert!(!op(&mut db, &mut s, &crew, host, flood, Latch)?);
        assert!(!op(&mut db, &mut s, &crew, host, flood, set)?);
        let later = flood + Duration::from_secs(55);
        db.heartbeat_at(true, 3, later)?;
        assert_eq!(
            op(&mut db, &mut s, &crew, host, later, Sample)?,
            branch == Fish
        );
        assert!(op(&mut db, &mut s, &crew, host, later, Return)?);
        assert_eq!(s.fill, 0);
        db.close(4)?;
    }
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn ink_crossing_survives_a_restart_and_only_powers_the_high_water_pull() -> Result<()> {
    use voyage::{Shore, TRAIL_MS, INTERVAL};
    let mut h = Home::new()?;
    let a = h.admin;
    let (mut db, mut s, _) = stable::founder(&mut h)?;
    let at = second_contact(&mut db, &mut s, a)?;
    let call = |db: &mut Ledger, s: &mut Snapshot, now, action| op(db, s, &[a], a, now, action);
    let sail = |db: &mut Ledger, s: &mut Snapshot, now| -> Result<()> {
        for action in [Open, Pack(Kit::Pot), Depart] {
            assert!(call(db, s, now, action)?);
        }
        Ok(())
    };
    sail(&mut db, &mut s, at)?;
    assert_eq!(db.chart.shore(db.pump.ms), Some(Shore::West));
    assert!(!call(&mut db, &mut s, at, EastLatch)?);
    assert!(!call(&mut db, &mut s, at, ReadInk)?);
    db.interrupt_settlement = true;
    assert!(call(&mut db, &mut s, at, FollowInk).is_err());
    assert_eq!(db.chart.ink, None);
    assert!(call(&mut db, &mut s, at, FollowInk)?);
    assert!(!call(&mut db, &mut s, at, FollowInk)?);
    let start = db.chart.ink.unwrap();
    assert!(!call(&mut db, &mut s, at + Duration::from_millis(TRAIL_MS as u64 - 1), ReadInk)?);
    db.heartbeat_at(true, 4, at + Duration::from_secs(3))?;
    db.close(5)?;
    drop(db);
    let (mut db, mut s) = resume(&mut h)?;
    assert_eq!(db.chart.ink, Some(start));
    assert!(matches!(db.chart.shore(db.pump.ms), Some(Shore::Crossing(_))));
    let now = Instant::now() + Duration::from_secs(6);
    db.heartbeat_at(true, 6, now)?;
    db.interrupt_settlement = true;
    assert!(call(&mut db, &mut s, now, ReadInk).is_err());
    assert_eq!(db.chart.shore(db.pump.ms), Some(Shore::East));
    assert!(call(&mut db, &mut s, now, ReadInk)?);
    let evidence = db.chart.ink.unwrap();
    let line = evidence.reading.unwrap();
    assert_eq!((line.span, line.drop, line.east, line.revision), (3, 1, a, s.revision));
    assert!(!call(&mut db, &mut s, now, ReadInk)?);
    assert!(call(&mut db, &mut s, now, EastLatch)?);
    assert!(!call(&mut db, &mut s, now, Latch)?);
    assert_eq!(db.chart.latch_until, Some(line.active_ms + voyage::FLOW));
    assert!(call(&mut db, &mut s, now, Sample)?);
    assert!(call(&mut db, &mut s, now, Return)?);
    assert_eq!((s.fill, s.logs), (2, 1));
    db.close(7)?;
    drop(db);
    let (mut db, mut s) = resume(&mut h)?;
    assert_eq!(db.chart.ink, Some(evidence));
    let origin = Instant::now();
    for tide in [1, 2] {
        let at = origin + Duration::from_millis((tide * INTERVAL) as u64);
        db.heartbeat_at(true, 7 + tide, at)?;
        sail(&mut db, &mut s, at)?;
        assert_eq!(db.chart.ink, Some(evidence));
        assert!(!call(&mut db, &mut s, at, FollowInk)?);
        assert_eq!(call(&mut db, &mut s, at, EastLatch)?, tide == 2);
        assert!(call(&mut db, &mut s, at, Return)?);
    }
    assert_eq!((s.fill, s.logs), (0, 1));
    db.close(10)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn ink_left_midway_never_teaches_the_eastern_pull() -> Result<()> {
    let mut h = Home::new()?;
    let a = h.admin;
    let (mut db, mut s, _) = stable::founder(&mut h)?;
    let at = second_contact(&mut db, &mut s, a)?;
    for action in [Open, Pack(Kit::Pot), Depart, FollowInk, Return] {
        assert!(op(&mut db, &mut s, &[a], a, at, action)?);
    }
    assert!(db.chart.ink.is_none());
    db.close(4)?;
    drop(db);
    let (mut db, mut s) = resume(&mut h)?;
    let at = Instant::now();
    for action in [Open, Pack(Kit::Pot), Depart] {
        assert!(op(&mut db, &mut s, &[a], a, at, action)?);
    }
    assert!(!op(&mut db, &mut s, &[a], a, at, EastLatch)?);
    assert!(op(&mut db, &mut s, &[a], a, at, FollowInk)?);
    let closed = at + Duration::from_millis(voyage::CONTACT as u64);
    assert!(!op(&mut db, &mut s, &[a], a, closed, ReadInk)?);
    assert!(op(&mut db, &mut s, &[a], a, closed + Duration::from_secs(31), Return)?);
    assert_eq!(db.chart.ink, None);
    db.close(5)
}

mod salt;
mod mordane;

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn nursery_relay_uses_a_new_crossing_and_protects_the_board_under_load() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, mut s, animal) = stable::founder(&mut h)?;
    let at = second_contact(&mut db, &mut s, h.admin)?;
    let crew = [h.admin, h.guest];
    for (actor, action) in [
        (h.admin, Open),
        (h.admin, Pack(Kit::Pot)),
        (h.guest, Pack(Kit::Sling(animal.individual))),
        (h.admin, LoadDeck(true)),
        (h.admin, Depart),
        (h.guest, SendCarrier),
    ] {
        assert!(op(&mut db, &mut s, &crew, actor, at, action)?, "{action:?}");
    }
    let detour = db.chart.relay.as_ref().unwrap().clone();
    assert!(detour.south());
    assert!(db.chart.pour_due().is_none());
    let fit = at + Duration::from_millis(4260);
    db.interrupt_settlement = true;
    assert!(op(&mut db, &mut s, &crew, h.admin, fit, FitDeck(true)).is_err());
    assert_eq!(db.chart.relay.as_ref(), Some(&detour));
    assert!(op(&mut db, &mut s, &crew, h.admin, fit, FitDeck(true))?);
    let run = db.chart.relay.as_ref().unwrap().clone();
    assert_eq!(
        run.position(run.started + 4260),
        detour.position(run.started + 4260)
    );
    assert_eq!(db.chart.pour_due(), Some(run.started + 30_000));
    let mid = at + Duration::from_secs(18);
    assert!(!op(&mut db, &mut s, &crew, h.admin, mid, FitDeck(false))?);
    assert_eq!(db.chart.walk(), Walk::Bridged);
    assert_eq!(db.chart.relay.as_ref(), Some(&run));
    let clear = at + Duration::from_secs(24);
    assert!(op(&mut db, &mut s, &crew, h.admin, clear, FitDeck(false))?);
    assert_eq!(db.chart.walk(), Walk::Flooded);
    db.close(4)?;
    drop(db);
    let (mut db, _) = resume(&mut h)?;
    assert_eq!(db.chart.relay.as_ref(), Some(&run));
    let end = Instant::now() + Duration::from_secs(7);
    db.heartbeat_at(true, 2, end)?;
    assert_eq!(db.chart.relay.as_ref().unwrap().delivered, Some(run.due()));
    assert_eq!(db.chart.sample, db.chart.handler().unwrap().cargo);
    let mut s = db.resumed_garden()?.0;
    assert!(op(&mut db, &mut s, &crew, h.admin, end, Return)?);
    assert_eq!((s.fill, s.logs), (2, 1));
    db.close(3)
}
