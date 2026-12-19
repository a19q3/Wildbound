use super::*;
use crate::orun::worker::Job;
use orun::work::{Cycle, Tile::*};

pub(super) fn advance(t: &mut Trial, crew: [Uuid; 2], seconds: u64) -> Result<()> {
    pulse(&mut t.room, &t.state, &crew, seconds)?;
    t.sync();
    Ok(())
}

pub(super) fn pulse(room: &mut Room, state: &State, crew: &[Uuid], seconds: u64) -> Result<()> {
    let r = room.0.as_mut().unwrap();
    r.scripted_pulse = true;
    r.pulse = r.pulse.max(Instant::now()) + Duration::from_secs(seconds);
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let caravan = r.caravan_step(state);
    let weather = Some(r.conditions(state));
    r.jobs.send(Job::Heartbeat {
        caravan,
        weather,
        feet: Default::default(),
        crew: crew.to_vec(),
        connection: r.connection,
        present: r.present.clone(),
        tick: 30 + r.pump.beat(),
        sent: r.pulse,
    })?;
    r.jobs.send(Job::Flush(tx))?;
    rx.recv_timeout(Duration::from_secs(5))?;
    room.drain(state, 14);
    Ok(())
}

pub(super) fn rain(t: &mut Trial, amount: f32) {
    let mut grid = common::weather::WeatherGrid::new(Vec2::broadcast(4));
    for (_, cell) in grid.iter_mut() {
        cell.rain = amount;
    }
    *t.state.weather_grid_mut() = grid;
}

fn cycle(t: &Trial, pos: Vec3<i32>) -> Cycle {
    let read = |peer: &Peer| peer.works.iter().find_map(|p| p.cycle(pos));
    assert_eq!(read(&t.a), read(&t.b));
    read(&t.a).expect("both peers received the station clock")
}

