//! A work flag claims the output slot, never the station's next inputs.
//! Pickup moves a pair into named cargo. Only a successful receipt at the
//! flag or a keeper's measured handoff can credit shared stock.
use super::{Outcome, Result, Snapshot, production, works};
use common::orun::{
    crew::{Freight, Haul, Yard},
    work::{
        Edit,
        orders::{Action, Product, Request},
    },
};
use postgres::Transaction;
use vek::Vec3;

pub(super) fn dispatch(
    tx: &mut Transaction<'_>,
    id: &str,
    y: Yard,
    rack: Vec3<i32>,
    product: Product,
) -> Result<std::result::Result<Freight, Outcome>> {
    if !y.contains(rack) {
        return Ok(Err(Outcome::OutsideYard));
    }
    if y.held(rack) {
        return Ok(Err(Outcome::Reserved));
    }
    let Some((_, cycle)) = works::orders(tx, id, rack, 0)?.pop() else {
        return Ok(Err(Outcome::Stale));
    };
    let Some(order) = cycle.order.filter(|o| o.product == product) else {
        return Ok(Err(Outcome::Stale));
    };
    if y.job.is_some_and(|j| j.assembly.is_some()) && order.ready == 0 {
        return Ok(Err(Outcome::Working));
    }
    if !cycle.valid(product.station()) || works::installed(tx, id, rack)? != Some(product.station())
    {
        return Err("invalid freight source".into());
    }
    Ok(Ok(Freight {
        trips: order.trips(),
        ..Freight::pair(product, None)
    }))
}

fn item(f: Freight) -> Result<&'static str> {
    let (name, qty) = f
        .product
        .pair()
        .lines()
        .next()
        .ok_or("empty freight recipe")?;
    if qty != 2 {
        return Err("invalid freight quantity".into());
    }
    Ok(name)
}

pub(super) fn pick(
    tx: &mut Transaction<'_>,
    id: &str,
    s: Snapshot,
    y: Yard,
    j: Haul,
    now: i64,
) -> Result<Option<Edit>> {
    let f = j.freight.ok_or("missing route")?;
    let req = Request {
        pos: j.target,
        product: f.product,
        action: Action::Collect,
    };
    let Some((_, cycle)) = works::orders(tx, id, j.target, 0)?.pop() else {
        return Ok(None);
    };
    let Ok(change) = req.pick(cycle, now) else {
        return Ok(None);
    };
    if works::installed(tx, id, j.target)? != Some(req.site().tile) {
        return Ok(None);
    }
    let key = format!("pickup:{}:{}", j.freight_id(), f.trips);
    let rev = production::commit(tx, id, s, req.site(), change, &y.worker.to_string(), &key)?;
    tx.execute(
        "INSERT INTO orun_freight(campaign,job,worker,trip,item,picked)
        VALUES ($1,$2::text::uuid,$3::text::uuid,$4,$5,$6)",
        &[
            &id,
            &j.freight_id().to_string(),
            &y.worker.to_string(),
            &i16::from(f.trips),
            &item(f)?,
            &rev,
        ],
    )?;
    Ok(Some(req.site()))
}

// A pair can terminate at stock or be consumed by an on-site installation.
// Both paths close exactly one pickup. Only the first credits free stock.
pub(super) fn arrive(tx: &mut Transaction<'_>, id: &str, y: Yard, j: Haul, rev: i64) -> Result<()> {
    let f = j.freight.ok_or("missing cargo")?;
    tx.query_one(
        "UPDATE orun_freight SET delivered=$6 WHERE campaign=$1
        AND job=$2::text::uuid AND worker=$3::text::uuid AND trip=$4 AND item=$5
        AND delivered IS NULL RETURNING picked",
        &[
            &id,
            &j.freight_id().to_string(),
            &y.worker.to_string(),
            &i16::from(f.trips),
            &item(f)?,
            &rev,
        ],
    )?;
    Ok(())
}

pub(super) fn deliver(
    tx: &mut Transaction<'_>,
    id: &str,
    y: Yard,
    j: Haul,
    rev: i64,
) -> Result<()> {
    arrive(tx, id, y, j, rev)?;
    works::apply(tx, id, j.freight.ok_or("missing cargo")?.product.pair())
}
