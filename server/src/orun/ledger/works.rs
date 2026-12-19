//! Each writer locks its own stock before reading the bill. Work queries
//! see both historical public edits and the current private terrain.
use super::{Ledger, Outcome, Result, Snapshot};
use common::orun::work::{self, Bill, Cycle, Edit, Fire, Tile};
use postgres::Transaction;
use vek::Vec3;

pub(super) fn tile(code: i16) -> Result<Tile> {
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
        18 => Tile::Kiln,
        19 => Tile::Gutter,
        20 => Tile::Sleeve,
        21 => Tile::Valve,
        22 => Tile::ShutValve,
        23 => Tile::Beam,
        24 => Tile::DryingRack,
        _ => return Err("unknown Orun work material".into()),
    })
}

impl Ledger {
    pub(in crate::orun) fn works(&mut self) -> Result<Vec<(Edit, i64)>> {
        latest(&mut self.db, &self.id)
    }

    // Recovery installs private surfaces with their clocks in a second
    // pass. Never load their local revisions as public tank revisions.
    pub(in crate::orun) fn public_works(&mut self) -> Result<Vec<(Edit, i64)>> {
        scan(&mut self.db, &self.id, false)
    }
}

pub(super) fn latest(db: &mut impl postgres::GenericClient, id: &str) -> Result<Vec<(Edit, i64)>> {
    scan(db, id, true)
}

