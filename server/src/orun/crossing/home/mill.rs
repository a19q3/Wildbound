//! Native peers commission installed saws. No operator or test path mints
//! timber.
mod arch;
mod commission;
mod cargo;
mod caravan;
mod parcel;
mod river;
mod relief;
use super::*;
use crate::orun::ledger::mill::Visit;
use common::orun::work::Tile::Bench;
use common_net::msg::orun::mill::{Action::*, Quote, Rack, Reply, Request, Result as Status};

fn point(y: i32) -> Vec3<i32> { orun::world(Vec2::new(124, y)).with_z(orun::SEA + 24) }
fn inspect(y: i32, private: bool) -> Request {
    Request {
        id: Uuid::new_v4(),
        pos: point(y),
        private,
        action: Inspect,
        accepted: None,
    }
}
fn accept(req: Request, quote: Quote, action: common_net::msg::orun::mill::Action) -> Request {
    Request {
        id: Uuid::new_v4(),
        action,
        accepted: Some(quote.stamp),
        ..req
    }
}
fn send(t: &mut Trial, a: bool, req: Request) {
    let offset = if matches!(req.action, Land(_))
        && t.state.terrain().get(req.pos).is_ok_and(|b| b.is_solid())
    {
        Vec3::unit_z()
    } else {
        Vec3::zero()
    };
    t.stand(a, req.pos + Vec3::unit_x() + offset);
    let peer = if a { &t.a } else { &t.b };
    peer.game.send(ClientGeneral::OrunMill(req)).unwrap();
    submit(&t.room, &t.state, peer);
}
fn submit(room: &Room, state: &State, peer: &Peer) {
    let ecs = state.ecs();
    let mut clients = ecs.write_storage::<Client>();
    let c = clients.get_mut(peer.entity).unwrap();
    let ClientGeneral::OrunMill(input) = wait_for("mill input", || c.recv(2).unwrap()) else {
        panic!()
    };
    let actor = ecs
        .read_storage::<Player>()
        .get(peer.entity)
        .unwrap()
        .uuid();
    let feet = ecs.read_storage::<Pos>().get(peer.entity).unwrap().0;
    room.mill(
        peer.entity,
        actor,
        c,
        feet,
        true,
        &[feet],
        &state.terrain(),
        input,
    );
}
fn read(t: &mut Trial, a: bool, req: Request) -> Reply {
    let peer = if a { &mut t.a } else { &mut t.b };
    receive(&mut t.room, &t.state, peer, req)
}
fn receive(room: &mut Room, state: &State, peer: &mut Peer, req: Request) -> Reply {
    wait_for("mill response", || {
        room.drain(state, 32);
        state.apply_terrain_changes(|_, _| {});
        room.publish(state, 32);
        while let Some(msg) = peer.game.try_recv::<ServerGeneral>().unwrap() {
            match msg {
                ServerGeneral::OrunMill(reply) => {
                    assert_eq!(reply.id, req.id);
                    return Some(reply);
                },
                other => peer.receive(other),
            }
        }
        None
    })
}
fn run(t: &mut Trial, a: bool, req: Request, expected: Status) -> Reply {
    send(t, a, req);
    let r = read(t, a, req);
    assert_eq!(r.result, expected, "{req:?} -> {r:?}");
    r
}
fn quote(t: &mut Trial, a: bool, req: Request) -> Quote {
    run(t, a, req, Status::Quoted).quote.unwrap()
}

// The three public benches leave two boards. Cut another pair to
// build a supporting column and one projecting floor over a loaded turn.
fn saw_for_loft(t: &mut Trial, crew: [Uuid; 2]) -> Result<()> {
    use common::orun::work::Tile;
    let saw = point(387);
    t.stand(true, saw - Vec3::unit_x() * 2);
    t.submit(true, work(saw, Tile::SplitBlock), Outcome::Built);
    t.submit(true, work(saw, Tile::SplitBlock), Outcome::Sawing);
    crate::orun::crossing::joinery::advance(t, crew, 30)?;
    t.submit(true, work(saw, Tile::SplitBlock), Outcome::BoardsReady);
    t.submit(true, work(saw, Tile::Cut), Outcome::Reclaimed);
    Ok(())
}

fn loft_view(feet: Vec3<i32>, out: Vec3<i32>) -> Vec3<i32> {
    (feet + Vec3::new(-out.y, out.x, 0) * 2).with_z(orun::SEA + 24)
}

