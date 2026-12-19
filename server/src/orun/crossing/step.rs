use super::*;
use crate::orun::{footing::Watch, worker::Job};
use common::orun::step::{Direction, Flow};
use common_net::msg::orun::pump;

pub(super) fn check(peer: &Peer, pulse: pump::Pulse) {
    let mut wet = 0;
    for (p, b) in world::orun_plate::surface(pulse) {
        let actual = *peer.view.get(p).unwrap();
        assert_eq!(actual, b, "different water at {p:?}");
        wet += usize::from(actual.kind().is_liquid());
    }
    assert_eq!(wet, 7);
    let door = pump::doorway().map(|v| v.floor() as i32);
    assert_eq!(
        peer.view.get(door).unwrap().kind().is_liquid(),
        pulse.door_flow().wet()
    );
    assert!(peer.view.get(door - Vec3::unit_z()).unwrap().is_solid());
    assert!(!peer.view.get(door + Vec3::unit_z()).unwrap().is_solid());
}

fn verify_streams(t: &mut Trial, pulse: pump::Pulse) {
    let key = world::orun_plate::key();
    for peer in [&mut t.a, &mut t.b] {
        while peer.pump != Some(pulse) {
            peer.next();
        }
        let chunk = SerializedTerrainChunk::via_heuristic(
            t.state.terrain().get_key_real(key).unwrap(),
            false,
        );
        peer.transfer(&t.state, ServerGeneral::TerrainChunkUpdate {
            key,
            chunk: Ok(chunk),
        });
        check(peer, pulse);
    }
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn the_stair_waits_on_two_streams_and_reopens_during_the_release() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let host = Uuid::new_v4();
    let guest = Uuid::new_v4();
    let profile = common_net::msg::orun_profile(format!("stair-{host}"));
    let mut wire = Wire::listen()?;
    let mut t = Trial::start(&mut wire, &profile, &dsn, host, guest)?;
    let key = world::orun_plate::key();
    t.load(key);
    let mut watch = Watch::default();
    let t0 = Instant::now();
    let mut pulse = t.room.0.as_ref().unwrap().pump;
    let mut history = vec![];
    for n in 1..=6 {
        let now = t0 + Duration::from_secs(n);
        for i in 1..=20 {
            let offset = if n != 4 {
                2.3
            } else if i <= 6 {
                -1.
            } else if i == 7 {
                -0.45
            } else {
                0.
            };
            let at = if n == 5 && i < 7 {
                0.25
            } else if n == 5 && i < 13 {
                0.8
            } else {
                offset
            };
            watch.sample(
                now - Duration::from_millis(50 * (20 - i)),
                pulse,
                None,
                std::iter::once((t.a.entity, pump::doorway() + Vec3::unit_x() * at)),
            );
        }
        let r = t.room.0.as_mut().unwrap();
        r.scripted_pulse = true;
        r.pulse += Duration::from_secs(1);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        r.jobs.send(Job::Heartbeat {
            caravan: None,
            weather: None,
            feet: watch.take(),
            crew: vec![host, guest],
            connection: r.connection,
            present: vec![],
            tick: 10 + n as i64,
            sent: r.pulse,
        })?;
        r.jobs.send(Job::Flush(tx))?;
        rx.recv_timeout(Duration::from_secs(5))?;
        t.room.drain(&t.state, 10 + n);
        t.sync();
        pulse = t.room.0.as_ref().unwrap().pump;
        history.push(pulse.door_flow());
        assert_eq!(pulse.beat(), n as i64);
        verify_streams(&mut t, pulse);
    }
    assert_eq!(history, [
        Flow::Low,
        Flow::Crest,
        Flow::Low,
        Flow::Low,
        Flow::Waiting,
        Flow::Release
    ]);
    let prior = pulse.joint.step;
    assert_eq!(prior.last.unwrap().direction, Direction::East);
    assert!(prior.last.unwrap().crossed);
    t.stop();
    let mut t = Trial::start(&mut wire, &profile, &dsn, host, guest)?;
    t.load(key);
    let restored = t.room.0.as_ref().unwrap().pump;
    assert_eq!(restored.joint.step, prior);
    assert_eq!(restored.door_flow(), Flow::Release);
    verify_streams(&mut t, restored);
    // The outstanding discharge survives restart. The journal entry must
    // not recreate old footsteps on either peer.
    let bank = pump::doorway().map(|v| v.floor() as i32) - Vec3::unit_x();
    assert_eq!(restored.colony.moving, 0);
    for peer in [&t.a, &t.b] {
        assert_eq!(*peer.view.get(bank).unwrap(), common::terrain::Block::empty());
    }
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_missed_splash_reaches_one_bed_or_one_real_header_after_restart() -> Result<()> {
    use common::orun::{
        step::{
            Feet,
            branch::{Setting, State as FlowState},
        },
        tank::{Op, Plan},
    };
    use pump::Control;
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let mut wire = Wire::listen()?;
    let mut readings = vec![];
    for lift in [false, true] {
        let host = Uuid::new_v4();
        let guest = Uuid::new_v4();
        let profile = common_net::msg::orun_profile(format!("tee-{host}"));
        let open = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, host, guest);
        let key = world::orun_plate::key();
        let mut t = open(&mut wire)?;
        t.material(if lift { 3 } else { 1 });
        if lift {
            let plan = Plan::new(district::water::native(Vec3::new(121, 387, 24)), 0);
            t.stand(true, plan.approach());
            t.stand(false, district::water::native(Vec3::new(124, 385, 24)));
            t.submit(
                true,
                Intent::Tank {
                    epoch: t.snapshot().epoch,
                    op: Op::Place(plan),
                },
                Outcome::TankBuilt,
            );
            assert_eq!(t.inspect_tank().water, 0);
        }
        t.load(orun::gallery::key());
        t.load(district::water::native(orun::BOARD).xy().wpos_to_cpos());
        t.stand(true, district::water::native(orun::SITES[3].1));
        t.submit(true, Intent::SetSluice { diverted: true }, Outcome::Opened);
        t.load(key);
        let turn = |t: &mut Trial, control| -> Result<()> {
            let s = t.snapshot();
            let op = pump::Operate {
                epoch: s.epoch,
                expected: s.revision,
                control,
            };
            let pos = pump::doorway();
            t.stand(true, pos.floor().as_());
            t.a.game.send(ClientGeneral::OrunPump(op))?;
            let ClientGeneral::OrunPump(received) = wait_for("tee", || {
                t.state
                    .ecs()
                    .write_storage::<Client>()
                    .get_mut(t.a.entity)
                    .unwrap()
                    .recv(2)
                    .unwrap()
            }) else {
                panic!("unexpected message")
            };
            t.room
                .operate_pump(guest, pos, &t.state.terrain(), received);
            t.room.operate_pump(
                host,
                pos + Vec3::unit_x() * 2.,
                &t.state.terrain(),
                received,
            );
            let flush = |t: &mut Trial| -> Result<()> {
                let (tx, rx) = std::sync::mpsc::sync_channel(1);
                t.room.0.as_ref().unwrap().jobs.send(Job::Flush(tx))?;
                rx.recv_timeout(Duration::from_secs(5))?;
                t.room.drain(&t.state, 12);
                t.sync();
                Ok(())
            };
            flush(t)?;
            assert_eq!(t.snapshot(), s);
            t.room.operate_pump(host, pos, &t.state.terrain(), received);
            t.room.operate_pump(host, pos, &t.state.terrain(), received);
            flush(t)?;
            assert_eq!(t.snapshot().revision, s.revision + 1);
            assert_eq!(t.a.snapshot, t.b.snapshot);
            Ok(())
        };
        turn(&mut t, Control::FitBranch)?;
        assert_eq!(t.snapshot().fill, 0);
        if lift {
            turn(&mut t, Control::TurnBranch)?;
        }
        let pulse = |t: &Trial| t.room.0.as_ref().unwrap().pump;
        assert_eq!(
            pulse(&t).joint.step.branch.setting,
            if lift { Setting::Lift } else { Setting::Low }
        );
        let advance = |t: &mut Trial, feet| -> Result<pump::Pulse> {
            let r = t.room.0.as_mut().unwrap();
            // Anchor once after live pump commands. Test runner load and
            // transfer time must not add beats between scripted samples.
            let prior = r.scripted_pulse.then_some(r.pump.ms);
            if !r.scripted_pulse {
                r.pulse = r.pulse.max(Instant::now());
                r.scripted_pulse = true;
            }
            r.pulse += Duration::from_millis(orun::BEAT_MS as u64);
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            r.jobs.send(Job::Heartbeat {
                caravan: None,
                weather: None,
                feet,
                crew: vec![host, guest],
                connection: r.connection,
                present: vec![],
                tick: 30 + r.pump.beat(),
                sent: r.pulse,
            })?;
            r.jobs.send(Job::Flush(tx))?;
            rx.recv_timeout(Duration::from_secs(5))?;
            t.room.drain(&t.state, 14);
            t.sync();
            let p = pulse(t);
            if let Some(ms) = prior {
                assert_eq!(p.ms, ms + orun::BEAT_MS);
            }
            verify_streams(t, p);
            Ok(p)
        };
        let clear = Feet {
            clear: true,
            ..Default::default()
        };
        let cross = |t: &mut Trial| -> Result<pump::Pulse> {
            for _ in 0..4 {
                if pulse(t).beat() % 3 == 0 {
                    break;
                }
                advance(t, clear)?;
            }
            advance(t, Feet {
                paused: Some(Direction::East),
                load: 2,
                ..Default::default()
            })?;
            let dry = advance(t, Feet {
                crossed: Some(Direction::East),
                ..clear
            })?;
            assert_eq!(dry.door_flow(), Flow::Waiting);
            let release = advance(t, clear)?;
            assert_eq!(release.door_flow(), Flow::Release);
            Ok(release)
        };
        // Synchronise with the last real input before choosing a crest.
        advance(&mut t, clear)?;
        let start = cross(&mut t)?;
        let b = start.joint.step.branch;
        assert_eq!(b.state, FlowState::Moving);
        assert_eq!(b.taken, 1);
        let before = t.snapshot();
        assert_eq!(before.jug.watered, 0);
        readings.push((before, start));
        t.stop();
        let mut t = open(&mut wire)?;
        t.load(key);
        assert_eq!(pulse(&t).joint.step.branch, b);
        let mut p = pulse(&t);
        for _ in 0..9 {
            if p.joint.step.branch.state != FlowState::Moving {
                break;
            }
            p = advance(&mut t, clear)?;
            if p.beat() == start.beat() + if lift { 3 } else { 1 } {
                readings.push((t.snapshot(), p));
            }
        }
        let after = t.snapshot();
        readings.push((after, p));
        assert_eq!(after.revision, before.revision + 1);
        assert_eq!(p.joint.step.branch.delivered, 1);
        assert_eq!(p.joint.step.branch.overflow, 0);
        assert_eq!(after.jug.watered, i16::from(!lift));
        if lift {
            let tank = t.inspect_tank();
            assert_eq!((tank.water, tank.pumped, tank.spill), (1, 1, 0));
        }
        for _ in 0..4 {
            advance(&mut t, clear)?;
        }
        assert_eq!(cross(&mut t)?.joint.step.branch.state, FlowState::Spent);
        assert_eq!(t.snapshot().revision, after.revision);
        turn(&mut t, Control::PackBranch)?;
        assert_eq!(t.snapshot().fill, 1);
        assert_eq!(pulse(&t).joint.step.branch.taken, 1);
        if lift {
            let tank = t.inspect_tank();
            t.stand(true, tank.plan.approach());
            t.tank_op(Op::Water(tank.id), Outcome::TankWatered);
            let emptied = t.inspect_tank();
            assert_eq!((emptied.water, emptied.pumped, emptied.used), (0, 1, 1));
        }
        assert_eq!(t.snapshot().jug.watered, 1);
        t.stop();
    }
    assert_eq!(readings.len(), 6);
    if let Some(dir) = std::env::var_os("ORUN_NELL_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("return.ron"),
            ron::to_string(&readings)?,
        )?;
    }
    Ok(())
}
