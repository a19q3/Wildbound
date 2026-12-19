//! The farm buys a public wheel batch or an emergency pair upstream.
//! Reservation, both physical handoffs and the recovery cursor use the
//! same fenced transaction as the saw command or the world heartbeat.
use super::{Change, Quote, Result, Site, Status, Tile, Transaction, Uuid, Vec3, Visit, works};
use common::orun::crew::{
    LoadAxis, at_rack,
    caravan::{Leg, Price, Run, Trail},
};
use common_net::msg::orun::{mill::{Demand, Offer, Reach}, pump::PackRoad};
use rtsim::rule::orun::caravan::{Proposal, Step, served};

mod road;

const LOADING_MS: i64 = 60_000;

pub(super) fn offer(
    tx: &mut Transaction<'_>,
    id: &str,
    reach: Reach,
    demand: Demand,
    price: Price,
    farm: Vec3<i32>,
) -> Result<Option<Offer>> {
    let pair = reach.market.mill_pair.map(|p| p.to_string());
    let supplier = if pair.is_some() {
        reach.mill
    } else {
        reach.intake
    };
    let sources = tx.query(
        "SELECT s.site::text,s.revision,b.revision,s.x,s.y,s.z,goods.lot::text
         FROM orun_mill_site s JOIN orun_mill_bin b USING(campaign,town)
         JOIN orun_spring_route r USING(campaign)
         CROSS JOIN LATERAL (
            SELECT l.lot FROM orun_mill_lot l WHERE l.campaign=s.campaign
            AND l.town=s.town AND l.keeper=b.keeper AND l.boards AND l.spent_by IS NULL
            AND ($8::text IS NULL OR l.lot=$8::text::uuid) ORDER BY l.lot LIMIT 1
         ) goods
         WHERE s.campaign=$1 AND s.town=$2 AND b.keeper=$3::text::uuid
           AND s.collection AND s.commissioning AND s.contribution
           AND ($8::text IS NULL OR s.site=r.wheel)
           AND NOT EXISTS (SELECT FROM orun_spring_sale WHERE campaign=$1
              AND demand=$4::text::uuid)
         ORDER BY abs(s.x-$5)+abs(s.y-$6)+abs(s.z-$7),s.site",
        &[
            &id,
            &supplier,
            &Uuid::nil().to_string(),
            &demand.receipt().to_string(),
            &farm.x,
            &farm.y,
            &farm.z,
            &pair,
        ],
    )?;
    for r in sources {
        let bench = Vec3::new(r.get(3), r.get(4), r.get(5));
        if !served(farm, bench) || works::installed(tx, id, bench)? != Some(Tile::Bench) {
            continue;
        }
        return Ok(Some(Offer {
            demand,
            price,
            source: r.get::<_, &str>(0).parse()?,
            boards: r.get::<_, &str>(6).parse()?,
            source_revision: r.get(1),
            bin: r.get(2),
        }));
    }
    Ok(None)
}

fn touch(tx: &mut Transaction<'_>, id: &str, town: i32) -> Result<()> {
    tx.query_one(
        "UPDATE orun_mill_bin SET revision=revision+1
        WHERE campaign=$1 AND town=$2 AND keeper=$3::text::uuid RETURNING revision",
        &[&id, &town, &Uuid::nil().to_string()],
    )?;
    Ok(())
}

