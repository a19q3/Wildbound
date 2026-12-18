//! Real room streams, geometry, stock and worker ownership. Nothing is
//! credited for the walk until a loaded animal reaches a valid recipient.
use super::*;
use crate::orun::{Completion, Job, crossing::joinery::advance};
use Outcome::*;
use Tile::*;
use common::orun::work::orders::{Action, Product, Request};

fn walk_until(t: &mut Trial, done: impl Fn(Yard) -> bool) {
    for _ in 0..30 {
        if done(t.yard()) {
            return;
        }
        t.step();
    }
    panic!("freight did not reach its next stop: {:?}", t.yard());
}

#[test]
fn a_single_trip_takes_the_paid_pair_from_each_kind_of_station() {
    use common::orun::work::Bill;
    for (product, item) in [
        (Product::Boards, "board"),
        (Product::Charcoal, "charcoal"),
        (Product::Sleeves, "sleeve"),
        (Product::Copper, "blank"),
    ] {
        let req = Request {
            pos: point(124, 385),
            product,
            action: Action::MakeTwo,
        };
        let (_, paid) = req.apply(None, 0, false, product.recipe().input).unwrap();
        let running = paid.cycle.unwrap();
        assert_eq!(running.order.unwrap().trips(), 1);
        let end = running.left_ms(0);
        let finished = running
            .produce(end, Bill::default())
            .unwrap()
            .cycle
            .unwrap();
        assert_eq!(finished.order.unwrap().trips(), 1);
        let take = Request {
            action: Action::Collect,
            ..req
        };
        let cargo = take.pick(finished, end).unwrap();
        assert_eq!(cargo.bill, Bill::default());
        assert!(cargo.cycle.is_none_or(|c| c.order.is_none()));
        assert_eq!(product.pair().lines().collect::<Vec<_>>(), vec![(item, 2)]);
    }
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn two_pairs_travel_to_the_flag_or_a_nearby_keeper_once() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("haul-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let flag = point(121, 382);
    let tree = point(124, 384);
    let kiln = point(124, 385) + Vec3::unit_z();
    assert_ne!(kiln.xy().wpos_to_cpos(), flag.xy().wpos_to_cpos());
    let supply = Order::Supply {
        rack: kiln,
        product: Product::Charcoal,
    };
    let request = |action| {
        Intent::Production(Request {
            pos: kiln,
            product: Product::Charcoal,
            action,
        })
    };
    let crew_cmd = |t: &Trial, order| Intent::Crew {
        epoch: t.snapshot().epoch,
        order,
    };
    let rack = |t: &Trial| {
        let read = |peer: &Peer| {
            peer.works
                .iter()
                .find_map(|p| p.cycle(kiln))
                .unwrap()
                .order
                .unwrap()
        };
        assert_eq!(read(&t.a), read(&t.b));
        read(&t.a)
    };
    // Five permanent soil loads and two temporarily held by the press.
    t.material(7);
    t.stand(true, point(122, 384));
    t.submit(true, work(tree, Coppice), Built);
    t.order(true, Order::Pitch(flag));
    t.stand(true, point(122, 385));
    t.submit(true, work(point(124, 385), Footing), Founded);
    t.submit(true, work(kiln, Press), Built);
    t.submit(true, work(kiln, Kiln), PressedClay);
    t.submit(true, work(kiln, Cut), Reclaimed);
    t.submit(true, work(kiln, Kiln), Built);
    assert_eq!(t.snapshot().logs, 0);
    t.submit(true, request(Action::KeepFour), Stocking);
    t.stand(false, point(126, 385));
    t.submit(false, crew_cmd(&t, supply), HostOnly);
    t.order(true, supply);
    t.step();
    assert_eq!(t.yard().job.unwrap().pause, Some(Pause::Rack));
    t.order(true, Order::Cancel);
    assert!(t.yard().job.is_none());
    assert_eq!(t.snapshot().fill, 2);
    let dispatch = t.order(true, supply);
    let job = t.yard().job.unwrap();
    assert_eq!(job.freight.unwrap().trips, 2);
    t.submit(true, request(Action::Collect), Reserved);
    advance(&mut t, crew, 46)?;
    t.stand(true, point(122, 384));
    t.submit(true, work(tree, Coppice), HarvestLogs);
    advance(&mut t, crew, 1)?;
    advance(&mut t, crew, 26)?;
    assert_eq!(rack(&t).ready, 2);
    let mut frames = vec![t.snapshot()];
    let edits = t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>();
    t.stand(true, point(120, 386));
    // Seal off the destination behind the worker. Even with a clear
    // approach to the rack there must be a way home before taking a pair.
    t.step();
    t.step();
    let outgoing = t.yard();
    assert_eq!(outgoing.job.unwrap().cursor, 2);
    let x = Vec3::unit_x();
    let y = Vec3::unit_y();
    for side in [x, -x, y, -y] {
        for z in 0..3 {
            t.state
                .set_block(flag + side + Vec3::unit_z() * z, Footing.block());
        }
    }
    t.state.apply_terrain_changes(|_, _| {});
    t.step();
    assert_eq!(t.yard().feet, outgoing.feet);
    assert_eq!(t.yard().job.unwrap().pause, Some(Pause::Obstacle));
    assert!(!t.yard().job.unwrap().carrying);
    assert_eq!(rack(&t).ready, 2);
    regenerate(&mut t.state, &t.room);
    t.sync();
    walk_until(&mut t, |y| y.job.is_some_and(|j| j.carrying));
    assert_eq!(rack(&t).ready, 0);
    assert_eq!(t.snapshot().joinery.coal, None);
    frames.push(t.snapshot());
    let cargo = t.yard();
    assert_eq!(cargo.job.unwrap().id, job.id);
    t.stand(false, flag);
    t.step();
    assert_eq!(t.yard().job.unwrap().pause, Some(Pause::Occupied));
    assert_eq!(t.yard().feet, cargo.feet);
    frames.push(t.snapshot());
    let first = cargo.job.unwrap().recall();
    t.submit(true, crew_cmd(&t, first), OutOfReach);
    t.submit(true, crew_cmd(&t, Order::Cancel), Stale);
    assert_eq!(t.snapshot().joinery.coal, None);
    t.stop();
    let mut t = start(&mut wire)?;
    t.stand(true, point(120, 386));
    t.stand(false, point(126, 385));
    assert_eq!(t.yard().worker, cargo.worker);
    assert!(t.yard().job.unwrap().carrying);
    t.retry(dispatch, Ordered, dispatch.expected + 1);
    advance(&mut t, crew, 16)?;
    assert_eq!(rack(&t).ready, 2);
    t.step();
    t.step();
    frames.push(t.snapshot());
    walk_until(&mut t, |y| y.feet == flag);
    assert_eq!(t.snapshot().joinery.coal, None);
    // Roll back between the stock credit and commit. The cargo must be
    // redeliverable without another pickup.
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
            Completion::Step(_) => panic!("interrupted receipt escaped the writer"),
            _ => {},
        }
    }
    t.lose_writer();
    let mut t = start(&mut wire)?;
    t.stand(true, point(120, 386));
    t.stand(false, point(126, 385));
    assert_eq!(t.snapshot().joinery.coal, None);
    assert!(t.yard().job.unwrap().carrying);
    t.step();
    assert_eq!(t.snapshot().joinery.coal, Some(2));
    frames.push(t.snapshot());
    assert!(!t.yard().job.unwrap().carrying);
    assert_eq!(t.yard().job.unwrap().freight.unwrap().trips, 1);
    walk_until(&mut t, |y| y.job.is_some_and(|j| j.carrying));
    assert_eq!(rack(&t).ready, 0);
    // The closest working face is on top of the coppice. Reject a
    // floating keeper, then hand the parcel down one safe stair.
    let step = t.yard().feet - Vec3::unit_x();
    assert_eq!(step.z, flag.z + 1);
    t.stand(true, step);
    let second = t.yard().job.unwrap().recall();
    t.submit(true, crew_cmd(&t, second), Obstructed);
    assert_eq!(t.snapshot().joinery.coal, Some(2));
    t.stand(true, step.with_z(flag.z));
    t.submit(true, crew_cmd(&t, first), Stale);
    t.submit(false, crew_cmd(&t, second), HostOnly);
    let handoff = t.order(true, second);
    assert!(t.yard().job.is_none());
    t.retry(handoff, Ordered, handoff.expected + 1);
    assert_eq!(t.snapshot().joinery.coal, Some(4));
    assert_eq!((t.snapshot().fill, t.snapshot().logs), (2, 0));
    let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
    let row = db.query_one(
        "SELECT count(*), count(delivered), count(distinct picked), count(distinct delivered)
        FROM orun_freight WHERE campaign=$1 AND job=$2::text::uuid",
        &[&profile.campaign, &job.id.to_string()],
    )?;
    for i in 0..4 {
        assert_eq!(row.get::<_, i64>(i), 2);
    }
    t.stand(true, point(126, 385));
    t.submit(true, request(Action::Stop), Stopped);
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_FREIGHT_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("freight.ron"), ron::to_string(&(frames, edits))?)?;
    }
    Ok(())
}
