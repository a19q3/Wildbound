//! The campaign row is locked before reading a bill. No user-supplied
//! block, price or credit crosses the room boundary.
use super::{Ledger, Outcome, Result, Snapshot};
use common::orun::work::{self, Bill, Edit, Tile};
use postgres::Transaction;
use vek::Vec3;

fn tile(code: i16) -> Result<Tile> {
    Ok(match code {
        0 => Tile::Cut,
        1 => Tile::Fill,
        2 => Tile::Footing,
        3 => Tile::Deck,
        4 => Tile::Press,
        5 => Tile::Pier,
        6 => Tile::Lintel,
        7 => Tile::Splitter,
        8 => Tile::Roof,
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
) -> Result<(Outcome, Bill)> {
    if work::reserved(e.pos) {
        return Ok((Outcome::Stale, Bill::default()));
    }
    // A one-cell overhang can depend on a second neighbour's direct seat.
    // Read across chunk boundaries under the same lock as the material bill.
    let mut local = std::collections::HashMap::new();
    for row in tx.query(
        "SELECT DISTINCT ON (x,y,z) x,y,z,tile FROM orun_work WHERE campaign=$1
           AND x BETWEEN $2::integer-2 AND $2::integer+2
           AND y BETWEEN $3::integer-2 AND $3::integer+2
           AND z BETWEEN $4::integer-1 AND $4::integer+1
           ORDER BY x,y,z,revision DESC",
        &[&id, &e.pos.x, &e.pos.y, &e.pos.z],
    )? {
        let pos = Vec3::<i32>::new(row.get(0), row.get(1), row.get(2));
        local.insert(pos, tile(row.get(3))?);
    }
    match e.quote(Bill::available(state, held), |q| local.get(&q).copied()) {
        Err(reason) => Ok((reason, Bill::default())),
        Ok((_, bill)) if bill.fill > 0 && !accepts_soil(tx, id, bill.fill)? => {
            Ok((Outcome::StoreFull, Bill::default()))
        },
        Ok(order) => Ok(order),
    }
}

pub(super) fn commit(
    tx: &mut Transaction<'_>,
    id: &str,
    edit: Edit,
    revision: i64,
    delta: Bill,
) -> Result<()> {
    apply(tx, id, delta)?;
    record(tx, id, edit, revision, delta)
}

pub(super) fn stock(tx: &mut Transaction<'_>, id: &str, delta: (i64, i64)) -> Result<()> {
    apply(tx, id, Bill::new(delta.0, delta.1, 0, 0))
}

fn apply(tx: &mut Transaction<'_>, id: &str, delta: Bill) -> Result<()> {
    for (item, quantity) in [
        ("fill", delta.fill),
        ("log", delta.logs),
        ("brick", delta.bricks),
        ("shingle", delta.shingles),
    ] {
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
    delta: Bill,
) -> Result<()> {
    let p = edit.pos;
    tx.execute(
        "INSERT INTO \
         orun_work(campaign,revision,x,y,z,tile,fill_delta,log_delta,brick_delta,shingle_delta)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        &[
            &id,
            &revision,
            &p.x,
            &p.y,
            &p.z,
            &(edit.tile as i16),
            &(delta.fill as i16),
            &(delta.logs as i16),
            &(delta.bricks as i16),
            &(delta.shingles as i16),
        ],
    )?;
    Ok(())
}