impl Site {
    pub(super) fn charter(
        &self,
        tx: &mut Transaction<'_>,
        id: &str,
        v: Visit,
        q: Quote,
        accepted: Offer,
        op: &str,
        cost: &mut Change,
    ) -> Result<Status> {
        let Some(reach) = q.reach.filter(|r| r.offer == Some(accepted)) else {
            return Ok(Status::Changed);
        };
        let logs = accepted.price.logs();
        let from_wheel = reach.market.mill_pair.is_some();
        let supplier = if from_wheel { reach.mill } else { reach.intake };
        if v.request.private
            || self.town != reach.farms
            || q.logs < i64::from(logs) + reach.market.reserve()
            || q.boards != 0
        {
            return Ok(Status::Changed);
        }
        let public = Uuid::nil().to_string();
        let Some(r) = tx.query_opt(
            "SELECT s.x,s.y,s.z,d.pack_animal::text,r.wheel::text,w.pulse_ms,w.revision
             FROM orun_spring_route r JOIN orun_rooms w USING(campaign)
             JOIN orun_settlement d ON d.campaign=r.campaign AND d.town=r.farms
             JOIN orun_mill_site s ON s.campaign=r.campaign AND s.town=$6
             JOIN orun_mill_bin b ON b.campaign=r.campaign AND b.town=s.town
             WHERE r.campaign=$1 AND b.keeper=$2::text::uuid AND s.site=$3::text::uuid
             AND s.revision=$4 AND b.revision=$5 AND s.commissioning AND s.collection AND \
             s.contribution
             FOR UPDATE OF s,b",
            &[
                &id,
                &public,
                &accepted.source.to_string(),
                &accepted.source_revision,
                &accepted.bin,
                &supplier,
            ],
        )?
        else {
            return Ok(Status::Changed);
        };
        let run = Run {
            order: op.parse()?,
            carrier: r.get::<_, &str>(3).parse()?,
            actor: v.actor,
            farm: v.request.pos,
            pickup: Vec3::new(r.get(0), r.get(1), r.get(2)),
            from_wheel,
            boards: accepted.boards,
            feet: None,
            leg: Leg::Payment,
            price: accepted.price,
            cursor: 0,
            axis: LoadAxis::Free,
            surveyed: r.get(6),
            trail: Trail::Clear,
        };
        let a = self.spend(tx, id, op, false)?;
        let b = (logs >= 2)
            .then(|| self.spend(tx, id, op, false))
            .transpose()?;
        let c = (logs == 3)
            .then(|| self.spend(tx, id, op, false))
            .transpose()?;
        let pair = accepted.boards.to_string();
        tx.query_one(
            "UPDATE orun_mill_lot SET spent_by=$4::text::uuid
             WHERE campaign=$1 AND town=$2 AND keeper=$3::text::uuid AND boards
               AND lot=$5::text::uuid AND spent_by IS NULL RETURNING 1",
            &[&id, &supplier, &public, &op, &pair],
        )?;
        tx.execute(
            "INSERT INTO orun_spring_freight
            (campaign,operation,demand,wheel,intake,farms,source,destination,
             log_a,log_b,log_c,boards,journey,booked_ms,step_ms,supplier) VALUES
            ($1,$2::text::uuid,$3::text::uuid,$4::text::uuid,$5,$6,$7::text::uuid,$8::text::uuid,
             \
             $9::text::uuid,$10::text::uuid,$11::text::uuid,$12::text::uuid,$13::text::jsonb,$14,\
             $14,$15)",
            &[
                &id,
                &op,
                &accepted.demand.receipt().to_string(),
                &r.get::<_, &str>(4),
                &reach.intake,
                &self.town,
                &accepted.source.to_string(),
                &self.site,
                &a,
                &b,
                &c,
                &pair,
                &serde_json::to_string(&run)?,
                &r.get::<_, i64>(5),
                &supplier,
            ],
        )?;
        touch(tx, id, self.town)?;
        touch(tx, id, supplier)?;
        cost.lot = Some(pair);
        cost.log = -i16::from(logs);
        Ok(Status::Chartered)
    }
}

pub(super) fn recall(
    tx: &mut Transaction<'_>,
    id: &str,
    v: Visit,
    q: Quote,
    order: Uuid,
) -> Result<Status> {
    let Some(mut run) = q.reach.and_then(|r| r.caravan) else {
        return Ok(Status::Changed);
    };
    if v.request.private || run.order != order || !run.may_recall(v.actor, v.request.pos) {
        return Ok(Status::Changed);
    }
    road::cancel(tx, id, &mut run)?;
    run.leg = Leg::Recall;
    tx.query_one(
        "UPDATE orun_spring_freight SET journey=$3::text::jsonb WHERE campaign=$1
         AND operation=$2::text::uuid AND closed_ms IS NULL AND traded_ms IS NULL RETURNING 1",
        &[&id, &order.to_string(), &serde_json::to_string(&run)?],
    )?;
    Ok(Status::Returning)
}

/// Reassign only the sealed lots named by this receipt. A sale or recall
/// never creates a replacement piece or spends a newly donated log.
fn release(
    tx: &mut Transaction<'_>,
    id: &str,
    op: &str,
    payment: Option<Price>,
    from: i32,
    to: i32,
) -> Result<()> {
    let boards = payment.is_none();
    let changed = tx.execute(
        "UPDATE orun_mill_lot l SET spent_by=NULL,town=$4 FROM orun_spring_freight f
         WHERE l.campaign=$1 AND l.town=$2 AND l.boards=$3 AND l.keeper=$5::text::uuid
         AND f.campaign=l.campaign AND l.spent_by=f.operation AND f.operation=$6::text::uuid
         AND (CASE WHEN $3 THEN l.lot=f.boards ELSE l.lot IN(f.log_a,f.log_b,f.log_c) END)",
        &[&id, &from, &boards, &to, &Uuid::nil().to_string(), &op],
    )?;
    if changed != payment.map_or(1, |price| u64::from(price.logs())) {
        return Err("missing sealed caravan cargo".into());
    }
    touch(tx, id, to)
}

