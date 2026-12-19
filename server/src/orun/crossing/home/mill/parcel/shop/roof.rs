use super::*;
use crate::orun::crossing::joinery::prepare;
use common::orun::{
    crew::{Order, Pause},
    work::plan::{self, Site},
};
use common_net::msg::orun::parcel::{
    Command::{PackCord, UnpackCord, Withdraw},
    Exchange,
};

fn frame(t: &mut Trial, crew: [Uuid; 2]) -> Result<(Vec3<i32>, Vec3<i32>)> {
    prepare(t, crew, 0)?;
    let up = Vec3::unit_z();
    let x = Vec3::unit_x();
    let post = point(386);
    let flag = point(384) + x * 2;
    let bench = point(387);
    let panel = bench + up * 2;
    t.stand(false, point(388) + x * 3);
    t.stand(true, post - x * 2);
    t.submit(true, work(post, Tile::Post), Outcome::Built);
    t.submit(true, work(post + up, Tile::Post), Outcome::Built);
    for p in [post + up * 2, post - x + up * 2] {
        t.submit(true, work(p, Tile::Panel), Outcome::Built);
    }
    t.stand(true, bench - x * 2);
    t.submit(true, work(bench, Tile::Bench), Outcome::Built);
    // The carrier needs an elevated approach. Keep the opposite feed
    // lane and the south turning bay open for the finished workshop.
    t.stand(true, bench + x * 3);
    t.submit(true, work(bench + x, Tile::Footing), Outcome::Founded);
    assert_eq!(t.snapshot().joinery.cord, Some(0));
    t.stand(true, flag + x);
    t.order(true, Order::Pitch(flag));
    t.stand(true, post - x * 2);
    let first = post - x + up * 2;
    t.submit(
        true,
        Intent::Drawing(plan::Request::Trace { first, last: first }),
        Outcome::PlanSaved,
    );
    t.submit(
        true,
        Intent::Drawing(plan::Request::Pin(Site {
            anchor: panel,
            turn: 0,
        })),
        Outcome::PlanPinned,
    );
    t.stand(true, flag + x);
    t.order(true, Order::Assemble);
    t.step();
    assert_eq!(
        t.snapshot().yard.unwrap().job.unwrap().pause,
        Some(Pause::Supplies)
    );
    Ok((flag, panel))
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn a_pledged_log_pays_the_peg_once_and_the_worker_installs_the_panel() -> Result<()> {
    let (mut f, mut wire, mut t) = public_workshop()?;
    let crew = [f.resident, f.guest];
    let (tree, saw) = stand_up(&mut t, true, 144);
    let (bed, peg) = start_plot(&mut t, false, 208, Tile::ReedBed, Tile::Twister);
    let (flag, panel) = frame(&mut t, crew)?;
    let bench = point(387);
    let pay = |t: &mut Trial, covered, ms| {
        t.stand(true, bench - Vec3::unit_x() * 2);
        let logs = t.snapshot().logs;
        t.submit(true, work(bench, Tile::Bench), Outcome::Sawing);
        assert_eq!(t.snapshot().logs, logs - 1);
        for peer in [&t.a, &t.b] {
            let cut = peer.works.iter().find_map(|p| p.cycle(bench)).unwrap();
            assert_eq!((cut.sheltered, cut.left_ms(cut.at)), (covered, ms));
        }
    };
    pay(&mut t, false, 30_000);
    advance(&mut t, crew, 31)?;
    t.submit(true, work(bench, Tile::Bench), Outcome::BoardsReady);
    harvest(&mut t, true, tree);
    let q = look(&mut t, false, bed);
    let home = place(&mut t, false, bed, q, Tile::ReedBed, Outcome::HarvestReeds);
    let q = issue(&mut t, true, saw, Take, S::Carrying);
    let log = q.cargo.unwrap();
    let at = look(&mut t, true, flag);
    let roof = at.roof.unwrap().roof;
    assert_eq!(roof.panel, panel);
    let post = Task::Roof(roof, Exchange::Post(log));
    act(&mut t, false, flag, at, post, S::Changed);
    let post = req(flag, post, Some(at));
    let posted = run(&mut t, true, post, Status::Land(S::Posted))
        .land
        .unwrap();
    assert!(posted.cargo.is_none());
    let ticket = posted.roof.unwrap().ticket.unwrap();
    assert!(run(&mut t, true, post, Status::Land(S::Posted)).replay);
    issue(&mut t, false, peg, Withdraw(ticket), S::Changed);
    let pack = PackCord {
        ticket,
        twist: true,
    };
    let q = issue(&mut t, false, peg, pack, S::Bound);
    assert_eq!(q.stock.reeds, home.stock.reeds - 2);
    let pickup = q.roof.unwrap().pickup.unwrap();
    let sell = Task::Roof(roof, Exchange::Sell { ticket, pickup });
    act(&mut t, false, peg, q, sell, S::Changed);
    t.stop();

    let mut t = open_workshop(&mut f, &mut wire)?;
    t.load(peg.xy().wpos_to_cpos());
    t.load(saw.xy().wpos_to_cpos());
    let floor = flag - Vec3::unit_z();
    let q = look(&mut t, false, floor);
    assert_eq!(q.roof.unwrap().pickup, Some(pickup));
    let boards = t.snapshot().joinery.boards.unwrap();
    // Block headroom above the carrier's only elevated approach after
    // the quote. Neither store may pay until the path opens again.
    let head = panel + Vec3::unit_x();
    let clear = *t.state.terrain().get(head).unwrap();
    t.state.set_block(head, Tile::Footing.block());
    t.state.apply_terrain_changes(|_, _| {});
    let refused = act(&mut t, false, floor, q, sell, S::Changed);
    assert_eq!(refused.roof.unwrap().pickup, Some(pickup));
    assert!(refused.cargo.is_none());
    assert_eq!(t.snapshot().joinery.boards, Some(boards));
    t.state.set_block(head, clear);
    t.state.apply_terrain_changes(|_, _| {});
    let sale = req(floor, sell, Some(q));
    let paid = run(&mut t, false, sale, Status::Land(S::Paid))
        .land
        .unwrap();
    assert!(run(&mut t, false, sale, Status::Land(S::Paid)).replay);
    let log = paid.cargo.unwrap();
    act(&mut t, false, flag, q, sell, S::Changed);
    issue(&mut t, true, saw, Withdraw(ticket), S::Changed);
    issue(&mut t, false, peg, UnpackCord(pickup), S::Changed);
    assert_eq!(t.snapshot().joinery.boards, Some(boards - 1));
    assert_eq!(t.snapshot().joinery.cord, Some(0));
    assert_eq!(
        t.snapshot()
            .yard
            .unwrap()
            .job
            .unwrap()
            .assembly
            .unwrap()
            .load,
        Some(Tile::Panel)
    );
    for _ in 0..48 {
        if t.snapshot().yard.unwrap().job.is_none() {
            break;
        }
        t.step();
    }
    assert!(t.snapshot().yard.unwrap().job.is_none());
    for peer in [&mut t.a, &mut t.b] {
        peer.refresh(&t.state);
        assert_eq!(
            peer.view.get(panel).ok().copied(),
            Some(Tile::Panel.block())
        );
    }
    pay(&mut t, true, 20_000);
    let boards = t.snapshot().joinery.boards.unwrap();
    advance(&mut t, crew, 21)?;
    t.submit(true, work(bench, Tile::Bench), Outcome::BoardsReady);
    assert_eq!(t.snapshot().joinery.boards, Some(boards + 2));
    issue(&mut t, true, saw, Deliver(log), S::Changed);
    let received = issue(&mut t, false, peg, Deliver(log), S::Returned);
    assert_eq!(received.stock.logs, 1);
    assert_eq!(look(&mut t, true, saw).stock.logs, 1);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn withdrawal_and_replacement_never_rebind_cord_and_a_cancelled_job_refunds_both_sides()
-> Result<()> {
    let (f, _wire, mut t) = public_workshop()?;
    let (tree, saw) = stand_up(&mut t, true, 144);
    let (bed, peg) = start_plot(&mut t, false, 208, Tile::ReedBed, Tile::Twister);
    let (flag, _) = frame(&mut t, [f.resident, f.guest])?;
    harvest(&mut t, true, tree);
    let q = look(&mut t, false, bed);
    let home = place(&mut t, false, bed, q, Tile::ReedBed, Outcome::HarvestReeds);
    let at = look(&mut t, true, flag);
    let roof = at.roof.unwrap().roof;
    let post = |t: &mut Trial| {
        let log = issue(t, true, saw, Take, S::Carrying).cargo.unwrap();
        let at = look(t, true, flag);
        act(
            t,
            true,
            flag,
            at,
            Task::Roof(roof, Exchange::Post(log)),
            S::Posted,
        )
        .roof
        .unwrap()
        .ticket
        .unwrap()
    };
    let ticket = post(&mut t);
    let q = issue(
        &mut t,
        false,
        peg,
        PackCord {
            ticket,
            twist: true,
        },
        S::Bound,
    );
    let pickup = q.roof.unwrap().pickup.unwrap();
    let old = req(
        flag,
        Task::Roof(roof, Exchange::Sell { ticket, pickup }),
        Some(at),
    );
    // Salvaging another panel clears the shortage before the next
    // crew tick. An old offer must not spend the pledged log.
    let original = point(386) - Vec3::unit_x() + Vec3::unit_z() * 2;
    t.stand(true, point(386) - Vec3::unit_x() * 2);
    t.submit(true, work(original, Tile::Cut), Outcome::Reclaimed);
    assert_eq!(t.snapshot().joinery.cord, Some(1));
    let obsolete = req(
        flag,
        Task::Roof(roof, Exchange::Sell { ticket, pickup }),
        Some(at),
    );
    run(&mut t, false, obsolete, Status::Land(S::Changed));
    let still_held = look(&mut t, false, peg).roof.unwrap();
    assert!(!still_held.live);
    assert_eq!(still_held.pickup, Some(pickup));
    t.submit(true, work(original, Tile::Panel), Outcome::Built);
    assert!(look(&mut t, false, peg).roof.unwrap().live);
    let at_saw = look(&mut t, true, saw);
    let refund = req(saw, Task::Shop(Withdraw(ticket)), Some(at_saw));
    assert_eq!(
        run(&mut t, true, refund, Status::Land(S::Withdrawn))
            .land
            .unwrap()
            .stock
            .logs,
        2
    );
    assert!(run(&mut t, true, refund, Status::Land(S::Withdrawn)).replay);
    let replacement = post(&mut t);
    assert_ne!(ticket, replacement);
    run(&mut t, false, old, Status::Land(S::Changed));
    let stale = look(&mut t, false, peg).roof.unwrap();
    assert!(!stale.live);
    assert_eq!(stale.ticket, Some(ticket));
    let back = issue(&mut t, false, peg, UnpackCord(pickup), S::Unbound);
    assert_eq!(
        (back.stock.cord, back.stock.reeds),
        (1, home.stock.reeds - 2)
    );
    let again = issue(
        &mut t,
        false,
        peg,
        PackCord {
            ticket: replacement,
            twist: false,
        },
        S::Bound,
    );
    let next = again.roof.unwrap().pickup.unwrap();
    assert_ne!(next, pickup);
    t.stand(true, flag + Vec3::unit_x());
    t.order(true, Order::Cancel);
    let q = look(&mut t, false, flag);
    assert!(!q.roof.unwrap().live);
    act(
        &mut t,
        false,
        flag,
        q,
        Task::Roof(roof, Exchange::Sell {
            ticket: replacement,
            pickup: next,
        }),
        S::Changed,
    );
    assert_eq!(
        issue(&mut t, true, saw, Withdraw(replacement), S::Withdrawn)
            .stock
            .logs,
        2
    );
    assert_eq!(
        issue(&mut t, false, peg, UnpackCord(next), S::Unbound).stock,
        back.stock
    );
    issue(&mut t, false, peg, UnpackCord(next), S::Changed);
    assert_eq!(t.snapshot().joinery.cord, Some(0));
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn two_suppliers_compete_for_one_log_and_the_other_keeps_their_cord() -> Result<()> {
    let third = Uuid::new_v4();
    let (mut f, mut wire, mut t) = workshop_with(&[third])?;
    let (tree, saw) = stand_up(&mut t, true, 144);
    let (bed, peg) = start_plot(&mut t, false, 208, Tile::ReedBed, Tile::Twister);
    let (flag, _) = frame(&mut t, [f.resident, f.guest])?;
    harvest(&mut t, true, tree);
    let q = look(&mut t, false, bed);
    place(&mut t, false, bed, q, Tile::ReedBed, Outcome::HarvestReeds);
    let log = issue(&mut t, true, saw, Take, S::Carrying).cargo.unwrap();
    let at = look(&mut t, true, flag);
    let roof = at.roof.unwrap().roof;
    let ticket = act(
        &mut t,
        true,
        flag,
        at,
        Task::Roof(roof, Exchange::Post(log)),
        S::Posted,
    )
    .roof
    .unwrap()
    .ticket
    .unwrap();
    let pack = PackCord {
        ticket,
        twist: true,
    };
    let a = issue(&mut t, false, peg, pack, S::Bound)
        .roof
        .unwrap()
        .pickup
        .unwrap();
    let mut other = wire.join(&mut t.state, &t.room, third, false)?;
    sync(&mut t.room, &t.state, "active");
    other.synced(&t.room);
    std::mem::swap(&mut t.b, &mut other);
    let (crop, station) = start_plot(&mut t, false, 272, Tile::ReedBed, Tile::Twister);
    advance(&mut t, [f.resident, third], 46)?;
    let q = look(&mut t, false, crop);
    place(&mut t, false, crop, q, Tile::ReedBed, Outcome::HarvestReeds);
    let b = issue(&mut t, false, station, pack, S::Bound)
        .roof
        .unwrap()
        .pickup
        .unwrap();
    let sell = |pickup| {
        req(
            flag,
            Task::Roof(roof, Exchange::Sell { ticket, pickup }),
            Some(at),
        )
    };
    run(&mut t, false, sell(a), Status::Land(S::Changed));
    let (first, second) = (sell(b), sell(a));
    send(&mut t, false, first);
    std::mem::swap(&mut t.b, &mut other);
    send(&mut t, false, second);
    let r = read(&mut t, false, second);
    let s = receive(&mut t.room, &t.state, &mut other, first);
    assert_eq!(s.result, Status::Land(S::Paid));
    assert_eq!(r.result, Status::Land(S::Changed));
    assert_eq!(
        issue(&mut t, false, peg, UnpackCord(a), S::Unbound)
            .stock
            .cord,
        1
    );
    let row = f.db.query_one(
        "SELECT count(*),count(*) FILTER(WHERE project IS NULL)
        FROM orun_parcel_load WHERE campaign=$1 AND delivery IS NULL",
        &[&f.profile.campaign],
    )?;
    assert_eq!((row.get::<_, i64>(0), row.get::<_, i64>(1)), (1, 1));
    t.stop();
    Ok(())
}
