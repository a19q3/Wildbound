//! Pulse and edit traffic traverse the native game streams. Keepers at
//! A, B and C hear the same event while the host tends the joint at D.
use super::*;
mod warning;
mod clutch;
use crate::orun::worker::Job;
use Outcome::*;
use common::orun::{gallery, sill::SILL};
use common_net::msg::{
    OrunInvite, OrunInviteResult,
    orun::pump::{Joint, Pulse},
};

fn cell(x: i32, y: i32) -> Vec3<i32> { orun::world(Vec2::new(x, y)).with_z(orun::SEA + 42) }

fn replay(t: &mut Trial, host: bool, command: Command) {
    t.send(host, command);
    replies(&mut t.room, &t.state, 10, command.id);
    t.sync();
    t.ack(host, command, SillTended, true);
}

struct Watchers {
    more: [Peer; 2],
    worst_us: u128,
}

impl Watchers {
    fn enter(wire: &mut Wire, t: &mut Trial, ids: [Uuid; 4]) -> Result<Self> {
        // Only advance() posts heartbeats after admission. Native terrain
        // serialization and socket waits must not advance the pump as well.
        t.room.0.as_mut().unwrap().scripted_pulse = true;
        for guest in &ids[2..] {
            let req = OrunInvite {
                epoch: t.snapshot().epoch,
                guest: *guest,
            };
            assert_eq!(t.room.invite(ids[0], req), OrunInviteResult::Allowed);
        }
        let mut more = [
            wire.join(&mut t.state, &t.room, ids[2], false)?,
            wire.join(&mut t.state, &t.room, ids[3], false)?,
        ];
        for (i, peer) in more.iter_mut().enumerate() {
            t.state
                .ecs()
                .write_storage::<Pos>()
                .get_mut(peer.entity)
                .unwrap()
                .0 = orun::feet(orun::SITES[i + 1].1);
        }
        t.stand(false, district::water::native(orun::SITES[0].1));
        t.load(gallery::key());
        t.load(district::water::native(orun::BOARD).xy().wpos_to_cpos());
        Ok(Self { more, worst_us: 0 })
    }

    fn observe(&mut self, t: &mut Trial) -> Pulse {
        let expected = t.room.0.as_ref().unwrap().pump;
        for peer in [&mut t.a, &mut t.b].into_iter().chain(&mut self.more) {
            peer.synced(&t.room);
            while peer.pump != Some(expected) {
                peer.next();
            }
        }
        // Check the actual two streamed banks. The three distant peers
        // intentionally have no dependency on a local mesh at D.
        let key = gallery::key();
        let board = district::water::native(orun::BOARD).xy().wpos_to_cpos();
        if let Some(chunk) = t.state.terrain().get_key_real(key) {
            t.a.transfer(&t.state, ServerGeneral::TerrainChunkUpdate {
                key,
                chunk: Ok(SerializedTerrainChunk::via_heuristic(chunk, false)),
            });
            for (p, b) in district::gallery::updates(t.snapshot().gallery)
                .chain([world::orun_sill::ridge(expected.joint.bank.ridge)])
                .chain(district::water::updates(key, t.snapshot().diverted))
            {
                assert_eq!(t.a.view.get(p).ok(), Some(&b));
            }
            let bank = t.state.terrain();
            t.a.transfer(&t.state, ServerGeneral::TerrainChunkUpdate {
                key: board,
                chunk: Ok(SerializedTerrainChunk::via_heuristic(
                    bank.get_key_real(board).unwrap(),
                    false,
                )),
            });
            for (p, b) in district::water::updates(board, t.snapshot().diverted) {
                assert_eq!(t.a.view.get(p).ok(), Some(&b));
            }
        }
        let j = expected.joint;
        assert_eq!(j.supplied, j.rinsed_units + j.vented);
        let flow = j.wash();
        let supply = district::water::spring(t.snapshot().diverted);
        let fed = u32::from(flow.through + flow.vent);
        let bypass = supply.wash.checked_sub(fed).unwrap();
        assert_eq!(
            bypass + fed + supply.crops + supply.spill,
            district::water::INFLOW
        );
        assert_eq!(expected.plate, Default::default());
        expected
    }