pub(in crate::orun::ledger) fn advance(
    tx: &mut Transaction<'_>,
    id: &str,
    ms: i64,
    revision: i64,
    proposal: Proposal,
) -> Result<Option<(Run, PackRoad)>> {
    let op = proposal.run.order.to_string();
    if revision != proposal.revision {
        return Ok(None);
    }
    let Some(row) = tx.query_opt(
        "SELECT f.journey::text, f.supplier,f.farms,f.booked_ms,
           a.commissioning AND a.collection AND a.contribution AND
           b.commissioning AND b.collection AND b.contribution,f.demand::text,f.boards::text
         FROM orun_spring_freight f
         JOIN orun_mill_site a ON a.campaign=f.campaign AND a.site=f.source
         JOIN orun_mill_site b ON b.campaign=f.campaign AND b.site=f.destination
         WHERE f.campaign=$1 AND f.operation=$2::text::uuid AND f.closed_ms IS NULL
           AND f.step_ms+900 <= $3 FOR UPDATE OF f FOR SHARE OF a,b",
        &[&id, &op, &ms],
    )?
    else {
        return Ok(None);
    };
    let mut run: Run = serde_json::from_str(row.get(0))?;
    if run != proposal.run {
        return Ok(None);
    }
    let supplier: i32 = row.get(1);
    let farms: i32 = row.get(2);
    let due = ms - row.get::<_, i64>(3) >= LOADING_MS;
    let mut close = false;
    let mut road = None;
    if run.leg == Leg::Payment && (!row.get::<_, bool>(4) || run.feet.is_none() && due) {
        // An issued cargo has to walk back. An unclaimed load is still at the rack.
        road::cancel(tx, id, &mut run)?;
        run.leg = Leg::Recall;
    } else if run.leg == Leg::Recall && run.feet.is_none() {
        close = true;
    } else {
        road::observe(tx, id, &mut run, &proposal, row.get(5))?;
        match proposal.step {
            Step::Hold | Step::Broken | Step::Turn(_) => {},
            Step::Walk(p) => {
                let valid = run.feet.map_or_else(
                    || at_rack(p, run.farm),
                    |f| f.x.abs_diff(p.x) + f.y.abs_diff(p.y) == 1 && f.z.abs_diff(p.z) <= 1,
                );
                if !valid {
                    return Err("invalid caravan edge".into());
                }
                run.axis = LoadAxis::along(run.feet.unwrap_or(run.farm), p);
                run.feet = Some(p);
                road = proposal.after_walk().and_then(PackRoad::from_path);
                run.cursor = run
                    .cursor
                    .checked_add(1)
                    .ok_or("caravan cursor exhausted")?;
            },
            Step::Handoff => {
                let Some(feet) = run.feet.filter(|&p| at_rack(p, run.destination())) else {
                    return Err("caravan is away from the receiving rack".into());
                };
                match run.leg {
                    Leg::Payment => {
                        release(tx, id, &op, Some(run.price), farms, supplier)?;
                        run.axis = LoadAxis::along(run.pickup, feet);
                        run.leg = Leg::Boards;
                    },
                    Leg::Boards => {
                        release(tx, id, &op, None, supplier, farms)?;
                        super::market::deliver(tx, id, row.get(5), &op, row.get(6), run.price)?;
                        close = true;
                    },
                    Leg::Recall => close = true,
                }
            },
        }
    }
    if run.leg == Leg::Recall && (close || run.feet.is_none()) {
        release(tx, id, &op, None, supplier, supplier)?;
        release(tx, id, &op, Some(run.price), farms, farms)?;
        close = true;
    }
    tx.query_one(
        "UPDATE orun_spring_freight SET journey=$3::text::jsonb,step_ms=$4,
         loaded_ms=COALESCE(loaded_ms,CASE WHEN $5 THEN $4::bigint END),
         traded_ms=COALESCE(traded_ms,CASE WHEN $6 THEN $4::bigint END),
         closed_ms=CASE WHEN $7 THEN $4::bigint END
         WHERE campaign=$1 AND operation=$2::text::uuid AND closed_ms IS NULL RETURNING 1",
        &[
            &id,
            &op,
            &serde_json::to_string(&run)?,
            &ms,
            &run.feet.is_some(),
            &(run.leg == Leg::Boards),
            &close,
        ],
    )?;
    Ok(road.map(|path| (run, path)))
}
