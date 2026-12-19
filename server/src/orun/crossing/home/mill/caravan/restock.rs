//! Harvest, saw, buy at the wheel and fit that exact shipment at Broken Arch.
//! Every later offer is driven by the stock and the work done at the sockets.
use super::*;
use common::orun::crew::{ArchLeg, Order, caravan::Price};
use common_net::msg::orun::{
    mill::{ArchStock, Demand, Need, Reward},
    pump::FarmNotice,
};

fn loaded() -> Result<(Home, Wire, Trial, Uuid, Uuid)> {
    let (mut f, wire, mut t) = harvest(4)?;
    prices::permit(&mut f)?;
    wheel::restore(&f, &mut t)?;
    let buy = order(&mut t, false);
    run(&mut t, false, buy, Status::Chartered);
    travel(&f, &mut t, |r| r.is_some_and(|r| r.feet.is_some()))?;
    let first = animal(&mut t).unwrap();
    assert!(first.from_wheel);
    travel(&f, &mut t, |r| r.is_none())?;
    let low = inspect(386, false);
    assert_eq!(quote(&mut t, true, low).boards, 2);
    t.stand(true, low.pos + Vec3::unit_x());
    t.order(true, Order::Pitch(point(385) + Vec3::unit_x() * 2));
    t.load(district::arch::key());
    dispatch(&mut t);
    Ok((f, wire, t, first.order, first.boards))
}

fn dispatch(t: &mut Trial) {
    let low = inspect(386, false);
    let q = quote(t, false, low);
    let req = accept(low, q, Repair(q.arch.unwrap()));
    run(t, false, req, Status::Dispatched);
    t.sync();
    t.stand(true, low.pos - Vec3::unit_x() * 3);
    t.stand(false, point(385) - Vec3::unit_x() * 3);
    arch::walk(t, |s| s.arch_run.is_some_and(|r| r.leg == ArchLeg::Loaded));
}

fn finish(t: &mut Trial, pair: Uuid) -> i64 {
    t.stand(true, point(386) - Vec3::unit_x() * 3);
    t.stand(false, point(385) - Vec3::unit_x() * 3);
    arch::walk(t, |s| s.planked);
    let fitted = t.snapshot().arch.unwrap();
    assert_eq!(t.snapshot().arch_run.unwrap().leg, ArchLeg::Home);
    let m = quote(t, false, inspect(386, false)).reach.unwrap().market;
    assert_eq!(m.arch, Some(ArchStock::Refill(pair)));
    t.stand(false, point(385) - Vec3::unit_x() * 3);
    arch::walk(t, |s| s.arch_run.is_none());
    let bill = fitted.mill.unwrap();
    assert_eq!(bill.lot, pair);
    assert_eq!((bill.origin, bill.saw, bill.from, bill.deliveries), (2, Some(2), 3, 1));
    fitted.revision
}

