//! Inspect the same shortage through all three saws and from a private
//! locker. All working stock is cut from the residents' harvests.
use super::*;
use common::orun::crew::caravan::Price;
use common_net::msg::orun::mill::{Market, Need, Reward};

fn market(t: &mut Trial) -> Market {
    let at = |t: &mut Trial, y| quote(t, true, inspect(y, false)).reach.unwrap().market;
    let m = at(t, 384);
    assert_eq!(at(t, 385), m);
    assert_eq!(at(t, 386), m);
    assert_eq!(quote(t, false, inspect(386, true)).reach.unwrap().market, m);
    m
}

pub(super) fn permit(f: &mut Home) -> Result<()> {
    f.db.execute("UPDATE orun_mill_bin SET allowance=6 WHERE campaign=$1", &[
        &f.profile.campaign,
    ])?;
    f.db.execute(
        "INSERT INTO orun_mill_bin(campaign,town,keeper,allowance)
        VALUES ($1,3,$2::text::uuid,1)",
        &[&f.profile.campaign, &f.resident.to_string()],
    )?;
    Ok(())
}

pub(super) fn stock(t: &mut Trial, bin: Request) {
    let move_log = accept(bin, quote(t, true, bin), Stock);
    run(t, true, move_log, Status::Stocked);
}

fn contribute(t: &mut Trial) -> Request {
    let low = inspect(386, false);
    let donate = accept(low, quote(t, true, low), Contribute);
    run(t, true, donate, Status::Contributed);
    donate
}

