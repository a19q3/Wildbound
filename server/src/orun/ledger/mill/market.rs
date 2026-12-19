//! Both suppliers compete for one pair at the same funded farm price.
//! Demand rises only when delivered boards actually leave for common works.
use super::{Result, Transaction, Uuid};
use common::orun::crew::caravan::Price;
use common_net::msg::orun::mill::{Market, Need, Reach};

fn rate(pairs: i64, recent_use: bool) -> Price {
    match (pairs >= 2, recent_use) {
        (true, false) => Price::One,
        (false, true) => Price::Three,
        _ => Price::Two,
    }
}

pub(super) fn read(
    tx: &mut Transaction<'_>,
    id: &str,
    cut: Option<Uuid>,
    stopped: bool,
) -> Result<Market> {
    // Use the database clock for both the contribution and the window.
    // An idle wheel, a recall or a restart cannot create another sale.
    let row = tx.query_one(
        "WITH sales AS (
          SELECT s.* FROM orun_spring_sale s JOIN orun_spring_route r
          USING(campaign,wheel,intake,farms) WHERE s.campaign=$1
        )
        SELECT count(*) FILTER (WHERE l.town=r.intake AND l.boards),
          count(*) FILTER (WHERE l.town=r.farms AND NOT l.boards),
          count(*) FILTER (WHERE l.town=r.farms AND l.boards),
          EXISTS(SELECT FROM sales s
            JOIN orun_mill_lot b ON b.campaign=s.campaign AND b.lot=s.boards AND b.town=s.farms
            JOIN orun_mill_receipt c ON c.campaign=b.campaign AND c.operation=b.spent_by
            WHERE b.keeper=$2::text::uuid AND c.lot=b.lot AND c.board_delta=-2
              AND c.common_revision IS NOT NULL AND c.committed_at >= s.delivered_at
              AND c.committed_at > statement_timestamp()-interval '10 minutes'),
          (SELECT price FROM sales ORDER BY delivered_at DESC,operation LIMIT 1),
          EXISTS(SELECT FROM sales WHERE cut=$3::text::uuid)
        FROM orun_spring_route r JOIN orun_mill_lot l USING(campaign)
        WHERE r.campaign=$1 AND l.town IN (r.intake,r.farms)
          AND l.keeper=$2::text::uuid AND l.spent_by IS NULL",
        &[&id, &Uuid::nil().to_string(), &cut.map(|c| c.to_string())],
    )?;
    let intake_pairs = row.get(0);
    let farm_pairs = row.get(2);
    let recent_use = row.get(3);
    let last = match row.get::<_, Option<i16>>(4) {
        None => None,
        Some(1) => Some(Price::One),
        Some(2) => Some(Price::Two),
        Some(3) => Some(Price::Three),
        _ => return Err("invalid settled farm price".into()),
    };
    let wants_pair = cut.is_some() && stopped && farm_pairs == 0 && !row.get::<_, bool>(5);
    Ok(Market {
        intake_pairs,
        farm_logs: row.get(1),
        farm_pairs,
        recent_use,
        last,
        bid: wants_pair.then(|| rate(intake_pairs, recent_use)),
    })
}

pub(super) fn request(reach: Reach, cut: Option<Uuid>) -> Option<Need> {
    let price = reach.market.bid?;
    (reach.market.farm_logs >= i64::from(price.logs()))
        .then_some(Need::RiverBoards { cut: cut?, price })
}

pub(super) fn deliver(
    tx: &mut Transaction<'_>,
    id: &str,
    cut: &str,
    op: &str,
    boards: &str,
    price: Price,
) -> Result<()> {
    tx.query_one(
        "INSERT INTO orun_spring_sale(campaign,cut,operation,intake,farms,wheel,boards,price)
         SELECT r.campaign,$2::text::uuid,$3::text::uuid,r.intake,r.farms,r.wheel,l.lot,$5
         FROM orun_spring_route r JOIN orun_mill_lot l USING(campaign)
         WHERE r.campaign=$1 AND l.lot=$4::text::uuid AND l.town=r.farms AND l.boards
           AND l.keeper=$6::text::uuid AND l.spent_by IS NULL RETURNING 1",
        &[
            &id,
            &cut,
            &op,
            &boards,
            &i16::from(price.logs()),
            &Uuid::nil().to_string(),
        ],
    )?;
    Ok(())
}

#[test]
fn each_additional_pair_and_recent_use_shift_the_quote_by_one_log() {
    for (pairs, cold, hot) in [
        (0, Price::Two, Price::Three),
        (1, Price::Two, Price::Three),
        (2, Price::One, Price::Two),
        (8, Price::One, Price::Two),
    ] {
        assert_eq!(rate(pairs, false), cold);
        assert_eq!(rate(pairs, true), hot);
    }
}