fn scan(db: &mut impl postgres::GenericClient, id: &str, all: bool) -> Result<Vec<(Edit, i64)>> {
    let rows = db.query(
        "SELECT DISTINCT ON (x,y,z) x,y,z,tile,revision FROM orun_visible_work
         WHERE campaign=$1 AND ($2 OR parcel IS NULL) ORDER BY x,y,z,revision DESC",
        &[&id, &all],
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
        "SELECT tile FROM orun_visible_work WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4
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

// The room checked reach and the live terrain. Reprice and check every
// bearing again under the campaign lock, including supports across a seam.
pub(super) fn refit(
    tx: &mut Transaction<'_>, id: &str, op: work::Refit, s: Snapshot, held: bool,
) -> Result<(Outcome, Bill)> {
    let p = op.edit.pos;
    if work::reserved(p) {
        return Ok((Outcome::Stale, Bill::default()));
    }
    if op.reserved(s) {
        return Ok((Outcome::Reserved, Bill::default()));
    }
    let local = nearby(tx, id, p, 2)?;
    let cycle = orders(tx, id, p, 0)?.pop().map(|(_, c)| c);
    match op.quote(Bill::available(s, held), cycle, |q| local.get(&q).copied()) {
        Err(reason) => Ok((reason, Bill::default())),
        Ok(bill) if bill.fill > 0 && !accepts_soil(tx, id, bill.fill)? => {
            Ok((Outcome::StoreFull, Bill::default()))
        },
        Ok(bill) => Ok((Outcome::Refitted, bill)),
    }
}

pub(super) fn price(
    tx: &mut Transaction<'_>,
    id: &str,
    e: Edit,
    state: Snapshot,
    held: bool,
    now: i64,
) -> Result<(Outcome, Bill)> {
    quote(tx, id, e, Bill::available(state, held), now)
}

// A kit in transit is already paid. Reinspect the live support and cell
// using only that kit, without charging the stockroom again.
pub(super) fn quote(
    tx: &mut Transaction<'_>, id: &str, e: Edit, stock: Bill, now: i64,
) -> Result<(Outcome, Bill)> {
    quote_at(tx, id, e, stock, now, true)
}

pub(super) fn quote_at(
    tx: &mut Transaction<'_>, id: &str, e: Edit, stock: Bill, now: i64, common_store: bool,
) -> Result<(Outcome, Bill)> {
    if work::reserved(e.pos) {
        return Ok((Outcome::Stale, Bill::default()));
    }
    let local = nearby(tx, id, e.pos, 2)?;
    let cycle = if common_store {
        orders(tx, id, e.pos, 0)?.pop().map(|(_, c)| c)
    } else {
        super::mill::surface::cycle(tx, id, e.pos)?
    };
    if let Some(c) = cycle {
        if !local.get(&e.pos).is_some_and(|t| c.valid(*t)) {
            return Err("invalid workshop cycle".into());
        }
        if c.order.is_some() {
            return Ok((Outcome::OrderActive, Bill::default()));
        }
        if e.tile != Tile::Cut && c.blocked {
            return Ok((Outcome::NeedVent, Bill::default()));
        }
    }
    if e.tile != Tile::Cut && cycle.is_some_and(|c| !c.warm() && c.left_ms(now) > 0) {
        return Ok((Outcome::Working, Bill::default()));
    }
    if e.tile.growing() && local.get(&e.pos) == Some(&e.tile) && cycle.is_none() {
        return Err("missing growth clock".into());
    }
    match e.quote(stock, cycle, |q| {
        local.get(&q).copied()
    }) {
        Err(reason) => Ok((reason, Bill::default())),
        Ok((_, bill)) if common_store && bill.fill > 0 && !accepts_soil(tx, id, bill.fill)? => {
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
    survey: &crate::orun::works::StationSurvey,
    outcome: Outcome,
) -> Result<()> {
    apply(tx, id, delta)?;
    record(
        tx,
        id,
        edit.site(outcome),
        revision,
        delta,
        now,
        survey,
        outcome,
    )
}

pub(super) fn stock(tx: &mut Transaction<'_>, id: &str, delta: (i64, i64)) -> Result<()> {
    apply(tx, id, Bill::new(delta.0, delta.1, 0, 0))
}

pub(super) fn apply(tx: &mut Transaction<'_>, id: &str, delta: Bill) -> Result<()> {
    for (item, quantity) in delta.lines() {
        // The measured can is debited in the same transaction by tank::after_work.
        if item == "can_water" {
            continue;
        }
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
    survey: &crate::orun::works::StationSurvey,
    outcome: Outcome,
) -> Result<()> {
    let recipe = match outcome {
        Outcome::Refitted => Some("refit.v1"),
        Outcome::MadeGutters => Some("gutter.v1"),
        Outcome::PressedClay => Some("clay.v1"),
        Outcome::BentElbow => Some("elbow.v1"),
        Outcome::Smelting | Outcome::Smelted => Some(Fire::Copper.recipe()),
        Outcome::FittedValve => Some("retrofit-valve.v1"),
        Outcome::OpenedValve | Outcome::ClosedValve => Some("turn-valve.v1"),
        Outcome::Charring | Outcome::Charred => Some(Fire::Coal.recipe()),
        Outcome::Firing | Outcome::Fired => Some(Fire::Ceramic.recipe()),
        Outcome::Built if edit.tile == Tile::Beam => Some("beam.v1"),
        _ => edit.tile.recipe().map(|(id, _)| id),
    };
    insert(tx, id, edit, revision, delta, recipe)?;
    update_orders(tx, id, edit, revision, now, survey, outcome)
}

pub(super) fn insert(
    tx: &mut Transaction<'_>,
    id: &str,
    edit: Edit,
    revision: i64,
    delta: Bill,
    recipe: Option<&str>,
) -> Result<()> {
    let p = edit.pos;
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
    Ok(())
}

type Site = std::collections::HashMap<Vec3<i32>, Tile>;

pub(super) fn nearby(tx: &mut Transaction<'_>, id: &str, p: Vec3<i32>, radius: i32) -> Result<Site> {
    let mut local = Site::new();
    for row in tx.query(
        "SELECT DISTINCT ON (x,y,z) x,y,z,tile FROM orun_visible_work WHERE campaign=$1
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

pub(super) fn read_order(row: &postgres::Row) -> Result<(Vec3<i32>, Cycle)> {
    let fire = match row.get::<_, &str>(6) {
        "charcoal.v1" => Some(Fire::Coal),
        "sleeves.v1" => Some(Fire::Ceramic),
        "copper.v1" => Some(Fire::Copper),
        "kiln-warm.v1" => Some(Fire::Warm),
        "coppice.v1" | "reed.v1" | "split.v1" | "drying.v1" => None,
        _ => return Err("unknown workshop recipe".into()),
    };
    Ok((Vec3::new(row.get(0), row.get(1), row.get(2)), Cycle {
        at: row.get(3),
        units: row.get(4),
        sheltered: row.get(5),
        fire,
        blocked: row.get(7),
        mill: row.get::<_, Option<i16>>(9).map(u8::try_from).transpose()?,
        order: row
            .get::<_, Option<&str>>(8)
            .map(serde_json::from_str)
            .transpose()?,
    }))
}

pub(super) fn orders(
    tx: &mut Transaction<'_>,
    id: &str,
    p: Vec3<i32>,
    radius: i32,
) -> Result<Vec<(Vec3<i32>, Cycle)>> {
    tx.query(
        "SELECT x,y,z,at_ms,units,sheltered,recipe,blocked,production,mill FROM orun_cycle WHERE \
         campaign=$1
           AND x BETWEEN $2::integer-$5::integer AND $2::integer+$5
           AND y BETWEEN $3::integer-$5 AND $3::integer+$5
           AND z BETWEEN $4::integer-$5 AND $4::integer+$5",
        &[&id, &p.x, &p.y, &p.z, &radius],
    )?
    .iter()
    .map(read_order)
    .collect()
}

impl Ledger {
    pub(in crate::orun) fn cycles(
        &mut self,
        revision: Option<i64>,
    ) -> Result<Vec<(Vec3<i32>, Cycle, i64)>> {
        self.db
            .query(
                "SELECT x,y,z,at_ms,units,sheltered,recipe,blocked,production,mill,COALESCE(service_revision,revision) FROM \
                 orun_cycle
             WHERE campaign=$1 AND ($2::bigint IS NULL OR COALESCE(service_revision,revision)=$2)",
                &[&self.id, &revision],
            )?
            .iter()
            .map(|row| {
                let (p, c) = read_order(row)?;
                Ok((p, c, row.get(10)))
            })
            .collect()
    }
}

// Apply the old service level through the instant of the edit. An open
// kiln and a dry bench continue to have their own rules for stored heat
// and completed work.
fn resurvey(tile: Tile, old: Cycle, ready: bool, now: i64) -> Option<Cycle> {
    match tile {
        Tile::DryingRack if old.blocked == ready => Some(old.vent(now, !ready)),
        Tile::Bench if old.sheltered != ready => Some(old.advance(now, ready)),
        _ => None,
    }
}

// The original work revision still owns the station and its inputs.
// A cistern edit only changes the rate or ventilation of an existing clock.
pub(super) fn after_tank(
    tx: &mut Transaction<'_>,
    id: &str,
    outlet: Vec3<i32>,
    revision: i64,
    now: i64,
    survey: &crate::orun::works::StationSurvey,
) -> Result<()> {
    if survey.is_empty() {
        return Ok(());
    }
    super::mill::saw::resurvey(tx, id, survey)?;
    // The rim extends three cells from the outlet. The longest feed
    // lane reaches another two cells in either horizontal direction.
    let local = nearby(tx, id, outlet, 5)?;
    for (p, old) in orders(tx, id, outlet, 5)? {
        let Some(&ready) = survey.get(&p) else { continue };
        let tile = *local.get(&p).ok_or("missing station beside cistern")?;
        let Some(c) = resurvey(tile, old, ready, now) else { continue };
        if !c.valid(tile) {
            return Err("invalid station clock beside cistern".into());
        }
        tx.execute(
            "UPDATE orun_cycle SET service_revision=$5,at_ms=$6,units=$7,sheltered=$8,blocked=$9,mill=$10
             WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4",
            &[&id, &p.x, &p.y, &p.z, &revision, &c.at, &c.units, &c.sheltered, &c.blocked, &c.mill.map(i16::from)],
        )?;
    }
    Ok(())
}

// A changed work surface, lane or roof can alter the rate or stop a batch.
// Charge the old rate up to this edit, then snapshot the new rate. No
// heartbeat writes are required and distant workshops do not advance here.
fn update_orders(
    tx: &mut Transaction<'_>,
    id: &str,
    edit: Edit,
    revision: i64,
    now: i64,
    survey: &crate::orun::works::StationSurvey,
    outcome: Outcome,
) -> Result<()> {
    let p = edit.pos;
    super::mill::saw::resurvey(tx, id, survey)?;
    let mut active = orders(tx, id, p, 2)?;
    let prior = active.iter().find(|v| v.0 == p).map(|v| v.1);
    if prior.is_some() {
        tx.execute(
            "DELETE FROM orun_cycle WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4",
            &[&id, &p.x, &p.y, &p.z],
        )?;
        active.retain(|(q, _)| *q != p);
    }
    let start = match outcome {
        Outcome::Charring => Some(Cycle::kiln(Fire::Coal, now, prior)),
        Outcome::Firing => Some(Cycle::kiln(Fire::Ceramic, now, prior)),
        Outcome::Smelting => Some(Cycle::kiln(Fire::Copper, now, prior)),
        Outcome::Charred | Outcome::Fired | Outcome::Smelted => {
            Some(Cycle::kiln(Fire::Warm, now, prior))
        },
        Outcome::Sawing => Some(Cycle::start(
            edit.tile,
            now,
            survey.get(&p).copied().unwrap_or(false),
        )),
        _ if edit.tile.growing() => Some(Cycle::start(edit.tile, now, false)),
        _ => None,
    };
    if let Some(c) = start {
        active.push((p, c));
    }
    if active.is_empty() {
        return Ok(());
    }
    let local = nearby(tx, id, p, 2)?;
    for (q, old) in active {
        let t = *local.get(&q).ok_or("missing work surface")?;
        let c = if p == q {
            old
        } else if t == Tile::Kiln
            && (old.burning() || old.order.is_some())
            && p.xy() == q.xy()
            && (1..=2).contains(&(p.z - q.z))
        {
            let blocked = (1..=2).any(|dz| {
                local
                    .get(&(q + Vec3::unit_z() * dz))
                    .is_some_and(|&v| v != Tile::Cut)
            });
            if blocked == old.blocked || (old.order.is_none() && old.left_ms(now) == 0) {
                continue;
            }
            old.vent(now, blocked)
        } else if let Some(&ready) = survey.get(&q)
            && let Some(updated) = resurvey(t, old, ready, now)
        {
            updated
        } else {
            continue;
        };
        store_cycle(tx, id, q, t, revision, c)?;
    }
    Ok(())
}

pub(super) fn store_cycle(
    tx: &mut Transaction<'_>,
    id: &str,
    q: Vec3<i32>,
    t: Tile,
    revision: i64,
    c: Cycle,
) -> Result<()> {
    if !c.valid(t) {
        return Err("invalid clock for workshop station".into());
    }
    let recipe = match c.fire {
        Some(f) => f.recipe(),
        None => t.recipe().ok_or("invalid production site")?.0,
    };
    tx.execute(
        "INSERT INTO \
         orun_cycle(campaign,x,y,z,revision,recipe,at_ms,units,sheltered,blocked,production,mill)
             VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)
             ON CONFLICT(campaign,x,y,z) DO UPDATE SET
             \
         revision=excluded.revision,service_revision=NULL,at_ms=excluded.at_ms,units=excluded.units,sheltered=excluded.\
         sheltered,blocked=excluded.blocked,recipe=excluded.recipe,production=excluded.production,mill=excluded.mill",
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
            &c.blocked,
            &c.order.map(|o| serde_json::to_string(&o)).transpose()?,
            &c.mill.map(i16::from),
        ],
    )?;
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn refit_bills_match_the_database_in_both_directions() -> Result<()> {
    use Tile::*;
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(dsn.parse::<postgres::Config>()?.get_dbname().is_some_and(|s| s.starts_with("wildbound_test")));
    let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
    super::ensure_room_schema(&mut db)?;
    let mut tx = db.transaction()?;
    // Exercise the production insert and CHECK with no fake room or inventory.
    tx.batch_execute("CREATE TEMP TABLE orun_work (LIKE orun_work INCLUDING CONSTRAINTS) ON COMMIT DROP")?;
    let mut n = 0;
    for source in [Fill, Footing, Post, Beam, Lintel, Pier, Roof, Panel, Deck, Stair, Floor, Gutter, Sleeve, Valve, ShutValve] {
        let first = work::Refit::first(Vec3::zero(), source).unwrap();
        let mut op = first;
        loop {
            n += 1;
            insert(&mut tx, "refit", op.edit, n, op.delta(), Some("refit.v1"))?;
            op.cycle();
            if op == first { break; }
        }
    }
    assert_eq!(n, 32);
    for tile in [Stair, Pier, Post, Footing, Beam, Lintel, Roof, Bench, Gutter, Sleeve, Valve, ShutValve] {
        let mut savepoint = tx.transaction()?;
        let bill = Bill { boards: 3, ..Bill::default() };
        let invalid = Edit { pos: Vec3::zero(), tile };
        let error = insert(&mut savepoint, "refit", invalid, n + 1, bill, Some("refit.v1")).unwrap_err();
        assert_eq!(error.downcast_ref::<postgres::Error>().unwrap().code(),
            Some(&postgres::error::SqlState::CHECK_VIOLATION));
        savepoint.rollback()?;
    }
    tx.rollback()?;
    Ok(())
}
