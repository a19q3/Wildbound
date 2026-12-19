//! Burst test of the native post-admission room streams. All peers send
//! before the test thread handles any request. Keep explicit backpressure
//! visible and retry each busy request with its original message ID.
use super::*;
use crate::orun::worker::Job;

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
    let ids: Vec<Uuid> =
        f.db.query(
            "WITH entrants AS (INSERT INTO wb_player(network,account_lock)
         SELECT 'testnet',uuid_send(gen_random_uuid()) FROM generate_series(1,126) RETURNING id)
         INSERT INTO wb_world_resident(campaign,player) SELECT $1,id FROM entrants RETURNING \
             player::text",
            &[&f.profile.campaign],
        )?
        .iter()
        .map(|r| r.get::<_, &str>(0).parse().unwrap())
        .collect();
    f.db.execute("UPDATE wb_home SET roster=roster+1 WHERE campaign=$1", &[
        &f.profile.campaign,
    ])?;
    room.0.as_mut().unwrap().pulse = Instant::now() - Duration::from_secs(2);
    wait_for("resident roster", || {
        room.drain(&state, 40);
        let lease = room.0.as_ref()?.home.as_ref()?;
        (lease.residents.len() == 128).then_some(())
    });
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
