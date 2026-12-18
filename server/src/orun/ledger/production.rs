//! Orders are attached to installed work surfaces, never to a connection.
//! The campaign revision serialises funding, collection and cancellation.
use super::{Outcome, Result, Snapshot, record_edit, snapshot, tank, works};
use common::{
    orun::{
        Receipt,
        work::{
            self, Bill, Edit,
            orders::{Change, Request},
        },
    },
    terrain::CoordinateConversions,
};
use postgres::Transaction;

pub(super) fn commit(
    tx: &mut Transaction<'_>,
    id: &str,
    prior: Snapshot,
    site: Edit,
    change: Change,
    actor: &str,
    key: &str,
) -> Result<i64> {
    let rev = record_edit(
        tx,
        id,
        actor,
        prior.epoch,
        prior.revision,
        "orun.production.v1",
        key,
    )?;
    works::apply(tx, id, change.bill)?;
    works::insert(tx, id, site, rev, change.bill, Some("order.v1"))?;
    if change.bill.can != 0 {
        tank::after_work(tx, id, prior.tank, rev, change.bill, Outcome::Firing)?;
    }
    let p = site.pos;
    if let Some(c) = change.cycle {
        works::store_cycle(tx, id, p, site.tile, rev, c)?;
    } else {
        tx.execute(
            "DELETE FROM orun_cycle WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4",
            &[&id, &p.x, &p.y, &p.z],
        )?;
    }
    let chunk = p.xy().wpos_to_cpos();
    tx.execute(
        "INSERT INTO orun_chunks(campaign,x,y,revision) VALUES($1,$2,$3,$4)
        ON CONFLICT(campaign,x,y) DO UPDATE SET revision=excluded.revision",
        &[&id, &chunk.x, &chunk.y, &rev],
    )?;
    Ok(rev)
}

pub(super) fn act(
    tx: &mut Transaction<'_>,
    id: &str,
    actor: &str,
    req: Request,
    ack: &mut Receipt,
    now: i64,
    held: bool,
    sheltered: bool,
) -> Result<Outcome> {
    let s = snapshot(tx, id)?;
    if work::reserved(req.pos) || works::installed(tx, id, req.pos)? != Some(req.site().tile) {
        return Ok(Outcome::Stale);
    }
    if s.tank.is_some_and(|t| t.plan.holds(req.pos)) || s.yard.is_some_and(|y| y.held(req.pos)) {
        return Ok(Outcome::Reserved);
    }
    let prior = works::orders(tx, id, req.pos, 0)?.pop().map(|(_, c)| c);
    match req.apply(prior, now, sheltered, Bill::available(s, held)) {
        Err(reason) => Ok(reason),
        Ok((result, change)) => {
            ack.revision = commit(tx, id, s, req.site(), change, actor, &ack.id.to_string())?;
            Ok(result)
        },
    }
}

// Only the campaign's active orders participate. Coordinates arbitrate a
// tie for the last ingredient identically after a restart or chunk unload.
pub(super) fn tick(
    tx: &mut Transaction<'_>,
    id: &str,
    s: &mut Snapshot,
    now: i64,
    held: bool,
) -> Result<crate::orun::worker::Clocks> {
    let mut clocks = vec![];
    let rows = tx.query(
        "SELECT x,y,z,at_ms,units,sheltered,recipe,blocked,production
        FROM orun_cycle WHERE campaign=$1 AND production IS NOT NULL ORDER BY x,y,z",
        &[&id],
    )?;
    if rows.is_empty() {
        return Ok(clocks);
    }
    tx.query_one(
        "SELECT 1 FROM orun_rooms WHERE campaign=$1 AND epoch=$2 AND revision=$3 FOR UPDATE",
        &[&id, &s.epoch, &s.revision],
    )?;
    for row in rows {
        let (pos, c) = works::read_order(&row)?;
        let tile = c.order.ok_or("missing workshop order")?.product.station();
        if !c.valid(tile) {
            return Err("invalid workshop order".into());
        }
        let Some(change) = c.produce(now, Bill::available(*s, held)) else {
            continue;
        };
        if works::installed(tx, id, pos)? != Some(tile) {
            return Err("missing ordered station".into());
        }
        let key = format!("batch:{}", s.revision);
        let rev = commit(tx, id, *s, Edit { pos, tile }, change, "workshop", &key)?;
        clocks.push((pos, change.cycle.ok_or("lost workshop order")?, rev));
        *s = snapshot(tx, id)?;
    }
    Ok(clocks)
}
