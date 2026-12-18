use super::*;
use crate::orun::{footing::Watch, worker::Job};
use common::orun::step::{Direction, Flow, Morning};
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
                Some(Morning { day: 0, hour: 7 }),
                None,
                std::iter::once((t.a.entity, pump::doorway() + Vec3::unit_x() * at)),
            );
        }
        let r = t.room.0.as_mut().unwrap();
        r.scripted_pulse = true;
        r.pulse += Duration::from_secs(1);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        r.jobs.send(Job::Heartbeat {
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
    assert_eq!(prior.habit.unwrap().direction, Direction::East);
    assert!(prior.last.unwrap().crossed);
    t.stop();
    let mut t = Trial::start(&mut wire, &profile, &dsn, host, guest)?;
    t.load(key);
    let restored = t.room.0.as_ref().unwrap().pump;
    assert_eq!(restored.joint.step, prior);
    assert_eq!(restored.door_flow(), Flow::Release);
    verify_streams(&mut t, restored);
    t.stop();
    Ok(())
}
