//! The campaign row is locked before reading a bill. No user-supplied
//! block, price or credit crosses the room boundary.
use super::{Ledger, Outcome, Result, Snapshot};
use common::orun::work::{self, Bill, Cycle, Edit, Tile};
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
        9 => Tile::Coppice,
        10 => Tile::ReedBed,
        11 => Tile::SplitBlock,
        12 => Tile::Twister,
        13 => Tile::Post,
        14 => Tile::Panel,
        15 => Tile::Bench,
        16 => Tile::Stair,
        17 => Tile::Floor,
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
    now: i64,
) -> Result<(Outcome, Bill)> {
    if work::reserved(e.pos) {
        return Ok((Outcome::Stale, Bill::default()));
    }
    let local = nearby(tx, id, e.pos, 2)?;
    let cycle = orders(tx, id, e.pos, 0)?.pop().map(|(_, c)| c);
    if e.tile != Tile::Cut && cycle.is_some_and(|c| c.left_ms(now) > 0) {
        return Ok((Outcome::Working, Bill::default()));
    }
    if e.tile.growing() && local.get(&e.pos) == Some(&e.tile) && cycle.is_none() {
        return Err("missing growth clock".into());
    }
    match e.quote(Bill::available(state, held), cycle, |q| {
        local.get(&q).copied()
    }) {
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
    now: i64,
    survey: &crate::orun::works::BenchSurvey,
) -> Result<()> {
    apply(tx, id, delta)?;
    record(tx, id, edit, revision, delta, now, survey)
}

pub(super) fn stock(tx: &mut Transaction<'_>, id: &str, delta: (i64, i64)) -> Result<()> {
    apply(tx, id, Bill::new(delta.0, delta.1, 0, 0))
}

fn apply(tx: &mut Transaction<'_>, id: &str, delta: Bill) -> Result<()> {
    for (item, quantity) in delta.lines() {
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
    now: i64,
    survey: &crate::orun::works::BenchSurvey,
) -> Result<()> {
    let p = edit.pos;
    let recipe = edit.tile.recipe().map(|(id, _)| id);
    let bill = serde_json::to_string(&delta.lines().collect::<std::collections::BTreeMap<_, _>>())?;
    tx.execute(
        "INSERT INTO \
         orun_work(campaign,revision,x,y,z,tile,fill_delta,log_delta,brick_delta,shingle_delta,\
         bill,recipe)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11::text::jsonb,$12)",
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
            &bill,
            &recipe,
        ],
    )?;
    update_orders(tx, id, edit, revision, delta, now, survey)
}

type Site = std::collections::HashMap<Vec3<i32>, Tile>;

fn nearby(tx: &mut Transaction<'_>, id: &str, p: Vec3<i32>, radius: i32) -> Result<Site> {
    let mut local = Site::new();
    for row in tx.query(
        "SELECT DISTINCT ON (x,y,z) x,y,z,tile FROM orun_work WHERE campaign=$1
           AND x BETWEEN $2::integer-$5::integer AND $2::integer+$5
           AND y BETWEEN $3::integer-$5 AND $3::integer+$5
           AND z BETWEEN $4::integer-$5 AND $4::integer+$5
           ORDER BY x,y,z,revision DESC",
        &[&id, &p.x, &p.y, &p.z, &radius],
    )? {
        local.insert(
            Vec3::new(row.get(0), row.get(1), row.get(2)),
            tile(row.get(3))?,
        );
    }
    Ok(local)
}

fn read_order(row: &postgres::Row) -> (Vec3<i32>, Cycle) {
    (Vec3::new(row.get(0), row.get(1), row.get(2)), Cycle {
        at: row.get(3),
        units: row.get(4),
        sheltered: row.get(5),
    })
}

fn orders(
    tx: &mut Transaction<'_>,
    id: &str,
    p: Vec3<i32>,
    radius: i32,
) -> Result<Vec<(Vec3<i32>, Cycle)>> {
    Ok(tx
        .query(
            "SELECT x,y,z,at_ms,units,sheltered FROM orun_cycle WHERE campaign=$1
           AND x BETWEEN $2::integer-$5::integer AND $2::integer+$5
           AND y BETWEEN $3::integer-$5 AND $3::integer+$5
           AND z BETWEEN $4::integer-$5 AND $4::integer+$5",
            &[&id, &p.x, &p.y, &p.z, &radius],
        )?
        .iter()
        .map(read_order)
        .collect())
}

impl Ledger {
    pub(in crate::orun) fn cycles(
        &mut self,
        revision: Option<i64>,
    ) -> Result<Vec<(Vec3<i32>, Cycle, i64)>> {
        Ok(self
            .db
            .query(
                "SELECT x,y,z,at_ms,units,sheltered,revision FROM orun_cycle
             WHERE campaign=$1 AND ($2::bigint IS NULL OR revision=$2)",
                &[&self.id, &revision],
            )?
            .iter()
            .map(|row| {
                let (p, c) = read_order(row);
                (p, c, row.get(6))
            })
            .collect())
    }
}

// Only a changed work surface, lane or roof can alter a running split.
// Charge the old rate up to this edit, then snapshot the new rate. No
// heartbeat writes are required and distant workshops do not advance here.
fn update_orders(
    tx: &mut Transaction<'_>,
    id: &str,
    edit: Edit,
    revision: i64,
    delta: Bill,
    now: i64,
    survey: &crate::orun::works::BenchSurvey,
) -> Result<()> {
    let p = edit.pos;
    let start = edit.tile.growing() || (edit.tile.saw() && delta.logs < 0);
    let mut active = orders(tx, id, p, 2)?;
    if active.iter().any(|(q, _)| *q == p) {
        tx.execute(
            "DELETE FROM orun_cycle WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4",
            &[&id, &p.x, &p.y, &p.z],
        )?;
        active.retain(|(q, _)| *q != p);
    }
    if start {
        active.push((p, Cycle::start(edit.tile, now, false)));
    }
    if active.is_empty() {
        return Ok(());
    }
    let local = nearby(tx, id, p, 2)?;
    for (q, old) in active {
        let t = *local.get(&q).ok_or("missing work surface")?;
        // The SQL window also includes diagonals and lower storeys.
        // An unrelated edit must never slow down an unmeasured bench.
        let dry = survey.get(&q).copied();
        if p != q && dry.is_none() {
            continue;
        }
        let dry = t == Tile::Bench && dry.unwrap_or(false);
        if p != q && dry == old.sheltered {
            continue;
        }
        let c = old.advance(now, dry);
        let recipe = t.recipe().ok_or("invalid production site")?.0;
        tx.execute(
            "INSERT INTO orun_cycle(campaign,x,y,z,revision,recipe,at_ms,units,sheltered)
             VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)
             ON CONFLICT(campaign,x,y,z) DO UPDATE SET
             \
             revision=excluded.revision,at_ms=excluded.at_ms,units=excluded.units,\
             sheltered=excluded.sheltered",
            &[
                &id,
                &q.x,
                &q.y,
                &q.z,
                &revision,
                &recipe,
                &c.at,
                &c.units,
                &c.sheltered,
            ],
        )?;
    }
    Ok(())
}
