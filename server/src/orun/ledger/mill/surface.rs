//! A bounded, complete projection travels with the committed receipt.
//! Partial deliveries cannot strand a parcel behind a missing delta.
use super::{Result, works};
use common::{
    orun::{
        Outcome,
        work::{Cycle, Edit, Tile},
    },
    uuid::Uuid,
};
use common_net::msg::orun::parcel::View;
use postgres::{GenericClient, Transaction};
use std::collections::HashMap;
use vek::Vec3;

#[derive(Clone, Debug)]
pub(in crate::orun) struct Surface {
    pub site: Uuid,
    pub revision: i64,
    pub cells: Vec<(Edit, Option<Cycle>)>,
}

pub(in crate::orun) fn load(
    db: &mut impl GenericClient,
    id: &str,
    site: Option<Uuid>,
) -> Result<Vec<Surface>> {
    let mut surfaces = HashMap::new();
    for row in db.query(
        "SELECT parcel::text,revision,x,y,z,tile,cycle::text FROM orun_parcel_cell
         WHERE campaign=$1 AND ($2::text IS NULL OR parcel=$2::text::uuid)",
        &[&id, &site.map(|s| s.to_string())],
    )? {
        let site = row.get::<_, &str>(0).parse()?;
        let s = surfaces.entry(site).or_insert_with(|| Surface {
            site,
            revision: 0,
            cells: Vec::new(),
        });
        s.revision = s.revision.max(row.get(1));
        let edit = Edit {
            pos: Vec3::new(row.get(2), row.get(3), row.get(4)),
            tile: works::tile(row.get(5))?,
        };
        let cycle = row
            .get::<_, Option<&str>>(6)
            .map(serde_json::from_str::<Cycle>)
            .transpose()?;
        if common::orun::work::reserved(edit.pos) || cycle.is_some_and(|c| !c.valid(edit.tile)) {
            return Err("invalid saved parcel surface".into());
        }
        s.cells.push((edit, cycle));
    }
    Ok(surfaces.into_values().collect())
}

pub(in crate::orun::ledger) fn cycle(
    tx: &mut Transaction<'_>,
    id: &str,
    p: Vec3<i32>,
) -> Result<Option<Cycle>> {
    if let Some(row) = tx.query_opt(
        "SELECT cycle::text FROM orun_parcel_cell WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4",
        &[&id, &p.x, &p.y, &p.z],
    )? {
        return Ok(row
            .get::<_, Option<&str>>(0)
            .map(serde_json::from_str)
            .transpose()?);
    }
    Ok(works::orders(tx, id, p, 0)?.pop().map(|(_, c)| c))
}

fn write(
    tx: &mut Transaction<'_>,
    id: &str,
    q: &View,
    edit: Edit,
    clock: Option<Cycle>,
) -> Result<()> {
    let p = edit.pos;
    if !q.area.covers(p) || clock.is_some_and(|c| !c.valid(edit.tile)) {
        return Err("invalid parcel clock or address".into());
    }
    let key = q.stamp.site.to_string();
    // Transfer any pre-upgrade manual cycle on the first local edit.
    tx.execute(
        "DELETE FROM orun_cycle WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4",
        &[&id, &p.x, &p.y, &p.z],
    )?;
    tx.query_one(
        "INSERT INTO orun_parcel_cell AS c(campaign,parcel,revision,x,y,z,tile,cycle)
         VALUES($1,$2::text::uuid,$3,$4,$5,$6,$7,$8::text::jsonb)
         ON CONFLICT(campaign,x,y,z) DO UPDATE SET
           revision=excluded.revision,tile=excluded.tile,cycle=excluded.cycle
         WHERE c.parcel=excluded.parcel AND c.revision<excluded.revision RETURNING revision",
        &[
            &id,
            &key,
            &q.stamp.revision,
            &p.x,
            &p.y,
            &p.z,
            &(edit.tile as i16),
            &clock.map(|c| serde_json::to_string(&c)).transpose()?,
        ],
    )?;
    Ok(())
}

pub(super) fn record(
    tx: &mut Transaction<'_>,
    id: &str,
    q: &View,
    edit: Edit,
    outcome: Outcome,
    now: i64,
    survey: &crate::orun::works::StationSurvey,
) -> Result<()> {
    let clock = match outcome {
        Outcome::Sawing => Some(Cycle::start(
            edit.tile,
            now,
            survey.get(&edit.pos).copied().unwrap_or(false),
        )),
        _ if edit.tile.growing() => Some(Cycle::start(edit.tile, now, false)),
        _ => None,
    };
    write(tx, id, q, edit, clock)?;
    // Private automatic orders have their own paid clocks in Shop. A
    // manual bench still changes rate when a roof goes up or comes down.
    for (&p, &sheltered) in survey {
        if p != edit.pos
            && q.area.covers(p)
            && works::installed(tx, id, p)? == Some(Tile::Bench)
            && let Some(c) = cycle(tx, id, p)?
            && c.sheltered != sheltered
        {
            write(
                tx,
                id,
                q,
                Edit {
                    pos: p,
                    tile: Tile::Bench,
                },
                Some(c.advance(now, sheltered)),
            )?;
        }
    }
    Ok(())
}
