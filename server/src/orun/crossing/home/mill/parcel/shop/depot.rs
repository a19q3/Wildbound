use super::*;
use common_net::msg::orun::parcel::{Command::Supply, Stage, SupplyItem::*, Transfer::*};

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn a_sealed_log_crosses_a_restart_and_pays_one_waiting_saw() -> Result<()> {
    use common::terrain::exploration::Coverage;
    let mut f = registered_workshop(&[])?;
    let mut wire = Wire::listen()?;
    let mut t = open_workshop(&mut f, &mut wire)?;
    assert_eq!(t.room.coverage(), Coverage::EastRibs);
    let (tree, a) = stand_up(&mut t, true, 144);
    issue(&mut t, false, a, Supply(Ask(Log)), S::NoHolding);
    let (_, b) = stand_up(&mut t, false, 208);
    advance(&mut t, [f.resident, f.guest], 46)?;
    harvest(&mut t, true, tree);
    let revision = t.snapshot().revision;
    let waiting = issue(&mut t, false, b, MakeTwo, S::Requested);
    assert!(waiting.desk.unwrap().waiting);
    let ask = issue(&mut t, false, a, Supply(Ask(Log)), S::Asked);
    assert_eq!(ask.stock, Default::default());
    assert!(!ask.desk.unwrap().may_order);
    let k = ask.route.unwrap().order.ticket;
    issue(&mut t, false, a, Supply(Fund(k)), S::Closed);
    issue(&mut t, false, a, Supply(PickUp(k)), S::Closed);
    let owner = look(&mut t, true, a);
    let order = owner.desk.unwrap().orders[0].unwrap();
    assert_eq!((order.ticket, order.town), (k, waiting.town));
    let pay = req(a, Task::Shop(Supply(Fund(k))), Some(owner));
    let q = run(&mut t, true, pay, Status::Land(S::Earmarked))
        .land
        .unwrap();
    assert_eq!(q.stock.logs, 1);
    assert!(run(&mut t, true, pay, Status::Land(S::Earmarked)).replay);
    act(&mut t, true, a, q, Task::Work(Tile::Cut), S::DepotInUse);
    let offer = look(&mut t, false, a);
    assert_eq!(offer.route.unwrap().order.stage, Stage::Ready);
    let pick = req(a, Task::Shop(Supply(PickUp(k))), Some(offer));
    let loaded = run(&mut t, false, pick, Status::Land(S::Loading))
        .land
        .unwrap();
    assert_eq!(loaded.route.unwrap().order.stage, Stage::InTransit);
    assert!(loaded.cargo.is_none());
    issue(&mut t, false, a, Supply(Unload(k)), S::Closed);
    issue(&mut t, false, a, Deliver(k), S::Changed);
    issue(&mut t, true, a, Supply(Cancel(k)), S::Closed);
    t.stop();

    let mut t = open_workshop(&mut f, &mut wire)?;
    assert_eq!(t.room.coverage(), Coverage::EastRibs);
    for p in [&t.a, &t.b] {
        assert!(
            p.events
                .borrow()
                .iter()
                .any(|e| e["update"]["coverage"] == "EastRibs")
        );
    }
    t.load(a.xy().wpos_to_cpos());
    t.load(b.xy().wpos_to_cpos());
    assert!(run(&mut t, false, pick, Status::Land(S::Loading)).replay);
    let dest = look(&mut t, false, b);
    assert_eq!(dest.route, loaded.route);
    assert!(dest.desk.unwrap().waiting);
    let unload = req(b, Task::Shop(Supply(Unload(k))), Some(dest));
    let done = run(&mut t, false, unload, Status::Land(S::Unloaded))
        .land
        .unwrap();
    assert!(done.route.is_none() && done.stock.logs == 0);
    assert!(done.desk.unwrap().left_ms.is_some());
    assert!(run(&mut t, false, unload, Status::Land(S::Unloaded)).replay);
    issue(&mut t, true, a, Supply(Recall(k)), S::Changed);
    elapsed(&mut f, done.town, 31000)?;
    let output = issue(&mut t, false, b, Collect, S::Collected);
    assert_eq!((output.stock.boards, output.stock.logs), (2, 0));
    assert_eq!(look(&mut t, true, a).stock.logs, 1);
    let row = f.db.query_one(
        "SELECT count(*),count(DISTINCT e.operation)
        FROM orun_depot_order d JOIN orun_parcel_load l ON l.campaign=d.campaign AND \
         l.project=d.ticket
        JOIN orun_mill_receipt e ON e.campaign=d.campaign AND e.operation \
         IN(d.ticket,d.funding,d.pickup,d.closed)
        WHERE d.campaign=$1 AND d.delivered AND d.pickup=l.pickup AND d.closed=l.delivery",
        &[&f.profile.campaign],
    )?;
    assert_eq!((row.get::<_, i64>(0), row.get::<_, i64>(1)), (4, 4));
    assert_eq!(t.snapshot().revision, revision);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn boards_obey_the_last_log_floor_and_a_return_races_one_receiving_plot() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let (tree, a) = stand_up(&mut t, true, 144);
    let (other, b) = stand_up(&mut t, false, 208);
    advance(&mut t, [f.resident, f.guest], 46)?;
    harvest(&mut t, true, tree);
    harvest(&mut t, false, other);
    let home = issue(&mut t, true, a, MakeTwo, S::Requested);
    elapsed(&mut f, home.town, 31000)?;
    let source = issue(&mut t, true, a, Collect, S::Collected);
    assert_eq!((source.stock.boards, source.stock.logs), (2, 1));
    issue(&mut t, true, a, Reserve, S::HeldBack);
    let ask = issue(&mut t, false, a, Supply(Ask(Log)), S::Asked);
    let k = ask.route.unwrap().order.ticket;
    issue(&mut t, true, a, Supply(Fund(k)), S::ReservedLog);
    issue(&mut t, false, a, Supply(Cancel(k)), S::Dropped);
    let ask = issue(&mut t, false, a, Supply(Ask(Pair)), S::Asked);
    let k = ask.route.unwrap().order.ticket;
    let paid = issue(&mut t, true, a, Supply(Fund(k)), S::Earmarked);
    assert_eq!(paid.stock.boards, 0);
    let cargo = issue(&mut t, false, b, Take, S::Carrying).cargo.unwrap();
    issue(&mut t, false, a, Supply(PickUp(k)), S::Busy);
    issue(&mut t, false, b, Deliver(cargo), S::Returned);
    issue(&mut t, false, a, Supply(PickUp(k)), S::Loading);
    let at_a = look(&mut t, true, a);
    let at_b = look(&mut t, false, b);
    let recall = req(a, Task::Shop(Supply(Recall(k))), Some(at_a));
    let unload = req(b, Task::Shop(Supply(Unload(k))), Some(at_b));
    send(&mut t, true, recall);
    send(&mut t, false, unload);
    let r = read(&mut t, true, recall);
    let u = read(&mut t, false, unload);
    assert!(matches!(
        (r.result, u.result),
        (Status::Land(S::Refunded), Status::Land(S::Changed))
            | (Status::Land(S::Changed), Status::Land(S::Unloaded))
    ));
    assert!(run(&mut t, true, recall, r.result).replay);
    assert!(run(&mut t, false, unload, u.result).replay);
    let src = look(&mut t, true, a);
    let dest = look(&mut t, false, b);
    assert_eq!(src.stock.boards + dest.stock.boards, 2);
    assert_eq!(src.stock.logs, 1);
    assert_eq!(dest.stock.logs, 2);
    assert!(dest.route.is_none() && src.desk.unwrap().orders.iter().all(Option::is_none));
    let filled = if src.stock.boards > 0 {
        (true, a, src)
    } else {
        (false, b, dest)
    };
    let widened = act(
        &mut t,
        filled.0,
        filled.1,
        filled.2,
        Task::Extend(filled.2.area, false),
        S::Enlarged,
    );
    assert_eq!(widened.stock.boards, 0);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn stale_enrollment_cannot_claim_an_earmarked_lot_or_repeat_a_refund() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let (tree, a) = stand_up(&mut t, true, 144);
    let (_, b) = stand_up(&mut t, false, 208);
    advance(&mut t, [f.resident, f.guest], 46)?;
    harvest(&mut t, true, tree);
    let ask = issue(&mut t, false, a, Supply(Ask(Log)), S::Asked);
    let k = ask.route.unwrap().order.ticket;
    let earmarked = issue(&mut t, true, a, Supply(Fund(k)), S::Earmarked);
    let stale = req(a, Task::Shop(Supply(PickUp(k))), Some(earmarked));
    f.db.execute(
        "UPDATE wb_world_resident SET enrollment=enrollment+1 WHERE campaign=$1 AND \
         player=$2::text::uuid",
        &[&f.profile.campaign, &f.guest.to_string()],
    )?;
    run(&mut t, false, stale, Status::Land(S::Changed));
    let q = look(&mut t, true, a);
    assert!(!q.desk.unwrap().orders[0].unwrap().current);
    let cancel = req(a, Task::Shop(Supply(Cancel(k))), Some(q));
    let balance = run(&mut t, true, cancel, Status::Land(S::Refunded))
        .land
        .unwrap();
    assert_eq!(balance.stock.logs, 2);
    assert!(run(&mut t, true, cancel, Status::Land(S::Refunded)).replay);
    issue(&mut t, true, a, Supply(Cancel(k)), S::Changed);
    assert!(look(&mut t, false, b).route.is_none());
    assert_eq!(look(&mut t, true, a).stock.logs, 2);
    // A later unfunded request also belongs to one enrollment. It leaves
    // the chalk notice on expiry, but remains cancellable at the counter.
    let unpaid = issue(&mut t, false, a, Supply(Ask(Pair)), S::Asked);
    let k = unpaid.route.unwrap().order.ticket;
    assert_eq!(look(&mut t, true, tree).demand.unwrap().item, Pair);
    f.db.execute(
        "UPDATE wb_world_resident SET enrollment=enrollment+1 WHERE campaign=$1 AND \
         player=$2::text::uuid",
        &[&f.profile.campaign, &f.guest.to_string()],
    )?;
    assert!(look(&mut t, true, tree).demand.is_none());
    issue(&mut t, true, a, Supply(Fund(k)), S::Changed);
    issue(&mut t, true, a, Supply(Cancel(k)), S::Dropped);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn five_holders_compete_for_four_slots_without_stalling_the_suppliers_own_work() -> Result<()> {
    let ids = std::array::from_fn::<_, 4, _>(|_| Uuid::new_v4());
    let (mut f, mut wire, mut t) = workshop_with(&ids)?;
    let plots = super::super::district::sites(&mut t, 5);
    let (tree, source) = stand_up(&mut t, true, 144);
    advance(&mut t, [f.resident, f.guest], 46)?;
    harvest(&mut t, true, tree);
    let before = look(&mut t, true, source);
    let Trial {
        mut room,
        mut state,
        mut a,
        b,
    } = t;
    let mut clients = vec![b];
    for id in ids {
        clients.push(wire.join(&mut state, &room, id, false)?);
    }
    sync(&mut room, &state, "active");
    let stand = |peer: &Peer, p| {
        state
            .ecs()
            .write_storage::<Pos>()
            .get_mut(peer.entity)
            .unwrap()
            .0 = orun::crew::centre(p + Vec3::unit_x() + Vec3::unit_z());
    };
    let mut claim = vec![];
    for (peer, &p) in clients.iter_mut().zip(&plots) {
        peer.synced(&room);
        stand(peer, p);
        claim.push(req(p, Task::Look, None));
    }
    let surveyed = burst(
        &mut room,
        &state,
        &mut clients,
        &claim,
        Status::Land(S::Available),
        5,
    );
    for (r, q) in claim.iter_mut().zip(surveyed) {
        *r = req(r.pos, Task::Claim, q);
    }
    burst(
        &mut room,
        &state,
        &mut clients,
        &claim,
        Status::Land(S::Claimed),
        5,
    );
    let surveys = [(); 5].map(|_| req(source, Task::Look, None));
    for peer in &clients {
        stand(peer, source);
    }
    let views = burst(
        &mut room,
        &state,
        &mut clients,
        &surveys,
        Status::Land(S::Closed),
        5,
    );
    let asks: Vec<_> = views
        .into_iter()
        .map(|q| req(source, Task::Shop(Supply(Ask(Log))), q))
        .collect();
    for (peer, &request) in clients.iter().zip(&asks) {
        peer.game.send(ClientGeneral::OrunMill(request))?;
    }
    for peer in &clients {
        submit(&room, &state, peer);
    }
    let mut tickets = vec![];
    for (i, peer) in clients.iter_mut().enumerate() {
        let reply = receive(&mut room, &state, peer, asks[i]);
        let view = reply.land.unwrap();
        assert!(view.desk.unwrap().orders.iter().all(Option::is_none));
        assert_eq!(view.stamp, before.stamp);
        if reply.result == Status::Land(S::Asked) {
            tickets.push((i, view.route.unwrap().order.ticket));
        } else {
            assert_eq!(reply.result, Status::Land(S::DepotFull));
        }
    }
    assert_eq!(tickets.len(), 4);
    let mut issue_at = |peer: &mut Peer, task: Task, view: View, expect: S| {
        let request = req(source, task, Some(view));
        peer.game.send(ClientGeneral::OrunMill(request)).unwrap();
        submit(&room, &state, peer);
        let reply = receive(&mut room, &state, peer, request);
        assert_eq!(reply.result, Status::Land(expect));
        reply.land.unwrap()
    };
    // A pre-existing private command remains current after four visitors ask.
    let q = issue_at(&mut a, Task::Shop(Reserve), before, S::HeldBack);
    assert_eq!(q.desk.unwrap().orders.iter().flatten().count(), 4);
    assert_eq!(q.demand.unwrap().station, source);
    let (carrier, k) = tickets[0];
    let q = issue_at(&mut a, Task::Shop(Supply(Fund(k))), q, S::Earmarked);
    assert_eq!(q.demand.unwrap().item, Log);
    issue_at(
        &mut clients[tickets[1].0],
        Task::Shop(Supply(PickUp(k))),
        q,
        S::Closed,
    );
    issue_at(
        &mut clients[carrier],
        Task::Shop(Supply(PickUp(k))),
        q,
        S::Loading,
    );
    let q = issue_at(&mut a, Task::Shop(Supply(Recall(k))), q, S::Refunded);
    assert_eq!(q.stock.logs, 2);
    // Removing the saw closes only the unfunded applications. They cannot
    // pin someone else's station indefinitely.
    issue_at(
        &mut a,
        Task::Work(Tile::Cut),
        q,
        S::Applied(Outcome::Reclaimed),
    );
    let open: i64 =
        f.db.query_one(
            "SELECT count(*) FROM orun_depot_order WHERE campaign=$1 AND closed IS NULL",
            &[&f.profile.campaign],
        )?
        .get(0);
    assert_eq!(open, 0);
    room.stop(60);
    for peer in clients.into_iter().chain([a]) {
        peer.disconnect(&mut state);
    }
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn a_neighbours_reeds_become_a_paid_cord_and_finish_a_bench_after_restart() -> Result<()> {
    let (mut f, mut wire, mut t) = public_workshop()?;
    let (bed, peg) = start_plot(&mut t, true, 144, Tile::ReedBed, Tile::Twister);
    let (tree, saw) = stand_up(&mut t, false, 208);
    issue(&mut t, true, peg, MakeTwo, S::Closed);
    issue(&mut t, false, peg, Supply(Ask(Log)), S::Closed);
    issue(&mut t, true, saw, Supply(Ask(Cord)), S::Closed);
    let asked = issue(&mut t, false, peg, Supply(Ask(Cord)), S::Asked);
    let ticket = asked.route.unwrap().order.ticket;
    assert_eq!(asked.route.unwrap().order.item, Cord);
    assert!(asked.demand.is_none());
    let notice = look(&mut t, true, bed).demand.unwrap();
    assert_eq!((notice.station, notice.item), (peg, Cord));
    assert!(look(&mut t, false, bed).demand.is_none());
    issue(&mut t, false, peg, Supply(Twist(ticket)), S::Closed);
    issue(
        &mut t,
        true,
        peg,
        Supply(Fund(ticket)),
        S::Refused(Outcome::NeedCord),
    );
    issue(
        &mut t,
        true,
        peg,
        Supply(Twist(ticket)),
        S::Refused(Outcome::NeedReeds),
    );
    let crew = [f.resident, f.guest];
    advance(&mut t, crew, 46)?;
    harvest(&mut t, false, tree);
    let cutting = issue(&mut t, false, saw, MakeTwo, S::Requested);
    elapsed(&mut f, cutting.town, 31000)?;
    let cut = issue(&mut t, false, saw, Collect, S::Collected);
    assert_eq!(cut.stock.boards, 2);
    let plot = place(&mut t, false, tree, cut, Tile::Cut, Outcome::Reclaimed);
    act(
        &mut t,
        false,
        tree,
        plot,
        Task::Work(Tile::Bench),
        S::Refused(Outcome::NeedCord),
    );
    let q = look(&mut t, true, bed);
    let crop = place(&mut t, true, bed, q, Tile::ReedBed, Outcome::HarvestReeds);
    assert_eq!(crop.stock.reeds, 3);
    let twist = req(peg, Task::Shop(Supply(Twist(ticket))), Some(crop));
    let done = run(&mut t, true, twist, Status::Land(S::TwistedToOrder))
        .land
        .unwrap();
    assert_eq!((done.stock.reeds, done.stock.cord), (1, 0));
    assert!(done.demand.is_none());
    assert!(run(&mut t, true, twist, Status::Land(S::TwistedToOrder)).replay);
    issue(&mut t, true, peg, Supply(Twist(ticket)), S::Closed);
    act(
        &mut t,
        true,
        peg,
        done,
        Task::Work(Tile::Cut),
        S::DepotInUse,
    );
    let pickup = issue(&mut t, false, peg, Supply(PickUp(ticket)), S::Loading);
    assert_eq!(pickup.stock, Default::default());
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    t.load(peg.xy().wpos_to_cpos());
    t.load(saw.xy().wpos_to_cpos());
    let home = look(&mut t, false, saw);
    assert_eq!(home.route, pickup.route);
    let unload = req(saw, Task::Shop(Supply(Unload(ticket))), Some(home));
    let received = run(&mut t, false, unload, Status::Land(S::Unloaded))
        .land
        .unwrap();
    assert_eq!((received.stock.cord, received.stock.boards), (1, 2));
    let built = place(&mut t, false, tree, received, Tile::Bench, Outcome::Built);
    assert_eq!((built.stock.cord, built.stock.boards), (0, 0));
    assert!(run(&mut t, false, unload, Status::Land(S::Unloaded)).replay);
    assert_eq!(look(&mut t, false, tree).stock.cord, 0);
    issue(&mut t, true, peg, Supply(Recall(ticket)), S::Changed);
    let origin = look(&mut t, true, peg);
    assert_eq!((origin.stock.reeds, origin.stock.cord), (1, 0));
    let row = f.db.query_one(
        "SELECT (s.delta->>'reeds')::int, (r.delta->>'cord')::int
         FROM orun_depot_order d JOIN orun_parcel_event s ON
         (s.campaign,s.parcel,s.operation)=(d.campaign,d.source,d.funding)
         JOIN orun_parcel_event r ON
         (r.campaign,r.parcel,r.operation)=(d.campaign,d.destination,d.closed)
         WHERE d.campaign=$1 AND d.ticket=$2::text::uuid AND d.item='cord' AND d.delivered",
        &[&f.profile.campaign, &ticket.to_string()],
    )?;
    assert_eq!((row.get::<_, i32>(0), row.get::<_, i32>(1)), (-2, 1));
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn a_cancelled_twist_returns_cord_and_raw_reeds_can_be_finished_at_home() -> Result<()> {
    let (f, _wire, mut t) = public_workshop()?;
    let (bed, source) = start_plot(&mut t, true, 144, Tile::ReedBed, Tile::Twister);
    let (_, home) = start_plot(&mut t, false, 208, Tile::Coppice, Tile::Twister);
    let crew = [f.resident, f.guest];
    advance(&mut t, crew, 31)?;
    let q = look(&mut t, true, bed);
    place(&mut t, true, bed, q, Tile::ReedBed, Outcome::HarvestReeds);
    let order = issue(&mut t, false, source, Supply(Ask(Cord)), S::Asked);
    let k = order.route.unwrap().order.ticket;
    issue(&mut t, true, source, Supply(Twist(k)), S::TwistedToOrder);
    issue(&mut t, false, source, Supply(Cancel(k)), S::Refunded);
    let store = look(&mut t, true, source);
    assert_eq!((store.stock.reeds, store.stock.cord), (1, 1));
    let order = issue(&mut t, false, source, Supply(Ask(Cord)), S::Asked);
    let k = order.route.unwrap().order.ticket;
    let packed = issue(&mut t, true, source, Supply(Fund(k)), S::Earmarked);
    assert_eq!((packed.stock.reeds, packed.stock.cord), (1, 0));
    issue(&mut t, false, source, Supply(PickUp(k)), S::Loading);
    let back = issue(&mut t, true, source, Supply(Recall(k)), S::Refunded);
    assert_eq!(back.stock.cord, 1);
    issue(&mut t, false, home, Supply(Unload(k)), S::Changed);
    let raw = issue(&mut t, false, source, Supply(Ask(Reeds)), S::Asked);
    let k = raw.route.unwrap().order.ticket;
    issue(&mut t, true, source, Supply(Twist(k)), S::Closed);
    issue(
        &mut t,
        true,
        source,
        Supply(Fund(k)),
        S::Refused(Outcome::NeedReeds),
    );
    advance(&mut t, crew, 31)?;
    let q = look(&mut t, true, bed);
    place(&mut t, true, bed, q, Tile::ReedBed, Outcome::HarvestReeds);
    let packed = issue(&mut t, true, source, Supply(Fund(k)), S::Earmarked);
    assert_eq!((packed.stock.reeds, packed.stock.cord), (2, 1));
    issue(&mut t, false, source, Supply(PickUp(k)), S::Loading);
    let delivery = issue(&mut t, false, home, Supply(Unload(k)), S::Unloaded);
    assert_eq!((delivery.stock.reeds, delivery.stock.cord), (2, 0));
    let done = place(
        &mut t,
        false,
        home,
        delivery,
        Tile::Twister,
        Outcome::Twisted,
    );
    assert_eq!((done.stock.reeds, done.stock.cord), (0, 1));
    t.stop();
    Ok(())
}
