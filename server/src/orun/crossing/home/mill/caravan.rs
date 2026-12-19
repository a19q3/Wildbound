//! Two admitted residents, three registered stations. Only normal coppice
//! harvests and a paid cut supply these depots.
use super::*;
use crate::orun::crossing::joinery::advance;
use common::orun::{
    crew::caravan::{Leg, Run, Trail},
    work::Tile,
};

mod prices;
mod restock;
mod pact;
mod wheel;
mod road;

fn stalled() -> Result<(Home, Wire, Trial)> { harvest(0) }

fn harvest(extra: u8) -> Result<(Home, Wire, Trial)> { harvest_after(extra, 0) }

fn harvest_after(extra: u8, flowing: u64) -> Result<(Home, Wire, Trial)> {
    let (mut f, wire, mut t) = setup_towns(3)?;
    let crew = [f.resident, f.guest];
    let p = point(387);
    t.stand(true, p - Vec3::unit_x() * 2);
    t.submit(true, work(p, Tile::Coppice), Outcome::Built);
    for _ in 0..=extra {
        advance(&mut t, crew, 46)?;
        t.submit(true, work(p, Tile::Coppice), Outcome::HarvestLogs);
    }
    t.submit(true, work(p, Tile::Cut), Outcome::Reclaimed);
    assert_eq!(t.snapshot().logs, 4 + 2 * i64::from(extra));
    let id = &f.profile.campaign;
    f.db.execute(
        "INSERT INTO orun_mill_bin(campaign,town,allowance) VALUES($1,3,2)",
        &[id],
    )?;
    f.db.execute(
        "INSERT INTO orun_spring_route(campaign,intake,mill,farms,wheel,outfall)
        SELECT m.campaign,1,m.town,b.town,m.site,b.site FROM orun_mill_site m
        JOIN orun_mill_site b USING(campaign) WHERE m.campaign=$1 AND m.town=2 AND b.town=3",
        &[id],
    )?;
    let [top, mid, low] = [384, 385, 386].map(|n| inspect(n, false));
    for bench in [top, mid, low, low] {
        let stock = accept(bench, quote(&mut t, true, bench), Stock);
        run(&mut t, true, stock, Status::Stocked);
    }
    commission::saw(&mut f, &mut t, true, top)?;
    let start = accept(mid, quote(&mut t, true, mid), RiverCut);
    run(&mut t, true, start, Status::Flowing);
    assert!(quote(&mut t, true, low).reach.unwrap().offer.is_none());
    if flowing > 0 { advance(&mut t, crew, flowing)?; }
    river::divert(&mut t);
    advance(&mut t, crew, 3)?;
    assert!(
        quote(&mut t, true, inspect(386, true))
            .reach
            .unwrap()
            .offer
            .is_none()
    );
    assert!(quote(&mut t, true, low).reach.unwrap().offer.is_some());
    Ok((f, wire, t))
}

fn order(t: &mut Trial, a: bool) -> Request {
    let bin = inspect(386, false);
    let q = quote(t, a, bin);
    accept(bin, q, Charter(q.reach.unwrap().offer.unwrap()))
}

fn animal(t: &mut Trial) -> Option<Run> {
    let cart = t.room.0.as_ref().unwrap().pump.river_saw?.caravan;
    // Travel advances the pulse without changing the construction snapshot.
    for peer in [&mut t.a, &mut t.b] {
        while peer.pump.and_then(|p| p.river_saw?.caravan) != cart {
            peer.next();
        }
    }
    cart
}

fn travel(f: &Home, t: &mut Trial, until: impl Fn(Option<Run>) -> bool) -> Result<()> {
    t.stand(true, point(385) - Vec3::unit_x() * 3);
    t.stand(false, point(386) - Vec3::unit_x() * 3);
    for _ in 0..32 {
        advance(t, [f.resident, f.guest], 1)?;
        if until(animal(t)) {
            return Ok(());
        }
    }
    panic!("cart stopped at {:?}", animal(t));
}

