//! A single water right on the existing Spring Cut wash. A race cuts on
//! measured throughput, including credited absence. The wheel never creates
//! a second water supply and never draws from a cistern.
use super::{Result, Site, Transaction, Uuid};
use crate::orun::ledger::wash;
use common_net::msg::orun::{
    mill::{Reach, WHEEL_UNITS},
    pump::Joint,
};
use rtsim::rule::orun::seam::Seam;

#[derive(Clone, Copy)]
pub(super) struct Gauge {
    pub reach: Reach,
    pub public_cut: Option<Uuid>,
    meter: i64,
}

impl Gauge {
    pub(super) fn remaining(self, end: i64) -> Result<u8> {
        let n = (end - self.meter).max(0);
        if n > i64::from(WHEEL_UNITS) {
            return Err("spring meter regressed behind a paid cut".into());
        }
        Ok(n as u8)
    }

    pub(super) fn target(self) -> Result<i64> {
        self.meter
            .checked_add(i64::from(WHEEL_UNITS))
            .ok_or_else(|| "spring meter exhausted".into())
    }
}

/// Test the two apertures with the same inlet. A dry cut can be dredged
/// before the sluice is restored. A bypass already taking all the flow
/// prevents an unproductive brush stroke from earning a second payment.
fn obstruction(mut j: Joint) -> bool {
    if !j.exposed || j.mineral == 0 {
        return false;
    }
    j.rinsed = true;
    let old = j.wash().through;
    j.mineral = 0;
    j.wash().through > old
}

pub(super) fn gauge(tx: &mut Transaction<'_>, id: &str, site: &Site) -> Result<Option<Gauge>> {
    let Some(row) = tx.query_opt(
        "SELECT r.intake,r.mill,r.farms,r.wheel=$3::text::uuid,w.spring_sill,c.river_end,
           NOT EXISTS(SELECT FROM orun_spring_relief a WHERE a.campaign=r.campaign AND \
         a.operation=c.operation)
           AND EXISTS(SELECT FROM orun_mill_lot l WHERE l.campaign=r.campaign AND l.town=r.farms
               AND l.keeper=$4::text::uuid AND NOT l.boards AND l.spent_by IS NULL),
           CASE WHEN c.keeper=$4::text::uuid THEN c.operation::text END,f.journey::text
         FROM orun_spring_route r JOIN orun_rooms w USING(campaign)
         LEFT JOIN orun_mill_cut c ON c.campaign=r.campaign AND c.site=r.wheel
         LEFT JOIN orun_spring_freight f ON f.campaign=r.campaign AND f.closed_ms IS NULL
         WHERE r.campaign=$1 AND $2 IN (r.intake,r.mill,r.farms)",
        &[&id, &site.town, &site.site, &Uuid::nil().to_string()],
    )?
    else {
        return Ok(None);
    };
    let joint = row
        .get::<_, Option<&str>>(4)
        .map(serde_json::from_str::<Seam>)
        .transpose()?
        .map(wash::view)
        .unwrap_or_default();
    let public_cut = row.get::<_, Option<&str>>(7).map(str::parse).transpose()?;
    let meter = i64::try_from(joint.rinsed_units)?;
    let end = row.get::<_, Option<i64>>(5);
    let caravan = row.get::<_, Option<&str>>(8).map(serde_json::from_str).transpose()?;
    let stopped = caravan.is_none() && joint.wash().through == 0 && end.is_some_and(|n| n > meter);
    let mut g = Gauge {
        public_cut,
        meter,
        reach: Reach {
            intake: row.get(0),
            mill: row.get(1),
            farms: row.get(2),
            wheel: row.get(3),
            through: joint.wash().through,
            mineral: joint.mineral,
            remaining: 0,
            bounty: false,
            offer: None,
            caravan,
            market: super::market::read(tx, id, public_cut, stopped)?,
        },
    };
    if let Some(end) = end {
        g.reach.remaining = g.remaining(end)?;
        g.reach.bounty = g.reach.remaining > 0 && obstruction(joint) && row.get(6);
    }
    Ok(Some(g))
}

