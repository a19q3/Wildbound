//! A public cut interrupts an already loaded animal. No injected journey,
//! inventory or damage flag. Both keepers use the normal TCP commands.
use super::*;
use common::orun::crew::caravan::Gap;

fn open(f: &mut Home, t: &mut Trial, available: bool, cut: Outcome) -> Result<(Run, Gap)> {
    let charter = order(t, true);
    run(t, true, charter, Status::Chartered);
    travel(f, t, |r| r.is_some_and(|r| r.cursor == 1))?;
    let loaded = animal(t).unwrap();
    let feet = loaded.feet.unwrap();
    t.stand(false, feet);
    advance(t, [f.resident, f.guest], 1)?;
    assert_eq!(animal(t).unwrap().trail, Trail::Occupied);
    assert_eq!(
        quote(t, true, inspect(385, false)).logs,
        i64::from(available)
    );
    t.stand(false, feet - Vec3::unit_x() * 3);
    t.stand(true, feet + Vec3::unit_x() * 2);
    let pos = feet - Vec3::unit_z();
    t.submit(true, work(pos, Tile::Cut), cut);
    let damage = t.snapshot().revision;
    advance(t, [f.resident, f.guest], 1)?;
    let stopped = animal(t).unwrap();
    let Trail::Gap(gap) = stopped.trail else {
        panic!("{stopped:?}")
    };
    assert_eq!((gap.pos, gap.damage), (pos, damage));
    assert_eq!(gap.log.is_some(), available);
    assert_eq!(stopped.feet, loaded.feet);
    assert_eq!(stopped.cursor, loaded.cursor);
    assert_eq!(quote(t, false, inspect(385, false)).logs, 0);
    Ok((stopped, gap))
}

fn mend(t: &mut Trial, at: Vec3<i32>, actor: bool) -> i64 {
    let feet = at + Vec3::unit_z();
    t.stand(!actor, feet - Vec3::unit_x() * 3);
    t.stand(actor, feet + Vec3::unit_x() * 2);
    t.submit(actor, work(at, Tile::Fill), Outcome::Packed);
    t.snapshot().revision
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn a_second_resident_recovers_the_exact_wheel_log_across_restart() -> Result<()> {
    let (mut f, mut wire, mut t) = harvest(1)?;
    prices::permit(&mut f)?;
    prices::stock(&mut t, inspect(385, false));
    let initial = lots(&mut f)?;
    let (stopped, gap) = open(&mut f, &mut t, true, Outcome::Excavated)?;
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    assert_eq!(animal(&mut t), Some(stopped));
    let repaired = mend(&mut t, gap.pos, false);
    // Leave a keeper on the finished surface. Payment depends on the repair,
    // even while live traffic still prevents motion.
    t.stand(true, stopped.feet.unwrap());
    advance(&mut t, [f.resident, f.guest], 1)?;
    let held = animal(&mut t).unwrap();
    assert_eq!(held.trail, Trail::Occupied);
    assert_eq!(held.cursor, stopped.cursor);
    assert_eq!(held.carrier, stopped.carrier);
    assert_eq!(quote(&mut t, false, inspect(385, true)).logs, 1);
    assert_eq!(quote(&mut t, true, inspect(385, false)).logs, 0);
    travel(&f, &mut t, |r| r.is_none())?;
    let row = f.db.query_one(
        "SELECT r.operation::text,r.damage,r.revision,r.lot::text,l.keeper::text
         FROM orun_spring_repair r JOIN orun_mill_lot l USING(campaign,lot,town,keeper)
         WHERE r.campaign=$1 AND l.spent_by IS NULL AND NOT l.boards AND r.town=2",
        &[&f.profile.campaign],
    )?;
    assert_eq!(row.get::<_, &str>(0), stopped.order.to_string());
    assert_eq!(row.get::<_, i64>(1), gap.damage);
    assert_eq!(row.get::<_, i64>(2), repaired);
    assert_eq!(row.get::<_, &str>(3), gap.log.unwrap().to_string());
    assert_eq!(row.get::<_, &str>(4), f.guest.to_string());
    assert_eq!(quote(&mut t, true, inspect(386, false)).boards, 2);
    assert_eq!(lots(&mut f)?.len(), initial.len());
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn recall_and_self_repair_return_the_reservation_to_the_wheel() -> Result<()> {
    let (mut f, _wire, mut t) = harvest(1)?;
    prices::permit(&mut f)?;
    prices::stock(&mut t, inspect(385, false));
    let initial = lots(&mut f)?;
    let (stopped, gap) = open(&mut f, &mut t, true, Outcome::Excavated)?;
    let low = inspect(386, false);
    let cancel = accept(low, quote(&mut t, true, low), TurnBack(stopped.order));
    run(&mut t, true, cancel, Status::Returning);
    assert_eq!(quote(&mut t, true, inspect(385, false)).logs, 1);
    mend(&mut t, gap.pos, false);
    travel(&f, &mut t, |r| r.is_none())?;
    assert_eq!(lots(&mut f)?, initial);
    let (_, gap) = open(&mut f, &mut t, true, Outcome::Reclaimed)?;
    mend(&mut t, gap.pos, true);
    travel(&f, &mut t, |r| r.is_none())?;
    assert_eq!(quote(&mut t, true, inspect(385, false)).logs, 1);
    assert_eq!(quote(&mut t, true, inspect(385, true)).logs, 0);
    let receipts =
        f.db.query("SELECT FROM orun_spring_repair WHERE campaign=$1", &[&f
            .profile
            .campaign])?;
    assert!(receipts.is_empty());
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn only_a_new_donation_can_fund_a_gap_and_the_same_cut_never_pays_twice() -> Result<()> {
    let (mut f, _wire, mut t) = harvest(1)?;
    prices::permit(&mut f)?;
    let (stopped, gap) = open(&mut f, &mut t, false, Outcome::Excavated)?;
    let crew = [f.resident, f.guest];
    advance(&mut t, crew, 1)?;
    assert_eq!(animal(&mut t).unwrap(), stopped);
    prices::stock(&mut t, inspect(385, false));
    advance(&mut t, crew, 1)?;
    let Trail::Gap(funded) = animal(&mut t).unwrap().trail else {
        panic!("lost gap")
    };
    assert!(funded.log.is_some());
    assert_eq!(funded.damage, gap.damage);
    mend(&mut t, gap.pos, false);
    t.stand(true, stopped.feet.unwrap());
    advance(&mut t, crew, 1)?;
    assert_eq!(quote(&mut t, false, inspect(385, true)).logs, 1);
    prices::stock(&mut t, inspect(385, false));
    t.stand(true, stopped.feet.unwrap() + Vec3::unit_x() * 2);
    t.submit(true, work(gap.pos, Tile::Cut), Outcome::Reclaimed);
    advance(&mut t, crew, 1)?;
    let Trail::Gap(second) = animal(&mut t).unwrap().trail else {
        panic!("lost second gap")
    };
    assert_eq!(second.log, None);
    assert_eq!(quote(&mut t, true, inspect(385, false)).logs, 1);
    mend(&mut t, gap.pos, false);
    travel(&f, &mut t, |r| r.is_none())?;
    assert_eq!(quote(&mut t, false, inspect(385, true)).logs, 1);
    assert_eq!(quote(&mut t, true, inspect(385, false)).logs, 1);
    t.stop();
    Ok(())
}