fn lots(f: &mut Home) -> Result<Vec<(String, i32, bool, bool)>> {
    Ok(f.db
        .query(
            "SELECT lot::text,town,boards,spent_by IS NOT NULL
        FROM orun_mill_lot WHERE campaign=$1 ORDER BY lot",
            &[&f.profile.campaign],
        )?
        .into_iter()
        .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3)))
        .collect())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn two_bidders_only_one_animal_and_the_same_goods_on_both_banks() -> Result<()> {
    let (mut f, mut wire, mut t) = stalled()?;
    let [top, _, low] = [384, 385, 386].map(|n| inspect(n, false));
    let initial = lots(&mut f)?;
    let mut expected = initial.clone();
    assert_eq!(initial.iter().filter(|r| !r.3).count(), 3);
    let charter = order(&mut t, true);
    let other = order(&mut t, false);
    send(&mut t, true, charter);
    send(&mut t, false, other);
    let a = read(&mut t, true, charter);
    let b = read(&mut t, false, other);
    let (owner, won) = match (a.result, b.result) {
        (Status::Chartered, Status::Changed) => (true, charter),
        (Status::Changed, Status::Chartered) => (false, other),
        pair => panic!("{pair:?}"),
    };
    assert!(run(&mut t, owner, won, Status::Chartered).replay);
    assert!(lots(&mut f)?.iter().all(|r| r.3));
    assert_eq!(quote(&mut t, false, top).boards, 0);
    let q = quote(&mut t, true, low);
    assert!(q.commission.is_none() && q.logs == 0 && q.reach.unwrap().offer.is_none());
    let id = q.reach.unwrap().caravan.unwrap().order;
    let denied = accept(low, q, TurnBack(id));
    run(&mut t, !owner, denied, Status::Changed);
    travel(&f, &mut t, |run| run.is_some_and(|r| r.feet.is_some()))?;
    let outbound = animal(&mut t).unwrap();
    t.stand(false, outbound.feet.unwrap());
    advance(&mut t, [f.resident, f.guest], 1)?;
    let paused = animal(&mut t).unwrap();
    assert!(paused.trail == Trail::Occupied && paused.feet == outbound.feet && paused.cursor == outbound.cursor);
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    let restored = quote(&mut t, true, low).reach.unwrap().caravan.unwrap();
    assert_eq!(restored, paused);
    assert!(run(&mut t, owner, won, Status::Chartered).replay);
    // Reopening the sluice cannot revoke a committed purchase.
    t.load(orun::gallery::key());
    t.load(district::water::native(orun::BOARD).xy().wpos_to_cpos());
    t.stand(true, district::water::native(orun::SITES[3].1));
    t.submit(true, Intent::SetSluice { diverted: false }, Outcome::Closed);
    travel(&f, &mut t, |run| run.is_some_and(|r| r.leg == Leg::Boards))?;
    let back = animal(&mut t).unwrap();
    assert_eq!((back.order, back.carrier), (id, paused.carrier));
    assert!(back.cursor > paused.cursor);
    assert_eq!(quote(&mut t, true, top).logs, 2);
    assert_eq!(quote(&mut t, false, low).boards, 0);
    let late = accept(low, quote(&mut t, owner, low), TurnBack(id));
    run(&mut t, owner, late, Status::Changed);
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    assert_eq!(
        quote(&mut t, true, top).reach.unwrap().caravan.unwrap(),
        back
    );
    travel(&f, &mut t, |r| r.is_none())?;
    for (_, town, boards, sealed) in &mut expected {
        if !*sealed {
            *town = if *boards { 3 } else { 1 };
        }
    }
    assert_eq!(lots(&mut f)?, expected);
    let arrived = quote(&mut t, false, low);
    assert_eq!((arrived.logs, arrived.boards), (0, 2));
    let before = t.snapshot().joinery.boards.unwrap_or(0);
    let use_pair = accept(low, arrived, Contribute);
    run(&mut t, false, use_pair, Status::Contributed);
    assert!(run(&mut t, false, use_pair, Status::Contributed).replay);
    assert_eq!(t.snapshot().joinery.boards, Some(before + 2));
    assert!(run(&mut t, owner, won, Status::Chartered).replay);
    assert_eq!(quote(&mut t, true, low).boards, 0);
    assert_eq!(
        f.db.query_one(
            "SELECT count(*) FROM orun_spring_freight
        WHERE campaign=$1 AND booked_ms<=loaded_ms AND loaded_ms<traded_ms AND traded_ms<closed_ms",
            &[&f.profile.campaign]
        )?
        .get::<_, i64>(0),
        1
    );
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn a_recall_walks_home_before_relisting_and_an_unclaimed_order_expires() -> Result<()> {
    let (mut f, _wire, mut t) = stalled()?;
    let initial = lots(&mut f)?;
    let low = inspect(386, false);
    let res = order(&mut t, true);
    run(&mut t, true, res, Status::Chartered);
    travel(&f, &mut t, |r| r.is_some_and(|r| r.cursor >= 2))?;
    let q = quote(&mut t, true, low);
    let id = q.reach.unwrap().caravan.unwrap().order;
    let cancel = accept(low, q, TurnBack(id));
    run(&mut t, true, cancel, Status::Returning);
    assert!(run(&mut t, true, cancel, Status::Returning).replay);
    assert!(lots(&mut f)?.iter().all(|r| r.3));
    travel(&f, &mut t, |r| r.is_none())?;
    assert_eq!(lots(&mut f)?, initial);
    let new = order(&mut t, true);
    run(&mut t, true, new, Status::Chartered);
    let people = [f.resident, f.guest];
    // Publish the new order, then miss the loading window before pickup.
    advance(&mut t, people, 1)?;
    advance(&mut t, people, 61)?;
    assert!(animal(&mut t).is_none());
    assert_eq!(lots(&mut f)?, initial);
    assert!(run(&mut t, true, cancel, Status::Returning).replay);
    assert_eq!(quote(&mut t, true, low).logs, 2);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn a_changed_grant_invalidates_the_offer_and_recalls_only_unsold_goods() -> Result<()> {
    use rtsim::rule::orun::caravan::Step;
    let (mut f, _wire, mut t) = stalled()?;
    let original = lots(&mut f)?;
    let grant = |f: &mut Home, enabled: bool| -> Result<()> {
        assert_eq!(
            f.db.execute(
                "UPDATE orun_mill_site SET collection=$2 WHERE campaign=$1 AND town=1",
                &[&f.profile.campaign, &enabled],
            )?,
            1
        );
        Ok(())
    };
    let stale = order(&mut t, true);
    grant(&mut f, false)?;
    grant(&mut f, true)?;
    run(&mut t, true, stale, Status::Changed);
    assert_eq!(lots(&mut f)?, original);
    let charter = order(&mut t, false);
    run(&mut t, false, charter, Status::Chartered);
    travel(&f, &mut t, |r| r.is_some_and(|r| r.cursor == 1))?;
    let first = animal(&mut t).unwrap();
    let Step::Walk(blocked) = t
        .room
        .0
        .as_mut()
        .unwrap()
        .caravan_step(&t.state)
        .unwrap()
        .step
    else {
        panic!("expected a route from the farm");
    };
    let before = t.a.pump.unwrap().river_saw.unwrap().road.unwrap();
    assert_eq!(before.cells(first.feet.unwrap()).nth(1), Some(blocked));
    // A resident stands on the intended next cell. Walk around them.
    t.stand(true, blocked);
    let crew = [f.resident, f.guest];
    advance(&mut t, crew, 1)?;
    let detour = animal(&mut t).unwrap();
    assert_ne!(detour.feet, Some(blocked));
    assert_eq!(detour.cursor, first.cursor + 1, "{detour:?}");
    assert_eq!(detour.carrier, first.carrier);
    let after = t.a.pump.unwrap().river_saw.unwrap().road.unwrap();
    assert!(!after.cells(detour.feet.unwrap()).any(|p| p == blocked));
    grant(&mut f, false)?;
    advance(&mut t, crew, 1)?;
    let returning = animal(&mut t).unwrap();
    assert_eq!((returning.leg, returning.feet), (Leg::Recall, detour.feet));
    assert!(t.a.pump.unwrap().river_saw.unwrap().road.is_none());
    assert!(lots(&mut f)?.iter().all(|r| r.3));
    travel(&f, &mut t, |r| r.is_none())?;
    assert_eq!(lots(&mut f)?, original);
    assert!(
        quote(&mut t, false, inspect(386, false))
            .reach
            .unwrap()
            .offer
            .is_none()
    );
    grant(&mut f, true)?;
    let replacement = order(&mut t, true);
    run(&mut t, true, replacement, Status::Chartered);
    travel(&f, &mut t, |r| r.is_some_and(|r| r.leg == Leg::Boards))?;
    grant(&mut f, false)?;
    travel(&f, &mut t, |r| r.is_none())?;
    assert_eq!(quote(&mut t, true, inspect(386, false)).boards, 2);
    assert_eq!(quote(&mut t, true, inspect(384, false)).logs, 2);
    t.stop();
    Ok(())
}