fn next_cut(f: &mut Home, t: &mut Trial) -> Result<()> {
    let mid = inspect(385, false);
    let crew = [f.resident, f.guest];
    let board = district::water::native(orun::SITES[3].1);
    t.stand(false, board);
    t.submit(
        false,
        Intent::SetSluice { diverted: false },
        Outcome::Closed,
    );
    advance(t, crew, 60)?;
    let done = accept(mid, quote(t, true, mid), Collect);
    run(t, true, done, Status::Delivered);
    stock(t, mid);
    let cut = accept(mid, quote(t, true, mid), RiverCut);
    run(t, true, cut, Status::Flowing);
    assert!(market(t).bid.is_none());
    t.stand(false, board);
    t.submit(false, Intent::SetSluice { diverted: true }, Outcome::Opened);
    advance(t, crew, 3)?;
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn confirmed_surplus_discounts_freight_and_public_use_funds_a_later_rush() -> Result<()> {
    let (mut f, mut wire, mut t) = harvest(3)?;
    permit(&mut f)?;
    let top = inspect(384, false);
    let low = inspect(386, false);
    assert_eq!(market(&mut t).bid, Some(Price::Two));
    let old = order(&mut t, false);
    stock(&mut t, top);
    commission::saw(&mut f, &mut t, true, top)?;
    let m = market(&mut t);
    assert_eq!(
        (m.intake_pairs, m.bid, m.last, m.recent_use),
        (2, Some(Price::One), None, false)
    );
    run(&mut t, false, old, Status::Changed);
    let mut tampered = order(&mut t, true);
    let Charter(ref mut offer) = tampered.action else {
        unreachable!()
    };
    offer.price = Price::Three;
    run(&mut t, true, tampered, Status::Changed);
    let initial = lots(&mut f)?;
    let cheap = order(&mut t, true);
    run(&mut t, true, cheap, Status::Chartered);
    let m = market(&mut t);
    assert_eq!(
        (m.intake_pairs, m.farm_logs, m.farm_pairs, m.bid),
        (1, 1, 0, None)
    );
    assert!(quote(&mut t, true, top).commission.is_none());
    travel(&f, &mut t, |r| r.is_some_and(|r| r.cursor > 0))?;
    assert_eq!(animal(&mut t).unwrap().price, Price::One);
    travel(&f, &mut t, |r| r.is_none())?;
    let m = market(&mut t);
    assert_eq!(
        (m.farm_logs, m.farm_pairs, m.last, m.recent_use),
        (1, 1, Some(Price::One), false)
    );
    assert_eq!(quote(&mut t, true, top).logs, 1);
    let after = lots(&mut f)?;
    assert_eq!(
        initial.iter().zip(&after).filter(|(a, b)| a != b).count(),
        2
    );
    let receipt = contribute(&mut t);
    let m = market(&mut t);
    assert!(m.recent_use && m.bid.is_none());
    assert!(run(&mut t, true, receipt, Status::Contributed).replay);
    next_cut(&mut f, &mut t)?;
    let m = market(&mut t);
    assert_eq!(m.bid, Some(Price::Three));
    let q = quote(&mut t, false, low);
    assert!(q.commission.is_none() && q.reach.unwrap().offer.is_none());
    stock(&mut t, low);
    assert!(quote(&mut t, false, low).reach.unwrap().offer.is_none());
    stock(&mut t, low);
    let premium = order(&mut t, false);
    let public = quote(&mut t, true, low);
    assert_eq!(public.commission.unwrap().need.price(), Price::Three);
    run(&mut t, false, premium, Status::Chartered);
    travel(&f, &mut t, |r| r.is_some_and(|r| r.cursor >= 2))?;
    let outbound = animal(&mut t).unwrap();
    assert_eq!(outbound.price, Price::Three);
    let cancel = accept(low, quote(&mut t, false, low), TurnBack(outbound.order));
    run(&mut t, false, cancel, Status::Returning);
    travel(&f, &mut t, |r| r.is_none())?;
    let m = market(&mut t);
    assert_eq!(
        (m.farm_logs, m.intake_pairs, m.last, m.bid),
        (3, 1, Some(Price::One), Some(Price::Three))
    );
    let again = order(&mut t, false);
    run(&mut t, false, again, Status::Chartered);
    travel(&f, &mut t, |r| r.is_some_and(|r| r.cursor > 0))?;
    // A real new cut becomes available after dispatch. Its lower marginal
    // price cannot change the carrier's sealed payment, even after a restart.
    commission::saw(&mut f, &mut t, true, top)?;
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    assert!(run(&mut t, false, again, Status::Chartered).replay);
    travel(&f, &mut t, |r| r.is_none())?;
    let m = market(&mut t);
    assert_eq!(
        (m.intake_pairs, m.farm_logs, m.farm_pairs, m.last),
        (1, 0, 1, Some(Price::Three))
    );
    assert_eq!(quote(&mut t, true, top).logs, 3);
    let rows = f.db.query(
        "SELECT price,log_delta FROM orun_spring_sale
        JOIN orun_mill_receipt USING(campaign,operation) WHERE campaign=$1 ORDER BY price",
        &[&f.profile.campaign],
    )?;
    let costs: Vec<(i16, i16)> = rows.into_iter().map(|r| (r.get(0), r.get(1))).collect();
    assert_eq!(costs, [(1, -1), (3, -3)]);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn private_supplier_and_pack_dispatcher_compete_for_one_funded_pair() -> Result<()> {
    let (mut f, mut wire, mut t) = harvest(2)?;
    permit(&mut f)?;
    let private = inspect(386, true);
    let low = inspect(386, false);
    stock(&mut t, private);
    commission::saw(&mut f, &mut t, true, private)?;
    let send_away = order(&mut t, false);
    let q = quote(&mut t, true, private);
    let c = q.commission.unwrap();
    assert!(matches!(c.need, Need::RiverBoards {
        price: Price::Two,
        ..
    }));
    let local = accept(private, q, Fulfil(c));
    let initial = lots(&mut f)?;
    let r = run_local(&mut t, local);
    run(&mut t, false, send_away, Status::Changed);
    assert_eq!(lots(&mut f)?, initial);
    let m = market(&mut t);
    assert_eq!(
        (m.last, m.farm_logs, m.farm_pairs, m.intake_pairs),
        (Some(Price::Two), 0, 1, 1)
    );
    assert_eq!(quote(&mut t, true, private).logs, 2);
    contribute(&mut t);
    for _ in 0..2 {
        stock(&mut t, low);
    }
    let m = market(&mut t);
    assert!(m.bid.is_none() && m.recent_use);
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    assert!(run(&mut t, true, local, r).replay);
    assert_eq!(market(&mut t), m);
    assert_eq!(quote(&mut t, true, private).logs, 2);
    assert_eq!(
        f.db.query_one(
            "SELECT count(*) FROM orun_spring_sale WHERE campaign=$1",
            &[&f.profile.campaign]
        )?
        .get::<_, i64>(0),
        1
    );
    t.stop();
    Ok(())
}

fn run_local(t: &mut Trial, local: Request) -> Status {
    send(t, true, local);
    let r = read(t, true, local).result;
    assert!(
        matches!(
            r,
            Status::Supplied(Reward::Logs {
                second: Some(_),
                third: None,
                ..
            })
        ),
        "{r:?}"
    );
    r
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and native TCP"]
fn private_logs_are_paid_at_both_extremes_and_an_expired_premium_needs_review() -> Result<()> {
    let (mut f, _wire, mut t) = harvest(5)?;
    permit(&mut f)?;
    let [top, low] = [384, 386].map(|n| inspect(n, false));
    let private = inspect(386, true);
    let invoice = |t: &mut Trial, expected: Price| {
        let q = quote(t, true, private);
        let c = q.commission.unwrap();
        assert!(matches!(c.need,Need::RiverBoards { price,.. } if price==expected));
        accept(private, q, Fulfil(c))
    };
    let sell = |t: &mut Trial, offer: Request, n: u8| {
        send(t, true, offer);
        let Status::Supplied(reward) = read(t, true, offer).result else {
            panic!("no payment")
        };
        assert_eq!(reward.logs(), n);
        assert!(run(t, true, offer, Status::Supplied(reward)).replay);
    };

    stock(&mut t, private);
    commission::saw(&mut f, &mut t, true, private)?;
    let old = invoice(&mut t, Price::Two);
    stock(&mut t, top);
    commission::saw(&mut f, &mut t, true, top)?;
    run(&mut t, true, old, Status::Changed);
    let first = invoice(&mut t, Price::One);
    sell(&mut t, first, 1);
    assert_eq!(quote(&mut t, true, private).logs, 1);
    contribute(&mut t);
    let other = accept(top, quote(&mut t, false, top), Contribute);
    run(&mut t, false, other, Status::Contributed);
    next_cut(&mut f, &mut t)?;
    for _ in 0..2 {
        stock(&mut t, low);
    }
    commission::saw(&mut f, &mut t, true, private)?;
    let premium = invoice(&mut t, Price::Three);
    sell(&mut t, premium, 3);
    assert_eq!(quote(&mut t, true, private).logs, 3);
    assert_eq!(quote(&mut t, false, low).logs, 0);
    contribute(&mut t);
    next_cut(&mut f, &mut t)?;
    for _ in 0..3 {
        stock(&mut t, low);
    }
    commission::saw(&mut f, &mut t, true, private)?;
    let expiring = invoice(&mut t, Price::Three);
    let dispatch = order(&mut t, false);
    // Age the two settled trades and their actual public-use receipts.
    // No bins, station revisions or cargo change when this window closes.
    assert_eq!(
        f.db.execute(
            "UPDATE orun_spring_sale SET delivered_at=clock_timestamp()-interval '12 minutes'
        WHERE campaign=$1",
            &[&f.profile.campaign]
        )?,
        2
    );
    assert_eq!(
        f.db.execute(
            "UPDATE orun_mill_receipt c SET committed_at=clock_timestamp()-interval '11 minutes'
        FROM orun_spring_sale s WHERE c.campaign=$1 AND s.campaign=c.campaign
          AND c.lot=s.boards AND c.common_revision IS NOT NULL AND c.board_delta=-2",
            &[&f.profile.campaign]
        )?,
        2
    );
    let before = lots(&mut f)?;
    run(&mut t, true, expiring, Status::Changed);
    run(&mut t, false, dispatch, Status::Changed);
    assert_eq!(lots(&mut f)?, before);
    let cooled = market(&mut t);
    assert_eq!(
        (cooled.last, cooled.bid, cooled.recent_use),
        (Some(Price::Three), Some(Price::Two), false)
    );
    let fresh = invoice(&mut t, Price::Two);
    sell(&mut t, fresh, 2);
    assert_eq!(quote(&mut t, true, private).logs, 4);
    let q = quote(&mut t, false, low);
    assert_eq!((q.logs, q.boards), (1, 2));
    t.stop();
    Ok(())
}