    fn advance(&mut self, t: &mut Trial, cycles: u64) -> Result<()> {
        self.advance_ms(t, 3000 * cycles)
    }

    fn advance_ms(&mut self, t: &mut Trial, ms: u64) -> Result<()> {
        let r = t.room.0.as_mut().unwrap();
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        r.pulse += Duration::from_millis(ms);
        let tick = (r.pump.ms + ms as i64) / 1000;
        r.jobs
            .send(Job::Heartbeat {
                caravan: None,
                weather: None,
                feet: Default::default(),
                crew: vec![r.host],
                connection: r.connection,
                present: Vec::new(),
                tick,
                sent: r.pulse,
            })
            .unwrap();
        r.jobs.send(Job::Flush(tx)).unwrap();
        rx.recv_timeout(Duration::from_secs(5))?;
        // Time the ECS application and publication only. Socket waits and
        // PostgreSQL execution happen outside this interval.
        let start = Instant::now();
        t.room.drain(&t.state, 10);
        t.state.apply_terrain_changes(|_, _| {});
        t.room.publish(&t.state, 10);
        self.worst_us = self.worst_us.max(start.elapsed().as_micros());
        self.observe(t);
        Ok(())
    }

    fn leave(self, t: &mut Trial) -> u128 {
        for p in self.more {
            p.disconnect(&mut t.state);
        }
        self.worst_us
    }
}

fn dig(i: u8) -> Intent {
    Intent::Gallery(gallery::Edit {
        index: i,
        dig: true,
    })
}

