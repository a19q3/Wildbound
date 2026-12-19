mod depot;
mod roof;
use super::*;
use crate::orun::{crossing::joinery::advance, ledger::mill::pulse};
use common_net::msg::orun::parcel::Command::{
    Collect, Deliver, Grant, KeepFour, MakeTwo, Reserve, Revoke, Stop, Take,
};

fn stand_up(t: &mut Trial, first: bool, x: i32) -> (Vec3<i32>, Vec3<i32>) {
    start_plot(t, first, x, Tile::Coppice, Tile::SplitBlock)
}

fn start_plot(
    t: &mut Trial,
    first: bool,
    x: i32,
    crop: Tile,
    station: Tile,
) -> (Vec3<i32>, Vec3<i32>) {
    let p = meadow(t, x);
    let y = Vec3::unit_y();
    let z = Vec3::unit_z();
    let q = look(t, first, p);
    let q = act(t, first, p, q, Task::Claim, S::Claimed);
    let q = place(t, first, p - y, q, Tile::Cut, Outcome::Excavated);
    let q = place(
        t,
        first,
        p - Vec3::unit_x(),
        q,
        Tile::Cut,
        Outcome::Excavated,
    );
    let q = place(t, first, p + z, q, crop, Outcome::Built);
    place(t, first, p + y + z, q, station, Outcome::Built);
    (p + z, p + y + z)
}
fn harvest(t: &mut Trial, first: bool, p: Vec3<i32>) -> View {
    let q = look(t, first, p);
    place(t, first, p, q, Tile::Coppice, Outcome::HarvestLogs)
}
fn issue(
    t: &mut Trial,
    a: bool,
    p: Vec3<i32>,
    c: common_net::msg::orun::parcel::Command,
    expect: S,
) -> View {
    let q = look(t, a, p);
    act(t, a, p, q, Task::Shop(c), expect)
}

