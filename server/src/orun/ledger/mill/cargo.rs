//! Carry the same lot between depots. A dispatch can close once, regardless
//! of how many times the item has changed hands since packing.
use super::{Action, Change, Quote, Request, Result, Site, Status, Transaction, Uuid};
use common::orun::crew::caravan::Waybill;
use common_net::msg::orun::parcel::Timber;

pub(super) type Stage<'a> = dyn FnMut(Option<Waybill>) -> Result<Status> + 'a;

impl Site {
    pub(super) fn cargo(
        &self,
        tx: &mut Transaction<'_>,
        id: &str,
        req: Request,
        q: Quote,
        op: &str,
        cost: &mut Change,
        stage: &mut Stage<'_>,
    ) -> Result<Status> {
        let (timber, returning, pack) = match req.action {
            Action::Stow(_, kind, issue) => (kind, issue, false),
            Action::Pack(_, kind) => (kind, None, true),
            _ => return Err("invalid freight request".into()),
        };
        let boards = timber == Timber::Pair;
        if pack && (!req.private || !q.collect)
            || !pack && (!q.open || !req.private && !q.contribute)
            || !req.private && q.stamp.bin < 0
        {
            return Ok(Status::Closed);
        }

        // Lock the goods before asking the simulation to stage a bag. A
        // rejected or replayed request must never remove a different item.
        let seal = if pack {
            let Some(row) = tx.query_opt(
                "SELECT lot::text FROM orun_mill_lot
                 WHERE campaign=$1 AND town=$2 AND keeper=$3::text::uuid AND boards=$4
                 AND spent_by IS NULL ORDER BY lot LIMIT 1 FOR UPDATE",
                &[&id, &self.town, &self.keeper, &boards],
            )?
            else {
                return Ok(if boards {
                    Status::NeedBoards
                } else {
                    Status::NeedLog
                });
            };
            Some(waybill(tx, id, row.get(0), op.parse()?)?)
        } else if let Some(issue) = returning {
            let Some(row) = tx.query_opt(
                "SELECT l.lot::text FROM orun_mill_shipment s
                 JOIN orun_mill_lot l USING (campaign,lot)
                 WHERE s.campaign=$1 AND s.dispatch=$2::text::uuid AND s.arrival IS NULL
                 AND l.boards=$3 AND l.spent_by=s.dispatch FOR UPDATE OF l,s",
                &[&id, &issue.to_string(), &boards],
            )?
            else {
                return Ok(Status::Changed);
            };
            Some(waybill(tx, id, row.get(0), issue)?)
        } else {
            None
        };
        let status = stage(seal)?;
        let expected = if pack {
            Status::Packed(timber)
        } else {
            Status::Stowed(timber)
        };
        if status != expected {
            return Ok(status);
        }

        if !pack && q.stamp.bin < 0 {
            tx.execute(
                "INSERT INTO orun_mill_bin(campaign,town,keeper)
                VALUES ($1,$2,$3::text::uuid) ON CONFLICT DO NOTHING",
                &[&id, &self.town, &self.keeper],
            )?;
        }
        if let Some(seal) = seal {
            let lot = seal.lot.to_string();
            if pack {
                tx.query_one(
                    "UPDATE orun_mill_lot SET spent_by=$3::text::uuid
                     WHERE campaign=$1 AND lot=$2::text::uuid AND spent_by IS NULL RETURNING 1",
                    &[&id, &lot, &op],
                )?;
                tx.execute(
                    "INSERT INTO orun_mill_shipment(campaign,dispatch,lot,departure)
                     VALUES($1,$2::text::uuid,$3::text::uuid,$4)",
                    &[&id, &op, &lot, &self.town],
                )?;
            } else {
                let issue = seal.dispatch.to_string();
                tx.query_one(
                    "UPDATE orun_mill_shipment SET arrival=$3::text::uuid,destination=$4
                     WHERE campaign=$1 AND dispatch=$2::text::uuid AND arrival IS NULL RETURNING 1",
                    &[&id, &issue, &op, &self.town],
                )?;
                tx.query_one(
                    "UPDATE orun_mill_lot SET town=$3,keeper=$4::text::uuid,spent_by=NULL
                     WHERE campaign=$1 AND lot=$2::text::uuid AND spent_by=$5::text::uuid \
                     RETURNING 1",
                    &[&id, &lot, &self.town, &self.keeper, &issue],
                )?;
            }
            cost.lot = Some(lot);
        } else {
            // Loose native timber enters the lot ledger for the first time.
            cost.lot = Some(op.to_owned());
        }
        let sign = if pack { -1 } else { 1 };
        if boards {
            cost.board = 2 * sign;
        } else {
            cost.log = sign;
        }
        Ok(status)
    }
}

pub(super) fn waybill(
    tx: &mut Transaction<'_>,
    id: &str,
    lot: &str,
    dispatch: Uuid,
) -> Result<Waybill> {
    // The supplier receives payment at the turn. A named payment log can
    // already have become a plank by the time the animal gets back. Count
    // the board leg only on delivery, and neither leg on an unpaid recall.
    let row = tx.query_one(
        "SELECT COALESCE(log.entered,l.entered), CASE WHEN l.cut_from IS NOT NULL THEN l.entered \
         END,
         l.town, (SELECT count(*) FROM orun_mill_shipment s WHERE s.campaign=l.campaign
                   AND s.lot IN (l.lot,l.cut_from) AND s.arrival IS NOT NULL)
             + (SELECT count(*) FROM orun_spring_freight f
                WHERE f.campaign=l.campaign AND f.traded_ms IS NOT NULL
                  AND ((f.boards=l.lot AND f.closed_ms IS NOT NULL)
                       OR COALESCE(l.cut_from,l.lot) IN (f.log_a,f.log_b,f.log_c)))
         FROM orun_mill_lot l LEFT JOIN orun_mill_lot log
         ON log.campaign=l.campaign AND log.lot=l.cut_from
         WHERE l.campaign=$1 AND l.lot=$2::text::uuid",
        &[&id, &lot],
    )?;
    Ok(Waybill {
        dispatch,
        lot: lot.parse()?,
        origin: row.get(0),
        saw: row.get(1),
        from: row.get(2),
        deliveries: row.get(3),
    })
}
