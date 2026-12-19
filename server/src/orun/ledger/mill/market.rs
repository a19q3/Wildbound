//! Both suppliers compete for one pair at the same funded farm price.
//! Reserved bridge timber still belongs to the bin until the last hammer tap.
use super::{Result, Transaction, Uuid};
use common::orun::crew::caravan::Price;
use common_net::msg::orun::mill::{ArchStock, Demand, Market, Need, Reach};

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
    stalled: bool,
    in_transit: bool,
) -> Result<(Market, Option<Demand>)> {
    // Use the database clock for both the contribution and the window.
    // An idle wheel, a recall or a restart cannot create another sale.
    let row = tx.query_one(
        "WITH sales AS (
          SELECT s.* FROM orun_spring_sale s JOIN orun_spring_route r
          USING(campaign,wheel,intake,farms) WHERE s.campaign=$1
        ), latest AS (
          SELECT * FROM sales ORDER BY delivered_at DESC,operation LIMIT 1
        ), fitted AS (
          SELECT s.operation,s.boards,a.installed,
            (SELECT min(h.fitted_at) FROM orun_arch_freight h
             WHERE h.campaign=s.campaign AND h.lot=s.boards
               AND h.fitted_at>=s.delivered_at) AS first_use
          FROM latest s JOIN orun_plank p USING(campaign)
          JOIN orun_arch_freight a ON a.campaign=s.campaign AND a.operation=p.shipment
            AND a.installed=p.revision AND a.town=s.farms AND a.lot=s.boards
          WHERE a.refunded IS NULL AND a.fitted_at>=s.delivered_at
            AND NOT EXISTS (SELECT FROM orun_spring_sale b
                WHERE b.campaign=s.campaign AND b.demand=s.operation)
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
          (SELECT price FROM latest),
          EXISTS(SELECT FROM sales WHERE demand=$3::text::uuid),
          EXISTS(SELECT FROM orun_arch_freight a JOIN orun_spring_route r USING(campaign)
            WHERE a.campaign=$1 AND a.town=r.farms AND NOT a.finished
              AND a.installed IS NULL AND a.refunded IS NULL),
          (SELECT operation::text FROM fitted), (SELECT boards::text FROM fitted),
          (SELECT installed FROM fitted),
          EXISTS(SELECT FROM fitted WHERE first_use>statement_timestamp()-interval '10 minutes')
        FROM orun_spring_route r JOIN orun_mill_lot l USING(campaign)
        WHERE r.campaign=$1 AND l.town IN (r.intake,r.farms)
          AND l.keeper=$2::text::uuid AND l.spent_by IS NULL",
        &[&id, &Uuid::nil().to_string(), &cut.map(|c| c.to_string())],
    )?;
    let intake_pairs = row.get(0);
    let farm_pairs = row.get(2);
    // A dispatch may still be recalled. Only installed timber counts as
    // demand, and salvaging and refitting it cannot restart the rush clock.
    let mut arch = (farm_pairs == 0 && row.get::<_, bool>(6)).then_some(ArchStock::Hauling);
    let recent_use = row.get::<_, bool>(3) || row.get::<_, bool>(10);
    let last = match row.get::<_, Option<i16>>(4) {
        None => None,
        Some(1) => Some(Price::One),
        Some(2) => Some(Price::Two),
        Some(3) => Some(Price::Three),
        _ => return Err("invalid settled farm price".into()),
    };
    // A payment promised against a stoppage belongs to that same cut even
    // after collection. Only the first unused public batch can be quoted.
    let mut mill_pair = None;
    let mut order = None;
    let mut bid = None;
    if farm_pairs == 0 && !in_transit && arch.is_none() {
        if stalled && cut.is_some() {
            if !row.get::<_, bool>(5) {
                order = cut.map(Demand::Cut);
                bid = Some(rate(intake_pairs, recent_use));
            }
        } else if let Some(batch) = tx.query_opt(
            "SELECT a.cut::text,a.boards::text FROM orun_spring_route r
             JOIN orun_spring_batch a USING(campaign,wheel,intake,farms)
             JOIN orun_mill_lot p ON p.campaign=a.campaign AND p.lot=a.boards
             WHERE r.campaign=$1 AND p.town=r.mill AND p.boards AND p.keeper=$2::text::uuid
               AND p.spent_by IS NULL AND NOT EXISTS (
                   SELECT FROM orun_spring_sale s WHERE s.campaign=a.campaign AND s.demand=a.cut)
             ORDER BY a.collected_at,a.cut LIMIT 1",
            &[&id, &Uuid::nil().to_string()],
        )? {
            order = Some(Demand::Cut(batch.get::<_, &str>(0).parse()?));
            mill_pair = Some(batch.get::<_, &str>(1).parse()?);
            // One log replaces the input to the public wheel. The same
            // witnessed construction premium applies on both routes.
            bid = Some(if recent_use { Price::Two } else { Price::One });
        }
        // Prefer a funded mill order. A later sale on this route replaces
        // "latest" even if the farm eventually uses those boards elsewhere.
        if order.is_none() && let Some(purchase) = row.get::<_, Option<&str>>(7) {
            arch = Some(ArchStock::Refill(row.get::<_, &str>(8).parse()?));
            order = Some(Demand::Arch { purchase: purchase.parse()?, revision: row.get(9) });
            bid = Some(rate(intake_pairs, recent_use));
        }
    }
    Ok((
        Market {
            arch,
            intake_pairs,
            farm_logs: row.get(1),
            farm_pairs,
            recent_use,
            last,
            mill_pair,
            bid,
        },
        order,
    ))
}

pub(super) fn request(reach: Reach, demand: Option<Demand>) -> Option<Need> {
    let price = reach.market.bid?;
    (reach.market.shortfall() == 0).then_some(Need::RiverBoards { demand: demand?, price })
}

pub(super) fn deliver(
    tx: &mut Transaction<'_>,
    id: &str,
    demand: &str,
    op: &str,
    boards: &str,
    price: Price,
) -> Result<()> {
    tx.query_one(
        "INSERT INTO orun_spring_sale(campaign,demand,operation,intake,farms,wheel,boards,price)
         SELECT r.campaign,$2::text::uuid,$3::text::uuid,r.intake,r.farms,r.wheel,l.lot,$5
         FROM orun_spring_route r JOIN orun_mill_lot l USING(campaign)
         WHERE r.campaign=$1 AND l.lot=$4::text::uuid AND l.town=r.farms AND l.boards
           AND l.keeper=$6::text::uuid AND l.spent_by IS NULL RETURNING 1",
        &[
            &id,
            &demand,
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
