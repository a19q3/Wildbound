//! Split a rotated walkway across the chunk boundary. The first footing
//! travels by pack, the second goes in by hand, the deck is a second trip.
use super::*;
use crate::orun::{Completion, Job};
use Outcome::*;
use Tile::*;
use common::orun::work::plan::{Request, Site};

fn until(t: &mut Trial, done: impl Fn(Yard) -> bool) {
    for _ in 0..40 {
        if done(t.yard()) {
            return;
        }
        t.step();
    }
    panic!("incomplete assembly: {:?}", t.yard());
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_shared_walkway_loads_one_kit_and_survives_a_lost_writer() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("assembly-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let flag = point(121, 382);
    let first = point(124, 385);
    let second = point(124, 386);
    let up = Vec3::unit_z();
    let anchor = point(124, 384);
    let base = point(124, 383);
    let site = Site { anchor, turn: 2 };
    let stand = |t: &mut Trial| {
        t.stand(true, point(122, 385));
        t.stand(false, point(126, 383));
    };
    let capture = |t: &Trial| {
        (
            t.snapshot(),
            t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>(),
        )
    };
    let request = |t: &Trial| Intent::Crew {
        epoch: t.snapshot().epoch,
        order: Order::Assemble,
    };
    t.material(4);
    stand(&mut t);
    t.order(true, Order::Pitch(flag));
    t.submit(true, work(first, Footing), Founded);
    t.submit(true, work(second, Footing), Founded);
    t.submit(true, work(second + up, Deck), Decked);
    t.submit(
        true,
        Intent::Drawing(Request::Trace {
            first,
            last: second + up,
        }),
        PlanSaved,
    );
    t.submit(true, Intent::Drawing(Request::Pin(site)), PlanPinned);
    t.submit(false, request(&t), HostOnly);
    let order = t.order(true, Order::Assemble);
    t.step();
    assert_eq!(t.yard().job.unwrap().pause, Some(Pause::Supplies));
    assert_eq!(t.snapshot().fill, 0);
    let mut frames = vec![capture(&t)];
    t.submit(true, Intent::Drawing(Request::Lift), Reserved);
    t.submit(true, work(second + up, Cut), Reclaimed);
    t.submit(true, work(second, Cut), Reclaimed);
    t.submit(true, work(first, Cut), Reclaimed);
    let logs = t.snapshot().logs;
    // Someone occupies the first choice. Go to the other support now.
    t.stand(false, base);
    t.step();
    let j = t.yard().job.unwrap();
    assert!(j.carrying);
    assert_eq!(j.target, anchor);
    assert_eq!((t.snapshot().fill, t.snapshot().logs), (2, logs));
    t.step();
    frames.push(capture(&t));
    t.stop();

    let mut t = start(&mut wire)?;
    stand(&mut t);
    t.retry(order, Ordered, order.expected + 1);
    assert_eq!(t.yard().job.unwrap().id, j.id);
    t.order(true, Order::Grant(Some(crew[1])));
    t.submit(
        false,
        Intent::FitPart(Edit {
            pos: base,
            tile: Footing,
        }),
        Founded,
    );
    assert_eq!((t.snapshot().fill, t.snapshot().logs), (0, logs));
    assert_eq!(
        t.yard()
            .job
            .unwrap()
            .assembly
            .unwrap()
            .remaining
            .count_ones(),
        2
    );
    assert!(!t.yard().grant.unwrap().footing);
    t.stand(false, anchor);
    t.step();
    assert_eq!(t.yard().job.unwrap().pause, Some(Pause::Occupied));
    assert!(t.yard().job.unwrap().carrying);
    stand(&mut t);
    until(&mut t, |y| y.job.unwrap().taps == 2);
    frames.push(capture(&t));
    until(&mut t, |y| {
        y.job.is_some_and(|j| j.target == base + up && j.carrying)
    });
    assert_eq!(t.snapshot().logs, logs - 1);
    assert_eq!(
        t.yard()
            .job
            .unwrap()
            .assembly
            .unwrap()
            .remaining
            .count_ones(),
        1
    );
    t.step();
    frames.push(capture(&t));
    until(&mut t, |y| y.job.unwrap().taps == 3);
    t.room
        .0
        .as_ref()
        .unwrap()
        .jobs
        .send(Job::InterruptSettlement)?;
    t.queue_step();
    let rx = t.room.0.as_mut().unwrap().done.get_mut();
    loop {
        match rx.recv_timeout(Duration::from_secs(5))? {
            Completion::Unavailable => break,
            Completion::Step(_) => panic!("uncommitted deck published"),
            _ => {},
        }
    }
    t.lose_writer();
    let mut t = start(&mut wire)?;
    stand(&mut t);
    assert_eq!(t.state.get_block(base + up), Some(Block::empty()));
    assert_eq!(t.yard().job.unwrap().taps, 3);
    t.step();
    assert_eq!(t.snapshot().logs, logs - 1);
    frames.push(capture(&t));
    until(&mut t, |y| y.job.is_none());
    assert_eq!(t.yard().feet, flag);
    t.submit(true, request(&t), PlanNoFrame);
    for peer in [&mut t.a, &mut t.b] {
        peer.refresh(&t.state);
        for (p, tile) in [(anchor, Footing), (base, Footing), (base + up, Deck)] {
            assert_eq!(peer.view.get(p).ok().copied(), Some(tile.block()));
        }
    }
    frames.push(capture(&t));

    // Recall an actual load. Free the target now, but credit only at the flag.
    t.submit(true, work(base + up, Cut), Reclaimed);
    t.order(true, Order::Assemble);
    t.step();
    t.step();
    assert_eq!(t.snapshot().logs, logs - 1);
    assert_ne!(t.yard().feet, flag);
    let recall = t.order(true, Order::Cancel);
    assert_eq!(t.snapshot().logs, logs - 1);
    assert!(!t.yard().held(base + up));
    t.stop();
    let mut t = start(&mut wire)?;
    stand(&mut t);
    t.retry(recall, Ordered, recall.expected + 1);
    until(&mut t, |y| y.job.is_none());
    t.retry(recall, Ordered, recall.expected + 1);
    assert_eq!(t.snapshot().logs, logs);
    assert_eq!(t.state.get_block(base + up), Some(Block::empty()));
    t.submit(true, Intent::Drawing(Request::Lift), PlanLifted);
    t.stop();
    if let Some(path) = std::env::var_os("ORUN_ASSEMBLY_DIR") {
        let path = std::path::PathBuf::from(path);
        std::fs::create_dir_all(&path)?;
        std::fs::write(path.join("assembly.ron"), ron::to_string(&frames)?)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_recalled_kit_waits_for_space_and_cannot_rebuild_a_manual_part() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("return-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let flag = point(121, 382);
    let first = point(124, 385);
    let anchor = point(124, 384);
    t.material(2);
    t.stand(true, point(122, 385));
    t.order(true, Order::Pitch(flag));
    t.submit(true, work(first, Footing), Founded);
    t.submit(
        true,
        Intent::Drawing(Request::Trace { first, last: first }),
        PlanSaved,
    );
    t.submit(
        true,
        Intent::Drawing(Request::Pin(Site { anchor, turn: 0 })),
        PlanPinned,
    );
    t.submit(true, work(first, Cut), Reclaimed);
    let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
    assert_eq!(
        db.execute(
            "UPDATE orun_stock SET fill_limit=2 WHERE campaign=$1 AND item='fill'",
            &[&profile.campaign]
        )?,
        1
    );
    t.order(true, Order::Assemble);
    t.step();
    t.step();
    assert_eq!(t.snapshot().fill, 0);
    assert!(t.yard().job.unwrap().carrying);
    t.submit(
        true,
        Intent::FitPart(Edit {
            pos: anchor,
            tile: Footing,
        }),
        Reserved,
    );
    t.stand(true, point(122, 386));
    for y in [386, 387] {
        t.submit(true, work(point(124, y) - Vec3::unit_z(), Cut), Excavated);
    }
    t.order(true, Order::Cancel);
    until(&mut t, |y| {
        y.job.is_some_and(|j| j.pause == Some(Pause::StoreFull))
    });
    assert_eq!(t.yard().feet, flag);
    let take = t.yard().job.unwrap().recall();
    assert!(matches!(take, Order::Receive { .. }));
    let claim = |t: &Trial| Intent::Crew {
        epoch: t.snapshot().epoch,
        order: take,
    };
    t.submit(true, claim(&t), OutOfReach);
    t.stand(true, flag);
    t.submit(true, claim(&t), StoreFull);
    t.stop();
    let mut t = start(&mut wire)?;
    t.stand(true, point(122, 385));
    assert_eq!(t.snapshot().fill, 2);
    assert_eq!(t.yard().job.unwrap().recall(), take);
    t.submit(
        true,
        Intent::FitPart(Edit {
            pos: anchor,
            tile: Footing,
        }),
        Founded,
    );
    assert_eq!(t.snapshot().fill, 0);
    t.stand(true, flag);
    let c = t.order(true, take);
    t.retry(c, Ordered, c.expected + 1);
    assert!(t.yard().job.is_none());
    assert_eq!(t.snapshot().fill, 2);
    assert_eq!(t.state.get_block(anchor), Some(Footing.block()));
    t.submit(true, claim(&t), Stale);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_lintel_keeps_its_paid_brick_until_both_piers_are_sound() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("lintel-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let flag = point(121, 382);
    let up = Vec3::unit_z();
    let first = point(124, 385);
    let last = point(124, 387);
    let middle = point(124, 386) + up;
    let anchor = point(124, 384);
    let lintel = point(124, 383) + up;
    let spot = |t: &mut Trial| {
        t.stand(true, point(122, 385));
        t.stand(false, point(126, 385));
    };
    t.material(6);
    spot(&mut t);
    t.order(true, Order::Pitch(flag));
    t.submit(true, work(first, Footing), Founded);
    t.submit(true, work(first + up, Press), Built);
    t.submit(true, work(first + up, Press), Pressed);
    t.submit(true, work(first + up, Cut), Reclaimed);
    t.submit(true, work(first + up, Pier), Built);
    t.submit(true, work(last, Footing), Founded);
    t.submit(true, work(last + up, Pier), Built);
    t.submit(true, work(middle, Lintel), Built);
    t.submit(
        true,
        Intent::Drawing(Request::Trace {
            first,
            last: last + up,
        }),
        PlanSaved,
    );
    t.submit(
        true,
        Intent::Drawing(Request::Pin(Site { anchor, turn: 2 })),
        PlanPinned,
    );
    for p in [middle, last + up, last, first + up, first] {
        t.submit(true, work(p, Cut), Reclaimed);
    }
    assert_eq!((t.snapshot().fill, t.snapshot().bricks), (4, Some(4)));
    t.order(true, Order::Assemble);
    // The lintel occurs before one of its supports in the saved order.
    for _ in 0..5 {
        until(&mut t, |y| y.job.unwrap().carrying);
        if t.yard().job.unwrap().target == lintel {
            break;
        }
        until(&mut t, |y| !y.job.unwrap().carrying);
    }
    assert_eq!(t.yard().job.unwrap().target, lintel);
    assert_eq!((t.snapshot().fill, t.snapshot().bricks), (0, Some(1)));
    t.submit(true, work(anchor + up, Cut), Reclaimed);
    t.step();
    assert_eq!(t.yard().job.unwrap().pause, Some(Pause::Bearing));
    assert_eq!(t.snapshot().bricks, Some(2));
    t.stop();
    let mut t = start(&mut wire)?;
    spot(&mut t);
    t.submit(true, work(anchor + up, Pier), Built);
    until(&mut t, |y| y.job.is_none());
    assert_eq!(t.state.get_block(lintel), Some(Lintel.block()));
    assert_eq!(t.snapshot().bricks, Some(1));
    t.submit(true, work(anchor + up, Cut), Bearing);
    t.stop();
    Ok(())
}