// The two workshops use the same starter clearing, tools and hand recipes.
pub(super) fn prepare(t: &mut Trial, crew: [Uuid; 2], extra_harvests: usize) -> Result<()> {
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    for x in [124, 123] {
        for y in [382, 383] {
            t.stand(true, cell(122, y));
            t.submit(true, work(cell(x, y) - up, Cut), Outcome::Excavated);
        }
    }
    let tools = [
        (384, Coppice),
        (385, ReedBed),
        (386, SplitBlock),
        (387, Twister),
    ];
    for (y, tile) in tools {
        t.stand(true, cell(122, y));
        t.submit(true, work(cell(124, y), tile), Outcome::Built);
    }
    let logs = work(cell(124, 384), Coppice);
    let harvest = work(cell(124, 385), ReedBed);
    let split = work(cell(124, 386), SplitBlock);
    t.stand(true, cell(122, 384));
    t.submit(true, logs, Outcome::Working);
    assert_eq!(t.snapshot().fill, 0);
    for i in 0..3 {
        advance(t, crew, 46)?;
        t.stand(true, cell(122, 384));
        t.submit(true, logs, Outcome::HarvestLogs);
        if i < 2 {
            t.stand(true, cell(122, 385));
            t.submit(true, harvest, Outcome::HarvestReeds);
            t.submit(true, harvest, Outcome::Working);
        }
    }
    assert_eq!(
        (t.snapshot().logs, t.snapshot().joinery.reeds),
        (6, Some(6))
    );
    t.stand(true, cell(122, 387));
    for _ in 0..3 {
        t.submit(true, work(cell(124, 387), Twister), Outcome::Twisted);
    }
    t.submit(true, work(cell(124, 387), Twister), Outcome::NeedReeds);
    t.stand(true, cell(122, 386));
    for _ in 0..4 {
        t.submit(true, split, Outcome::Sawing);
        t.submit(true, work(cell(124, 386), Cut), Outcome::CollectFirst);
        advance(t, crew, 29)?;
        t.submit(true, split, Outcome::Working);
        advance(t, crew, 1)?;
        t.submit(true, split, Outcome::BoardsReady);
    }
    for _ in 0..extra_harvests {
        advance(t, crew, 31)?;
        t.stand(true, cell(122, 385));
        t.submit(true, harvest, Outcome::HarvestReeds);
    }
    for (y, _) in tools {
        t.stand(true, cell(122, y));
        t.submit(true, work(cell(124, y), Cut), Outcome::Reclaimed);
    }
    let s = t.snapshot();
    assert_eq!(
        (s.fill, s.logs, s.joinery.boards, s.joinery.cord),
        (4, 2, Some(8), Some(3))
    );
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn joinery_from_four_soil_six_logs_and_six_reeds_survives_a_wet_restart() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("join-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    prepare(&mut t, crew, 0)?;
    let bench = cell(124, 385);
    for y in [387, 386] {
        t.stand(true, cell(122, y));
        for dz in [0, 1] {
            t.submit(true, work(cell(124, y) + up * dz, Post), Outcome::Built);
        }
    }
    for y in [386, 385] {
        t.stand(true, cell(122, y));
        t.submit(true, work(cell(124, y) + up * 2, Panel), Outcome::Built);
    }
    t.stand(true, cell(122, 385));
    t.submit(true, work(bench, Bench), Outcome::Built);
    for x in [123, 122] {
        t.stand(true, cell(x, 387));
        t.submit(true, work(cell(x, 385), Footing), Outcome::Founded);
        t.submit(true, work(cell(x, 385) + up, Deck), Outcome::Decked);
    }
    let s = t.snapshot();
    assert_eq!(
        (s.fill, s.logs, s.joinery.boards, s.joinery.cord),
        (0, 0, Some(0), Some(0))
    );
    assert!(!s.felled);
    // Fund a test run with the untouched orchard log.
    t.stand(
        true,
        orun::world(orun::TREE).with_z(orun::SEA + 24) + Vec3::unit_x(),
    );
    t.submit(true, Intent::FellOrchardTree, Outcome::Felled);
    t.stand(true, cell(124, 384));
    let run = work(bench, Bench);
    // A native obstruction on the open side blocks both the feed lane
    // and the turn. It has no row in the chalk ledger.
    let lane = cell(125, 385);
    let bank = *t.state.terrain().get(lane).unwrap();
    t.state.set_block(lane, Footing.block());
    t.state.apply_terrain_changes(|_, _| {});
    let inspection = |t: &Trial| {
        t.room.0.as_ref().unwrap().survey_stations(
            orun::work::Edit {
                pos: bench,
                tile: Bench,
            },
            &t.state.terrain(),
        )
    };
    assert_eq!(inspection(&t).get(&bench), Some(&false));
    t.state.set_block(lane, bank);
    t.state.apply_terrain_changes(|_, _| {});
    assert_eq!(inspection(&t).get(&bench), Some(&true));
    let paid = t.submit(true, run, Outcome::Sawing);
    let dry = cycle(&t, bench);
    assert_eq!(dry.left_ms(dry.at), 20_000);
    t.stand(true, cell(122, 386));
    t.submit(true, work(cell(123, 386) - up, Cut), Outcome::Excavated);
    assert_eq!(cycle(&t, bench), dry);
    t.stand(true, cell(124, 384));
    advance(&mut t, crew, 10)?;
    t.submit(true, work(bench + up * 2, Cut), Outcome::Reclaimed);
    let wet = cycle(&t, bench);
    assert!(!wet.sheltered);
    assert_eq!(wet.left_ms(wet.at), 15_000);
    t.stop();
    let mut t = start(&mut wire)?;
    assert_eq!(cycle(&t, bench), wet);
    t.stand(true, cell(124, 384));
    t.send(true, paid);
    replies(&mut t.room, &t.state, 10, paid.id);
    t.sync();
    t.ack(true, paid, Outcome::Sawing, true);
    assert_eq!(t.snapshot().logs, 0);
    t.submit(true, run, Outcome::Working);
    advance(&mut t, crew, 16)?;
    let collected = t.submit(true, run, Outcome::BoardsReady);
    t.send(true, collected);
    replies(&mut t.room, &t.state, 10, collected.id);
    t.sync();
    t.ack(true, collected, Outcome::BoardsReady, true);
    t.submit(true, run, Outcome::NeedTimber);
    assert_eq!(t.snapshot().joinery.boards, Some(3));
    let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
    let row = db.query_one(
        "SELECT sum(quantity)::bigint FROM orun_work_line
        WHERE campaign=$1 AND item='board'",
        &[&profile.campaign],
    )?;
    assert_eq!(row.get::<_, i64>(0), 3);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_shaded_loft_stops_in_still_air_and_delivers_two_real_pairs() -> Result<()> {
    use Outcome::*;
    use orun::{
        crew::Order,
        work::orders::{Action::*, Product::Cord, Request},
    };
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(dsn.parse::<postgres::Config>()?.get_dbname()
        .is_some_and(|s| s.starts_with("wildbound_test")));
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("loft-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    prepare(&mut t, crew, 2)?;
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    let floor = cell(124, 385);
    let rack = floor + up;
    let roof = rack + up * 2;
    let shutter = cell(125, 385) + up;
    let flag = cell(121, 385);
    let west = cell(122, 385);
    let east = cell(126, 385);
    let job = |action| Intent::Production(Request {pos: rack, product: Cord, action});
    let frame = |t: &Trial| (
        t.snapshot(),
        t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>(),
        cycle(t, rack),
    );
    let stock = |t: &Trial| {
        let s = t.snapshot().joinery;
        (s.boards.unwrap(), s.cord.unwrap(), s.reeds.unwrap())
    };
    assert_eq!(stock(&t), (8, 3, 6));
    t.stand(true, west);
    t.submit(true, work(floor, DryingRack), NeedLoft);
    for dz in 0..=2 {
        t.stand(true, cell(122, 386));
        t.submit(true, work(cell(124, 386) + up * dz, Post), Built);
    }
    t.stand(true, west);
    t.submit(true, work(floor, Floor), Built);
    t.submit(true, work(rack, DryingRack), Built);
    t.submit(true, work(floor, Cut), Bearing);
    t.stand(false, east);
    t.submit(false, job(KeepFour), HostOnly);
    t.submit(true, job(SetAside), ReservesChanged);
    let ticket = t.submit(true, job(KeepFour), Stocking);
    advance(&mut t, crew, 32)?;
    let idle = cycle(&t, rack);
    assert!(idle.blocked && !idle.order.unwrap().running);
    assert_eq!(stock(&t), (3, 2, 6));
    let mut frames = vec![frame(&t)];
    t.submit(true, work(roof, Panel), Built);
    advance(&mut t, crew, 1)?;
    assert_eq!(stock(&t), (2, 1, 3));
    assert!(cycle(&t, rack).order.unwrap().running);
    frames.push(frame(&t));
    advance(&mut t, crew, 8)?;
    t.stand(false, cell(126, 384));
    t.stand(true, east);
    t.submit(true, work(shutter - up, Post), Built);
    t.submit(true, work(shutter, Post), Built);
    let held = cycle(&t, rack);
    assert!(held.blocked && held.order.unwrap().running);
    assert_eq!(held.left_ms(held.at), 12_000);
    advance(&mut t, crew, 45)?;
    assert_eq!(cycle(&t, rack), held);
    frames.push(frame(&t));
    t.stop();

    let mut t = start(&mut wire)?;
    t.stand(true, west);
    assert_eq!(cycle(&t, rack), held);
    t.send(true, ticket);
    replies(&mut t.room, &t.state, 10, ticket.id);
    t.sync();
    t.ack(true, ticket, Stocking, true);
    t.submit(true, work(rack, Cut), OrderActive);
    t.submit(true, job(Collect), Working);
    assert_eq!(stock(&t), (0, 1, 3));
    t.stand(true, east);
    t.submit(true, work(shutter, Cut), Reclaimed);
    t.submit(true, work(shutter - up, Cut), Reclaimed);
    advance(&mut t, crew, 11)?;
    assert_eq!(cycle(&t, rack).order.unwrap().ready, 0);
    advance(&mut t, crew, 2)?;
    let pair = cycle(&t, rack).order.unwrap();
    assert_eq!((pair.ready, pair.running), (2, false));
    assert_eq!(stock(&t), (2, 1, 3));
    frames.push(frame(&t));
    t.stand(true, west);
    t.submit(true, job(SetAside), ReservesChanged);
    advance(&mut t, crew, 1)?;
    assert_eq!(stock(&t), (2, 1, 0));
    t.submit(true, work(roof, Cut), Reclaimed);
    advance(&mut t, crew, 21)?;
    assert!(cycle(&t, rack).blocked);
    assert_eq!(cycle(&t, rack).order.unwrap().ready, 2);
    frames.push(frame(&t));
    t.submit(true, work(roof, Panel), Built);
    advance(&mut t, crew, 21)?;
    assert_eq!(cycle(&t, rack).order.unwrap().ready, 4);
    frames.push(frame(&t));
    t.submit(true, job(Stop), Stopped);
    t.order(true, Order::Pitch(flag));
    t.order(true, Order::Supply {rack, product: Cord});
    t.stand(true, cell(122, 387));
    let mut loaded = false;
    for _ in 0..64 {
        let Some(j) = t.snapshot().yard.unwrap().job else { break };
        if j.carrying && !loaded {
            assert_eq!(stock(&t), (2, 1, 0));
            frames.push(frame(&t));
            loaded = true;
        }
        t.step();
    }
    assert!(loaded && t.snapshot().yard.unwrap().job.is_none());
    assert_eq!(stock(&t), (2, 5, 0));
    t.stand(true, west);
    t.submit(true, work(rack, Cut), Reclaimed);
    assert_eq!(stock(&t), (3, 6, 0));
    t.submit(true, work(floor, Cut), Reclaimed);
    let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
    let row = db.query_one(
        "SELECT sum(quantity)::bigint FROM orun_work_line WHERE campaign=$1 AND item='cord'",
        &[&profile.campaign],
    )?;
    assert_eq!(row.get::<_, i64>(0), 6);
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_LOFT_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(std::path::Path::new(&dir).join("loft.ron"), ron::to_string(&frames)?)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_shaded_loft_keeps_its_paid_reeds_through_rain_and_a_shuttered_restart() -> Result<()> {
    use Outcome::*;
    use orun::work::orders::{Action::*, Product::Cord, Request};

    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(dsn.parse::<postgres::Config>()?.get_dbname()
        .is_some_and(|s| s.starts_with("wildbound_test")));
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("slats-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    let rack = cell(124, 385) + up;
    let job = |action| Intent::Production(Request { pos: rack, product: Cord, action });
    let frame = |t: &Trial| (
        t.snapshot(),
        t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>(),
        cycle(t, rack),
    );
    prepare(&mut t, crew, 2)?;
    t.stand(true, cell(122, 386));
    for dz in 0..=2 {
        t.submit(true, work(cell(124, 386) + up * dz, Post), Built);
    }
    t.stand(true, cell(122, 385));
    t.stand(false, cell(126, 385));
    t.submit(true, work(rack - up, Floor), Built);
    t.submit(true, work(rack, DryingRack), Built);
    t.submit(true, work(rack + up * 2, Panel), Built);
    rain(&mut t, 0.6);
    advance(&mut t, crew, 1)?;
    t.submit(true, job(KeepFour), Stocking);
    let waiting = cycle(&t, rack).order.unwrap();
    assert!(waiting.exposed() && !waiting.running);
    t.submit(false, job(CloseShutters), HostOnly);
    advance(&mut t, crew, 32)?;
    assert_eq!(t.snapshot().joinery.reeds, Some(6));
    rain(&mut t, 0.01);
    advance(&mut t, crew, 1)?;
    let mut frames = vec![frame(&t)];
    assert_eq!(t.snapshot().joinery.reeds, Some(3));
    rain(&mut t, 0.7);
    advance(&mut t, crew, 8)?;
    let wet = cycle(&t, rack);
    assert!(wet.order.unwrap().exposed() && !wet.blocked);
    assert_eq!(wet.left_ms(wet.at), 12_000);
    advance(&mut t, crew, 45)?;
    assert_eq!(cycle(&t, rack), wet);
    frames.push(frame(&t));
    let shut = t.submit(true, job(CloseShutters), ShuttersClosed);
    t.tank_retry(shut, ShuttersClosed);
    t.submit(true, job(CloseShutters), Stale);
    let slow = cycle(&t, rack);
    assert_eq!(slow.left_ms(slow.at), 24_000);
    assert!(slow.order.unwrap().shuttered);
    frames.push(frame(&t));
    advance(&mut t, crew, 6)?;
    assert_eq!(t.snapshot().joinery.reeds, Some(3));
    t.stop();

    let mut t = start(&mut wire)?;
    t.stand(true, cell(122, 385));
    let restored = cycle(&t, rack);
    assert!(restored.order.unwrap().shuttered);
    t.tank_retry(shut, ShuttersClosed);
    rain(&mut t, 0.0);
    advance(&mut t, crew, 1)?;
    let open = t.submit(true, job(OpenShutters), ShuttersOpen);
    t.tank_retry(open, ShuttersOpen);
    let fast = cycle(&t, rack);
    assert!(!fast.order.unwrap().spray && !fast.order.unwrap().shuttered);
    assert!((8_000..=9_000).contains(&fast.left_ms(fast.at)));
    advance(&mut t, crew, 8)?;
    assert_eq!(cycle(&t, rack).order.unwrap().ready, 0);
    advance(&mut t, crew, 1)?;
    assert_eq!(cycle(&t, rack).order.unwrap().ready, 2);
    assert_eq!(t.snapshot().joinery.reeds, Some(0));
    frames.push(frame(&t));

    // A keeper can still adjust the second pair behind a carrier claim,
    // without taking the first pair from under the worker.
    use orun::crew::Order;
    t.order(true, Order::Pitch(cell(121, 385)));
    t.order(true, Order::Supply { rack, product: Cord });
    let claim = t.snapshot().yard.unwrap().job.unwrap();
    t.submit(true, job(Collect), Reserved);
    t.submit(true, job(CloseShutters), ShuttersClosed);
    assert_eq!(cycle(&t, rack).order.unwrap().ready, 2);
    t.submit(true, job(OpenShutters), ShuttersOpen);
    assert_eq!(t.snapshot().yard.unwrap().job, Some(claim));
    t.submit(true, job(Collect), Reserved);
    t.order(true, Order::Cancel);
    t.submit(true, job(Stop), Stopped);
    advance(&mut t, crew, 20)?;
    assert_eq!(cycle(&t, rack).order.unwrap().ready, 4);
    t.submit(true, job(Collect), Collected);
    assert_eq!(t.snapshot().joinery.cord, Some(5));
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_LOFT_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(std::path::Path::new(&dir).join("shutters.ron"), ron::to_string(&frames)?)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_cistern_wall_stops_a_paid_pair_until_the_kit_is_packed() -> Result<()> {
    use Outcome::*;
    use orun::{
        tank::{Op, Plan},
        work::orders::{Action, Product, Request},
    };
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(dsn.parse::<postgres::Config>()?.get_dbname()
        .is_some_and(|s| s.starts_with("wildbound_test")));
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("air-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    let rack = cell(124, 385) + up;
    let order = |action| Intent::Production(Request {pos: rack, product: Product::Cord, action});
    prepare(&mut t, crew, 1)?;
    t.gather_soil(18);
    let plan = Plan::new(cell(121, 387) + up, 0);
    let face = plan.approach() - up;
    for y in 384..=387 {
        for x in 120..=123 {
            t.stand(true, cell(x, y + 1));
            t.submit(true, work(cell(x, y), Fill), Packed);
        }
    }
    t.stand(true, cell(126, 386));
    for dz in 0..=2 {
        t.submit(true, work(cell(124, 386) + up * dz, Post), Built);
    }
    t.stand(true, cell(126, 385));
    t.submit(true, work(rack - up, Floor), Built);
    t.submit(true, work(rack, DryingRack), Built);
    t.submit(true, work(rack + up * 2, Panel), Built);
    t.submit(true, order(Action::MakeTwo), Queued);
    advance(&mut t, crew, 8)?;
    let paid = t.snapshot().joinery;
    assert_eq!(paid.reeds, Some(0));
    t.stand(true, face);
    t.stand(false, cell(126, 384));
    let frame = |t: &Trial| (
        t.snapshot(),
        t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>(),
        cycle(t, rack),
    );
    let mut frames = vec![frame(&t)];
    let put = t.tank_op(Op::Place(plan), TankBuilt);
    let held = cycle(&t, rack);
    assert!(held.blocked && held.order.unwrap().running);
    assert_eq!(held.left_ms(held.at), 12_000);
    t.tank_retry(put, TankBuilt);
    advance(&mut t, crew, 37)?;
    assert_eq!(cycle(&t, rack), held);
    assert_eq!(t.snapshot().joinery, paid);
    frames.push(frame(&t));
    t.stop();

    let mut t = start(&mut wire)?;
    assert_eq!(cycle(&t, rack), held);
    t.stand(true, face);
    let pack = t.tank_op(Op::Pack(put.id), TankPacked);
    let open = cycle(&t, rack);
    assert!(!open.blocked);
    assert_eq!(open.left_ms(open.at), 12_000);
    t.tank_retry(pack, TankPacked);
    assert_eq!(cycle(&t, rack), open);
    frames.push(frame(&t));
    t.stop();

    let mut t = start(&mut wire)?;
    assert_eq!(cycle(&t, rack), open);
    t.stand(true, cell(126, 385));
    advance(&mut t, crew, 11)?;
    assert_eq!(cycle(&t, rack).order.unwrap().ready, 0);
    advance(&mut t, crew, 2)?;
    frames.push(frame(&t));
    t.submit(true, order(Action::Collect), Collected);
    let done = t.snapshot();
    assert_eq!(done.joinery.reeds, Some(0));
    assert_eq!(done.joinery.cord, Some(paid.cord.unwrap() + 2));
    assert_eq!((done.fill, done.logs), (2, 2));
    let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
    let row = db.query_one(
        "SELECT count(*),sum(quantity)::bigint FROM orun_work_line
         WHERE campaign=$1 AND item='reed' AND recipe='order.v1'",
        &[&profile.campaign],
    )?;
    assert_eq!((row.get::<_, i64>(0), row.get::<_, i64>(1)), (1, -3));
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_LOFT_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(std::path::Path::new(&dir).join("cistern.ron"), ron::to_string(&frames)?)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_mill_below_the_spillway_charges_one_cut_and_keeps_the_next_measure_for_the_keeper() -> Result<()> {
    use Outcome::*;
    use orun::{
        tank::{Op, Plan},
        work::orders::{Action::*, Product::Boards, Request},
    };
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(dsn.parse::<postgres::Config>()?.get_dbname()
        .is_some_and(|s| s.starts_with("wildbound_test")));
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("mill-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    let plan = Plan::new(cell(123, 386) + up, 1);
    let bench = plan.saw();
    assert_eq!(bench, cell(124, 384));
    let roof = bench + up * 2;
    let tool = work(bench, Bench);
    let job = |action| Intent::Production(Request { pos: bench, product: Boards, action });
    let frame = |t: &Trial| (
        t.snapshot(),
        t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>(),
        cycle(t, bench),
    );
    prepare(&mut t, crew, 0)?;
    t.gather_soil(19);
    t.stand(true, cell(125, 384));
    let tree = work(cell(126, 384), Coppice);
    t.submit(true, tree, Built);
    advance(&mut t, crew, 46)?;
    t.submit(true, tree, HarvestLogs);
    t.submit(true, work(cell(126, 384), Cut), Reclaimed);
    for y in 384..=387 {
        for x in 120..=123 {
            t.stand(true, cell(x, y + 1));
            t.submit(true, work(cell(x, y), Fill), Packed);
        }
    }
    t.stand(true, cell(125, 383));
    t.submit(true, work(cell(124, 383) - up, Fill), Packed);
    t.stand(true, cell(125, 384));
    for h in 0..=1 {
        t.submit(true, work(cell(124, 383) + up * h, Post), Built);
    }
    t.submit(true, tool, Built);
    t.submit(true, job(RunSaw), NeedSpillway);
    t.stand(true, plan.approach() - up);
    t.stand(false, cell(126, 384));
    let unit = t.tank_op(Op::Place(plan), TankBuilt).id;
    t.stand(true, cell(125, 384));
    t.submit(true, job(RunSaw), NeedDrySaw);
    t.submit(true, work(roof, Panel), Built);
    t.submit(true, job(RunSaw), TankEmpty);
    assert_eq!(t.snapshot().logs, 3);
    t.load(district::terrace::pool_key());
    t.stand(true, cell(258, 329) - up * 3);
    t.tank_op(Op::Fetch(unit), TankLifted);
    t.stand(true, plan.approach() - up);
    t.tank_op(Op::Fill(unit), TankFilled);
    t.stand(true, cell(125, 384));
    t.submit(false, job(RunSaw), HostOnly);
    let start_cut = t.submit(true, job(RunSaw), SawPowered);
    t.tank_retry(start_cut, SawPowered);
    t.submit(true, job(RunSaw), Stale);
    let loaded = t.inspect_tank();
    assert_eq!((loaded.milled, loaded.water, t.snapshot().logs), (1, 1, 2));
    let cut = cycle(&t, bench);
    assert_eq!(cut.left_ms(cut.at), 15_000);
    let mut frames = vec![frame(&t)];
    advance(&mut t, crew, 5)?;
    t.submit(true, work(roof, Cut), Reclaimed);
    let wet = cycle(&t, bench);
    assert_eq!(wet.left_ms(wet.at), 20_000);
    assert!(!wet.sheltered && wet.mill == Some(plan.turn));
    frames.push(frame(&t));
    t.stop();

    let mut t = start(&mut wire)?;
    t.stand(true, cell(125, 384));
    t.tank_retry(start_cut, SawPowered);
    assert_eq!(cycle(&t, bench), wet);
    assert_eq!(t.inspect_tank(), loaded);
    advance(&mut t, crew, 6)?;
    t.submit(true, work(roof, Panel), Built);
    let dry = cycle(&t, bench);
    assert!((6_900..=7_000).contains(&dry.left_ms(dry.at)));
    frames.push(frame(&t));
    advance(&mut t, crew, 6)?;
    t.submit(true, tool, Working);
    advance(&mut t, crew, 1)?;
    t.submit(true, tool, BoardsReady);
    t.submit(true, job(KeepFour), Stocking);
    let ordinary = cycle(&t, bench);
    assert_eq!(ordinary.left_ms(ordinary.at), 20_000);
    assert_eq!(t.inspect_tank(), loaded);
    frames.push(frame(&t));
    advance(&mut t, crew, 4)?;
    let mid = t.submit(true, job(RunSaw), SawPowered);
    t.tank_retry(mid, SawPowered);
    let boosted = cycle(&t, bench);
    assert_eq!(boosted.left_ms(boosted.at), 12_000);
    let used = t.inspect_tank();
    assert_eq!((used.water, used.milled, t.snapshot().logs), (0, 2, 1));
    frames.push(frame(&t));
    advance(&mut t, crew, 12)?;
    let next = cycle(&t, bench);
    assert_eq!(next.order.unwrap().ready, 2);
    assert_eq!((next.mill, next.left_ms(next.at)), (None, 20_000));
    t.submit(true, job(RunSaw), TankEmpty);
    t.submit(true, job(Stop), Stopped);
    advance(&mut t, crew, 20)?;
    t.submit(true, job(Collect), Collected);
    assert_eq!(t.snapshot().logs, 0);
    assert_eq!(t.snapshot().joinery.boards, Some(9));
    assert_eq!(t.inspect_tank(), used);
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_MILL_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(std::path::Path::new(&dir).join("mill.ron"), ron::to_string(&frames)?)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_mill_and_a_live_gutter_share_two_measures_without_an_extra_draw() -> Result<()> {
    use Outcome::*;
    use orun::{
        tank::{Line, Op, Plan},
        work::orders::{Action::RunSaw, Product::Boards, Request},
    };
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(dsn.parse::<postgres::Config>()?.get_dbname()
        .is_some_and(|s| s.starts_with("wildbound_test")));
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("mill-row-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let mut t = Trial::start(&mut wire, &profile, &dsn, crew[0], crew[1])?;
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    let plan = Plan::new(cell(121, 385) + up, 0);
    let bench = plan.saw();
    assert_eq!(bench, cell(123, 386));
    prepare(&mut t, crew, 0)?;
    t.gather_soil(20);
    // The hand workshop dug out two cells beneath the next foundation.
    for y in 382..=383 {
        t.stand(true, cell(124, y));
        t.submit(true, work(cell(123, y) - up, Fill), Packed);
    }
    for y in 382..=385 {
        for x in 120..=123 {
            t.stand(true, cell(x, y + 1));
            t.submit(true, work(cell(x, y), Fill), Packed);
        }
    }
    let face = plan.approach() - up;
    t.stand(true, face);
    let unit = t.tank_op(Op::Place(plan), TankBuilt).id;
    t.submit(true, work(bench, Bench), Built);
    t.submit(true, work(bench, Gutter), MadeGutters);
    t.submit(true, work(cell(121, 386), Gutter), Built);
    t.stand(true, cell(122, 387));
    t.submit(true, work(cell(121, 387), Gutter), Built);
    let line = Line::Joined { sections: 2, open: 2, rows: 1 };
    assert_eq!(t.inspect_tank().line, line);
    t.stand(true, cell(124, 387));
    for h in 0..=1 {
        t.submit(true, work(cell(124, 386) + up * h, Post), Built);
    }
    t.stand(true, face);
    t.submit(true, work(bench + up * 2, Panel), Built);
    t.load(district::terrace::pool_key());
    t.stand(true, cell(258, 329) - up * 3);
    t.tank_op(Op::Fetch(unit), TankLifted);
    t.stand(true, face);
    let saw = Intent::Production(Request { pos: bench, product: Boards, action: RunSaw });
    t.submit(true, saw, TankEmpty);
    assert_eq!(t.inspect_tank().can, 2);
    t.tank_op(Op::Fill(unit), TankFilled);
    let cmd = t.submit(true, saw, SawPowered);
    let cut = cycle(&t, bench);
    assert_eq!(cut.left_ms(cut.at), 15_000);
    assert_eq!(t.inspect_tank().water, 1);
    t.tank_op(Op::Water(unit), TankWatered);
    t.tank_retry(cmd, SawPowered);
    let used = t.inspect_tank();
    assert_eq!(used.line, line);
    assert_eq!((used.water, used.milled, used.used, used.lifted), (0, 1, 1, 2));
    assert_eq!(t.snapshot().jug.watered, 1);
    assert_eq!(cycle(&t, bench), cut);
    t.tank_op(Op::Water(unit), TankEmpty);
    // The chamber has already received its water. Packing the empty
    // source cannot reclaim it or duplicate the cut on a lost receipt.
    let pack = t.tank_op(Op::Pack(unit), TankPacked);
    t.tank_retry(pack, TankPacked);
    t.tank_retry(cmd, SawPowered);
    assert_eq!(cycle(&t, bench), cut);
    advance(&mut t, crew, 15)?;
    t.submit(true, work(bench, Bench), BoardsReady);
    assert_eq!(t.snapshot().joinery.boards, Some(3));
    assert!(t.snapshot().tank.is_none());
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn a_cistern_in_the_turning_lane_slows_only_the_remaining_cut() -> Result<()> {
    use Outcome::*;
    use orun::tank::{Op, Plan};
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(dsn.parse::<postgres::Config>()?.get_dbname()
        .is_some_and(|s| s.starts_with("wildbound_test")));
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("lane-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let mut t = Trial::start(&mut wire, &profile, &dsn, crew[0], crew[1])?;
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    let bench = cell(124, 386);
    let plan = Plan::new(cell(121, 387), 0);
    prepare(&mut t, crew, 0)?;
    t.stand(true, cell(122, 387));
    for h in 0..=1 {
        t.submit(true, work(cell(124, 387) + up * h, Post), Built);
    }
    t.stand(true, cell(124, 384));
    t.submit(true, work(cell(125, 386), Post), Built);
    t.submit(true, work(bench + up * 2, Panel), Built);
    t.submit(true, work(bench, Bench), Built);
    t.submit(true, work(bench, Bench), Sawing);
    let dry = cycle(&t, bench);
    assert!(dry.sheltered);
    advance(&mut t, crew, 8)?;
    t.stand(true, plan.approach());
    t.stand(false, plan.inlet());
    t.tank_op(Op::Place(plan), WorkOccupied);
    assert_eq!(cycle(&t, bench), dry);
    t.stand(false, cell(126, 384));
    let put = t.tank_op(Op::Place(plan), TankBuilt);
    let hand = cycle(&t, bench);
    assert!(!hand.sheltered);
    assert_eq!(hand.left_ms(hand.at), 18_000);
    advance(&mut t, crew, 6)?;
    t.tank_op(Op::Pack(put.id), TankPacked);
    let restored = cycle(&t, bench);
    assert!(restored.sheltered);
    assert_eq!(restored.left_ms(restored.at), 8_000);
    t.stand(true, cell(124, 384));
    advance(&mut t, crew, 7)?;
    t.submit(true, work(bench, Bench), Working);
    advance(&mut t, crew, 1)?;
    t.submit(true, work(bench, Bench), BoardsReady);
    assert_eq!(t.snapshot().logs, 1);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn rain_from_a_reed_eave_survives_restart_and_flows_to_the_beds() -> Result<()> {
    use common::orun::tank::{Op, Plan};
    use Outcome::*;
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(dsn.parse::<postgres::Config>()?.get_dbname().is_some_and(|s| s.starts_with("wildbound_test")));
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("eave-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    prepare(&mut t, crew, 0)?;
    let plan = Plan::new(cell(121, 387), 0);
    let bench = cell(124, 387);
    t.stand(true, cell(122, 387));
    t.submit(true, work(bench, Bench), Built);
    t.submit(true, work(bench, Gutter), MadeGutters);
    t.stand(true, plan.approach());
    let unit = t.tank_op(Op::Place(plan), TankBuilt).id;
    let lip = cell(124, 385) + up;
    let post = cell(125, 385);
    let roof = post + up * 2;
    t.stand(true, cell(125, 384));
    for p in [post, post + up] {
        t.submit(true, work(p, Post), Built);
    }
    t.submit(true, work(roof, Panel), Built);
    t.stand(true, cell(124, 384));
    t.submit(true, work(lip - up, Fill), Packed);
    t.submit(true, work(lip, Gutter), Built);
    rain(&mut t, 0.);
    advance(&mut t, crew, 70)?;
    let dry = t.inspect_tank();
    assert_eq!((dry.rain.surface.panels, dry.water), (1, 0));
    rain(&mut t, 0.7);
    advance(&mut t, crew, 1)?;
    let wet = t.inspect_tank();
    assert_eq!((wet.rain.surface.rate, wet.rain.surface.lip), (2, Some(lip)));
    advance(&mut t, crew, 15)?;
    assert_eq!(t.inspect_tank(), wet);
    t.stop();

    let mut t = start(&mut wire)?;
    // Admission sampled the dry default grid. Resume the storm at this
    // observation, without credit for the time spent disconnected.
    assert_eq!(t.inspect_tank().water, 0);
    rain(&mut t, 0.7);
    advance(&mut t, crew, 1)?;
    let resumed = t.inspect_tank();
    let ms = t.room.0.as_ref().unwrap().pump.ms;
    assert!(matches!(resumed.rain.seconds_left(ms), Some(13..=16)), "{resumed:?} at {ms}");
    advance(&mut t, crew, 18)?;
    let filled = t.inspect_tank();
    let full_view = super::tank::frame(&t, None);
    assert_eq!((filled.rain.caught, filled.water, filled.lifted, filled.pumped), (1, 1, 0, 0));
    t.stand(true, plan.approach());
    let watered = t.tank_op(Op::Water(unit), TankWatered);
    t.tank_retry(watered, TankWatered);
    assert_eq!(t.snapshot().jug.watered, 1);
    let released_view = super::tank::frame(&t, None);
    t.stand(true, cell(124, 384));
    t.submit(true, work(lip, Cut), Reclaimed);
    advance(&mut t, crew, 90)?;
    let stopped = t.inspect_tank();
    assert_eq!((stopped.rain.caught, stopped.used, stopped.water), (1, 1, 0));
    assert_eq!(stopped.rain.surface, Default::default());
    if let Some(dir) = std::env::var_os("ORUN_TANK_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        let record = serde_json::json!({
            "elevation": plan.outlet.z - orun::SEA, "connected": plan.connected(),
            "head": plan.head(), "peak_load": filled.load(), "safe_fill": filled.limit(),
            "full": filled, "after": released_view.0.tank, "empty": stopped,
            "rows": released_view.0.jug.watered,
        });
        std::fs::write(dir.join("eave.json"), serde_json::to_string_pretty(&record)?)?;
        std::fs::write(dir.join("eave.ron"), ron::to_string(&[full_view, released_view])?)?;
    }
    t.stop();
    Ok(())
}
