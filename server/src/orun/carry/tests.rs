use super::*;
use crate::orun::{
    Outcome, Profile,
    ledger::{Ledger, Result},
};
use common::{
    orun,
    terrain::{MapSizeLg, TerrainChunk},
    vol::WriteVol,
};
use specs::{Builder, WorldExt};
use std::sync::Arc;
use vek::Vec2;
use world::orun::arch;

#[test]
#[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
fn one_spill_debits_the_full_jug_even_across_lost_replies_and_restart() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|n| n.starts_with("wildbound_test"))
    );
    let (host, guest) = (Uuid::new_v4(), Uuid::new_v4());
    let profile = Profile::new(format!("jug-{host}"));
    let (mut ledger, initial) = Ledger::open(&dsn, &profile, host)?;
    let (epoch, _) = ledger.heartbeat(true, 1)?;
    let action = |expected, intent| Command {
        id: Uuid::new_v4(),
        expected,
        intent,
    };
    let draw = action(0, Intent::DrawWater);
    let (same, ack) = ledger.execute(guest, epoch, draw, None)?;
    assert_eq!(
        (same.revision, ack.outcome),
        (initial.revision, Outcome::HostOnly)
    );
    let (same, ack) = ledger.execute(host, epoch, draw, Some(Outcome::Obstructed))?;
    assert_eq!((same.jug, ack.outcome), (initial.jug, Outcome::Obstructed));
    let (full, ack) = ledger.execute(host, epoch, draw, None)?;
    assert_eq!(
        (full.jug.carried, full.jug.remaining(), ack.outcome),
        (2, 1, Outcome::Filled)
    );
    let (same, ack) = ledger.execute(host, epoch, action(1, Intent::DrawWater), None)?;
    assert_eq!((same, ack.outcome), (full, Outcome::Stale));
    let mut grid = TerrainGrid::new(
        MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
        Arc::new(TerrainChunk::water(0)),
    )
    .unwrap();
    grid.insert(
        arch::key(),
        Arc::new(district::generate(arch::key(), Default::default()).unwrap()),
    );
    let mut ecs = specs::World::new();
    let keeper = ecs.create_entity().build();
    let mut crossing = Crossing::default();
    let pos = orun::feet(orun::PLANK);
    let low = pos + Vec3::new(0., 1., 0.);
    let high = low + Vec3::new(-1., 0., 1.);
    let now = Instant::now();
    // Downhill, sidestep, a respawn and an actual fitted deck.
    for p in [
        high,
        low,
        low + Vec3::unit_y(),
        high + Vec3::unit_y(),
        low,
        high - Vec3::unit_x() * 8.,
    ] {
        crossing.observe(Some((keeper, p)), full, &grid);
        assert!(!crossing.pending());
    }
    for (p, b) in arch::updates(true) {
        grid.set(p, b).unwrap();
    }
    for p in [low, high] {
        crossing.observe(
            Some((keeper, p)),
            Snapshot {
                planked: true,
                ..full
            },
            &grid,
        );
        assert!(!crossing.pending());
    }
    for (p, b) in arch::updates(false) {
        grid.set(p, b).unwrap();
    }
    for p in [low, high] {
        crossing.observe(Some((keeper, p)), full, &grid);
    }
    let Some(Job::Action(_, _, _, first, ..)) = crossing.poll(host, full, now) else {
        panic!("missed spill")
    };
    assert!(crossing.poll(host, full, now).is_none());
    let (cut, _) = ledger.execute(guest, epoch, action(1, Intent::FellOrchardTree), None)?;
    let (_, ack) = ledger.execute(host, epoch, first, None)?;
    assert_eq!(ack.outcome, Outcome::Stale);
    let Some(Job::Action(_, _, _, spill, ..)) = crossing.poll(host, cut, now) else {
        panic!("lost spill")
    };
    assert_ne!(spill.id, first.id);
    let (wet, ack) = ledger.execute(host, epoch, spill, None)?;
    assert_eq!(
        (wet.jug.carried, wet.jug.spilled, ack.outcome),
        (1, 1, Outcome::Spilled)
    );
    let Some(Job::Action(_, _, _, retry, ..)) =
        crossing.poll(host, cut, now + Duration::from_secs(1))
    else {
        panic!("no retry")
    };
    assert_eq!(retry, spill);
    ledger.close(2)?;
    drop(ledger);
    let (mut ledger, restored) = Ledger::open(&dsn, &profile, host)?;
    assert_eq!(restored, wet);
    let (epoch, _) = ledger.heartbeat(true, 3)?;
    for cmd in [draw, retry] {
        let (same, ack) = ledger.execute(host, epoch, cmd, Some(Outcome::OutOfReach))?;
        assert!(ack.replay);
        assert_eq!(same.jug, wet.jug);
    }
    crossing.observe(Some((keeper, high)), restored, &grid);
    assert!(!crossing.pending());
    let pour = action(3, Intent::WaterHerbs);
    let (_, ack) = ledger.execute(guest, epoch, pour, None)?;
    assert_eq!(ack.outcome, Outcome::HostOnly);
    let (one, ack) = ledger.execute(host, epoch, pour, None)?;
    assert_eq!(
        (one.jug.watered, one.jug.carried, ack.outcome),
        (1, 0, Outcome::Watered)
    );
    let (open, _) = ledger.execute(
        host,
        epoch,
        action(4, Intent::SetSluice { diverted: true }),
        None,
    )?;
    assert_eq!((open.jug, open.crop_flow), (one.jug, 2));
    let (last, _) = ledger.execute(host, epoch, action(5, Intent::DrawWater), None)?;
    assert_eq!((last.jug.carried, last.jug.remaining()), (1, 0));
    let (done, _) = ledger.execute(host, epoch, action(6, Intent::WaterHerbs), None)?;
    for attempt in [Intent::DrawWater, Intent::Spill, Intent::WaterHerbs] {
        let (same, ack) = ledger.execute(host, epoch, action(7, attempt), None)?;
        assert_eq!((same, ack.outcome), (done, Outcome::Stale));
    }
    let (same, ack) = ledger.execute(host, epoch, pour, None)?;
    assert_eq!((same, ack.replay, ack.revision), (done, true, 4));
    assert_eq!(
        (
            done.jug.watered,
            done.jug.carried,
            done.jug.spilled,
            done.logs
        ),
        (2, 0, 1, 1)
    );
    ledger.close(4)?;
    drop(ledger);
    let (_, restored) = Ledger::open(&dsn, &profile, host)?;
    assert_eq!(restored, done);
    Ok(())
}