type Frame = (Snapshot, Pulse);
fn trial(wire: &mut Wire, dsn: &str, restart: bool) -> Result<(Vec<Frame>, u128)> {
    let ids = std::array::from_fn(|_| Uuid::new_v4());
    let profile = common_net::msg::orun_profile(format!("wash-{}", ids[0]));
    let enter = |w: &mut Wire| Trial::start(w, &profile, dsn, ids[0], ids[1]);
    let mut t = enter(wire)?;
    let mut watchers = Watchers::enter(wire, &mut t, ids)?;
    let mut worst = 0;
    let mut samples = Vec::new();
    t.stand(true, cell(347, 246));
    for i in [19, 7, 31, 18, 6, 30, 17, 5, 29] {
        t.submit(true, dig(i), Dug);
    }
    let resting = watchers.observe(&mut t);
    assert_eq!((resting.joint.events, resting.joint.irritation), (0, 0));
    samples.push((t.snapshot(), resting));
    t.stand(true, cell(344, 246));
    // The face itself is the only strike. Clear the roof of the opening
    // separately so the camera can see the vent on the pocket wall.
    let strike = t.submit(true, dig(SILL), Dug);
    for i in [14, 26] {
        t.submit(true, dig(i), Dug);
    }
    let struck = watchers.observe(&mut t);
    assert_eq!((struck.joint.irritation, struck.joint.events), (5, 1));
    samples.push((t.snapshot(), struck));
    t.stand(true, district::water::native(orun::SITES[3].1));
    t.submit(true, Intent::SetSluice { diverted: true }, Opened);
    watchers.advance(&mut t, 2)?;
    let dry = watchers.observe(&mut t);
    assert!(dry.joint.flex && !dry.joint.rinsed);
    samples.push((t.snapshot(), dry));
    if restart {
        assert!(t.state.remove_chunk(gallery::key()));
        assert!(
            t.state
                .remove_chunk(district::water::native(orun::BOARD).xy().wpos_to_cpos())
        );
        watchers.advance(&mut t, 4)?;
        worst = watchers.leave(&mut t);
        t.stop();
        t = enter(wire)?;
        watchers = Watchers::enter(wire, &mut t, ids)?;
    } else {
        for _ in 0..4 {
            watchers.advance(&mut t, 1)?;
        }
    }
    let plug = watchers.observe(&mut t);
    assert_eq!(
        (plug.joint.mineral, plug.joint.irritation, plug.joint.events),
        (6, 9, 3)
    );
    samples.push((t.snapshot(), plug));
    t.stand(true, cell(344, 246));
    t.send(true, strike);
    replies(&mut t.room, &t.state, 10, strike.id);
    t.sync();
    t.ack(true, strike, Dug, true);
    assert_eq!(watchers.observe(&mut t).joint, plug.joint);
    let clear = |j: Joint, epoch| Intent::ClearSill {
        epoch,
        event: j.events,
        mineral: j.mineral,
    };
    let action = clear(plug.joint, t.snapshot().epoch);
    let illegal = Command {
        id: Uuid::new_v4(),
        expected: t.snapshot().revision,
        intent: action,
    };
    t.send(false, illegal);
    t.ack(false, illegal, HostOnly, false);
    t.stand(true, cell(347, 246));
    t.submit(true, action, Obstructed);
    t.stand(true, cell(344, 246));
    let brush = t.submit(true, action, SillCleared);
    t.send(true, brush);
    replies(&mut t.room, &t.state, 10, brush.id);
    t.sync();
    t.ack(true, brush, SillCleared, true);
    t.submit(true, action, Stale);
    let cleaned = watchers.observe(&mut t);
    assert_eq!(
        (
            cleaned.joint.mineral,
            cleaned.joint.irritation,
            cleaned.joint.events
        ),
        (0, 9, 4)
    );
    samples.push((t.snapshot(), cleaned));
    t.stand(true, district::water::native(orun::SITES[3].1));
    t.submit(true, Intent::SetSluice { diverted: false }, Closed);
    let wet = watchers.observe(&mut t);
    assert_eq!((wet.joint.wash().through, wet.joint.wash().vent), (1, 2));
    samples.push((t.snapshot(), wet));
    watchers.advance(&mut t, 8)?;
    let easing = watchers.observe(&mut t);
    assert!(easing.joint.flex && easing.joint.irritation == 1);
    samples.push((t.snapshot(), easing));
    watchers.advance(&mut t, 1)?;
    let healed = watchers.observe(&mut t);
    assert!(healed.joint.recovered && !healed.joint.flex);
    assert_eq!(
        (healed.joint.wash().through, healed.joint.wash().vent),
        (3, 0)
    );
    assert_eq!(
        (
            healed.joint.supplied,
            healed.joint.rinsed_units,
            healed.joint.vented
        ),
        (27, 9, 18)
    );
    assert!(healed.joint.restoration.last.is_none());
    watchers.advance(&mut t, 1)?;
    let resolved = watchers.observe(&mut t);
    let report = resolved.joint.restoration.last.unwrap();
    assert!(report.start.injured && report.work.dredge > 0);
    assert_eq!(report.new_marks, 1);
    assert_eq!((report.supplied, resolved.joint.rinsed_units), (30, 12));
    samples.push((t.snapshot(), resolved));

    // Remove the two remaining adjacent pillars. Support alone changes
    // without another strike. Leave the chamber before replacing them.
    t.stand(true, cell(344, 246));
    for i in [1, 3] {
        t.submit(true, dig(i), Dug);
    }
    let loaded = watchers.observe(&mut t);
    assert_eq!(
        (
            loaded.joint.load,
            loaded.joint.irritation,
            loaded.joint.wash().vent
        ),
        (6, 0, 1)
    );
    samples.push((t.snapshot(), loaded));
    t.stand(true, cell(347, 246));
    for i in [1, SILL, 3] {
        t.submit(
            true,
            Intent::Gallery(gallery::Edit {
                index: i,
                dig: false,
            }),
            Backfilled,
        );
    }
    let repaired = watchers.observe(&mut t);
    assert!(!repaired.joint.exposed && repaired.joint.recovered);
    assert_eq!(repaired.joint.load, 2);
    samples.push((t.snapshot(), repaired));
    assert_eq!(
        (t.snapshot().logs, t.snapshot().fill, t.snapshot().jug),
        (0, 0, Default::default())
    );
    worst = worst.max(watchers.leave(&mut t));
    t.stop();
    Ok((samples, worst))
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn four_observers_follow_one_wash() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|v| v.starts_with("wildbound_test"))
    );
    let mut wire = Wire::listen()?;
    let (live, a) = trial(&mut wire, &dsn, false)?;
    let (resumed, b) = trial(&mut wire, &dsn, true)?;
    assert_eq!((live.len(), resumed.len()), (10, 10));
    for ((s, p), (other, q)) in live.iter().zip(&resumed) {
        assert_eq!(
            (
                s.revision,
                s.gallery,
                s.diverted,
                s.crop_flow,
                p.ms,
                p.joint
            ),
            (
                other.revision,
                other.gallery,
                other.diverted,
                other.crop_flow,
                q.ms,
                q.joint
            )
        );
    }
    println!("Spring Cut four peers, worst pulse projection in microseconds live={a} resumed={b}");
    if let Some(root) = std::env::var_os("ORUN_WASH_DIR") {
        let dir = std::path::Path::new(&root);
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join("frames.ron"), ron::to_string(&resumed)?)?;
        std::fs::write(
            dir.join("trace.json"),
            serde_json::to_vec_pretty(&json!({
                "live":live, "restarted":resumed, "worst_us":[a,b],
                "flow":resumed.iter().map(|(_,p)|p.joint.wash()).collect::<Vec<_>>()
            }))?,
        )?;
    }
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn blocked_channel() -> Result<()> {
    channel_route(false)?;
    channel_route(true)
}