fn cover_turn(t: &mut Trial, feet: Vec3<i32>, out: Vec3<i32>) {
    use common::orun::work::Tile;
    let up = Vec3::unit_z();
    let low = feet + up * 2;
    t.stand(false, feet - out * 3);
    t.stand(true, loft_view(feet, out));
    for h in 0..3 {
        t.submit(true, work(feet + out + up * h, Tile::Post), Outcome::Built);
    }
    t.submit(true, work(low, Tile::Floor), Outcome::Built);
}

fn record_loft(t: &Trial, run: Option<common::orun::crew::caravan::Run>) -> Result<()> {
    if let Some(dir) = std::env::var_os("ORUN_TURN_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        let edits = t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>();
        let name = if run.is_some() { "farm.ron" } else { "arch.ron" };
        std::fs::write(dir.join(name), ron::to_string(&(t.snapshot(), run, edits))?)?;
    }
    Ok(())
}

fn setup() -> Result<(Home, Wire, Trial)> { setup_towns(1) }

fn setup_towns(third: i32) -> Result<(Home, Wire, Trial)> {
    let (mut f, w, mut t) = public_workshop()?;
    crate::orun::crossing::joinery::prepare(&mut t, [f.resident, f.guest], 0)?;
    for (town, y) in [(1, 384), (2, 385), (third, 386)] {
        let p = point(y);
        t.stand(true, p - Vec3::unit_x() * 2);
        t.submit(true, work(p, Bench), Outcome::Built);
        f.db.execute(
            "INSERT INTO orun_mill_site(campaign,town,x,y,z,contribution)
            VALUES($1,$2,$3,$4,$5,true)",
            &[&f.profile.campaign, &town, &p.x, &p.y, &p.z],
        )?;
    }
    f.db.execute(
        "INSERT INTO orun_mill_bin(campaign,town,allowance) VALUES ($1,1,1),($1,2,1)",
        &[&f.profile.campaign],
    )?;
    Ok((f, w, t))
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn two_towns_cut_while_one_store_is_locked_and_two_saws_race_its_last_log() -> Result<()> {
    let (mut f, _wire, mut t) = setup()?;
    let id = f.profile.campaign.clone();
    let a = inspect(384, false);
    let b = inspect(385, false);
    let c = inspect(386, false);
    let before = t.snapshot();
    assert_eq!(before.logs, 2);
    // An ordinary bench order or demolition must not bypass the depot.
    use common::orun::work::{Tile, orders};
    t.stand(true, a.pos + Vec3::unit_x());
    t.submit(
        true,
        Intent::Production(orders::Request {
            pos: a.pos,
            product: orders::Product::Boards,
            action: orders::Action::MakeTwo,
        }),
        Outcome::Reserved,
    );
    t.submit(true, work(a.pos, Tile::Cut), Outcome::Reserved);
    assert_eq!(t.snapshot().logs, before.logs);
    let load = accept(a, quote(&mut t, true, a), Stock);
    let qa = run(&mut t, true, load, Status::Stocked).quote.unwrap();
    assert!(run(&mut t, true, load, Status::Stocked).replay);
    run(
        &mut t,
        true,
        Request {
            action: Cut,
            ..load
        },
        Status::Conflict,
    );
    run(&mut t, true, accept(a, qa, Stock), Status::NoAllowance);
    let lb = accept(b, quote(&mut t, false, b), Stock);
    let qb = run(&mut t, false, lb, Status::Stocked).quote.unwrap();
    let qc = quote(&mut t, false, c);
    assert_eq!((qa.town, qb.town, qc.town), (1, 2, 1));
    assert_eq!((qa.logs, qb.logs, qc.logs, t.snapshot().logs), (1, 1, 1, 0));
    let baseline = t.snapshot().revision;
    let first = accept(a, qa, Cut);
    let other = accept(b, qb, Cut);
    let last = accept(c, qc, Cut);
    let mut lock = f.db.transaction()?;
    lock.query_one(
        "SELECT 1 FROM orun_mill_bin WHERE campaign=$1 AND town=1 FOR UPDATE",
        &[&id],
    )?;
    // A common-room lock must not block a dry cut either.
    lock.query_one("SELECT 1 FROM orun_rooms WHERE campaign=$1 FOR UPDATE", &[
        &id,
    ])?;
    send(&mut t, true, first);
    send(&mut t, false, other);
    assert_eq!(read(&mut t, false, other).result, Status::Started);
    lock.rollback()?;
    send(&mut t, false, last);
    let results = [read(&mut t, true, first), read(&mut t, false, last)];
    assert_eq!(
        results
            .iter()
            .filter(|r| r.result == Status::Started)
            .count(),
        1,
        "{results:?}"
    );
    let loser = results
        .iter()
        .find(|r| r.result == Status::Changed)
        .unwrap();
    assert_eq!(loser.quote.unwrap().logs, 0);
    let paid = if results[0].result == Status::Started {
        first
    } else {
        last
    };
    assert_eq!(t.snapshot().revision, baseline);
    assert!(run(&mut t, paid == first, paid, Status::Started).replay);
    let pending = quote(&mut t, true, b);
    assert!(matches!(pending.rack, Rack::Cutting(_)));
    run(&mut t, true, accept(b, pending, Collect), Status::Working);
    f.db.execute(
        "UPDATE orun_mill_site SET commissioning=false WHERE campaign=$1",
        &[&id],
    )?;
    relief::elapse(&mut f.db, &id, 60_000)?;
    let done = quote(&mut t, true, b);
    assert_eq!((done.open, done.rack), (false, Rack::Ready));
    let collect = accept(b, done, Collect);
    let boards = run(&mut t, true, collect, Status::Delivered).quote.unwrap();
    assert_eq!(boards.boards, 2);
    assert_eq!(quote(&mut t, true, a).boards, 0);
    let send_home = accept(b, boards, Contribute);
    run(&mut t, false, send_home, Status::Contributed);
    assert_eq!(
        t.snapshot().joinery.boards,
        Some(before.joinery.boards.unwrap() + 2)
    );
    assert!(run(&mut t, false, send_home, Status::Contributed).replay);
    t.stop();
    let instance = f.reserve()?;
    let (mut db, _) = Ledger::hosted(&f.dsn, &f.profile, f.admin, instance)?;
    db.heartbeat(false, 1)?;
    let visit = |actor, request| Visit {
        actor,
        tile: Bench,
        clock: 0,
        request,
        sheltered: false,
        denial: None,
    };
    assert!(db.mill(visit(f.resident, collect))?.0.replay);
    let rack = db
        .mill(visit(
            f.guest,
            inspect(if paid == first { 384 } else { 386 }, false),
        ))?
        .0
        .quote
        .unwrap();
    assert_eq!(rack.rack, Rack::Ready);
    let finish = accept(paid, rack, Collect);
    assert_eq!(db.mill(visit(f.guest, finish))?.0.result, Status::Delivered);
    let totals = f.db.query_one(
        "SELECT sum(log_delta)::bigint,sum(board_delta)::bigint,
       count(*) FILTER (WHERE log_delta=-1) FROM orun_mill_receipt WHERE campaign=$1",
        &[&id],
    )?;
    assert_eq!(
        (
            totals.get::<_, i64>(0),
            totals.get::<_, i64>(1),
            totals.get::<_, i64>(2)
        ),
        (0, 2, 2)
    );
    db.close(2)?;
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn private_stock_and_shared_water_have_independent_limits() -> Result<()> {
    use common::orun::{
        tank::{Plan, Tank},
        work::Tile,
    };
    let (mut f, _wire, mut t) = public_workshop()?;
    crate::orun::crossing::joinery::prepare(&mut t, [f.resident, f.guest], 0)?;
    let p = point(384);
    let up = Vec3::<i32>::unit_z();
    let plan = Plan::new(orun::world(Vec2::new(123, 386)).with_z(orun::SEA + 25), 1);
    assert_eq!(plan.saw(), p);
    t.stand(true, point(383) + Vec3::unit_x());
    t.submit(true, work(point(383) - up, Tile::Fill), Outcome::Packed);
    t.stand(true, p + Vec3::unit_x());
    for h in 0..=1 {
        t.submit(true, work(point(383) + up * h, Tile::Post), Outcome::Built);
    }
    t.submit(true, work(p, Tile::Bench), Outcome::Built);
    t.submit(true, work(p + up * 2, Tile::Panel), Outcome::Built);
    // Restore a filled shared spillway as infrastructure, not as a resident grant.
    let id = &f.profile.campaign;
    let mut tank = Tank::new(Uuid::new_v4(), plan, false);
    tank.water = 2;
    tank.lifted = 2;
    assert!(tank.valid());
    let rev = t.snapshot().revision;
    f.db.execute(
        "INSERT INTO orun_tanks(campaign,unit,built,revision,balance) VALUES($1,$2,$3,$3,$4)",
        &[
            id,
            &tank.id.to_string(),
            &rev,
            &serde_json::to_string(&tank)?,
        ],
    )?;
    f.db.execute(
        "INSERT INTO orun_mill_site(campaign,town,x,y,z,outlet,draws,reserve)
         VALUES($1,1,$2,$3,$4,$5::text::uuid,2,1)",
        &[id, &p.x, &p.y, &p.z, &tank.id.to_string()],
    )?;
    f.db.execute(
        "INSERT INTO orun_mill_bin(campaign,town,keeper,allowance) VALUES($1,1,$2::text::uuid,2)",
        &[id, &f.resident.to_string()],
    )?;
    let a = inspect(384, true);
    let other = quote(&mut t, false, a);
    assert_eq!(other.allowance, 0);
    run(&mut t, false, accept(a, other, Stock), Status::NoAllowance);
    let initial = quote(&mut t, true, a);
    assert!(initial.stamp.sheltered);
    let stock = run(&mut t, true, accept(a, initial, Stock), Status::Stocked)
        .quote
        .unwrap();
    assert_eq!((stock.logs, stock.water, stock.allowance), (1, 2, 1));
    let first = accept(a, stock, Power);
    f.db.execute("UPDATE orun_mill_site SET draws=0 WHERE campaign=$1", &[id])?;
    let changed = run(&mut t, true, first, Status::Changed).quote.unwrap();
    assert_eq!(
        (changed.logs, changed.water, changed.rack),
        (1, 0, Rack::Empty)
    );
    run(&mut t, true, accept(a, changed, Power), Status::NoHead);
    f.db.execute(
        "UPDATE orun_mill_site SET draws=2,draw_until=now()-interval '1s' WHERE campaign=$1",
        &[id],
    )?;
    let expired = quote(&mut t, true, a);
    assert_eq!((expired.water, expired.logs), (0, 1));
    run(&mut t, true, accept(a, expired, Power), Status::NoHead);
    f.db.execute(
        "UPDATE orun_mill_site SET draw_until=now()+interval '1 hour' WHERE campaign=$1",
        &[id],
    )?;
    assert!(run(&mut t, true, first, Status::Changed).replay);
    let power = accept(a, quote(&mut t, true, a), Power);
    let paid = run(&mut t, true, power, Status::Powered).quote.unwrap();
    assert!(matches!(paid.rack, Rack::Cutting(1..=15000)));
    assert_eq!((paid.logs, paid.water), (0, 1));
    assert!(run(&mut t, true, power, Status::Powered).replay);
    relief::elapse(&mut f.db, id, 3_000)?;
    let before = relief::clock(&mut f.db, id)?;
    t.stand(true, p + Vec3::unit_x());
    t.submit(true, work(p + up * 2, Tile::Cut), Outcome::Reclaimed);
    let outside = relief::clock(&mut f.db, id)?;
    assert_eq!(outside, before.advance(outside.at, false));
    assert!(outside.mill.is_some() && outside.units <= 48_000);
    assert!(!quote(&mut t, true, a).stamp.sheltered);
    relief::elapse(&mut f.db, id, 2_000)?;
    let exposed = relief::clock(&mut f.db, id)?;
    t.stand(true, p + Vec3::unit_x());
    t.submit(true, work(p + up * 2, Tile::Panel), Outcome::Built);
    let inside = relief::clock(&mut f.db, id)?;
    assert_eq!(inside, exposed.advance(inside.at, true));
    assert_eq!(inside.mill, before.mill);
    assert_eq!(quote(&mut t, true, a).water, 1);
    relief::elapse(&mut f.db, id, 60_000)?;
    for req in [a, inspect(384, false)] {
        let view = quote(&mut t, false, req);
        assert_eq!((view.rack, view.logs, view.boards), (Rack::Reserved, 0, 0));
        run(&mut t, false, accept(req, view, Collect), Status::Reserved);
    }
    assert!(
        f.db.execute("UPDATE orun_mill_site SET town=2 WHERE campaign=$1", &[id])
            .is_err()
    );
    assert!(
        f.db.execute(
            "UPDATE orun_mill_bin SET keeper=gen_random_uuid() WHERE campaign=$1",
            &[id]
        )
        .is_err()
    );
    let due = quote(&mut t, true, a);
    f.db.execute(
        "UPDATE orun_mill_site SET collection=false WHERE campaign=$1",
        &[id],
    )?;
    let closed = run(&mut t, true, accept(a, due, Collect), Status::Changed)
        .quote
        .unwrap();
    run(&mut t, true, accept(a, closed, Collect), Status::Closed);
    f.db.execute(
        "UPDATE orun_mill_site SET collection=true WHERE campaign=$1",
        &[id],
    )?;
    let delivery = accept(a, quote(&mut t, true, a), Collect);
    let pair = run(&mut t, true, delivery, Status::Delivered)
        .quote
        .unwrap();
    assert_eq!(pair.boards, 2);
    assert_eq!(quote(&mut t, false, a).boards, 0);
    run(&mut t, true, accept(a, pair, Contribute), Status::Closed);
    let next = run(&mut t, true, accept(a, pair, Stock), Status::Stocked)
        .quote
        .unwrap();
    let dry = run(&mut t, true, accept(a, next, Power), Status::NoHead)
        .quote
        .unwrap();
    assert_eq!((dry.logs, dry.water, dry.floor), (1, 1, 1));
    run(&mut t, true, accept(a, dry, Cut), Status::Started);
    let after = t.snapshot().tank.unwrap();
    assert_eq!((after.milled, after.water), (1, 1));
    Ok(())
}

fn burst(
    room: &mut Room,
    state: &State,
    peers: &mut [Peer],
    requests: &[Request],
    success: Status,
    winners: usize,
) -> Vec<Option<common_net::msg::orun::parcel::View>> {
    assert_eq!(peers.len(), requests.len());
    let mut plots = vec![None; peers.len()];
    let start = Instant::now();
    let mut retries = 0;
    let mut completed = 0;
    let mut held = 0;
    let mut denied = 0;
    let mut pending: Vec<_> = (0..peers.len()).collect();
    let mut rounds = 0;
    while !pending.is_empty() {
        rounds += 1;
        assert!(rounds <= peers.len());
        // Send the full batch before the server handles any command.
        for &i in &pending {
            peers[i]
                .game
                .send(ClientGeneral::OrunMill(requests[i]))
                .unwrap();
        }
        for &i in &pending {
            submit(room, state, &peers[i]);
        }
        pending.retain(|&i| {
            let r = receive(room, state, &mut peers[i], requests[i]);
            assert!(!r.replay);
            match r.result {
                Status::Busy => {
                    retries += 1;
                    return true;
                },
                s if s == success => {
                    plots[i] = r.land;
                    completed += 1;
                },
                Status::Land(common_net::msg::orun::parcel::Status::Changed) => {
                    assert!(matches!(success, Status::Land(_)));
                    assert!(!r.land.unwrap().owner);
                },
                Status::Land(common_net::msg::orun::parcel::Status::Closed) => {
                    assert_eq!(success, Status::Land(common_net::msg::orun::parcel::Status::Lifted));
                    let q = r.land.unwrap();
                    assert!(!q.owner && !q.bridge.unwrap().authorised);
                    denied += 1;
                },
                Status::Land(common_net::msg::orun::parcel::Status::AlreadyHeld) => {
                    assert!(matches!(success, Status::Land(_)));
                    held += 1;
                },
                Status::Changed => {
                    let q = r.quote.unwrap();
                    assert_eq!(q.logs, 0);
                    if success == Status::Delivered {
                        assert_eq!((q.boards, q.rack), (2, Rack::Empty));
                    }
                },
                _ => panic!("unexpected saw receipt {i}: {r:?}"),
            }
            false
        });
    }
    assert_eq!(completed, winners);
    println!(
        "Orun TCP peers={} action={success:?} committed={completed} held={held} changed={} \
         retries={retries} rounds={rounds} elapsed_ms={} denied={denied}",
        peers.len(),
        peers.len() - completed - held - denied,
        start.elapsed().as_millis()
    );
    plots
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn two_settlements_settle_once_at_32_64_and_128_connections() -> Result<()> {
    let (mut f, mut wire, mut t) = setup()?;
    let mut offers = vec![];
    for y in [384, 385] {
        let req = inspect(y, false);
        let load = accept(req, quote(&mut t, true, req), Stock);
        let funded = run(&mut t, true, load, Status::Stocked).quote.unwrap();
        offers.push((req, funded));
    }
    let revision = t.snapshot().revision;
    let Trial {
        mut room,
        mut state,
        a,
        b,
    } = t;
    let ids = super::crowd::enroll(&mut f, &mut room, &state)?;
    let mut peers = vec![a, b];
    for target in [32, 64, 128] {
        while peers.len() < target {
            peers.push(wire.join(&mut state, &room, ids[peers.len() - 2], false)?);
            if peers.len() % 16 == 0 {
                room.drain(&state, 41);
            }
        }
        sync(&mut room, &state, "active");
        if target == 128 {
            relief::elapse(&mut f.db, &f.profile.campaign, 60_000)?;
            for (idx, (req, offer)) in offers.iter_mut().enumerate() {
                let peer = &mut peers[idx];
                state
                    .ecs()
                    .write_storage::<Pos>()
                    .get_mut(peer.entity)
                    .unwrap()
                    .0 = orun::crew::centre(req.pos + Vec3::unit_x());
                let fresh = inspect(384 + idx as i32, false);
                peer.game.send(ClientGeneral::OrunMill(fresh)).unwrap();
                submit(&room, &state, peer);
                *offer = receive(&mut room, &state, peer, fresh).quote.unwrap();
                assert_eq!(offer.rack, Rack::Ready);
            }
        }
        let mut cmds = vec![];
        for (i, peer) in peers.iter_mut().enumerate() {
            peer.synced(&room);
            let (req, q) = offers[match target {
                32 => 0,
                64 => 1,
                _ => i % 2,
            }];
            state
                .ecs()
                .write_storage::<Pos>()
                .get_mut(peer.entity)
                .unwrap()
                .0 = orun::crew::centre(req.pos + Vec3::unit_x());
            cmds.push(accept(req, q, if target == 128 { Collect } else { Cut }));
        }
        let (result, winners) = if target == 128 {
            (Status::Delivered, 2)
        } else {
            (Status::Started, 1)
        };
        assert_eq!(room.0.as_ref().unwrap().present.len(), target);
        burst(&mut room, &state, &mut peers, &cmds, result, winners);
        assert_eq!(room.0.as_ref().unwrap().state.revision, revision);
    }
    let rows = f.db.query(
        "SELECT town,count(*) FROM orun_mill_lot WHERE campaign=$1 AND spent_by IS NULL AND \
         boards GROUP BY town ORDER BY town",
        &[&f.profile.campaign],
    )?;
    assert_eq!(
        rows.iter()
            .map(|r| (r.get::<_, i32>(0), r.get::<_, i64>(1)))
            .collect::<Vec<_>>(),
        vec![(1, 1), (2, 1)]
    );
    let receipts = f.db.query_one(
        "SELECT count(*),count(distinct actor) FROM orun_mill_receipt WHERE campaign=$1",
        &[&f.profile.campaign],
    )?;
    assert_eq!(
        (receipts.get::<_, i64>(0), receipts.get::<_, i64>(1)),
        (226, 128)
    );
    room.stop(60);
    for p in peers {
        p.disconnect(&mut state);
    }
    Ok(())
}

fn pair() -> Result<(Home, Wire, Trial)> {
    use common::orun::work::Tile::Coppice;
    let (f, w, mut t) = public_workshop()?;
    crate::orun::crossing::joinery::prepare(&mut t, [f.resident, f.guest], 0)?;
    t.stand(true, point(383) + Vec3::unit_x());
    t.submit(
        true,
        work(point(383) - Vec3::unit_z(), common::orun::work::Tile::Fill),
        Outcome::Packed,
    );
    for (y, tile) in [(385, Coppice), (384, Bench), (383, Coppice)] {
        t.stand(true, point(y) + Vec3::unit_x());
        t.submit(true, work(point(y), tile), Outcome::Built);
    }
    Ok((f, w, t))
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn neighbors_survey_their_own_trees_then_prune_two_separate_logs_into_one_locker() -> Result<()> {
    use common::orun::work::Tile::{Coppice, Cut as Dig};
    let (mut f, _wire, mut t) = pair()?;
    let id = &f.profile.campaign;
    let tree = inspect(385, true);
    let shared = inspect(385, false);
    let saw = inspect(384, true);
    let other = inspect(383, true);
    let offer = quote(&mut t, true, tree);
    assert_eq!(offer.grove.unwrap().bench, saw.pos);
    assert!(offer.grove.unwrap().left_ms > 0);
    let rival = accept(other, quote(&mut t, true, other), Register);
    run(&mut t, false, tree, Status::Unlisted);
    let register = accept(tree, offer, Register);
    run(&mut t, false, register, Status::SurveyChanged);
    let baseline = t.snapshot();
    let installed = run(&mut t, true, register, Status::Registered)
        .quote
        .unwrap();
    assert!(run(&mut t, true, register, Status::Registered).replay);
    run(&mut t, true, rival, Status::SurveyChanged);
    assert_eq!(
        (installed.logs, installed.allowance, installed.water),
        (0, 0, 0)
    );
    assert_eq!(t.snapshot(), baseline);
    let public = quote(&mut t, false, shared);
    run(
        &mut t,
        false,
        accept(shared, public, Harvest),
        Status::Regrowing,
    );
    run(
        &mut t,
        false,
        accept(shared, public, ToggleShare),
        Status::Closed,
    );
    let personal = quote(&mut t, false, tree);
    run(
        &mut t,
        false,
        accept(tree, personal, Harvest),
        Status::NoShare,
    );
    let start = accept(shared, quote(&mut t, true, shared), ToggleShare);
    run(&mut t, true, start, Status::ShareOpened);
    assert!(run(&mut t, true, start, Status::ShareOpened).replay);
    let open = quote(&mut t, false, tree);
    assert!(open.grove.unwrap().private_once);
    let mature = |db: &mut Pg| {
        db.execute(
            "UPDATE orun_timber_plot SET ready_at=now()-interval '1 second' WHERE campaign=$1",
            &[id],
        )
    };
    mature(&mut f.db)?;
    let a = accept(shared, quote(&mut t, true, shared), Harvest);
    let b = accept(tree, open, Harvest);
    let mut lock = f.db.transaction()?;
    lock.query_one("SELECT 1 FROM orun_rooms WHERE campaign=$1 FOR UPDATE", &[
        id,
    ])?;
    let private = run(&mut t, false, b, Status::Harvested).quote.unwrap();
    lock.rollback()?;
    assert_eq!((private.logs, private.allowance), (2, 0));
    assert!(!private.grove.unwrap().private_once);
    assert!(run(&mut t, false, b, Status::Harvested).replay);
    run(&mut t, true, a, Status::Changed);
    assert_eq!(quote(&mut t, true, tree).logs, 0);
    assert_eq!(quote(&mut t, true, shared).logs, 0);
    assert_eq!(t.snapshot(), baseline);
    for left in [1, 0] {
        let q = quote(&mut t, false, saw);
        let cut = run(&mut t, false, accept(saw, q, Cut), Status::Started)
            .quote
            .unwrap();
        assert_eq!(cut.logs, left);
        relief::elapse(&mut f.db, id, 60_000)?;
        let finish = accept(saw, quote(&mut t, false, saw), Collect);
        run(&mut t, false, finish, Status::Delivered);
    }
    assert_eq!(quote(&mut t, false, saw).boards, 4);
    assert_eq!(quote(&mut t, true, saw).boards, 0);
    assert_eq!(t.snapshot(), baseline);
    let batch = f.db.query_one(
        "SELECT count(*),count(distinct spent_by),count(distinct origin)
      FROM orun_mill_lot WHERE campaign=$1 AND NOT boards",
        &[id],
    )?;
    assert_eq!(
        (
            batch.get::<_, i64>(0),
            batch.get::<_, i64>(1),
            batch.get::<_, i64>(2)
        ),
        (2, 2, 1)
    );
    mature(&mut f.db)?;
    let view = quote(&mut t, false, tree);
    run(&mut t, false, accept(tree, view, Harvest), Status::NoShare);
    let offer = accept(shared, quote(&mut t, true, shared), ToggleShare);
    run(&mut t, true, offer, Status::ShareOpened);
    let req = accept(shared, quote(&mut t, true, shared), Harvest);
    f.db.execute("UPDATE wb_workshop SET timber=false WHERE campaign=$1", &[
        id,
    ])?;
    run(&mut t, true, req, Status::Closed);
    f.db.execute("UPDATE wb_workshop SET timber=true WHERE campaign=$1", &[
        id,
    ])?;
    assert!(run(&mut t, true, req, Status::Closed).replay);
    let reset = quote(&mut t, false, tree);
    assert!(!reset.grove.unwrap().private_once);
    run(&mut t, false, accept(tree, reset, Harvest), Status::NoShare);
    run(
        &mut t,
        true,
        Request {
            id: Uuid::new_v4(),
            ..req
        },
        Status::Changed,
    );
    let fresh = accept(shared, quote(&mut t, true, shared), Harvest);
    run(&mut t, true, fresh, Status::Harvested);
    assert_eq!(quote(&mut t, false, inspect(384, false)).logs, 2);
    assert_eq!(t.snapshot(), baseline);
    t.stand(true, tree.pos + Vec3::unit_x());
    t.submit(true, work(tree.pos, Coppice), Outcome::Reserved);
    t.submit(true, work(tree.pos, Dig), Outcome::Reserved);
    t.stop();
    let instance = f.reserve()?;
    let (mut db, _) = Ledger::hosted(&f.dsn, &f.profile, f.admin, instance)?;
    db.heartbeat(false, 1)?;
    let probe = |request| Visit {
        actor: f.guest,
        tile: Coppice,
        request,
        clock: 0,
        sheltered: false,
        denial: None,
    };
    assert!(db.mill(probe(b))?.0.replay);
    let restored = db.mill(probe(tree))?.0.quote.unwrap();
    assert_eq!((restored.logs, restored.boards), (0, 4));
    assert!(restored.grove.unwrap().left_ms > 0);
    db.close(2)?;
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn simultaneous_surveys_share_one_bench_and_grants_do_not_resurrect() -> Result<()> {
    use common::orun::work::Tile::Coppice;
    let (mut f, _wire, mut t) = pair()?;
    let id = &f.profile.campaign;
    let a = inspect(385, true);
    let b = inspect(383, true);
    let early = accept(a, quote(&mut t, true, a), Register);
    f.db.execute("UPDATE wb_workshop SET timber=false WHERE campaign=$1", &[
        id,
    ])?;
    f.db.execute("UPDATE wb_workshop SET timber=true WHERE campaign=$1", &[
        id,
    ])?;
    run(&mut t, true, early, Status::SurveyChanged);
    let claims = [a, b].map(|req| accept(req, quote(&mut t, true, req), Register));
    let r = t.room.0.as_ref().unwrap();
    let h = r.home.as_ref().unwrap();
    let (instance, generation, clock, actor) = (h.instance, h.generation, r.pump.ms, f.resident);
    let both = std::sync::Barrier::new(2);
    let dbs = [Pg::connect(&f.dsn, NoTls)?, Pg::connect(&f.dsn, NoTls)?];
    let outcomes = std::thread::scope(|scope| {
        let work = &both;
        let jobs: Vec<_> = dbs
            .into_iter()
            .zip(claims)
            .map(|(mut db, request)| {
                scope.spawn(move || {
                    work.wait();
                    crate::orun::ledger::mill::apply(
                        &mut db,
                        id,
                        instance,
                        generation,
                        Visit {
                            actor,
                            tile: Coppice,
                            clock,
                            request,
                            sheltered: false,
                            denial: None,
                        },
                        false,
                    )
                    .unwrap()
                    .0
                    .result
                })
            })
            .collect();
        jobs.into_iter()
            .map(|j| j.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert!(
        outcomes.contains(&Status::Registered) && outcomes.contains(&Status::SurveyChanged),
        "{outcomes:?}"
    );
    let row = f.db.query_one(
        "SELECT count(*),count(distinct settlement) FROM orun_timber_plot
        JOIN orun_mill_site USING(campaign,site) JOIN orun_settlement USING(campaign,town) WHERE \
         campaign=$1",
        &[id],
    )?;
    assert_eq!((row.get::<_, i64>(0), row.get::<_, i64>(1)), (1, 1));
    for (req, status) in claims.into_iter().zip(outcomes) {
        assert!(run(&mut t, true, req, status).replay);
    }
    Ok(())
}
