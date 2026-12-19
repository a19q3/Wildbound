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
        (Product::Cord, "cord"),
    ] {
        let req = Request {
            pos: point(124, 385),
            product,
            action: Action::MakeTwo,
        };
        let (_, paid) = req.apply(None, 0, true, product.recipe().input).unwrap();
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
    t.submit(true, request(Action::Rush), PriorityChanged);
    t.submit(true, request(Action::SetAside), ReservesChanged);
    assert!(rack(&t).rush);
    assert_eq!(t.yard().job, Some(job));
    t.submit(true, request(Action::Collect), Reserved);
    advance(&mut t, crew, 46)?;
    t.stand(true, point(122, 384));
    t.submit(true, work(tree, Coppice), HarvestLogs);
    advance(&mut t, crew, 1)?;
    advance(&mut t, crew, 26)?;
    assert_eq!(rack(&t).ready, 2);
    assert!(!rack(&t).rush && !rack(&t).running);
    assert_eq!(t.snapshot().logs, 1);
    t.stand(true, point(122, 385));
    t.submit(true, request(Action::SetAside), ReservesChanged);
    advance(&mut t, crew, 1)?;
    assert!(rack(&t).running);
    assert_eq!(t.snapshot().logs, 0);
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

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_paid_pair_goes_straight_into_a_beam_and_the_worker_walks_home() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("frame-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let flag = point(121, 382);
    let rack = point(124, 385);
    let post = point(124, 382);
    let up = Vec3::unit_z();
    let beam = point(123, 382) + up;
    let edge = point(122, 382) + up;
    let timber = point(124, 384);
    let pose = point(122, 380);
    let site = |t: &mut Trial| {
        t.stand(true, pose);
        t.stand(false, point(126, 380));
    };
    let capture = |t: &Trial| {
        (
            t.snapshot(),
            t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>(),
        )
    };
    let frame = Order::Frame { rack, beam };
    let cmd = |t: &Trial| Intent::Crew {
        epoch: t.snapshot().epoch,
        order: frame,
    };
    let batch = |action| {
        Intent::Production(Request {
            pos: rack,
            product: Product::Boards,
            action,
        })
    };
    assert_ne!(beam.xy().wpos_to_cpos(), rack.xy().wpos_to_cpos());
    t.material(4);
    let tools = [
        (384, Coppice),
        (385, ReedBed),
        (386, SplitBlock),
        (387, Twister),
    ];
    for (y, tile) in tools {
        t.stand(true, point(122, y));
        t.submit(true, work(point(124, y), tile), Built);
    }
    advance(&mut t, crew, 46)?;
    t.stand(true, point(122, 384));
    t.submit(true, work(timber, Coppice), HarvestLogs);
    t.stand(true, point(122, 385));
    t.submit(true, work(rack, ReedBed), HarvestReeds);
    t.submit(true, work(rack, Cut), Reclaimed);
    t.stand(true, point(122, 387));
    t.submit(true, work(point(124, 387), Twister), Twisted);
    t.stand(true, point(122, 386));
    for _ in 0..3 {
        t.submit(true, work(point(124, 386), SplitBlock), Sawing);
        advance(&mut t, crew, 31)?;
        t.submit(true, work(point(124, 386), SplitBlock), BoardsReady);
    }
    t.stand(true, point(122, 385));
    t.submit(true, work(rack, Bench), Built);
    t.submit(true, batch(Action::MakeTwo), Queued);
    assert_eq!(t.snapshot().logs, 0);
    site(&mut t);
    t.order(true, Order::Pitch(flag));
    t.submit(true, cmd(&t), NeedPost);
    t.submit(true, work(post, Post), Built);
    t.submit(true, work(post + up, Post), Built);
    t.submit(true, work(edge, Floor), NeedPost);
    // Use the last two loose boards on a second column. No free boards
    // may be needed to commission or finish a job paid from the rack.
    let spare = point(125, 383);
    t.stand(true, point(126, 383));
    t.submit(true, work(spare, Post), Built);
    t.submit(true, work(spare + up, Post), Built);
    site(&mut t);
    assert_eq!(t.snapshot().joinery.boards, Some(0));
    t.submit(true, work(beam, Beam), NeedBoards);
    t.submit(false, cmd(&t), HostOnly);
    let order = t.order(true, frame);
    let job = t.yard().job.unwrap();
    t.step();
    assert_eq!(t.yard().job.unwrap().pause, Some(Pause::Rack));
    t.submit(true, work(beam, Beam), Reserved);
    t.stand(true, point(122, 384));
    t.submit(true, work(timber, Coppice), HarvestLogs);
    advance(&mut t, crew, 1)?;
    advance(&mut t, crew, 31)?;
    site(&mut t);
    let mut frames = vec![capture(&t)];
    walk_until(&mut t, |y| y.job.unwrap().carrying);
    assert_eq!(t.snapshot().joinery.boards, Some(0));
    frames.push(capture(&t));
    // Pull the bearing after pickup. Only the removed post enters stock.
    t.submit(true, work(post + up, Cut), Reclaimed);
    t.step();
    assert_eq!(t.yard().job.unwrap().pause, Some(Pause::Bearing));
    assert_eq!(t.snapshot().joinery.boards, Some(1));
    assert!(t.yard().job.unwrap().carrying);
    t.submit(true, work(post + up, Post), Built);
    walk_until(&mut t, |y| y.job.unwrap().taps == 2);
    frames.push(capture(&t));
    t.step();
    assert_eq!(t.yard().job.unwrap().taps, 3);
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
            Completion::Step(_) => panic!("uncommitted beam escaped the writer"),
            _ => {},
        }
    }
    t.lose_writer();
    let mut t = start(&mut wire)?;
    site(&mut t);
    assert_eq!(t.state.get_block(beam), Some(Block::empty()));
    assert_eq!(t.yard().job.unwrap().taps, 3);
    t.step();
    assert_eq!(t.snapshot().joinery.boards, Some(0));
    assert_eq!(t.yard().job.unwrap().freight.unwrap().trips, 0);
    assert!(!t.yard().job.unwrap().carrying);
    frames.push(capture(&t));
    assert_ne!(t.yard().feet, flag);
    t.stop();
    let mut t = start(&mut wire)?;
    site(&mut t);
    t.retry(order, Ordered, order.expected + 1);
    walk_until(&mut t, |y| y.job.is_none());
    assert_eq!(t.yard().feet, flag);
    t.submit(true, work(post + up, Cut), Bearing);
    t.stand(true, point(126, 383));
    t.submit(true, work(spare + up, Cut), Reclaimed);
    t.submit(true, work(spare, Cut), Reclaimed);
    site(&mut t);
    t.submit(true, work(edge, Floor), Built);
    t.submit(true, work(beam, Cut), Bearing);
    frames.push(capture(&t));
    for peer in [&mut t.a, &mut t.b] {
        peer.refresh(&t.state);
        assert_eq!(*peer.view.get(beam).unwrap(), Beam.block());
        assert_eq!(*peer.view.get(edge).unwrap(), Floor.block());
    }
    t.submit(true, work(edge, Cut), Reclaimed);
    let salvage = t.submit(true, work(beam, Cut), Reclaimed);
    t.retry(salvage, Reclaimed, salvage.expected + 1);
    assert_eq!(t.snapshot().joinery.boards, Some(4));
    t.submit(true, work(beam, Beam), Built);
    assert_eq!(t.snapshot().joinery.boards, Some(2));
    let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
    let row = db.query_one(
        "SELECT f.item,w.tile,w.bill->>'board', (SELECT sum(quantity)::bigint FROM orun_work_line \
         WHERE campaign=f.campaign AND item='board') FROM orun_freight f JOIN orun_work w ON \
         f.campaign=w.campaign AND f.delivered=w.revision WHERE f.campaign=$1 AND \
         f.job=$2::text::uuid",
        &[&profile.campaign, &job.id.to_string()],
    )?;
    assert_eq!(row.get::<_, &str>(0), "board");
    assert_eq!(row.get::<_, i16>(1), Beam as i16);
    assert_eq!(row.get::<_, &str>(2), "-2");
    assert_eq!(row.get::<_, i64>(3), 2);
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_FRAME_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("frame.ron"), ron::to_string(&frames)?)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_loaded_pair_takes_the_dry_lane_until_the_gutter_goes_in() -> Result<()> {
    wet_return(false)
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_drip_on_the_flag_costs_one_beat_even_across_a_restart() -> Result<()> {
    wet_return(true)
}

fn wet_return(flag_under_drip: bool) -> Result<()> {
    use crate::orun::crossing::joinery::{prepare, rain};
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(dsn.parse::<postgres::Config>()?.get_dbname().is_some_and(|s| s.starts_with("wildbound_test")));
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("drip-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    prepare(&mut t, crew, 0)?;
    let up = Vec3::unit_z();
    let rack = point(124, 385);
    let wet = point(122, 385);
    let flag = if flag_under_drip { wet } else { point(120, 385) };
    let post = point(122, 387);
    let roof = point(122, 386) + up * 2;
    let drain = point(121, 386);
    t.stand(true, point(123, 386));
    t.submit(true, work(rack, Bench), Built);
    t.submit(true, work(rack, Gutter), MadeGutters);
    t.submit(true, work(post, Post), Built);
    t.submit(true, work(post + up, Post), Built);
    t.submit(true, work(roof, Panel), Built);
    t.stand(true, point(120, 384));
    t.order(true, Order::Pitch(flag));
    let worker = t.yard().worker;
    let pair = |t: &mut Trial| -> Result<()> {
        t.stand(true, point(124, 387));
        t.submit(true, Intent::Production(Request {
            pos: rack, product: Product::Boards, action: Action::MakeTwo,
        }), Queued);
        advance(t, crew, 32)?;
        t.order(true, Order::Supply { rack, product: Product::Boards });
        let mut crossed = t.yard().feet == wet;
        for _ in 0..10 {
            t.step();
            crossed |= t.yard().feet == wet;
            if t.yard().job.unwrap().carrying { break; }
        }
        assert!(crossed, "empty approach should still take the short lane");
        assert!(t.yard().job.unwrap().carrying);
        assert_eq!(t.yard().feet, point(123, 385));
        Ok(())
    };
    use rtsim::rule::orun::range::Cover;
    let cover = |t: &Trial, p| {
        let room = t.room.0.as_ref().unwrap();
        let survey = common::orun::work::eaves::Survey {
            grid: &t.state.terrain(),
            tile: |cell| room.work_tile(cell),
        };
        crate::orun::range::measure(
            &survey, &t.state.weather_grid(), common::orun::crew::centre(p),
        ).unwrap().cover
    };
    let capture = |t: &Trial| (
        t.snapshot(),
        t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>(),
    );
    rain(&mut t, 0.);
    assert_eq!(cover(&t, wet), Cover::Open);
    rain(&mut t, 0.8);
    assert_eq!(cover(&t, wet), Cover::Drip);
    assert_eq!(cover(&t, roof - up * 2), Cover::Eave);
    pair(&mut t)?;
    let loaded = t.yard().job.unwrap();
    let pause = Some(common::orun::crew::Pause::Drip(wet));
    if flag_under_drip {
        t.step();
        assert_eq!(t.yard().feet, point(123, 385));
        assert_eq!(t.yard().job.unwrap().pause, pause);
    }
    assert_eq!(t.snapshot().joinery.boards, Some(1));
    t.stop();

    let mut t = start(&mut wire)?;
    t.stand(true, point(124, 387));
    rain(&mut t, 0.8);
    assert_eq!(t.yard().worker, worker);
    assert_eq!(t.yard().job.unwrap().id, loaded.id);
    assert!(t.yard().job.unwrap().carrying);
    assert_eq!(cover(&t, wet), Cover::Drip);
    if flag_under_drip {
        assert_eq!(t.yard().job.unwrap().pause, pause);
        t.step();
        assert_eq!(t.yard().feet, wet);
        walk_until(&mut t, |y| y.job.is_none());
        assert_eq!(t.snapshot().joinery.boards, Some(3));
        t.stop();
        return Ok(());
    }
    let mut frames = vec![capture(&t)];
    let mut detour = Vec::new();
    for _ in 0..12 {
        if t.yard().job.is_none() { break; }
        t.step();
        assert_ne!(t.yard().feet, wet);
        detour.push(t.yard().feet);
    }
    assert!(t.yard().job.is_none() && detour.len() > 4, "{detour:?}");
    assert_eq!(t.snapshot().joinery.boards, Some(3));
    pair(&mut t)?;
    let second = t.yard().job.unwrap();
    t.stand(true, point(120, 387));
    t.submit(true, work(drain, Fill), Packed);
    frames.push(capture(&t));
    t.submit(true, work(drain + up, Gutter), Built);
    assert_eq!(cover(&t, wet), Cover::Open);
    assert_eq!(cover(&t, roof - up * 2), Cover::Eave);
    frames.push(capture(&t));
    t.stand(true, point(124, 387));
    t.step();
    assert_eq!(t.yard().feet, wet, "the gutter should reopen the short return");
    assert_eq!(t.yard().job.unwrap().id, second.id);
    walk_until(&mut t, |y| y.job.is_none());
    assert_eq!(t.yard().worker, worker);
    assert_eq!(t.snapshot().joinery.boards, Some(5));
    assert_eq!(t.snapshot().logs, 0);
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_EAVE_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("eaves.ron"), ron::to_string(&frames)?)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_low_saw_turn_keeps_the_same_boards_until_the_ceiling_is_lifted() -> Result<()> {
    saw_turn(false)
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn opening_a_second_pickup_face_releases_the_waiting_pair_without_rebuilding() -> Result<()> {
    saw_turn(true)
}

fn saw_turn(built_before_dispatch: bool) -> Result<()> {
    use crate::orun::crossing::joinery::{prepare, rain};
    use common::orun::crew::LoadAxis;
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(dsn.parse::<postgres::Config>()?.get_dbname().is_some_and(|s| s.starts_with("wildbound_test")));
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("turn-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    prepare(&mut t, crew, 0)?;
    let up = Vec3::unit_z();
    let flag = point(120, 385);
    let post = point(122, 385);
    let face = point(123, 385);
    let rack = point(124, 385);
    let ceiling = face + up * 2;
    t.stand(true, point(122, 386));
    t.submit(true, work(rack, Bench), Built);
    t.submit(true, Intent::Production(Request {
        pos: rack, product: Product::Boards, action: Action::MakeTwo,
    }), Queued);
    advance(&mut t, crew, 32)?;
    rain(&mut t, 0.);
    t.stand(true, point(120, 384));
    t.order(true, Order::Pitch(flag));
    let worker = t.yard().worker;
    let north = point(124, 384);
    if built_before_dispatch {
        t.stand(true, point(122, 386));
        t.submit(true, work(post, Post), Built);
        t.submit(true, work(post + up, Post), Built);
        t.submit(true, work(ceiling, Panel), Built);
        t.stand(true, point(126, 386));
        for side in [north, point(125, 385), point(124, 386)] {
            t.submit(true, work(side, Fill), Packed);
        }
        // Give the keeper a clear sightline over the new bank.
        t.stand(true, point(124, 386) + up);
    } else {
        t.stand(true, point(124, 387));
    }
    t.order(true, Order::Supply { rack, product: Product::Boards });
    if built_before_dispatch {
        let before = t.snapshot().joinery.boards.unwrap();
        let id = t.yard().job.unwrap().id;
        t.step();
        let held = t.yard().job.unwrap();
        assert_eq!(held.pause, Some(Pause::Turn(ceiling)));
        assert_eq!(held.freight.unwrap().axis, LoadAxis::Free);
        assert!(!held.carrying && t.yard().feet == flag);
        let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
        let receipts = |db: &mut postgres::Client| -> Result<i64> {
            Ok(db.query_one(
                "SELECT count(*) FROM orun_freight WHERE campaign=$1 AND job=$2::text::uuid",
                &[&profile.campaign, &id.to_string()],
            )?.get(0))
        };
        assert_eq!(receipts(&mut db)?, 0);
        let ready = |t: &Trial| t.a.works.iter().find_map(|p| p.cycle(rack))
            .and_then(|c| c.order).map_or(0, |o| o.ready);
        assert_eq!(ready(&t), 2);
        t.stand(true, point(126, 384));
        t.submit(true, work(north, Cut), Reclaimed);
        t.stand(true, point(124, 387));
        walk_until(&mut t, |y| y.job.unwrap().carrying);
        assert_eq!(t.yard().feet, north);
        assert_eq!(t.yard().job.unwrap().id, id);
        assert_eq!(t.yard().job.unwrap().freight.unwrap().axis, LoadAxis::Y);
        assert_eq!(receipts(&mut db)?, 1);
        assert_eq!(ready(&t), 0);
        walk_until(&mut t, |y| y.job.is_none());
        assert_eq!(t.snapshot().joinery.boards, Some(before + 2));
        assert_eq!(receipts(&mut db)?, 1);
        t.stop();
        return Ok(());
    }
    walk_until(&mut t, |y| y.job.unwrap().carrying);
    let job = t.yard().job.unwrap();
    assert_eq!(t.yard().feet, face);
    assert_eq!(job.freight.unwrap().axis, LoadAxis::X);
    let capture = |t: &Trial| (
        t.snapshot(),
        t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>(),
    );
    let mut frames = vec![capture(&t)];
    // The two-high post closes the straight route. A side step remains.
    t.stand(true, point(122, 386));
    t.submit(true, work(post, Post), Built);
    t.submit(true, work(post + up, Post), Built);
    frames.push(capture(&t));
    t.submit(true, work(ceiling, Panel), Built);
    t.stand(true, point(124, 387));
    t.step();
    let stalled = t.yard().job.unwrap();
    assert_eq!(stalled.pause, Some(Pause::Turn(ceiling)));
    assert!(stalled.carrying && stalled.id == job.id);
    assert_eq!(t.yard().feet, face);
    frames.push(capture(&t));
    let stock = t.snapshot().joinery.boards;
    t.step();
    assert_eq!(t.yard().job.unwrap(), stalled);
    t.stop();

    let mut t = start(&mut wire)?;
    rain(&mut t, 0.);
    t.stand(true, point(124, 387));
    t.step();
    let saved = t.yard().job.unwrap();
    assert_eq!(saved.pause, stalled.pause);
    assert_eq!(saved.freight, stalled.freight);
    assert_eq!(saved.cursor, stalled.cursor);
    assert_eq!(t.snapshot().joinery.boards, stock);
    t.stand(true, point(122, 386));
    t.submit(true, work(ceiling, Cut), Reclaimed);
    // Refit at the next socket without demolishing the post.
    t.submit(true, work(post + up * 2, Post), Built);
    t.submit(true, work(ceiling + up, Panel), Built);
    let before = t.snapshot().joinery.boards.unwrap();
    t.stand(true, point(124, 387));
    t.step();
    let moved = t.yard().job.unwrap();
    assert_eq!(moved.id, stalled.id);
    assert_eq!(moved.pause, None);
    assert_eq!(moved.freight.unwrap().axis, LoadAxis::Y);
    assert_eq!(moved.cursor, saved.cursor + 1);
    assert_eq!(t.yard().feet.x, face.x);
    frames.push(capture(&t));
    walk_until(&mut t, |y| y.job.is_none());
    assert_eq!(t.yard().worker, worker);
    assert_eq!(t.yard().feet, flag);
    assert_eq!(t.snapshot().joinery.boards, Some(before + 2));
    let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
    let row = db.query_one(
        "SELECT count(*), count(delivered) FROM orun_freight WHERE campaign=$1 AND job=$2::text::uuid",
        &[&profile.campaign, &job.id.to_string()],
    )?;
    assert_eq!((row.get::<_, i64>(0), row.get::<_, i64>(1)), (1, 1));
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_TURN_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("turn.ron"), ron::to_string(&frames)?)?;
    }
    Ok(())
}

#[test]
fn a_straight_pass_another_face_and_another_axis_can_each_save_a_low_turn() {
    use common::{
        orun::crew::{Freight, Ground, LoadAxis, centre},
        terrain::{CoordinateConversions, MapSizeLg, TerrainChunk, TerrainGrid},
        vol::WriteVol,
    };
    use std::sync::Arc;
    let start = point(123, 385);
    let up = Vec3::unit_z();
    let x = Vec3::unit_x();
    let y = Vec3::unit_y();
    let shelf = |floor: &[Vec3<i32>], low: Vec3<i32>| {
        let mut grid = TerrainGrid::new(
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(orun::SEA)),
        ).unwrap();
        for &p in floor {
            let key = p.xy().wpos_to_cpos();
            if !grid.contains_key_real(key) {
                grid.insert(key, Arc::new(TerrainChunk::water(orun::SEA)));
            }
            grid.set(p - up, Footing.block()).unwrap();
        }
        grid.set(low + up * 2, Panel.block()).unwrap();
        grid
    };
    let board = Freight::pair(Product::Boards, None);
    let yard = Yard {
        source: start + y * 2, feet: start, worker: Uuid::new_v4(), job: None, grant: None,
    };
    let rack = start + x;
    let grid = shelf(&[start, start + y, yard.source], start);
    let ground = Ground { grid: &grid, actors: &[], drips: &[] };
    let horizontal = Freight { axis: LoadAxis::X, ..board };
    let vertical = Freight { axis: LoadAxis::Y, ..board };
    assert_eq!(ground.freight(yard, rack, board, false), Err(Pause::Turn(start + up * 2)));
    assert_eq!(ground.freight(yard, rack, horizontal, true), Err(Pause::Turn(start + up * 2)));
    assert_eq!(ground.freight(yard, rack, vertical, true).unwrap().loaded.len(), 3);
    for product in [Product::Cord, Product::Charcoal, Product::Sleeves, Product::Copper] {
        let soft = Freight::pair(product, None);
        assert!(ground.freight(yard, rack, soft, true).is_ok());
    }
    let occupied = Ground { actors: &[centre(start + y)], ..ground };
    assert_eq!(occupied.freight(yard, rack, vertical, true), Err(Pause::Occupied));
    let broken = shelf(&[start, yard.source], start);
    let hole = Ground { grid: &broken, ..ground };
    assert_eq!(hole.freight(yard, rack, horizontal, true), Err(Pause::Obstacle));

    // The east-facing pickup is impossible. Move around to lift from
    // the north, unless the receipt has already left the rack.
    let far = shelf(&[start, start + y, yard.source, rack + y], start);
    let spare = Ground { grid: &far, ..ground };
    let trial = spare.freight(yard, rack, board, false).unwrap();
    assert_eq!(trial.approach.last(), Some(&(rack + y)));
    assert_eq!(trial.loaded.first(), trial.approach.last());
    assert_eq!(spare.freight(yard, rack, horizontal, true), Err(Pause::Turn(start + up * 2)));

    // The shortest branch explored first reaches the elbow along Y.
    // A cell-only visited set would throw away the viable X approach.
    let elbow = start + x + y;
    let end = elbow + x;
    let fork = shelf(&[start, start + x, start + y, elbow, end], elbow);
    let ground = Ground { grid: &fork, ..ground };
    let yard = Yard { source: end, ..yard };
    let route = ground.freight(yard, start - x, horizontal, true).unwrap();
    assert_eq!(route.loaded, [start, start + y, elbow, end]);
    let direct = Freight { beam: Some(end + x), ..horizontal };
    let path = ground.freight(yard, start - x, direct, true).unwrap();
    assert_eq!(path.loaded, route.loaded);
    assert_eq!(path.home, [end]);
}
