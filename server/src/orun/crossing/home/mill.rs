//! Native peers commission installed saws. No operator or test path mints
//! timber.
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
    t.stand(a, req.pos + Vec3::unit_x());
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
    room.mill(peer.entity, actor, c, feet, true, &state.terrain(), input);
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

fn setup() -> Result<(Home, Wire, Trial)> {
    let (mut f, w, mut t) = public_workshop()?;
    crate::orun::crossing::joinery::prepare(&mut t, [f.resident, f.guest], 0)?;
    for (town, y) in [(1, 384), (2, 385), (1, 386)] {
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
    f.db.execute(
        "UPDATE orun_mill_cut SET ready_at=now()-interval '1s' WHERE campaign=$1",
        &[&id],
    )?;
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
    f.db.execute(
        "UPDATE orun_mill_cut SET ready_at=now()-interval '1s' WHERE campaign=$1",
        &[id],
    )?;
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
) {
    let start = Instant::now();
    let mut retries = 0;
    let mut completed = 0;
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
                s if s == success => completed += 1,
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
        "Orun saw TCP peers={} action={success:?} committed={completed} changed={} \
         retries={retries} rounds={rounds} elapsed_ms={}",
        peers.len(),
        peers.len() - completed,
        start.elapsed().as_millis()
    );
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
            f.db.execute(
                "UPDATE orun_mill_cut SET ready_at=now()-interval '1s' WHERE campaign=$1",
                &[&f.profile.campaign],
            )?;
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
