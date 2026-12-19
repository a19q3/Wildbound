//! Stewards can connect three public saws without an operator editing stock.
//! All changes share the river writer guard with charters and the joint clock.
use super::{Quote, Result, Status, Tile, Transaction, Vec3, works};
use common_net::msg::orun::mill::{Bank, RiverBoard, RiverChange, Signature};
use rtsim::rule::orun::caravan::served;

pub(super) fn board(
    tx: &mut Transaction<'_>,
    id: &str,
) -> Result<Option<RiverBoard>> {
    let mut board = RiverBoard::default();
    if let Some(r) = tx.query_opt(
        "SELECT EXISTS(SELECT FROM orun_spring_signature WHERE campaign=$1 AND live_wheel IS NOT \
         NULL),
                EXISTS(SELECT FROM orun_mill_cut WHERE campaign=$1 AND river_end IS NOT NULL)
             OR EXISTS(SELECT FROM orun_spring_freight WHERE campaign=$1 AND closed_ms IS NULL)
         FROM orun_spring_route WHERE campaign=$1",
        &[&id],
    )? {
        if !r.get::<_, bool>(0) {
            // Operator registrations remain under operator control.
            return Ok(None);
        }
        board.live = true;
        board.pinned = r.get(1);
    }
    for row in tx.query(
        "SELECT p.bank,s.town,p.operation::text,s.x,s.y,s.z FROM orun_spring_signature p
         JOIN orun_mill_site s USING(campaign,site) WHERE p.campaign=$1
         AND ((p.live_wheel IS NOT NULL AND $2) OR (NOT $2 AND p.live_wheel IS NULL
           AND p.expires_at>transaction_timestamp() AND EXISTS (
               SELECT FROM orun_timber_plot t JOIN wb_workshop w USING(campaign,east,south,level)
               WHERE t.campaign=p.campaign AND t.site=p.site AND w.timber AND w.grant_id=p.grant_id
               FOR SHARE OF w)))",
        &[&id, &board.live],
    )? {
        let bank = usize::try_from(row.get::<_, i16>(0))?;
        board.banks[bank] = Some(Signature {
            town: row.get(1),
            bench: Vec3::new(row.get(3), row.get(4), row.get(5)),
            receipt: row.get::<_, &str>(2).parse()?,
        });
    }
    Ok(Some(board))
}

// Route changes invalidate previews at all participating counters. Withdrawing
// a draft affects only the signer's site. A fresh signature gets a fresh
// receipt.
fn refresh(tx: &mut Transaction<'_>, id: &str, signer: &str) -> Result<()> {
    tx.execute(
        "UPDATE orun_mill_site SET revision=revision+1 WHERE campaign=$1 AND site<>$2::text::uuid
         AND site IN (SELECT site FROM orun_spring_signature WHERE campaign=$1)",
        &[&id, &signer],
    )?;
    Ok(())
}

pub(super) fn apply(
    tx: &mut Transaction<'_>,
    id: &str,
    q: Quote,
    change: RiverChange,
    op: &str,
) -> Result<Status> {
    let Some(b) = q.grove.and_then(|g| g.river) else {
        return Ok(Status::Closed);
    };
    if b.pinned && change.sign.is_none() && b.banks.iter().flatten().any(|s| s.town == q.town) {
        return Ok(Status::RiverPinned);
    }
    if b.change(q.town, change.sign) != Some(change) {
        return Ok(Status::Changed);
    }
    let signer = q.stamp.site.to_string();
    let Some(bank) = change.sign else {
        // Even after a timber grant is suspended, an idle route can be
        // relinquished by one of its actual signers.
        if b.live {
            refresh(tx, id, &signer)?;
            tx.query_one(
                "DELETE FROM orun_spring_route r USING orun_spring_signature p
                 WHERE r.campaign=$1 AND p.campaign=r.campaign AND p.site=$2::text::uuid
                   AND p.live_wheel=r.wheel RETURNING r.wheel",
                &[&id, &signer],
            )?;
            return Ok(Status::RiverClosed);
        }
        tx.query_one(
            "DELETE FROM orun_spring_signature WHERE campaign=$1 AND site=$2::text::uuid
             AND live_wheel IS NULL RETURNING operation",
            &[&id, &signer],
        )?;
        return Ok(Status::RiverWithdrew);
    };
    let Some(grant) = q
        .stamp
        .grant
        .filter(|_| q.open && q.collect && q.contribute)
    else {
        return Ok(Status::Closed);
    };
    let grant = grant.to_string();
    // The board locked each signer's own survey and checked expiry under
    // the river writer guard. Retire only receipts excluded from that view.
    let valid: Vec<_> = b.banks.iter().flatten().map(|s| s.receipt.to_string()).collect();
    tx.execute(
        "DELETE FROM orun_spring_signature WHERE campaign=$1 AND live_wheel IS NULL
         AND operation::text<>ALL($2::text[])",
        &[&id, &valid],
    )?;
    let mut seats = [const { None }; 3];
    for row in tx.query(
        "SELECT COALESCE(p.bank,$3),s.site::text,s.town,s.x,s.y,s.z,
                s.commissioning AND s.collection AND s.contribution
         FROM orun_mill_site s LEFT JOIN orun_spring_signature p USING(campaign,site)
         WHERE s.campaign=$1 AND (s.site=$2::text::uuid OR p.bank IS NOT NULL)
         ORDER BY s.site FOR UPDATE OF s",
        &[&id, &signer, &(bank as i16)],
    )? {
        let pos = Vec3::new(row.get(3), row.get(4), row.get(5));
        if !row.get::<_, bool>(6) || works::installed(tx, id, pos)? != Some(Tile::Bench) {
            return Ok(Status::Closed);
        }
        let index = usize::try_from(row.get::<_, i16>(0))?;
        seats[index] = Some((row.get::<_, String>(1), row.get::<_, i32>(2), pos));
    }
    if let Some((_, _, farm)) = &seats[Bank::Farm as usize]
        && seats
            .iter()
            .flatten()
            .any(|(_, _, pos)| !served(*farm, *pos))
    {
        return Ok(Status::RiverTooFar);
    }
    tx.execute(
        "INSERT INTO orun_spring_signature(campaign,bank,site,operation,grant_id)
         VALUES($1,$2,$3::text::uuid,$4::text::uuid,$5::text::uuid)",
        &[&id, &(bank as i16), &signer, &op, &grant],
    )?;
    let [
        Some((_, intake, _)),
        Some((wheel, mill, _)),
        Some((outfall, farms, _)),
    ] = seats
    else {
        return Ok(Status::RiverSigned);
    };
    tx.execute(
        "INSERT INTO orun_spring_route(campaign,intake,mill,farms,wheel,outfall)
         VALUES($1,$2,$3,$4,$5::text::uuid,$6::text::uuid)",
        &[&id, &intake, &mill, &farms, &wheel, &outfall],
    )?;
    if tx.execute(
        "UPDATE orun_spring_signature SET live_wheel=$2::text::uuid WHERE campaign=$1",
        &[&id, &wheel],
    )? != 3
    {
        return Err("incomplete river agreement".into());
    }
    refresh(tx, id, &signer)?;
    Ok(Status::RiverOpened)
}
