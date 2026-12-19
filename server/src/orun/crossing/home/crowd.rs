//! Burst test of the native post-admission room streams. All peers send
//! before the test thread handles any request. Keep explicit backpressure
//! visible and retry each busy request with its original message ID.
use super::*;
use crate::orun::worker::Job;

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn only_the_live_listener_can_confirm_residents_it_has_seen() -> Result<()> {
    let mut f = Home::new()?;
    let id = f.profile.campaign.clone();
    f.db.execute(
        "INSERT INTO wb_world(campaign,issuer,title,endpoint)
         VALUES($1,'https://studio.example.test',$1,'studio.invalid:24114')\
         ",
        &[&id],
    )?;
    let enroll = |db: &mut Pg, player: Uuid| -> Result<()> {
        db.execute(
            "WITH next AS (UPDATE wb_home SET resident_seq=resident_seq+1
             WHERE campaign=$1 RETURNING resident_seq)
             INSERT INTO wb_world_resident(campaign,player,enrollment)
             SELECT $1,$2::text::uuid,resident_seq FROM next",
            &[&id, &player.to_string()],
        )?;
        Ok(())
    };
    let ready = |db: &mut Pg| -> Result<i64> {
        Ok(db
            .query_one("SELECT resident_ready FROM wb_home WHERE campaign=$1", &[
                &id,
            ])?
            .get(0))
    };
    enroll(&mut f.db, f.resident)?;
    let first = f.reserve()?;
    let (mut old, _) = Ledger::hosted(&f.dsn, &f.profile, f.admin, first)?;
    assert_eq!(old.heartbeat(false, 1)?, (1, Phase::Active));
    enroll(&mut f.db, f.guest)?;
    old.publish_residents(2)?;
    assert_eq!(ready(&mut f.db)?, 0);
    old.publish_residents(1)?;
    assert_eq!(ready(&mut f.db)?, 1);
    assert!(!old.refresh_members()?);
    assert!(old.home.as_ref().unwrap().residents.contains(&f.guest));
    f.db.execute(
        "UPDATE wb_home SET lease_until=now()-interval '1 second' WHERE campaign=$1",
        &[&id],
    )?;
    let replacement = f.reserve()?;
    let (mut live, _) = Ledger::hosted(&f.dsn, &f.profile, f.admin, replacement)?;
    assert_eq!(live.heartbeat(false, 2)?, (2, Phase::Active));
    old.publish_residents(2)?;
    assert_eq!(ready(&mut f.db)?, 1);
    live.publish_residents(2)?;
    live.publish_residents(1)?;
    assert_eq!(ready(&mut f.db)?, 2);
    live.close(3)?;
    Ok(())
}

fn flush(room: &mut Room, state: &State) {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    wait_for("ledger queue", || {
        room.drain(state, 50);
        room.0.as_ref()?.jobs.try_send(Job::Flush(tx.clone())).ok()
    });
    wait_for("ledger completion", || {
        room.drain(state, 50);
        rx.try_recv().ok()
    });
    // A heartbeat deferred by a full queue can land after Flush. Keep
    // ticking like the host until it publishes the committed changes.
    wait_for("active publication", || {
        room.drain(state, 50);
        state.apply_terrain_changes(|_, _| {});
        room.publish(state, 50);
        let r = room.0.as_ref()?;
        (r.live() && r.acknowledgements.is_empty()).then_some(())
    });
}

fn burst(peers: &mut [Peer], room: &mut Room, state: &State, cell: Vec3<i32>) {
    let base = room.0.as_ref().unwrap().state;
    let mut pending: Vec<_> = (0..peers.len())
        .map(|i| {
            (i, Command {
                id: Uuid::new_v4(),
                expected: base.revision,
                intent: work(cell, orun::work::Tile::Cut),
            })
        })
        .collect();
    let started = Instant::now();
    let mut rounds = 0;
    let mut busy = 0;
    let mut stale = 0;
    let mut winner = None;
    let mut initial_busy = 0;
    while !pending.is_empty() {
        rounds += 1;
        assert!(rounds <= peers.len());
        for &(i, cmd) in &pending {
            peers[i].send(cmd);
        }
        for &(i, _) in &pending {
            assert!(room.0.as_ref().unwrap().live(), "lease expired at peer {i}");
            peers[i].submit(state, room);
        }
        flush(room, state);
        pending.retain(|&(i, cmd)| {
            let peer = &mut peers[i];
            while peer.receipts.is_empty() {
                peer.next();
            }
            let r = peer.receipts.remove(0);
            assert_eq!(r.id, cmd.id);
            assert!(!r.replay);
            match r.outcome {
                Outcome::Busy => {
                    busy += 1;
                    return true;
                },
                Outcome::Excavated => assert!(winner.replace((i, cmd)).is_none()),
                Outcome::Stale => stale += 1,
                other => panic!("unresolved edit: {other:?}"),
            }
            assert_eq!(r.revision, base.revision + 1);
            false
        });
        if rounds == 1 {
            initial_busy = busy;
        }
    }
    assert_eq!(stale, peers.len() - 1);
    for p in peers.iter_mut() {
        p.synced(room);
        let s = p.snapshot.unwrap();
        assert_eq!((s.revision, s.fill), (base.revision + 1, base.fill + 1));
        assert_eq!(
            p.works.iter().find_map(|patch| patch.tile(cell)),
            Some(orun::work::Tile::Cut)
        );
    }
    let elapsed = started.elapsed();
    let (i, cmd) = winner.unwrap();
    peers[i].send(cmd);
    peers[i].submit(state, room);
    flush(room, state);
    peers[i].expect_receipt(cmd, Outcome::Excavated, true);
    assert_eq!(room.0.as_ref().unwrap().state.revision, base.revision + 1);
    println!(
        "Orun TCP peers={} committed=1 stale={stale} first_busy={initial_busy} retries={busy} \
         rounds={rounds} convergence_ms={} replay=1",
        peers.len(),
        elapsed.as_millis()
    );
}