// Backdate only the paid clock, never the materials or output count.
fn elapsed(f: &mut Home, town: i32, ms: i64) -> Result<()> {
    assert_eq!(
        f.db.execute(
            "UPDATE orun_parcel SET next_cut=next_cut-$3::bigint,
        shop=jsonb_set(shop,'{stations,0,job,paid,at}',
            to_jsonb((shop#>>'{stations,0,job,paid,at}')::bigint-$3))
        WHERE campaign=$1 AND town=$2 AND next_cut IS NOT NULL",
            &[&f.profile.campaign, &town, &ms]
        )?,
        1
    );
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn two_private_workshops_restock_with_one_paid_pair_and_no_world_writer() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let (tree, p) = stand_up(&mut t, true, 144);
    let (tree_b, b) = stand_up(&mut t, false, 208);
    let q = issue(&mut t, true, p, KeepFour, S::Stocking);
    assert!(q.desk.unwrap().waiting);
    let crew = [f.resident, f.guest];
    advance(&mut t, crew, 46)?;
    let first = harvest(&mut t, true, tree);
    assert_eq!(first.stock.logs, 1);
    harvest(&mut t, false, tree_b);
    let before = t.snapshot();
    let q = look(&mut t, true, p);
    assert!(matches!(q.desk.unwrap().left_ms, Some(1..=30000)));
    act(&mut t, true, p, q, Task::Work(Tile::Cut), S::Busy);
    act(&mut t, true, p, q, Task::Work(Tile::SplitBlock), S::Busy);
    let id = &f.profile.campaign;
    let mut lock = f.db.transaction()?;
    lock.query_one("SELECT 1 FROM orun_rooms WHERE campaign=$1 FOR UPDATE", &[
        id,
    ])?;
    lock.query_one(
        "SELECT 1 FROM orun_parcel WHERE campaign=$1 AND town=$2 FOR UPDATE",
        &[id, &q.town],
    )?;
    let other = issue(&mut t, false, b, MakeTwo, S::Requested);
    assert_eq!(other.stock.logs, 1);
    assert!(other.desk.unwrap().left_ms.is_some());
    lock.rollback()?;
    let reserved = issue(&mut t, true, p, Reserve, S::HeldBack);
    assert!(reserved.desk.unwrap().reserve);
    elapsed(&mut f, q.town, 31000)?;
    let one = look(&mut t, true, p);
    assert_eq!(one.desk.unwrap().ready, 2);
    assert!(one.desk.unwrap().waiting);
    assert_eq!(one.stock.logs, 1);
    let unheld = issue(&mut t, true, p, Reserve, S::Released);
    assert_eq!(unheld.stock.logs, 0);
    assert!(unheld.desk.unwrap().left_ms.is_some());
    elapsed(&mut f, q.town, 31000)?;
    elapsed(&mut f, other.town, 31000)?;
    // No player inspection is needed to start or finish work.
    wait_for("clock worker", || {
        t.room.drain(&t.state, 42);
        let n: i64 =
            f.db.query_one(
                "SELECT count(*) FROM orun_parcel WHERE campaign=$1 AND next_cut IS NOT NULL",
                &[&f.profile.campaign],
            )
            .unwrap()
            .get(0);
        (n == 0).then_some(())
    });
    let full = look(&mut t, true, p);
    assert_eq!(full.desk.unwrap().ready, 4);
    let stop = act(&mut t, true, p, full, Task::Shop(Stop), S::Stopped);
    let take = req(p, Task::Shop(Collect), Some(stop));
    let done = run(&mut t, true, take, Status::Land(S::Collected))
        .land
        .unwrap();
    assert_eq!((done.stock.logs, done.stock.boards), (0, 4));
    assert!(run(&mut t, true, take, Status::Land(S::Collected)).replay);
    let other = issue(&mut t, false, b, Collect, S::Collected);
    assert_eq!((other.stock.logs, other.stock.boards), (1, 2));
    let hand = place(&mut t, false, b, other, Tile::SplitBlock, Outcome::Sawing);
    act(&mut t, false, b, hand, Task::Shop(KeepFour), S::Busy);
    assert_eq!(t.snapshot().revision, before.revision);
    assert_eq!(t.snapshot().logs, before.logs);
    let n: i64 =
        f.db.query_one(
            "SELECT count(*) FROM orun_parcel_batch WHERE campaign=$1",
            &[&f.profile.campaign],
        )?
        .get(0);
    assert_eq!(n, 3);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn named_cut_and_carried_log_survive_revocation_and_new_lease() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let (_, p) = stand_up(&mut t, true, 144);
    let (tree, b) = stand_up(&mut t, false, 208);
    advance(&mut t, [f.resident, f.guest], 46)?;
    harvest(&mut t, false, tree);
    let before = t.snapshot();
    let load = issue(&mut t, false, b, Take, S::Carrying);
    assert_eq!(load.stock.logs, 1);
    let token = load.cargo.unwrap();
    issue(&mut t, false, b, Take, S::Busy);
    issue(&mut t, true, p, Deliver(token), S::Changed);
    issue(&mut t, false, p, Take, S::Closed);
    let dest = look(&mut t, false, p);
    assert_eq!(dest.cargo, Some(token));
    let give = req(p, Task::Shop(Deliver(token)), Some(dest));
    let gifted = run(&mut t, false, give, Status::Land(S::Donated))
        .land
        .unwrap();
    assert_eq!(gifted.stock, Default::default());
    assert!(gifted.cargo.is_none());
    assert_eq!(look(&mut t, true, p).stock.logs, 1);
    assert!(run(&mut t, false, give, Status::Land(S::Donated)).replay);
    let second = issue(&mut t, false, b, Take, S::Carrying);
    assert_ne!(second.cargo, Some(token));
    issue(&mut t, false, p, Deliver(token), S::Changed);
    let returned = issue(
        &mut t,
        false,
        b,
        Deliver(second.cargo.unwrap()),
        S::Returned,
    );
    assert_eq!(returned.stock.logs, 1);
    issue(&mut t, false, p, MakeTwo, S::Closed);
    issue(&mut t, true, p, Reserve, S::HeldBack);
    issue(&mut t, true, p, Grant, S::Granted);
    issue(&mut t, false, p, KeepFour, S::Closed);
    issue(&mut t, false, p, Reserve, S::Closed);
    let waiting = issue(&mut t, false, p, MakeTwo, S::Requested);
    assert!(waiting.desk.unwrap().waiting);
    let old = req(p, Task::Shop(MakeTwo), Some(waiting));
    let revoked = issue(&mut t, true, p, Revoke, S::Revoked);
    assert!(!revoked.desk.unwrap().occupied());
    issue(&mut t, true, p, Grant, S::Granted);
    issue(&mut t, false, p, MakeTwo, S::Requested);
    // Re-enrollment under the same player ID cannot revive a prior shift.
    f.db.execute(
        "UPDATE wb_world_resident SET enrollment=enrollment+1
        WHERE campaign=$1 AND player=$2::text::uuid",
        &[&f.profile.campaign, &f.guest.to_string()],
    )?;
    let released = issue(&mut t, true, p, Reserve, S::Released);
    assert_eq!(released.stock.logs, 1);
    assert!(!released.desk.unwrap().occupied());
    issue(&mut t, false, p, MakeTwo, S::Closed);
    issue(&mut t, true, p, Grant, S::Granted);
    run(&mut t, false, old, Status::Land(S::Changed));
    let started = issue(&mut t, false, p, MakeTwo, S::Requested);
    assert!(started.desk.unwrap().left_ms.is_some());
    assert_eq!(look(&mut t, true, p).stock.logs, 0);
    let revoked = issue(&mut t, true, p, Revoke, S::Revoked);
    assert!(revoked.desk.unwrap().left_ms.is_some());
    assert_eq!(t.snapshot().revision, before.revision);
    let h = t.room.0.as_ref().unwrap().home.as_ref().unwrap();
    let stale = (h.instance, h.generation);
    t.stop();
    elapsed(&mut f, revoked.town, 31000)?;
    let instance = f.reserve()?;
    let (mut db, _) = Ledger::hosted(&f.dsn, &f.profile, f.admin, instance)?;
    db.heartbeat(false, 1)?;
    let id = &f.profile.campaign;
    pulse(&mut f.db, id, stale.0, stale.1)?;
    let due = "SELECT count(*) FROM orun_parcel WHERE campaign=$1 AND next_cut IS NOT NULL";
    assert_eq!(f.db.query_one(due, &[id])?.get::<_, i64>(0), 1);
    pulse(
        &mut f.db,
        id,
        instance,
        db.home.as_ref().unwrap().generation,
    )?;
    assert_eq!(f.db.query_one(due, &[id])?.get::<_, i64>(0), 0);
    let visit = |actor, request| Visit {
        actor,
        request,
        tile: Tile::SplitBlock,
        sheltered: false,
        denial: None,
        clock: 0,
    };
    let offer = db
        .mill(visit(f.guest, req(p, Task::Look, None)))?
        .0
        .land
        .unwrap();
    assert_eq!(offer.desk.unwrap().ready, 2);
    assert!(!offer.desk.unwrap().may_collect);
    let collect = req(p, Task::Shop(Collect), Some(offer));
    assert_eq!(
        db.mill(visit(f.guest, collect))?.0.result,
        Status::Land(S::Closed)
    );
    let done = db.mill(visit(f.resident, collect))?.0.land.unwrap();
    assert_eq!((done.stock.logs, done.stock.boards), (0, 2));
    assert!(db.mill(visit(f.resident, collect))?.0.replay);
    db.close(2)?;
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and one real 30-second cut"]
fn empty_world_finishes_a_paid_cut_and_restores_the_carried_log() -> Result<()> {
    use crate::orun::crossing::joinery::pulse as beat;
    let (mut f, mut wire, mut t) = public_workshop()?;
    let (tree, p) = stand_up(&mut t, true, 144);
    let crew = [f.resident, f.guest];
    advance(&mut t, crew, 46)?;
    harvest(&mut t, true, tree);
    let token = issue(&mut t, true, p, Take, S::Carrying).cargo.unwrap();
    let start = Instant::now();
    let repeat = issue(&mut t, true, p, KeepFour, S::Stocking);
    assert_eq!(repeat.stock.logs, 0);
    let finish = act(&mut t, true, p, repeat, Task::Shop(Stop), S::Stopped);
    assert!(finish.desk.unwrap().left_ms.is_some());
    let Trial {
        mut room,
        mut state,
        a,
        b,
    } = t;
    a.disconnect(&mut state);
    b.disconnect(&mut state);
    // Only the world heartbeat and database clock run. No inspection or
    // UI publication may be needed for the last funded batch to finish.
    loop {
        room.drain(&state, 42);
        assert!(room.0.as_ref().unwrap().present.is_empty());
        beat(&mut room, &state, &[], 1)?;
        let row = f.db.query_one(
            "SELECT next_cut IS NULL,
                 (shop#>>'{stations,0,job,ready}')::integer FROM orun_parcel
                 WHERE campaign=$1 AND town=$2",
            &[&f.profile.campaign, &finish.town],
        )?;
        if row.get::<_, bool>(0) {
            assert_eq!(row.get::<_, i32>(1), 2);
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(39));
        std::thread::sleep(Duration::from_secs(1));
    }
    assert!(start.elapsed() >= Duration::from_secs(30));
    println!(
        "Orun unobserved paid cut elapsed_ms={} residents=0",
        start.elapsed().as_millis()
    );
    let a = wire.join(&mut state, &room, f.resident, false)?;
    let b = wire.join(&mut state, &room, f.guest, false)?;
    room.drain(&state, 51);
    beat(&mut room, &state, &crew, 1)?;
    sync(&mut room, &state, "active");
    let mut back = Trial { room, state, a, b };
    back.sync();
    let fresh = look(&mut back, true, p);
    assert_eq!(fresh.cargo, Some(token));
    assert_eq!(fresh.desk.unwrap().ready, 2);
    let restored = act(
        &mut back,
        true,
        p,
        fresh,
        Task::Shop(Deliver(token)),
        S::Returned,
    );
    let done = act(
        &mut back,
        true,
        p,
        restored,
        Task::Shop(Collect),
        S::Collected,
    );
    assert_eq!(
        (done.stock.logs, done.stock.boards, done.cargo),
        (1, 2, None)
    );
    assert!(!done.desk.unwrap().occupied());
    back.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn an_operators_delivery_funds_only_the_destination_and_exhausts_the_shift() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let (_, p) = stand_up(&mut t, true, 144);
    let (tree, b) = stand_up(&mut t, false, 208);
    advance(&mut t, [f.resident, f.guest], 46)?;
    harvest(&mut t, false, tree);
    let cargo = issue(&mut t, false, b, Take, S::Carrying).cargo.unwrap();
    issue(&mut t, false, p, Deliver(cargo), S::Donated);
    issue(&mut t, true, p, Grant, S::Granted);
    issue(&mut t, false, p, Take, S::Closed);
    let job = issue(&mut t, false, p, MakeTwo, S::Requested);
    assert!(job.desk.unwrap().may_collect);
    // A second visitor command with a fresh id cannot charge for a second pair.
    issue(&mut t, false, p, MakeTwo, S::Busy);
    elapsed(&mut f, job.town, 31000)?;
    let view = look(&mut t, false, p);
    let collect = req(p, Task::Shop(Collect), Some(view));
    let outcome = Status::Land(S::Collected);
    let after = run(&mut t, false, collect, outcome).land.unwrap();
    assert!(!after.desk.unwrap().may_order);
    assert_eq!(after.stock, Default::default());
    assert!(run(&mut t, false, collect, outcome).replay);
    issue(&mut t, false, p, MakeTwo, S::Closed);
    let owner = look(&mut t, true, p);
    let operator = look(&mut t, false, b);
    assert_eq!((owner.stock.logs, owner.stock.boards), (0, 2));
    assert_eq!((operator.stock.logs, operator.stock.boards), (1, 0));
    let row = f.db.query_one(
        "SELECT count(DISTINCT e.parcel),sum((e.delta->>'logs')::integer) FROM orun_parcel_event \
         e WHERE e.campaign=$1",
        &[&f.profile.campaign],
    )?;
    assert_eq!(row.get::<_, i64>(0), 2);
    assert_eq!(
        row.get::<_, i64>(1),
        owner.stock.logs + operator.stock.logs + 1
    );
    let paid = f.db.query_one(
        "SELECT count(*),bool_and(r.actor=$2::text::uuid)
        FROM orun_parcel_batch b JOIN orun_mill_receipt r
        ON r.campaign=b.campaign AND r.operation=b.ticket WHERE b.campaign=$1",
        &[&f.profile.campaign, &f.guest.to_string()],
    )?;
    assert_eq!((paid.get::<_, i64>(0), paid.get::<_, bool>(1)), (1, true));
    t.stop();
    Ok(())
}
