//! Public repairs travel over the actual district after admission.
use super::*;
use common::orun::crew::{ArchLeg, Order};

fn ready() -> Result<(Home, Wire, Trial, Request)> {
    let (mut f, wire, mut t) = setup()?;
    let bin = inspect(384, false);
    t.stand(true, bin.pos + Vec3::unit_x());
    let stock = accept(bin, quote(&mut t, true, bin), Stock);
    run(&mut t, true, stock, Status::Stocked);
    commission::saw(&mut f, &mut t, true, bin)?;
    t.order(true, Order::Pitch(point(385) + Vec3::unit_x() * 2));
    t.stand(true, bin.pos - Vec3::unit_x() * 2);
    t.load(district::arch::key());
    Ok((f, wire, t, bin))
}

fn request(t: &mut Trial, bin: Request) -> Request {
    let q = quote(t, true, bin);
    assert_eq!(q.boards, 2);
    accept(
        bin,
        q,
        Repair(q.arch.expect("public crossing at working mill")),
    )
}

pub(super) fn walk(t: &mut Trial, until: impl Fn(Snapshot) -> bool) {
    for _ in 0..180 {
        if until(t.snapshot()) {
            return;
        }
        t.step();
    }
    panic!("stuck at {:?}", t.snapshot().arch_run);
}