pub(super) fn enroll(f: &mut Home, room: &mut Room, state: &State) -> Result<Vec<Uuid>> {
    let ids: Vec<Uuid> =
        f.db.query(
            "WITH entrants AS (INSERT INTO wb_player(network,account_lock)
               SELECT 'testnet',uuid_send(gen_random_uuid()) FROM generate_series(1,126) RETURNING \
             id),
             advance AS (UPDATE wb_home SET resident_seq=resident_seq+126 WHERE campaign=$1
               RETURNING resident_seq)
             INSERT INTO wb_world_resident(campaign,player,enrollment)
             SELECT $1,id,resident_seq-126+row_number() OVER () FROM entrants,advance
             RETURNING player::text",
            &[&f.profile.campaign],
        )?
        .iter()
        .map(|r| r.get::<_, &str>(0).parse().unwrap())
        .collect();
    assert!(!room.admitted(ids[0]));
    // The application can still spend under its current lease while 126
    // new residents wait for the listener to publish their registrations.
    let lease = room.0.as_ref().unwrap().home.as_ref().unwrap();
    crate::orun::home::write(&mut f.db, &f.profile.campaign, Some(lease))?.commit()?;
    if room.0.as_ref().unwrap().scripted_pulse {
        // The saw fixture has already advanced its clock through several
        // production cycles. Rewinding by wall time can never make a scripted
        // heartbeat due. Publish the new roster at the current simulation time.
        super::super::joinery::pulse(room, state, &[f.resident, f.guest], 0)?;
    } else {
        room.0.as_mut().unwrap().pulse = Instant::now() - Duration::from_secs(2);
    }
    wait_for("resident roster", || {
        room.drain(state, 40);
        let lease = room.0.as_ref()?.home.as_ref()?;
        (lease.residents.len() == 128).then_some(())
    });
    assert!(ids.iter().all(|&actor| room.admitted(actor)));
    flush(room, state);
    let observed =
        f.db.query_one("SELECT resident_ready FROM wb_home WHERE campaign=$1", &[
            &f.profile.campaign,
        ])?;
    assert_eq!(observed.get::<_, i64>(0), 126);
    Ok(ids)
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn simultaneous_workshop_edits_converge_at_32_64_and_128_connections() -> Result<()> {
    let (
        mut f,
        mut wire,
        Trial {
            mut room,
            mut state,
            a,
            b,
        },
    ) = public_workshop()?;
    let ids = enroll(&mut f, &mut room, &state)?;
    let mut limits = crate::settings::Settings::default();
    assert_eq!(room.player_limit(&limits), 32);
    let mut peers = vec![a, b];
    let floor = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    for (target, south) in [(32, 382), (64, 383), (128, 384)] {
        limits.world_max_players = target as u16;
        assert_eq!(room.player_limit(&limits), target);
        while peers.len() < target {
            peers.push(wire.join(&mut state, &room, ids[peers.len() - 2], false)?);
            if peers.len() % 16 == 0 {
                room.drain(&state, 41);
                assert!(
                    room.0.as_ref().unwrap().live(),
                    "another join paused the world"
                );
            }
        }
        sync(&mut room, &state, "active");
        for p in &mut peers {
            p.synced(&room);
            state
                .ecs()
                .write_storage::<Pos>()
                .get_mut(p.entity)
                .unwrap()
                .0 = orun::crew::centre(floor(122, south));
        }
        assert_eq!(room.0.as_ref().unwrap().present.len(), target);
        burst(
            &mut peers,
            &mut room,
            &state,
            floor(124, south) - Vec3::unit_z(),
        );
    }
    let row = f.db.query_one(
        "SELECT count(*),count(distinct actor) FROM orun_receipts WHERE campaign=$1",
        &[&f.profile.campaign],
    )?;
    assert_eq!(row.get::<_, i64>(0), 224);
    assert_eq!(row.get::<_, i64>(1), 128);
    room.stop(60);
    for p in peers {
        p.disconnect(&mut state);
    }
    Ok(())
}
