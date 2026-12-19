//! A public cut interrupts an already loaded animal. No injected journey,
//! inventory or damage flag. Both keepers use the normal TCP commands.
use super::*;
use common::orun::crew::caravan::Gap;

fn open(f: &mut Home, t: &mut Trial, available: bool, cut: Outcome) -> Result<(Run, Gap)> {
    let charter = order(t, true);
    run(t, true, charter, Status::Chartered);
    travel(f, t, |r| r.is_some_and(|r| r.cursor == 1))?;
    let loaded = animal(t).unwrap();
    assert!(t.a.pump.unwrap().river_saw.unwrap().road.is_some());
    let feet = loaded.feet.unwrap();
    t.stand(false, feet);
    advance(t, [f.resident, f.guest], 1)?;
    assert_eq!(animal(t).unwrap().trail, Trail::Occupied);
    assert!(t.a.pump.unwrap().river_saw.unwrap().road.is_none());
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
    assert!(t.b.pump.unwrap().river_saw.unwrap().road.is_none());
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

// Hold the sighting one step off the trail. Read the repaired surface and
// the pack's actual footprint from the same room as both keepers.
fn bank_access(t: &Trial, feet: Vec3<i32>) -> (bool, bool) {
    use crate::orun::range::{measure, trace_bank};
    use common::{
        orun::{
            crew::{Ground, centre},
            work::eaves,
        },
        weather::WeatherGrid,
    };
    use common_net::msg::orun::voyage::Port;
    use rtsim::rule::orun::range::{Sighting, Survey};
    let grid = t.state.terrain();
    let weather = t.state.ecs().read_resource::<WeatherGrid>();
    let roofs = eaves::Survey {
        grid: &grid,
        tile: |p| t.room.0.as_ref()?.work_tile(p),
    };
    let at = centre(feet);
    let patch = measure(&roofs, &weather, at).unwrap();
    let ground = Ground {
        grid: &grid,
        drips: &[],
        actors: &[],
    };
    let x = Vec3::unit_x();
    let y = Vec3::unit_y();
    let start = [x, -x, y, -y]
        .into_iter()
        .map(|d| feet + d)
        .find(|&p| ground.stands(p))
        .expect("walkable verge");
    let mut frame = Survey {
        patches: vec![patch],
        seen: vec![Sighting {
            id: 1,
            at: centre(start),
            health: 1.,
        }],
        ..Default::default()
    };
    trace_bank(&mut frame, &grid, Some(&t.room), Port::Orun);
    (patch.food > 0, frame.walks == [(1, at, 1)])
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn a_second_resident_recovers_the_exact_wheel_log_across_restart() -> Result<()> {
    let (mut f, mut wire, mut t) = harvest(1)?;
    prices::permit(&mut f)?;
    prices::stock(&mut t, inspect(385, false));
    let initial = lots(&mut f)?;
    let (stopped, gap) = open(&mut f, &mut t, true, Outcome::Excavated)?;
    let feet = stopped.feet.unwrap();
    assert_eq!(bank_access(&t, feet), (false, false));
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
    assert_eq!(bank_access(&t, feet), (true, false));
    assert_eq!(quote(&mut t, false, inspect(385, true)).logs, 1);
    assert_eq!(quote(&mut t, true, inspect(385, false)).logs, 0);
    travel(&f, &mut t, |r| r.is_none())?;
    assert_eq!(bank_access(&t, feet), (true, true));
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

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn a_low_loft_cancels_the_road_bounty_but_keeps_the_original_load_across_restart() -> Result<()> {
    use common::orun::crew::LoadAxis;
    let (mut f, mut wire, mut t) = harvest(1)?;
    let crew = [f.resident, f.guest];
    prices::permit(&mut f)?;
    prices::stock(&mut t, inspect(385, false));
    // Saw the other log for the loft before sealing the outbound payment.
    saw_for_loft(&mut t, crew)?;
    let before = lots(&mut f)?;
    let (stopped, gap) = open(&mut f, &mut t, true, Outcome::Excavated)?;
    let feet = stopped.feet.unwrap();
    let out = (feet - stopped.farm).with_z(0);
    let up = Vec3::unit_z();
    let low = feet + up * 2;
    assert_eq!(stopped.axis, LoadAxis::along(stopped.farm, feet));
    // The other resident fills the hole. In the same interval a post
    // closes the straight approach and a floor covers the only turn.
    mend(&mut t, gap.pos, false);
    cover_turn(&mut t, feet, out);
    advance(&mut t, crew, 1)?;
    let held = animal(&mut t).unwrap();
    assert_eq!(held, Run {
        trail: Trail::Turn(low),
        ..stopped
    });
    assert_eq!(held.mark(), low);
    record_loft(&t, Some(held))?;
    assert_eq!(quote(&mut t, true, inspect(385, false)).logs, 1);
    assert_eq!(quote(&mut t, false, inspect(385, true)).logs, 0);
    t.stop();

    let mut t = open_workshop(&mut f, &mut wire)?;
    assert_eq!(animal(&mut t), Some(held));
    t.stand(true, loft_view(feet, out));
    t.stand(false, feet - out * 3);
    advance(&mut t, crew, 2)?;
    assert_eq!(animal(&mut t), Some(held));
    t.submit(true, work(low, Tile::Cut), Outcome::Reclaimed);
    travel(&f, &mut t, |r| r.is_some_and(|r| r.leg == Leg::Boards))?;
    let back = animal(&mut t).unwrap();
    assert_eq!((back.order, back.carrier), (held.order, held.carrier));
    assert_eq!(back.axis, LoadAxis::along(back.pickup, back.feet.unwrap()));
    travel(&f, &mut t, |r| r.is_none())?;
    assert_eq!(quote(&mut t, true, inspect(386, false)).boards, 2);
    assert_eq!(
        quote(&mut t, true, inspect(384, false)).logs,
        i64::from(held.price.logs())
    );
    assert_eq!(quote(&mut t, true, inspect(385, false)).logs, 1);
    assert!(
        f.db.query("SELECT FROM orun_spring_repair WHERE campaign=$1", &[&f
            .profile
            .campaign])?
            .is_empty()
    );
    assert_eq!(
        lots(&mut f)?.iter().map(|r| &r.0).collect::<Vec<_>>(),
        before.iter().map(|r| &r.0).collect::<Vec<_>>()
    );
    t.stop();
    Ok(())
}