fn lot(f: &mut Home) -> Result<(String, bool)> {
    let row = f.db.query_one(
        "SELECT lot::text,spent_by IS NULL FROM orun_mill_lot
        WHERE campaign=$1 AND boards AND town=1 AND keeper=$2::text::uuid",
        &[&f.profile.campaign, &Uuid::nil().to_string()],
    )?;
    Ok((row.get(0), row.get(1)))
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and native TCP"]
fn saw_to_arch_survives_handover_and_returns_the_same_pair() -> Result<()> {
    let (mut f, mut wire, mut t, bin) = ready()?;
    let (pair, true) = lot(&mut f)? else {
        panic!("missing pair")
    };
    let before = t.snapshot();
    let send = request(&mut t, bin);
    let mut lock = Pg::connect(&f.dsn, NoTls)?;
    let mut fence = lock.transaction()?;
    fence.query_one("SELECT 1 FROM orun_rooms WHERE campaign=$1 FOR UPDATE", &[
        &f.profile.campaign,
    ])?;
    run(&mut t, true, send, Status::Dispatched);
    t.sync();
    let order = t.snapshot().arch_run.unwrap().order;
    assert!(run(&mut t, true, send, Status::Dispatched).replay);
    walk(&mut t, |s| {
        s.arch_run.is_some_and(|j| j.leg == ArchLeg::Loaded)
    });
    fence.rollback()?;
    assert_eq!(lot(&mut f)?, (pair.clone(), false));
    assert_eq!(t.snapshot().revision, before.revision);
    let loaded = t.snapshot().arch_run.unwrap();
    assert_eq!(loaded.worker, before.yard.unwrap().worker);
    assert_eq!(loaded.order, order);
    t.stop();

    let mut t = open_workshop(&mut f, &mut wire)?;
    t.load(district::arch::key());
    assert_eq!(t.snapshot().arch_run, Some(loaded));
    // A keeper on the sockets interrupts the last few hammer strokes.
    t.stand(false, orun::plank_cells()[1]);
    walk(&mut t, |s| s.arch_run.is_some_and(|r| r.pause.is_some()));
    assert!(!t.snapshot().planked);
    assert!(!lot(&mut f)?.1);
    t.stand(false, orun::plank_cells()[1] + Vec3::unit_x() * 4);
    walk(&mut t, |s| s.planked);
    let built = t.snapshot();
    let credit = built.arch.unwrap();
    let stamp = credit.mill.unwrap();
    assert_eq!((credit.keeper, stamp.from), (f.resident, 1));
    assert_eq!(stamp.lot.to_string(), pair);
    assert_eq!((stamp.origin, stamp.saw, stamp.deliveries), (1, Some(1), 0));
    assert_eq!(built.logs, before.logs);
    let material = f.db.query_one(
        "SELECT timber,shipment::text FROM orun_plank WHERE campaign=$1",
        &[&f.profile.campaign],
    )?;
    assert_eq!(material.get::<_, i64>(0), 0);
    assert_eq!(material.get::<_, String>(1), order.to_string());
    assert!(district::arch::matches(true, |p| t.state.get_block(p)));
    walk(&mut t, |s| s.arch_run.is_none());
    let bank = orun::plank_cells()[1] + Vec3::unit_x() * 2;
    t.stand(true, bank);
    t.stand(false, bank + Vec3::unit_y());
    let remove = Intent::SetPlank { fitted: false };
    let ack = t.submit(false, remove, Outcome::ReturnedPair);
    t.send(false, ack);
    replies(&mut t.room, &t.state, 21, ack.id);
    t.sync();
    t.ack(false, ack, Outcome::ReturnedPair, true);
    assert_eq!(lot(&mut f)?, (pair, true));
    assert_eq!(t.snapshot().logs, before.logs);
    assert!(!t.snapshot().planked);
    assert_eq!(t.snapshot().first_arch, Some(credit));
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and native TCP"]
fn recall_replays_cannot_unload_a_new_order_and_a_reissued_grant_cancels_the_old_one() -> Result<()>
{
    let (mut f, _wire, mut t, bin) = ready()?;
    let initial = lot(&mut f)?;
    let first = request(&mut t, bin);
    run(&mut t, true, first, Status::Dispatched);
    t.sync();
    let order = t.snapshot().arch_run.unwrap().order;
    walk(&mut t, |s| {
        s.arch_run.is_some_and(|j| j.leg == ArchLeg::Loaded)
    });
    t.stand(false, bin.pos + Vec3::unit_y() * 2);
    let cancel = accept(bin, quote(&mut t, false, bin), RecallArch(order));
    run(&mut t, false, cancel, Status::Closed);
    let busy = t.submit(
        true,
        Intent::Crew {
            epoch: t.snapshot().epoch,
            order: Order::Pack,
        },
        Outcome::TreadBooked,
    );
    let recall = accept(bin, quote(&mut t, true, bin), RecallArch(order));
    run(&mut t, true, recall, Status::Recalled);
    t.sync();
    assert_eq!(lot(&mut f)?, initial);
    walk(&mut t, |s| s.arch_run.is_none());

    let second = request(&mut t, bin);
    run(&mut t, true, second, Status::Dispatched);
    t.sync();
    let new = t.snapshot().arch_run.unwrap().order;
    assert_ne!(order, new);
    assert!(run(&mut t, true, recall, Status::Recalled).replay);
    assert!(!lot(&mut f)?.1);
    assert_eq!(t.snapshot().arch_run.unwrap().order, new);
    // Restoring the same settings does not restore the old grant ID.
    for allowed in [false, true] {
        f.db.execute("UPDATE wb_workshop SET timber=$2 WHERE campaign=$1", &[
            &f.profile.campaign,
            &allowed,
        ])?;
    }
    walk(&mut t, |s| s.arch_run.is_none());
    assert_eq!(lot(&mut f)?, initial);
    assert!(!t.snapshot().planked);
    t.send(true, busy);
    replies(&mut t.room, &t.state, 21, busy.id);
    t.sync();
    t.ack(true, busy, Outcome::TreadBooked, true);
    assert!(t.snapshot().yard.is_some());
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and native TCP"]
fn changed_worker_assignment_recovers_material_without_writing_the_new_assignment() -> Result<()> {
    let (mut f, _wire, mut t, bin) = ready()?;
    let initial = lot(&mut f)?;
    let send = request(&mut t, bin);
    run(&mut t, true, send, Status::Dispatched);
    t.sync();
    walk(&mut t, |s| {
        s.arch_run.is_some_and(|j| j.leg == ArchLeg::Loaded)
    });
    let worker = t.snapshot().arch_run.unwrap().worker.to_string();
    let sql = "UPDATE wb_assignment SET generation=generation+1,receipt='new-worker-claim',
        principal=$2::text::uuid WHERE asset=$1::text::uuid RETURNING generation";
    let next: i64 =
        f.db.query_one(sql, &[&worker, &f.guest.to_string()])?
            .get(0);
    t.step();
    assert!(t.snapshot().arch_run.is_none() && t.snapshot().yard.is_none());
    assert_eq!(lot(&mut f)?, initial);
    let held = f.db.query_one(
        "SELECT generation,principal::text,receipt FROM wb_assignment WHERE asset=$1::text::uuid",
        &[&worker],
    )?;
    assert_eq!(held.get::<_, i64>(0), next);
    assert_eq!(held.get::<_, String>(1), f.guest.to_string());
    assert_eq!(held.get::<_, &str>(2), "new-worker-claim");
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and native TCP"]
fn a_ready_crew_and_missing_step_draw_an_order_against_the_last_two_logs() -> Result<()> {
    use common_net::msg::orun::mill::Need;
    let (mut f, _wire, mut t) = setup()?;
    let bin = inspect(384, false);
    t.stand(true, bin.pos + Vec3::unit_x());
    f.db.execute(
        "UPDATE orun_mill_bin SET allowance=2 WHERE campaign=$1 AND town=1",
        &[&f.profile.campaign],
    )?;
    for _ in 0..2 {
        let stock = accept(bin, quote(&mut t, true, bin), Stock);
        run(&mut t, true, stock, Status::Stocked);
    }
    t.sync();
    let normal = quote(&mut t, true, bin);
    assert_eq!((normal.logs, normal.boards), (2, 0));
    assert_eq!(normal.commission, None);
    t.order(true, Order::Pitch(point(385) + Vec3::unit_x() * 2));
    let urgent = quote(&mut t, true, bin);
    assert!(matches!(
        urgent.commission.unwrap().need,
        Need::ArchBoards { .. }
    ));
    t.order(true, Order::Pack);
    let after = quote(&mut t, true, bin);
    assert_eq!(after.commission, None);
    assert_eq!((after.logs, after.boards), (2, 0));
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and native TCP"]
fn arch_pair_waits_under_a_low_loft_and_resumes_at_the_same_post() -> Result<()> {
    use common::orun::{
        crew::{LoadAxis, Pause},
        work::Tile,
    };
    let (mut f, mut wire, mut t, bin) = ready()?;
    saw_for_loft(&mut t, [f.resident, f.guest])?;
    t.stand(true, bin.pos - Vec3::unit_x() * 2);
    let send = request(&mut t, bin);
    run(&mut t, true, send, Status::Dispatched);
    t.sync();
    walk(&mut t, |s| {
        s.arch_run.is_some_and(|r| r.leg == ArchLeg::Loaded)
    });
    let loaded = t.snapshot().arch_run.unwrap();
    let out = (loaded.feet - loaded.bench).with_z(0);
    assert_eq!(loaded.axis, LoadAxis::along(loaded.bench, loaded.feet));
    let low = loaded.feet + Vec3::unit_z() * 2;
    cover_turn(&mut t, loaded.feet, out);
    walk(&mut t, |s| s.arch_run.is_some_and(|r| r.pause.is_some()));
    let held = t.snapshot().arch_run.unwrap();
    assert_eq!(held.pause, Some(Pause::Turn(low)));
    assert_eq!(held.mark(), low);
    record_loft(&t, None)?;
    assert_eq!(
        (held.order, held.axis, held.feet),
        (loaded.order, loaded.axis, loaded.feet)
    );
    let reserved = lot(&mut f)?;
    assert!(!reserved.1);
    t.stop();

    let mut t = open_workshop(&mut f, &mut wire)?;
    t.load(district::arch::key());
    assert_eq!(t.snapshot().arch_run, Some(held));
    t.stand(true, loft_view(held.feet, out));
    t.submit(true, work(low, Tile::Cut), Outcome::Reclaimed);
    walk(&mut t, |s| s.planked);
    assert_eq!(lot(&mut f)?, reserved);
    assert_eq!(t.snapshot().arch_run.unwrap().order, held.order);
    walk(&mut t, |s| s.arch_run.is_none());
    t.stop();
    Ok(())
}
