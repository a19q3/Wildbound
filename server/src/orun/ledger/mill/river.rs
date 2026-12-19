//! A single water right on the existing Spring Cut wash. A race cuts on
//! measured throughput, including credited absence. The wheel never creates
//! a second water supply and never draws from a cistern.
use super::{Result, Site, Transaction, Uuid};
use crate::orun::ledger::wash;
use common_net::msg::orun::{
    mill::{Reach, WHEEL_UNITS},
    pump::{FarmNotice, HandDrive, Joint, RiverSaw},
};
use rtsim::rule::orun::seam::Seam;

#[derive(Clone, Copy)]
pub(super) struct Gauge {
    pub reach: Reach,
    pub purchase: Option<common_net::msg::orun::mill::Demand>,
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
    Ok(read(tx, id, Some(site))?.map(|(g, _)| g))
}

pub(in crate::orun::ledger) fn wheel(
    tx: &mut Transaction<'_>,
    id: &str,
) -> Result<Option<RiverSaw>> {
    Ok(read(tx, id, None)?.map(|(_, view)| view))
}

// One reading for the three counters and the district journal. Only a
// counter adds the authority to accept a particular offer.
fn read(
    tx: &mut Transaction<'_>,
    id: &str,
    site: Option<&Site>,
) -> Result<Option<(Gauge, RiverSaw)>> {
    let Some(row) = tx.query_opt(
        "SELECT r.intake,r.mill,r.farms,r.wheel IS NOT DISTINCT FROM \
         $3::text::uuid,w.spring_sill,CASE WHEN c.cycle IS NULL THEN c.river_end END,
           NOT EXISTS(SELECT FROM orun_spring_relief a WHERE a.campaign=r.campaign AND \
         a.operation=c.operation)
           AND EXISTS(SELECT FROM orun_mill_lot l WHERE l.campaign=r.campaign AND l.town=r.farms
               AND l.keeper=$4::text::uuid AND NOT l.boards AND l.spent_by IS NULL),
           CASE WHEN c.keeper=$4::text::uuid THEN c.operation::text END,f.journey::text,
           s.x,s.y,s.z,b.x,b.y,b.z,s.collection,
           b.commissioning AND b.collection AND b.contribution,c.stopped_at,c.cycle::text
         FROM orun_spring_route r JOIN orun_rooms w USING(campaign)
         JOIN orun_mill_site s ON s.campaign=r.campaign AND s.site=r.wheel
         JOIN orun_mill_site b ON b.campaign=r.campaign AND b.site=r.outfall
         LEFT JOIN orun_mill_cut c ON c.campaign=r.campaign AND c.site=r.wheel
         LEFT JOIN orun_spring_freight f ON f.campaign=r.campaign AND f.closed_ms IS NULL
         WHERE r.campaign=$1 AND ($2::integer IS NULL OR $2 IN (r.intake,r.mill,r.farms))",
        &[
            &id,
            &site.map(|s| s.town),
            &site.map(|s| &s.site),
            &Uuid::nil().to_string(),
        ],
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
    let caravan = row
        .get::<_, Option<&str>>(8)
        .map(serde_json::from_str)
        .transpose()?;
    let hand = if let Some(stop) = row.get::<_,Option<i64>>(17) {
        let cycle = super::saw::read(row.get(18))?;
        let left = cycle.left_ms(super::saw::now(tx)?);
        Some(HandDrive {
            quarter: u8::try_from(stop % 4)?,
            seconds: u8::try_from((left + 999) / 1000)?,
            sheltered: cycle.sheltered,
        })
    } else {
        None
    };
    let stalled = joint.wash().through == 0 && end.is_some_and(|n| n > meter);
    let (market, purchase) = super::market::read(tx, id, public_cut, stalled, caravan.is_some())?;
    let mut g = Gauge {
        purchase,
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
            market,
        },
    };
    if let Some(end) = end {
        g.reach.remaining = g.remaining(end)?;
        g.reach.bounty = g.reach.remaining > 0 && obstruction(joint) && row.get(6);
    }
    let notice = if caravan.is_some() {
        None
    } else if public_cut.is_some() && let Some(drive) = hand && row.get(15) {
        Some(if drive.seconds == 0 { FarmNotice::Collect } else { FarmNotice::HandSaw })
    } else if public_cut.is_some() && end.is_some_and(|n| n <= meter) && row.get(15) {
        Some(FarmNotice::Collect)
    } else if let Some(price) = market.bid
        && row.get(16)
    {
        let missing = u8::try_from(market.shortfall())?;
        Some(match market.arch {
            Some(common_net::msg::orun::mill::ArchStock::Refill(fitted)) =>
                FarmNotice::Restock { fitted, price, missing },
            _ => FarmNotice::Purchase { price, missing, mill_pair: market.mill_pair },
        })
    } else {
        None
    };
    let view = RiverSaw {
        pos: vek::Vec3::new(row.get(9), row.get(10), row.get(11)),
        outfall: vek::Vec3::new(row.get(12), row.get(13), row.get(14)),
        caravan,
        road: None,
        end: end.map(u64::try_from).transpose()?,
        hand,
        notice,
    };
    Ok(Some((g, view)))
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
         WHERE r.campaign=$1 AND c.river_end>$2 AND c.cycle IS NULL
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
