//! A shortage at a settlement saw is a spot order. Keep the reserve and
//! payment in the public bin until the same transaction receives the goods.
use super::{Change, Quote, Result, Site, Status, Uuid};
use common_net::msg::orun::mill::{Commission, Need};
use postgres::Transaction;

pub(super) fn demand(logs: i64, pairs: i64) -> Option<Need> {
    match (logs, pairs) {
        (3.., 0) => Some(Need::Boards),
        (0, 2..) => Some(Need::Log),
        _ => None,
    }
}

impl Site {
    pub(super) fn solicit(
        logs: i64,
        pairs: i64,
        revision: i64,
        crossing: Option<i64>,
    ) -> Option<Commission> {
        let need = match (logs, pairs, crossing) {
            (2, 0, Some(crossing)) => Need::ArchBoards { crossing },
            _ => demand(logs, pairs)?,
        };
        Some(Commission { need, revision })
    }

    /// The private bin has already been read or locked. Only fulfilment
    /// locks the public bin. Ordinary private work never waits for it.
    pub(super) fn commission(
        &self,
        tx: &mut Transaction<'_>,
        id: &str,
        lock: bool,
        crossing: Option<i64>,
    ) -> Result<Option<Commission>> {
        let public = Uuid::nil().to_string();
        let params: &[&(dyn postgres::types::ToSql + Sync)] = &[&id, &self.town, &public];
        let mut sql = "SELECT revision FROM orun_mill_bin WHERE campaign=$1 AND town=$2 AND \
                       keeper=$3::text::uuid"
            .to_owned();
        if lock {
            sql.push_str(" FOR UPDATE");
        }
        let Some(bin) = tx.query_opt(&sql, params)? else {
            return Ok(None);
        };
        let stock = tx.query_one(
            "SELECT count(*) FILTER (WHERE NOT boards), count(*) FILTER (WHERE boards)
             FROM orun_mill_lot WHERE campaign=$1 AND town=$2 AND keeper=$3::text::uuid
             AND spent_by IS NULL",
            params,
        )?;
        Ok(Self::solicit(
            stock.get(0),
            stock.get(1),
            bin.get(0),
            crossing,
        ))
    }

    pub(super) fn supply(
        &self,
        tx: &mut Transaction<'_>,
        id: &str,
        q: Quote,
        accepted: Commission,
        cost: &mut Change,
    ) -> Result<Status> {
        if self.keeper == Uuid::nil().to_string() || q.commission != Some(accepted) {
            return Ok(Status::Changed);
        }
        let boards = accepted.need.boards();
        if boards && q.boards < 2 {
            return Ok(Status::NeedBoards);
        }
        if !boards && q.logs < 1 {
            return Ok(Status::NeedLog);
        }
        // Only the keeper field changes. The original receipt, piece number
        // and lot ID follow even a split harvest through later exchanges.
        let public = Uuid::nil().to_string();
        let mut transfer = |from: &str, to: &str, pair: bool| -> Result<Uuid> {
            let row = tx.query_one(
                "UPDATE orun_mill_lot SET keeper=$5::text::uuid
                WHERE campaign=$1 AND lot=(
                    SELECT lot FROM orun_mill_lot WHERE campaign=$1 AND town=$2
                    AND keeper=$3::text::uuid AND boards=$4 AND spent_by IS NULL
                    ORDER BY lot LIMIT 1 FOR UPDATE)
                AND spent_by IS NULL RETURNING lot::text",
                &[&id, &self.town, &from, &pair, &to],
            )?;
            Ok(row.get::<_, &str>(0).parse()?)
        };
        cost.lot = Some(transfer(&self.keeper, &public, boards)?.to_string());
        let paid = transfer(&public, &self.keeper, !boards)?;
        let extra = if boards {
            Some(transfer(&public, &self.keeper, false)?)
        } else {
            None
        };
        (cost.log, cost.board) = if boards { (2, -2) } else { (-1, 2) };
        // The standard site and selected-bin updates follow in Site::execute.
        tx.query_one(
            "UPDATE orun_mill_bin SET revision=revision+1 WHERE campaign=$1 AND town=$2
            AND keeper=$3::text::uuid AND revision=$4 RETURNING revision",
            &[&id, &self.town, &public, &accepted.revision],
        )?;
        Ok(Status::Supplied { paid, extra })
    }
}

#[test]
fn commissions_keep_a_reserve_and_stop_at_the_first_delivery() {
    assert_eq!(demand(3, 0), Some(Need::Boards));
    assert_eq!(demand(0, 2), Some(Need::Log));
    for (logs, pairs) in [(0, 0), (2, 0), (0, 1), (1, 1), (3, 4)] {
        assert_eq!(demand(logs, pairs), None);
    }
}