fn channel_route(haul: bool) -> Result<()> {
    use common::orun::sill::{Seal, Siphon, Task};
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|v| v.starts_with("wildbound_test"))
    );
    let mut wire = Wire::listen()?;
    let ids = std::array::from_fn(|_| Uuid::new_v4());
    let profile = common_net::msg::orun_profile(format!("bank-{}", ids[0]));
    let enter = |w: &mut Wire| Trial::start(w, &profile, &dsn, ids[0], ids[1]);
    let mut t = enter(&mut wire)?;
    let mut w = Watchers::enter(&mut wire, &mut t, ids)?;
    let board = district::water::native(orun::SITES[3].1);
    let ledge = cell(344, 246);
    let task = |t: &Trial, p: Pulse, task| Intent::TendSill {
        epoch: t.snapshot().epoch,
        event: p.joint.events,
        task,
    };
    t.stand(true, cell(347, 246));
    for i in [19, 7, 31, 18, 6, 30, 17, 5, 29] {
        t.submit(true, dig(i), Dug);
    }
    t.stand(true, ledge);
    for i in [SILL, 14, 26] {
        t.submit(true, dig(i), Dug);
    }
    t.stand(true, board);
    t.submit(true, Intent::SetSluice { diverted: true }, Opened);
    w.advance(&mut t, 4)?;
    t.stand(true, ledge);
    let crust = w.observe(&mut t);
    let mut samples = vec![(t.snapshot(), crust)];
    t.submit(true, task(&t, crust, Task::Prime), Stale);
    let rake = task(&t, crust, Task::Rake);
    let denied = Command {
        id: Uuid::new_v4(),
        expected: t.snapshot().revision,
        intent: rake,
    };
    t.send(false, denied);
    t.ack(false, denied, HostOnly, false);
    let sill_bank = orun::sill::ridge();
    assert_eq!(sill_bank, cell(346, 246));
    assert!(orun::work::reserved(sill_bank));
    t.stand(false, sill_bank);
    t.submit(true, rake, WorkOccupied);
    assert_eq!(w.observe(&mut t).joint, crust.joint);
    t.stand(false, district::water::native(orun::SITES[0].1));
    let done = t.submit(true, rake, SillTended);
    t.send(true, done);
    replies(&mut t.room, &t.state, 10, done.id);
    t.sync();
    t.ack(true, done, SillTended, true);
    t.submit(true, rake, Stale);
    let ridge = w.observe(&mut t);
    assert!(ridge.joint.bank.ridge);
    assert_eq!(ridge.joint.mineral + 2, crust.joint.mineral);
    t.submit(true, task(&t, ridge, Task::Haul), Stale);
    samples.push((t.snapshot(), ridge));
    if haul {
        // A new publisher rebuilds the same obstacle before the next visit.
        w.leave(&mut t);
        t.stop();
        let mut t = enter(&mut wire)?;
        let mut w = Watchers::enter(&mut wire, &mut t, ids)?;
        let restored = w.observe(&mut t);
        assert_eq!(restored.joint.bank, ridge.joint.bank);
        assert!(t.a.view.get(sill_bank).unwrap().is_solid());
        t.stand(true, cell(347, 246));
        t.submit(true, task(&t, restored, Task::Scatter), SillTended);
        let clear = w.observe(&mut t);
        assert!(!clear.joint.bank.ridge);
        assert!(!t.a.view.get(sill_bank).unwrap().is_solid());
        assert_eq!(clear.joint.mineral, ridge.joint.mineral);
        t.stand(true, ledge);
        t.submit(true, task(&t, clear, Task::Rake), SillTended);
        let ridge = w.observe(&mut t);
        assert_eq!(ridge.joint.mineral, 0);
        t.load(district::terrace::pool_key());
        t.stand(
            true,
            district::water::native(orun::jug::POOL) + Vec3::unit_y(),
        );
        t.submit(true, Intent::DrawWater, Filled);
        let before = t.snapshot().jug;
        assert_eq!(before.carried, 2);
        t.stand(true, ledge);
        let hauled = t.submit(true, task(&t, ridge, Task::Haul), SillTended);
        t.send(true, hauled);
        replies(&mut t.room, &t.state, 10, hauled.id);
        t.sync();
        t.ack(true, hauled, SillTended, true);
        let used = t.snapshot().jug;
        assert_eq!(
            (used.carried, used.spilled, used.remaining()),
            (1, 1, before.remaining())
        );
        w.advance(&mut t, 2)?;
        assert_eq!(w.observe(&mut t).joint.bank.seal, Seal::Set);
        w.leave(&mut t);
        t.stop();
        let t = enter(&mut wire)?;
        assert_eq!(t.snapshot().jug, used);
        t.stop();
        return Ok(());
    }
    t.stand(true, board);
    t.submit(true, Intent::SetSluice { diverted: false }, Closed);
    t.stand(true, ledge);
    let flow = w.observe(&mut t);
    t.submit(true, task(&t, flow, Task::Press), SillTended);
    let pressed = w.observe(&mut t);
    assert_eq!(pressed.joint.bank.seal, Seal::Wet(4));
    samples.push((t.snapshot(), pressed));
    t.stand(true, board);
    t.submit(true, Intent::SetSluice { diverted: true }, Opened);
    w.advance(&mut t, 1)?;
    assert_eq!(w.observe(&mut t).joint.bank.seal, Seal::Drying);
    w.leave(&mut t);
    t.stop();
    let mut t = enter(&mut wire)?;
    let mut w = Watchers::enter(&mut wire, &mut t, ids)?;
    assert_eq!(w.observe(&mut t).joint.bank.seal, Seal::Drying);
    w.advance(&mut t, 1)?;
    assert_eq!(w.observe(&mut t).joint.bank.seal, Seal::Set);
    t.stand(true, board);
    t.submit(true, Intent::SetSluice { diverted: false }, Closed);
    t.stand(true, ledge);
    let wet = w.observe(&mut t);
    t.submit(true, task(&t, wet, Task::Prime), SillTended);
    let priming = w.observe(&mut t);
    assert_eq!(priming.joint.bank.siphon, Siphon::Filling);
    w.advance(&mut t, 1)?;
    let running = w.observe(&mut t);
    assert_eq!(running.joint.bank.siphon, Siphon::Running);
    assert_eq!(running.joint.wash().through, 3);
    samples.push((t.snapshot(), running));
    w.advance(&mut t, 1)?;
    let end = w.observe(&mut t).joint;
    assert_eq!(end.rinsed_units - running.joint.rinsed_units, 3);
    assert_eq!(end.supplied, end.rinsed_units + end.vented);
    t.stand(true, board);
    t.submit(true, Intent::SetSluice { diverted: true }, Opened);
    assert_eq!(w.observe(&mut t).joint.bank.siphon, Siphon::Empty);
    w.leave(&mut t);
    t.stop();
    if let Some(root) = std::env::var_os("ORUN_WASH_DIR") {
        let dir = std::path::Path::new(&root);
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join("bank.ron"), ron::to_string(&samples)?)?;
    }
    Ok(())
}