/// The public maintenance writer already holds the exclusive world lease.
/// The farm pays in its own locker. No material moves between towns here.
pub(in crate::orun::ledger) fn settle(
    tx: &mut Transaction<'_>,
    id: &str,
    actor: Uuid,
    revision: i64,
    before: Joint,
) -> Result<bool> {
    if !obstruction(before) {
        return Ok(false);
    }
    let public = Uuid::nil().to_string();
    let Some(row) = tx.query_opt(
        "SELECT r.farms,c.operation::text FROM orun_spring_route r
         JOIN orun_mill_cut c ON c.campaign=r.campaign AND c.site=r.wheel
         JOIN orun_mill_bin b ON b.campaign=r.campaign AND b.town=r.farms AND \
         b.keeper=$3::text::uuid
         WHERE r.campaign=$1 AND c.river_end>$2
           AND NOT EXISTS(SELECT FROM orun_spring_relief a WHERE a.campaign=r.campaign AND \
         a.operation=c.operation)
         FOR UPDATE OF c,b",
        &[&id, &i64::try_from(before.rinsed_units)?, &public],
    )?
    else {
        return Ok(false);
    };
    let farms: i32 = row.get(0);
    let op: &str = row.get(1);
    let Some(log) = tx.query_opt(
        "SELECT lot::text FROM orun_mill_lot WHERE campaign=$1 AND town=$2 AND \
         keeper=$3::text::uuid
         AND NOT boards AND spent_by IS NULL ORDER BY lot LIMIT 1 FOR UPDATE",
        &[&id, &farms, &public],
    )?
    else {
        return Ok(false);
    };
    let lot: &str = log.get(0);
    let player = actor.to_string();
    tx.execute(
        "INSERT INTO orun_mill_bin(campaign,town,keeper) VALUES($1,$2,$3::text::uuid)
                ON CONFLICT DO NOTHING",
        &[&id, &farms, &player],
    )?;
    tx.query_one(
        "UPDATE orun_mill_lot SET keeper=$4::text::uuid
                  WHERE campaign=$1 AND lot=$2::text::uuid AND keeper=$3::text::uuid
                  AND spent_by IS NULL RETURNING lot::text",
        &[&id, &lot, &public, &player],
    )?;
    tx.execute(
        "UPDATE orun_mill_bin SET revision=revision+1 WHERE campaign=$1 AND town=$2
                AND keeper IN ($3::text::uuid,$4::text::uuid)",
        &[&id, &farms, &public, &player],
    )?;
    tx.execute(
        "INSERT INTO orun_spring_relief(campaign,operation,revision,keeper,lot,town)
         VALUES($1,$2::text::uuid,$3,$4::text::uuid,$5::text::uuid,$6)",
        &[&id, &op, &revision, &player, &lot, &farms],
    )?;
    Ok(true)
}

pub(in crate::orun::ledger) fn wheel(
    tx: &mut Transaction<'_>,
    id: &str,
) -> Result<Option<common_net::msg::orun::pump::RiverSaw>> {
    tx.query_opt(
        "SELECT s.x,s.y,s.z,c.river_end,f.journey::text,b.x,b.y,b.z FROM orun_spring_route r
        JOIN orun_mill_site b ON b.campaign=r.campaign AND b.site=r.outfall
        JOIN orun_mill_site s ON s.campaign=r.campaign AND s.site=r.wheel
        LEFT JOIN orun_mill_cut c ON c.campaign=s.campaign AND c.site=s.site
        LEFT JOIN orun_spring_freight f ON f.campaign=r.campaign AND f.closed_ms IS NULL
        WHERE r.campaign=$1",
        &[&id],
    )?
    .map(|row| {
        Ok(common_net::msg::orun::pump::RiverSaw {
            pos: vek::Vec3::new(row.get(0), row.get(1), row.get(2)),
            outfall: vek::Vec3::new(row.get(5), row.get(6), row.get(7)),
            caravan: row
                .get::<_, Option<&str>>(4)
                .map(serde_json::from_str)
                .transpose()?,
            end: row
                .get::<_, Option<i64>>(3)
                .map(u64::try_from)
                .transpose()?,
        })
    })
    .transpose()
}
