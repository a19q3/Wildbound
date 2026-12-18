//! The campaign row is locked before reading a bill. No user-supplied
//! block, price or credit crosses the room boundary.
use super::{Ledger, Outcome, Result, Snapshot};
use common::orun::work::{self, Edit, Tile};
use postgres::Transaction;
use vek::Vec3;

fn tile(code: i16) -> Result<Tile> {
    Ok(match code {
        0 => Tile::Cut,
        1 => Tile::Fill,
        2 => Tile::Footing,
        3 => Tile::Deck,
        _ => return Err("unknown Orun work material".into()),
    })
}

impl Ledger {
    pub(in crate::orun) fn works(&mut self) -> Result<Vec<(Edit, i64)>> {
        latest(&mut self.db, &self.id)
    }
}

pub(super) fn latest(db: &mut impl postgres::GenericClient, id: &str) -> Result<Vec<(Edit, i64)>> {
    let rows = db.query(
        "SELECT DISTINCT ON (x,y,z) x,y,z,tile,revision FROM orun_work
         WHERE campaign=$1 ORDER BY x,y,z,revision DESC",
        &[&id],
    )?;
    rows.into_iter()
        .map(|row| {
            let pos = Vec3::new(row.get(0), row.get(1), row.get(2));
            if work::reserved(pos) {
                return Err("saved work outside the district".into());
            }
            Ok((
                Edit {
                    pos,
                    tile: tile(row.get(3))?,
                },
                row.get(4),
            ))
        })
        .collect()
}

pub(super) fn installed(tx: &mut Transaction<'_>, id: &str, p: Vec3<i32>) -> Result<Option<Tile>> {
    tx.query_opt(
        "SELECT tile FROM orun_work WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4
         ORDER BY revision DESC LIMIT 1",
        &[&id, &p.x, &p.y, &p.z],
    )?
    .map(|row| tile(row.get(0)))
    .transpose()
}

// Called under the campaign lock. Subtract first so even the unlimited
// store cannot overflow its bigint balance on salvage.
pub(super) fn accepts_soil(tx: &mut Transaction<'_>, id: &str, loads: i64) -> Result<bool> {
    Ok(tx
        .query_opt(
            "SELECT COALESCE(fill_limit, 9223372036854775807) - quantity - passage_hold >= $2
         FROM orun_stock WHERE campaign=$1 AND item='fill' FOR UPDATE",
            &[&id, &loads],
        )?
        .is_none_or(|row| row.get(0)))
}

pub(super) fn price(
    tx: &mut Transaction<'_>,
    id: &str,
    e: Edit,
    state: Snapshot,
    held: bool,
) -> Result<(Outcome, (i64, i64))> {
    let stale = (Outcome::Stale, (0, 0));
    if work::reserved(e.pos) {
        return Ok(stale);
    }
    let old = installed(tx, id, e.pos)?;
    if e.tile == Tile::Cut {
        if installed(tx, id, e.pos + Vec3::unit_z())?.is_some_and(|t| t != Tile::Cut) {
            return Ok(stale);
        }
        let quote = match old {
            None => (Outcome::Excavated, (1, 0)),
            Some(Tile::Cut) => stale,
            Some(t) => (Outcome::Reclaimed, t.cost()),
        };
        let (soil, _) = quote.1;
        if soil > 0 && !accepts_soil(tx, id, soil)? {
            return Ok((Outcome::StoreFull, (0, 0)));
        }
        return Ok(quote);
    }
    if old.is_some_and(|t| t != Tile::Cut) {
        return Ok(stale);
    }
    let below = installed(tx, id, e.pos - Vec3::unit_z())?;
    if below == Some(Tile::Cut)
        || below == Some(Tile::Deck)
        || (e.tile == Tile::Deck && below != Some(Tile::Footing))
    {
        return Ok(stale);
    }
    let (fill, logs) = e.tile.cost();
    if state.fill < fill {
        return Ok((Outcome::NeedFill, (0, 0)));
    }
    if logs > 0 && state.logs - i64::from(held) < logs {
        return Ok((Outcome::NeedTimber, (0, 0)));
    }
    let outcome = match e.tile {
        Tile::Fill => Outcome::Packed,
        Tile::Footing => Outcome::Founded,
        Tile::Deck => Outcome::Decked,
        Tile::Cut => unreachable!(),
    };
    Ok((outcome, (-fill, -logs)))
}

pub(super) fn commit(
    tx: &mut Transaction<'_>,
    id: &str,
    edit: Edit,
    revision: i64,
    delta: (i64, i64),
) -> Result<()> {
    stock(tx, id, delta)?;
    record(tx, id, edit, revision, delta)
}

pub(super) fn stock(tx: &mut Transaction<'_>, id: &str, delta: (i64, i64)) -> Result<()> {
    for (item, quantity) in [("fill", delta.0), ("log", delta.1)] {
        if quantity < 0 {
            tx.query_one(
                "UPDATE orun_stock SET quantity=quantity+$3
                 WHERE campaign=$1 AND item=$2 AND quantity>= -$3::bigint RETURNING quantity",
                &[&id, &item, &quantity],
            )?;
        } else if quantity > 0 {
            tx.execute(
                "INSERT INTO orun_stock(campaign,item,quantity) VALUES ($1,$2,$3)
                 ON CONFLICT(campaign,item) DO UPDATE SET \
                 quantity=orun_stock.quantity+excluded.quantity",
                &[&id, &item, &quantity],
            )?;
        }
    }
    Ok(())
}

pub(super) fn record(
    tx: &mut Transaction<'_>,
    id: &str,
    edit: Edit,
    revision: i64,
    delta: (i64, i64),
) -> Result<()> {
    let p = edit.pos;
    tx.execute(
        "INSERT INTO orun_work(campaign,revision,x,y,z,tile,fill_delta,log_delta)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8)",
        &[
            &id,
            &revision,
            &p.x,
            &p.y,
            &p.z,
            &(edit.tile as i16),
            &(delta.0 as i16),
            &(delta.1 as i16),
        ],
    )?;
    Ok(())
}
