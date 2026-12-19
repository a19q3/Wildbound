//! The same measured batch backs the stopped-wheel and finished-wheel offers.
use super::*;
use common::orun::crew::caravan::Price;
use common_net::msg::orun::{
    mill::{Demand, Market, Need},
    pump::FarmNotice,
};

pub(super) fn report(t: &mut Trial, expected: Option<FarmNotice>) {
    let saw = t.room.0.as_ref().unwrap().pump.river_saw.unwrap();
    assert_eq!(saw.notice, expected);
    for peer in [&mut t.a, &mut t.b] {
        while peer.pump.and_then(|p| p.river_saw) != Some(saw) {
            peer.next();
        }
    }
}

fn market(t: &mut Trial) -> Market {
    let farm = quote(t, true, inspect(386, false)).reach.unwrap().market;
    for y in [384, 385] {
        assert_eq!(
            quote(t, false, inspect(y, false)).reach.unwrap().market,
            farm
        );
    }
    farm
}

pub(super) fn restore(f: &Home, t: &mut Trial) -> Result<Request> {
    t.stand(false, district::water::native(orun::SITES[3].1));
    t.submit(
        false,
        Intent::SetSluice { diverted: false },
        Outcome::Closed,
    );
    advance(t, [f.resident, f.guest], 60)?;
    let mid = inspect(385, false);
    let q = quote(t, true, mid);
    assert_eq!(q.rack, Rack::Ready);
    report(t, Some(FarmNotice::Collect));
    let collect = accept(mid, q, Collect);
    run(t, true, collect, Status::Delivered);
    assert!(run(t, true, collect, Status::Delivered).replay);
    Ok(collect)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn restored_flow_ships_the_public_wheel_pair_and_pays_for_its_next_cut() -> Result<()> {
    let (mut f, mut wire, mut t) = harvest(2)?;
    prices::permit(&mut f)?;
    let [top, mid, low] = [384, 385, 386].map(|n| inspect(n, false));
    report(
        &mut t,
        Some(FarmNotice::Purchase {
            price: Price::Two,
            missing: 0,
            mill_pair: None,
        }),
    );
    let pending = order(&mut t, false);
    let Charter(rush) = pending.action else {
        unreachable!()
    };
    assert_eq!(rush.price, Price::Two);
    let collect = restore(&f, &mut t)?;
    run(&mut t, false, pending, Status::Changed);
    let m = market(&mut t);
    let pair = m.mill_pair.unwrap();
    assert_eq!(
        (m.bid, m.farm_logs, m.shortfall()),
        (Some(Price::One), 2, 0)
    );
    assert_ne!(pair, rush.boards);
    advance(&mut t, [f.resident, f.guest], 1)?;
    report(
        &mut t,
        Some(FarmNotice::Purchase {
            price: Price::One,
            missing: 0,
            mill_pair: Some(pair),
        }),
    );
    let stale = order(&mut t, false);
    // Add an ordinary pair to the same public bin. It must remain there.
    prices::stock(&mut t, mid);
    commission::saw(&mut f, &mut t, true, mid)?;
    run(&mut t, false, stale, Status::Changed);
    let mut other = order(&mut t, false);
    let Charter(ref mut offer) = other.action else {
        unreachable!()
    };
    assert_eq!((offer.boards, offer.demand), (pair, rush.demand));
    assert_ne!(offer.source, rush.source);
    offer.boards = rush.boards;
    run(&mut t, false, other, Status::Changed);
    let before = lots(&mut f)?;
    let accepted = order(&mut t, true);
    let late = order(&mut t, false);
    run(&mut t, true, accepted, Status::Chartered);
    run(&mut t, false, late, Status::Changed);
    assert_eq!(quote(&mut t, true, top).boards, 2);
    assert_eq!(quote(&mut t, false, mid).boards, 2);
    assert_eq!(quote(&mut t, true, low).logs, 1);
    travel(&f, &mut t, |r| r.is_some_and(|r| r.feet.is_some()))?;
    let loaded = animal(&mut t).unwrap();
    assert!(loaded.from_wheel);
    report(&mut t, None);
    assert_eq!(
        (loaded.pickup, loaded.boards, loaded.price),
        (mid.pos, pair, Price::One)
    );
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    assert_eq!(
        quote(&mut t, true, low).reach.unwrap().caravan,
        Some(loaded)
    );
    assert!(run(&mut t, true, accepted, Status::Chartered).replay);
    travel(&f, &mut t, |r| r.is_some_and(|r| r.leg == Leg::Boards))?;
    let back = animal(&mut t).unwrap();
    assert_eq!((back.boards, back.carrier), (pair, loaded.carrier));
    assert_eq!(quote(&mut t, false, mid).logs, 1);
    assert_eq!(quote(&mut t, false, top).logs, 0);
    assert_eq!(market(&mut t).last, None);
    travel(&f, &mut t, |r| r.is_none())?;
    let after = lots(&mut f)?;
    assert_eq!(before.len(), after.len());
    assert_eq!(before.iter().zip(&after).filter(|(a, b)| a != b).count(), 2);
    assert!(after.contains(&(pair.to_string(), 3, true, false)));
    let m = market(&mut t);
    assert_eq!(
        (m.farm_pairs, m.farm_logs, m.last),
        (1, 1, Some(Price::One))
    );
    let use_pair = accept(low, quote(&mut t, false, low), Contribute);
    run(&mut t, false, use_pair, Status::Contributed);
    assert!(run(&mut t, true, collect, Status::Delivered).replay);
    let m = market(&mut t);
    assert!(m.recent_use && m.bid.is_none() && m.mill_pair.is_none());
    // Payment is the next input. The farm now needs the premium and a reserve.
    let start = accept(mid, quote(&mut t, false, mid), RiverCut);
    run(&mut t, false, start, Status::Flowing);
    advance(&mut t, [f.resident, f.guest], 60)?;
    let collect = accept(mid, quote(&mut t, false, mid), Collect);
    run(&mut t, false, collect, Status::Delivered);
    let m = market(&mut t);
    assert_ne!(m.mill_pair.unwrap(), pair);
    assert_eq!((m.bid, m.shortfall()), (Some(Price::Two), 2));
    advance(&mut t, [f.resident, f.guest], 1)?;
    report(
        &mut t,
        Some(FarmNotice::Purchase {
            price: Price::Two,
            missing: 2,
            mill_pair: m.mill_pair,
        }),
    );
    prices::stock(&mut t, low);
    assert_eq!(market(&mut t).shortfall(), 1);
    assert!(quote(&mut t, true, low).reach.unwrap().offer.is_none());
    assert!(quote(&mut t, true, inspect(386, true)).commission.is_none());
    prices::stock(&mut t, low);
    let repeat = order(&mut t, false);
    let Charter(o) = repeat.action else {
        unreachable!()
    };
    assert_eq!(o.price, Price::Two);
    run(&mut t, false, repeat, Status::Chartered);
    assert_eq!(quote(&mut t, false, low).logs, 1);
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn recalled_wheel_load_returns_to_its_source_and_a_local_sale_closes_the_same_cut() -> Result<()> {
    let (mut f, _wire, mut t) = harvest(1)?;
    prices::permit(&mut f)?;
    let low = inspect(386, false);
    let private = inspect(386, true);
    prices::stock(&mut t, private);
    commission::saw(&mut f, &mut t, true, private)?;
    restore(&f, &mut t)?;
    let initial = lots(&mut f)?;
    let order_a = order(&mut t, false);
    run(&mut t, false, order_a, Status::Chartered);
    travel(&f, &mut t, |r| r.is_some_and(|r| r.feet.is_some()))?;
    let outbound = animal(&mut t).unwrap();
    let cancel = accept(low, quote(&mut t, false, low), TurnBack(outbound.order));
    run(&mut t, false, cancel, Status::Returning);
    travel(&f, &mut t, |r| r.is_none())?;
    assert_eq!(lots(&mut f)?, initial);
    let retry = order(&mut t, false);
    let Charter(offer) = retry.action else {
        unreachable!()
    };
    assert_eq!(offer.boards, outbound.boards);
    let q = quote(&mut t, true, private);
    let payment = q.commission.unwrap();
    assert_eq!(payment.need, Need::RiverBoards {
        demand: offer.demand,
        price: Price::One
    });
    let local = accept(private, q, Fulfil(payment));
    send(&mut t, true, local);
    let result = read(&mut t, true, local).result;
    assert!(
        matches!(result, Status::Supplied(r) if r.logs() == 1),
        "{result:?}"
    );
    run(&mut t, false, retry, Status::Changed);
    let use_pair = accept(low, quote(&mut t, true, low), Contribute);
    run(&mut t, true, use_pair, Status::Contributed);
    assert!(market(&mut t).bid.is_none());
    assert_eq!(quote(&mut t, true, inspect(385, false)).boards, 2);
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn buying_upstream_then_restarting_the_wheel_never_sells_the_same_cut_twice() -> Result<()> {
    let (mut f, _wire, mut t) = harvest(3)?;
    prices::permit(&mut f)?;
    let mid = inspect(385, false);
    let low = inspect(386, false);
    let rush = order(&mut t, true);
    run(&mut t, true, rush, Status::Chartered);
    travel(&f, &mut t, |r| r.is_none())?;
    let paid = accept(low, quote(&mut t, false, low), Contribute);
    run(&mut t, false, paid, Status::Contributed);
    for _ in 0..3 {
        prices::stock(&mut t, low);
    }
    restore(&f, &mut t)?;
    advance(&mut t, [f.resident, f.guest], 1)?;
    report(&mut t, None);
    let public = market(&mut t);
    assert_eq!(
        (public.farm_logs, public.farm_pairs, public.last),
        (3, 0, Some(Price::Two))
    );
    assert!(public.recent_use && public.bid.is_none() && public.mill_pair.is_none());
    assert!(quote(&mut t, true, low).reach.unwrap().offer.is_none());
    assert_eq!(quote(&mut t, false, mid).boards, 2);
    // A private river batch on the same wheel belongs to its keeper.
    let private = inspect(385, true);
    f.db.execute(
        "INSERT INTO orun_mill_bin(campaign,town,keeper,allowance)
         VALUES ($1,2,$2::text::uuid,1)",
        &[&f.profile.campaign, &f.resident.to_string()],
    )?;
    prices::stock(&mut t, private);
    let start = accept(private, quote(&mut t, true, private), RiverCut);
    run(&mut t, true, start, Status::Flowing);
    advance(&mut t, [f.resident, f.guest], 60)?;
    report(&mut t, None);
    let take = accept(private, quote(&mut t, true, private), Collect);
    run(&mut t, true, take, Status::Delivered);
    assert_eq!(quote(&mut t, true, private).boards, 2);
    assert_eq!(market(&mut t), public);
    let n = f.db.query_one(
        "SELECT count(*) FROM orun_spring_batch b JOIN orun_spring_sale s
         ON s.campaign=b.campaign AND s.demand=b.cut WHERE b.campaign=$1 AND b.boards<>s.boards",
        &[&f.profile.campaign],
    )?;
    assert_eq!(n.get::<_, i64>(0), 1);
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn a_partly_driven_cut_finishes_by_hand_and_trades_as_the_original_batch() -> Result<()> {
    let (mut f, mut wire, mut t) = harvest_after(0, 3)?;
    let crew = [f.resident, f.guest];
    let mid = inspect(385, false);
    let low = inspect(386, false);
    let rush = order(&mut t, true);
    let Charter(offer) = rush.action else {
        unreachable!()
    };
    let mut frames = Vec::new();
    let gallery = std::env::var_os("ORUN_MILL_DIR");
    let mut record = |t: &Trial| {
        if gallery.is_some() {
            let edits = t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>();
            frames.push((t.snapshot(), edits, t.room.0.as_ref().unwrap().pump));
        }
    };
    record(&t);
    let paused = quote(&mut t, true, mid);
    let hand = paused.hand_cut().unwrap();
    assert_eq!(Demand::Cut(hand.cut), offer.demand);
    assert_eq!(hand.left, 9);
    let wrong = inspect(385, true);
    let other = quote(&mut t, false, wrong);
    assert_eq!(other.rack, Rack::Reserved);
    run(
        &mut t,
        false,
        accept(wrong, other, FinishByHand(hand)),
        Status::Changed,
    );
    let mut stale = hand;
    stale.left = 1;
    run(
        &mut t,
        true,
        accept(mid, paused, FinishByHand(stale)),
        Status::Changed,
    );
    let manual = accept(mid, paused, FinishByHand(hand));
    let bought = run(&mut t, true, manual, Status::Uncoupled).quote.unwrap();
    assert!(matches!(bought.rack, Rack::Finishing(1..=22500)));
    assert_eq!(bought.logs, paused.logs);
    assert!(bought.hand_cut().is_none());
    assert!(!bought.reach.unwrap().bounty);
    run(
        &mut t,
        false,
        accept(mid, paused, FinishByHand(hand)),
        Status::Changed,
    );
    run(&mut t, true, rush, Status::Changed);
    advance(&mut t, crew, 1)?;
    report(&mut t, Some(FarmNotice::HandSaw));
    record(&t);
    let saw = t.room.0.as_ref().unwrap().pump.river_saw.unwrap();
    assert!(saw.hand.is_some() && saw.end.is_none());
    assert!(market(&mut t).bid.is_none());
    let unchanged = super::super::relief::clock(&mut f.db, &f.profile.campaign)?;
    assert_eq!(unchanged.units, 45000);
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    assert!(run(&mut t, true, manual, Status::Uncoupled).replay);
    t.load(orun::gallery::key());
    t.load(district::water::native(orun::BOARD).xy().wpos_to_cpos());
    t.stand(false, district::water::native(orun::SITES[3].1));
    t.submit(
        false,
        Intent::SetSluice { diverted: false },
        Outcome::Closed,
    );
    advance(&mut t, crew, 60)?;
    let pulse = t.room.0.as_ref().unwrap().pump;
    assert!(pulse.joint.wash().through > 0);
    assert_eq!(pulse.river_saw.unwrap().speed(pulse.joint), 0);
    assert_eq!(
        super::super::relief::clock(&mut f.db, &f.profile.campaign)?,
        unchanged
    );
    assert!(matches!(quote(&mut t, true, mid).rack, Rack::Finishing(_)));
    super::super::relief::elapsed(&mut f, 31000)?;
    advance(&mut t, crew, 1)?;
    report(&mut t, Some(FarmNotice::Collect));
    record(&t);
    if let Some(dir) = gallery {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(std::path::Path::new(&dir).join("river.ron"), ron::to_string(&frames)?)?;
    }
    let take = accept(mid, quote(&mut t, true, mid), Collect);
    run(&mut t, true, take, Status::Delivered);
    assert!(run(&mut t, true, take, Status::Delivered).replay);
    let bid = order(&mut t, true);
    let Charter(local) = bid.action else {
        unreachable!()
    };
    assert_eq!(local.demand, offer.demand);
    assert_eq!(local.price, Price::One);
    run(&mut t, true, bid, Status::Chartered);
    travel(&f, &mut t, |r| r.is_none())?;
    let delivered = quote(&mut t, true, low);
    assert_eq!((delivered.logs, delivered.boards), (1, 2));
    let paid = quote(&mut t, false, mid);
    assert_eq!((paid.logs, paid.boards), (1, 0));
    let bill = f.db.query_one(
        "SELECT COUNT(*) FROM orun_spring_sale s JOIN orun_mill_lot b
         ON b.campaign=s.campaign AND b.lot=s.boards JOIN orun_mill_receipt r
         ON r.campaign=b.campaign AND r.lot=b.cut_from AND r.operation=s.demand
         WHERE s.campaign=$1 AND r.log_delta=-1 AND s.demand=$2::text::uuid",
        &[&f.profile.campaign, &hand.cut.to_string()],
    )?;
    assert_eq!(bill.get::<_, i64>(0), 1);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn a_hand_finish_honours_a_caravan_already_on_the_road() -> Result<()> {
    let (mut f, _wire, mut t) = harvest(1)?;
    prices::permit(&mut f)?;
    let mid = inspect(385, false);
    let farm = inspect(386, false);
    let rush = order(&mut t, true);
    let Charter(offer) = rush.action else {
        unreachable!()
    };
    run(&mut t, true, rush, Status::Chartered);
    let q = quote(&mut t, false, mid);
    let hand = q.hand_cut().unwrap();
    assert_eq!(Demand::Cut(hand.cut), offer.demand);
    run(
        &mut t,
        false,
        accept(mid, q, FinishByHand(hand)),
        Status::Uncoupled,
    );
    super::super::relief::elapsed(&mut f, 31_000)?;
    let collect = accept(mid, quote(&mut t, true, mid), Collect);
    run(&mut t, true, collect, Status::Delivered);
    let reach = quote(&mut t, true, farm).reach.unwrap();
    assert!(reach.caravan.is_some() && reach.offer.is_none());
    travel(&f, &mut t, |r| r.is_none())?;
    assert_eq!(quote(&mut t, true, farm).boards, 2);
    let use_pair = accept(farm, quote(&mut t, false, farm), Contribute);
    run(&mut t, false, use_pair, Status::Contributed);
    prices::stock(&mut t, farm);
    prices::stock(&mut t, farm);
    assert_eq!(quote(&mut t, false, mid).boards, 2);
    let after = market(&mut t);
    assert_eq!(after.last, Some(offer.price));
    assert!(after.mill_pair.is_none() && after.bid.is_none());
    assert_eq!(
        f.db.query_one(
            "SELECT count(*) FROM orun_spring_sale WHERE campaign=$1 AND demand=$2::text::uuid AND \
             boards=$3::text::uuid",
            &[
                &f.profile.campaign,
                &offer.demand.receipt().to_string(),
                &offer.boards.to_string()
            ],
        )?
        .get::<_, i64>(0),
        1
    );
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn returning_water_cancels_a_preview_and_private_hand_work_never_supplies_the_farm() -> Result<()> {
    let (mut f, _wire, mut t) = harvest(1)?;
    let crew = [f.resident, f.guest];
    let mid = inspect(385, false);
    let old = quote(&mut t, true, mid);
    let manual = accept(mid, old, FinishByHand(old.hand_cut().unwrap()));
    t.stand(false, district::water::native(orun::SITES[3].1));
    t.submit(
        false,
        Intent::SetSluice { diverted: false },
        Outcome::Closed,
    );
    advance(&mut t, crew, 3)?;
    let resumed = quote(&mut t, false, mid);
    assert!(matches!(resumed.rack, Rack::River { .. }) && resumed.hand_cut().is_none());
    run(&mut t, true, manual, Status::Changed);
    advance(&mut t, crew, 60)?;
    let collect = accept(mid, quote(&mut t, true, mid), Collect);
    run(&mut t, true, collect, Status::Delivered);
    let private = inspect(385, true);
    f.db.execute(
        "INSERT INTO orun_mill_bin(campaign,town,keeper,allowance) VALUES ($1,2,$2::text::uuid,1)",
        &[&f.profile.campaign, &f.resident.to_string()],
    )?;
    prices::stock(&mut t, private);
    let start = accept(private, quote(&mut t, true, private), RiverCut);
    run(&mut t, true, start, Status::Flowing);
    // The gallery is already open from the first stoppage.
    t.stand(false, district::water::native(orun::SITES[3].1));
    t.submit(false, Intent::SetSluice { diverted: true }, Outcome::Opened);
    advance(&mut t, crew, 3)?;
    let prior = market(&mut t);
    let q = quote(&mut t, true, private);
    let hand = q.hand_cut().unwrap();
    let other = quote(&mut t, false, private);
    assert!(other.hand_cut().is_none() && other.rack == Rack::Reserved);
    run(
        &mut t,
        true,
        accept(private, q, FinishByHand(hand)),
        Status::Uncoupled,
    );
    advance(&mut t, crew, 1)?;
    let saw = t.room.0.as_ref().unwrap().pump.river_saw.unwrap();
    assert!(saw.hand.is_some() && !matches!(saw.notice, Some(FarmNotice::HandSaw)));
    super::super::relief::elapsed(&mut f, 31_000)?;
    let take = accept(private, quote(&mut t, true, private), Collect);
    run(&mut t, true, take, Status::Delivered);
    assert_eq!(quote(&mut t, true, private).boards, 2);
    assert_eq!(quote(&mut t, false, private).boards, 0);
    assert_eq!(market(&mut t), prior);
    assert_eq!(
        f.db.query_one(
            "SELECT count(*) FROM orun_spring_batch WHERE campaign=$1 AND cut=$2::text::uuid",
            &[&f.profile.campaign, &hand.cut.to_string()]
        )?
        .get::<_, i64>(0),
        0
    );
    t.stop();
    Ok(())
}