fn salvage(t: &mut Trial) {
    let bank = orun::plank_cells()[1] + Vec3::unit_x() * 2;
    t.stand(true, bank);
    t.stand(false, bank + Vec3::unit_y());
    t.submit(false, Intent::SetPlank { fitted: false }, Outcome::ReturnedPair);
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn the_last_tap_posts_one_replacement_even_when_both_suppliers_accept() -> Result<()> {
    let (mut f, mut wire, mut t, purchase, pair) = loaded()?;
    let low = inspect(386, false);
    let private = inspect(386, true);
    let crew = [f.resident, f.guest];
    prices::stock(&mut t, private);
    commission::saw(&mut f, &mut t, true, private)?;
    for _ in 0..2 {
        prices::stock(&mut t, low);
    }
    // Three logs would normally open a generic commission for two boards.
    for bin in [low, private] {
        let q = quote(&mut t, true, bin);
        let m = q.reach.unwrap().market;
        assert_eq!((m.farm_logs, m.arch), (3, Some(ArchStock::Hauling)));
        assert!(q.commission.is_none() && !m.recent_use && m.bid.is_none());
    }
    let revision = finish(&mut t, pair);
    let q = quote(&mut t, true, low);
    let m = q.reach.unwrap().market;
    assert_eq!((m.bid, m.arch), (Some(Price::Three), Some(ArchStock::Refill(pair))));
    assert!(m.recent_use && q.commission.is_none() && q.reach.unwrap().offer.is_none());
    assert_eq!(m.shortfall(), 1);
    advance(&mut t, crew, 1)?;
    wheel::report(&mut t, Some(FarmNotice::Restock {
        fitted: pair, missing: 1, price: Price::Three,
    }));
    prices::stock(&mut t, low);
    let freight = order(&mut t, false);
    let Charter(offer) = freight.action else { unreachable!() };
    assert_eq!(offer.demand, Demand::Arch { purchase, revision });
    assert_ne!(pair, offer.boards);
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    t.load(district::arch::key());
    let q = quote(&mut t, true, private);
    let sale = q.commission.unwrap();
    assert_eq!(sale.need, Need::RiverBoards { demand: offer.demand, price: Price::Three });
    let sell = accept(private, q, Fulfil(sale));
    send(&mut t, true, sell);
    let outcome = read(&mut t, true, sell).result;
    assert!(matches!(outcome, Status::Supplied(Reward::Logs { third: Some(_), .. })), "{outcome:?}");
    assert!(run(&mut t, true, sell, outcome).replay);
    run(&mut t, false, freight, Status::Changed);
    let delivered = quote(&mut t, true, low);
    assert_eq!((delivered.logs, delivered.boards), (1, 2));
    assert_eq!(quote(&mut t, true, private).logs, 3);
    assert_eq!(quote(&mut t, false, inspect(384, false)).boards, 2);
    let donate = accept(low, delivered, Contribute);
    run(&mut t, true, donate, Status::Contributed);
    assert!(quote(&mut t, false, low).reach.unwrap().market.bid.is_none());
    let paid = f.db.query_one(
        "SELECT count(*) FROM orun_spring_sale WHERE campaign=$1 AND demand=$2::text::uuid",
        &[&f.profile.campaign, &purchase.to_string()],
    )?;
    assert_eq!(paid.get::<_, i64>(0), 1);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn salvage_withdraws_the_bid_and_refitting_never_resets_the_price_clock() -> Result<()> {
    let (mut f, _wire, mut t, purchase, pair) = loaded()?;
    let low = inspect(386, false);
    let first = finish(&mut t, pair);
    for _ in 0..3 {
        prices::stock(&mut t, low);
    }
    let old = order(&mut t, false);
    salvage(&mut t);
    let returned = quote(&mut t, true, low);
    let m = returned.reach.unwrap().market;
    assert_eq!((returned.boards, m.arch, m.bid, m.recent_use), (2, None, None, false));
    run(&mut t, false, old, Status::Changed);
    dispatch(&mut t);
    let second = finish(&mut t, pair);
    assert_ne!(first, second);
    let fresh = order(&mut t, false);
    let Charter(offer) = fresh.action else { unreachable!() };
    assert_eq!(offer.demand, Demand::Arch { purchase, revision: second });
    assert_eq!(offer.price, Price::Three);
    // Advance the price window only. Keep the second installation recent.
    f.db.execute("UPDATE orun_spring_sale SET delivered_at=clock_timestamp()-interval '15 minutes'
                  WHERE campaign=$1", &[&f.profile.campaign])?;
    f.db.execute("UPDATE orun_arch_freight SET fitted_at=clock_timestamp()-interval '12 minutes'
                  WHERE campaign=$1 AND installed=$2", &[&f.profile.campaign, &first])?;
    run(&mut t, false, fresh, Status::Changed);
    let replacement = order(&mut t, false);
    let Charter(offer) = replacement.action else { unreachable!() };
    assert_eq!(offer.price, Price::Two);
    run(&mut t, false, replacement, Status::Chartered);
    travel(&f, &mut t, |r| r.is_some_and(|r| r.feet.is_some()))?;
    let sealed = animal(&mut t).unwrap();
    assert_eq!(sealed.leg, Leg::Payment);
    // This time salvage happens after acceptance. The original pair
    // comes back, but the farm still owes the sealed payment.
    salvage(&mut t);
    let pending = quote(&mut t, true, low);
    assert_eq!((pending.logs, pending.boards), (2, 2));
    assert!(pending.commission.is_none());
    assert_eq!(pending.reach.unwrap().caravan.unwrap().order, sealed.order);
    travel(&f, &mut t, |r| r.is_some_and(|r| r.leg == Leg::Boards))?;
    assert_eq!(animal(&mut t).unwrap().boards, offer.boards);
    travel(&f, &mut t, |r| r.is_none())?;
    let farm = quote(&mut t, false, low);
    assert_eq!((farm.logs, farm.boards), (2, 4));
    let stock = lots(&mut f)?;
    for lot in [pair, offer.boards] {
        assert!(stock.contains(&(lot.to_string(), 3, true, false)));
    }
    assert_eq!(quote(&mut t, true, inspect(384, false)).logs, 2);
    assert!(farm.reach.unwrap().market.bid.is_none());
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn a_recalled_repair_returns_the_pair_and_the_mill_can_build_with_its_payment() -> Result<()> {
    let (mut f, _wire, mut t, _, pair) = loaded()?;
    let low = inspect(386, false);
    let op = t.snapshot().arch_run.unwrap().order;
    let recall = accept(low, quote(&mut t, false, low), RecallArch(op));
    run(&mut t, false, recall, Status::Recalled);
    t.sync();
    // The keeper is standing at the loaded face. Step off it before
    // expecting the worker to walk home.
    arch::walk(&mut t, |s| {
        s.arch_run.is_some_and(|r| r.pause == Some(orun::crew::Pause::Occupied))
    });
    t.stand(false, point(385) - Vec3::unit_x() * 3);
    arch::walk(&mut t, |s| s.arch_run.is_none());
    let m = quote(&mut t, true, low).reach.unwrap().market;
    assert_eq!((m.farm_pairs, m.bid, m.arch, m.recent_use), (1, None, None, false));
    assert!(lots(&mut f)?.contains(&(pair.to_string(), 3, true, false)));

    // No donation. The wheel cuts the log that arrived as payment.
    let mid = inspect(385, false);
    assert_eq!(quote(&mut t, true, mid).logs, 1);
    commission::saw(&mut f, &mut t, true, mid)?;
    let q = quote(&mut t, true, mid);
    run(&mut t, true, accept(mid, q, Repair(q.arch.unwrap())), Status::Dispatched);
    t.sync();
    t.stand(true, point(385) - Vec3::unit_x() * 3);
    t.stand(false, point(386) - Vec3::unit_x() * 3);
    arch::walk(&mut t, |s| s.planked);
    let bill = t.snapshot().arch.unwrap().mill.unwrap();
    assert_ne!(bill.lot, pair);
    assert_eq!((bill.origin, bill.saw, bill.from, bill.deliveries), (3, Some(2), 2, 1));
    let m = quote(&mut t, true, low).reach.unwrap().market;
    assert_eq!((m.farm_pairs, m.bid, m.arch, m.recent_use), (1, None, None, false));
    t.stop();
    Ok(())
}
