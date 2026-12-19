//! Settlement jobs use a shared writer guard, one site and one bin.
//! Parcel work publishes its own projection independently of the public stock.
pub(super) mod surface;
pub(in crate::orun) use surface::Surface;
pub(in crate::orun::ledger) mod arch;
mod commission;
pub(super) mod saw;
mod market;
pub(in crate::orun::ledger) mod caravan;
pub(in crate::orun::ledger) mod river;
mod grove;
mod pact;
mod cargo;
mod land;
use super::{Ledger, Result, record_edit, snapshot, tank, works};
use common::{
    orun::{
        Snapshot,
        work::{Bill, Cycle, Tile},
    },
    uuid::Uuid,
};
use common_net::msg::orun::mill::{Action, Quote, Rack, Reply, Request, Result as Status, Stamp};
pub(in crate::orun) use land::{intersects,pulse};
use postgres::{Client, Transaction};
use vek::Vec3;

#[derive(Clone, Copy)]
pub(in crate::orun) struct Visit {
    pub actor: Uuid,
    pub tile: Tile,
    pub clock: i64,
    pub request: Request,
    pub sheltered: bool,
    pub denial: Option<Status>,
}

pub(in crate::orun) type Response = (Reply, Option<Snapshot>, Option<Surface>);

pub(super) fn registered(tx: &mut Transaction<'_>, id: &str, p: Vec3<i32>) -> Result<bool> {
    if tx
        .query_opt(
            "SELECT 1 FROM orun_timber_plot WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4 FOR SHARE",
            &[&id, &p.x, &p.y, &p.z],
        )?
        .is_some()
    {
        return Ok(true);
    }
    Ok(tx
        .query_opt(
            "SELECT 1 FROM orun_mill_site s WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4
         AND NOT EXISTS (SELECT FROM orun_cycle WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4)
         FOR SHARE OF s",
            &[&id, &p.x, &p.y, &p.z],
        )?
        .is_some())
}

impl Ledger {
    #[cfg(test)]
    pub(in crate::orun) fn mill(&mut self, visit: Visit) -> Result<Response> {
        self.mill_surveyed(visit, &Default::default())
    }

    pub(in crate::orun) fn surfaces(&mut self) -> Result<Vec<Surface>> {
        surface::load(&mut self.db, &self.id, None)
    }

    pub(in crate::orun) fn mill_surveyed(
        &mut self,
        visit: Visit,
        survey: &crate::orun::works::StationSurvey,
    ) -> Result<Response> {
        let Some(h) = self.home.as_ref().filter(|h| h.always_on) else {
            return Ok((visit.request.reply(Status::Unavailable), None, None));
        };
        execute(
            &mut self.db,
            &self.id,
            h.instance,
            h.generation,
            visit,
            self.builder.is_some(),
            survey,
        )
    }
}

struct Site {
    site: String,
    town: i32,
    keeper: String,
    outlet: Option<Uuid>,
    revision: i64,
    open: bool,
    collect: bool,
    contribute: bool,
    draws: i32,
    floor: i32,
}

impl Site {
    fn read(tx: &mut Transaction<'_>, id: &str, v: Visit) -> Result<Option<Self>> {
        let p = v.request.pos;
        let select = "SELECT site::text,town,revision,commissioning,collection,contribution,
            outlet::text,CASE WHEN draw_until <= clock_timestamp() THEN 0 ELSE draws END,
            reserve FROM orun_mill_site
            WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4";
        let sql = if v.request.action == Action::Inspect {
            select.to_string()
        } else {
            format!("{select} FOR UPDATE")
        };
        let Some(row) = tx.query_opt(&sql, &[&id, &p.x, &p.y, &p.z])? else {
            return Ok(None);
        };
        Ok(Some(Self {
            site: row.get(0),
            town: row.get(1),
            revision: row.get(2),
            open: row.get(3),
            collect: row.get(4),
            contribute: row.get(5),
            outlet: row.get::<_, Option<&str>>(6).map(str::parse).transpose()?,
            draws: row.get(7),
            floor: row.get(8),
            keeper: if v.request.private {
                v.actor
            } else {
                Uuid::nil()
            }
            .to_string(),
        }))
    }

    fn quote(&self, tx: &mut Transaction<'_>, id: &str, v: Visit) -> Result<Quote> {
        let args: &[&(dyn postgres::types::ToSql + Sync)] = &[&id, &self.town, &self.keeper];
        let mut bin = "SELECT revision,allowance FROM orun_mill_bin
            WHERE campaign=$1 AND town=$2 AND keeper=$3::text::uuid"
            .to_owned();
        if v.request.action != Action::Inspect {
            bin.push_str(" FOR UPDATE");
        }
        let grant = tx.query_opt(&bin, args)?;
        let stock = tx.query_one(
            "SELECT count(*) FILTER(WHERE NOT boards), count(*) FILTER(WHERE boards)
             FROM orun_mill_lot WHERE campaign=$1 AND town=$2 AND keeper=$3::text::uuid AND \
             spent_by IS NULL",
            args,
        )?;
        let mut gauge = river::gauge(tx, id, self)?;
        let cut = tx.query_opt(
            "SELECT keeper::text,cycle::text,river_end,operation::text
             FROM orun_mill_cut WHERE campaign=$1 AND site=$2::text::uuid",
            &[&id, &self.site],
        )?;
        let rack = match cut.as_ref() {
            None => Rack::Empty,
            Some(row) if row.get::<_, &str>(0) != self.keeper => Rack::Reserved,
            Some(row) if let Some(data) = row.get::<_,Option<&str>>(1) => {
                let ms = saw::read(data)?.left_ms(saw::now(tx)?);
                if ms == 0 {
                    Rack::Ready
                } else if row.get::<_, Option<i64>>(2).is_some() {
                    Rack::Finishing(ms)
                } else {
                    Rack::Cutting(ms)
                }
            },
            Some(row) => {
                let gauge = gauge.ok_or("missing river gauge for paid cut")?;
                match gauge.remaining(row.get(2))? {
                    0 => Rack::Ready,
                    left => Rack::River { cut: row.get::<_,&str>(3).parse()?, left },
                }
            },
        };
        let logs = stock.get(0);
        let pairs = stock.get(1);
        let revision = grant.as_ref().map_or(-1, |r| r.get(0));
        let arch = if self.open && self.contribute && v.tile == Tile::Bench {
            arch::offer(tx, id, v)?
        } else {
            None
        };
        let crossing = arch.map(|a| a.crossing);
        let trading = v.tile == Tile::Bench && self.open && self.collect && self.contribute;
        let inbound = gauge.is_some_and(|g| {
            g.reach.caravan.is_some_and(|run| {
                let supplier = if run.from_wheel { g.reach.mill } else { g.reach.intake };
                g.reach.farms == self.town || (supplier == self.town
                    && run.leg == common::orun::crew::caravan::Leg::Payment)
            })
        });
        let farm = gauge.filter(|g| self.town == g.reach.farms &&
            (g.reach.market.bid.is_some() || matches!(g.reach.market.arch,
                Some(common_net::msg::orun::mill::ArchStock::Hauling))));
        let urgent = farm.and_then(|g| market::request(g.reach, g.purchase));
        if trading && !v.request.private && let Some(g) = &mut gauge
            && let Some(common_net::msg::orun::mill::Need::RiverBoards { demand, price }) = urgent
            && (g.reach.market.mill_pair.is_some() || g.reach.market.intake_pairs > 0)
        {
            g.reach.offer = caravan::offer(tx, id, g.reach, demand, price, v.request.pos)?;
        }
        let commission = if !trading || inbound || (farm.is_some() && urgent.is_none()) {
            None
        } else if v.request.private {
            self.commission(tx, id, matches!(v.request.action, Action::Fulfil(_)), crossing, urgent)?
        } else {
            Self::solicit(logs, pairs, revision, crossing, urgent)
        };
        Ok(Quote {
            stamp: Stamp {
                site: self.site.parse()?,
                revision: self.revision,
                bin: revision,
                outlet: self.outlet,
                sheltered: v.sheltered,
                survey: None,
                grant: None,
            },
            town: self.town,
            logs,
            boards: 2 * pairs,
            allowance: grant.map_or(0, |r| r.get(1)),
            water: self.draws,
            floor: self.floor,
            rack,
            open: self.open,
            collect: self.collect,
            contribute: self.contribute,
            grove: None,
            commission,
            arch: arch.filter(|_| !v.request.private),
            reach: gauge.map(|g| g.reach),
        })
    }
}

#[derive(Default)]
struct Change {
    lot: Option<String>,
    log: i16,
    board: i16,
    water: i16,
    common: Option<i64>,
}

impl Site {
    fn spend(&self, tx: &mut Transaction<'_>, id: &str, op: &str, boards: bool) -> Result<String> {
        let row = tx.query_one(
            "UPDATE orun_mill_lot SET spent_by=$5::text::uuid WHERE campaign=$1 AND lot=(
            SELECT lot FROM orun_mill_lot WHERE campaign=$1 AND town=$2 AND keeper=$3::text::uuid
              AND boards=$4 AND spent_by IS NULL ORDER BY lot LIMIT 1 FOR UPDATE)
            AND spent_by IS NULL RETURNING lot::text",
            &[&id, &self.town, &self.keeper, &boards, &op],
        )?;
        Ok(row.get(0))
    }

    fn execute(
        &self,
        tx: &mut Transaction<'_>,
        id: &str,
        v: Visit,
        q: Quote,
        op: &str,
        held: bool,
        cost: &mut Change,
        bag: Option<&mut cargo::Stage<'_>>,
    ) -> Result<Status> {
        use Action::*;
        let req = v.request;
        let common = if req.action.uses_common_store() {
            Some(snapshot(tx, id)?)
        } else {
            None
        };
        let mut water = None;
        let mut river_batch = None;
        let result = match req.action {
            Inspect => return Ok(Status::Quoted),
            Charter(offer) => return self.charter(tx, id, v, q, offer, op, cost),
            TurnBack(order) => return caravan::recall(tx, id, v, q, order),
            Fulfil(order) => self.supply(tx, id, q, order, op, cost)?,
            Repair(permit) => self.dispatch(tx, id, v, q, permit, op, cost)?,
            RecallArch(order) => return self.recall(tx, id, v, order),
            Register | Harvest | ToggleShare | SignRiver(_) | Land(_) => return Ok(Status::Changed),
            Stow(..) | Pack(..) => {
                let status = self.cargo(tx, id, req, q, op, cost, bag.ok_or("missing bag writer")?)?;
                if !matches!(status, Status::Packed(_) | Status::Stowed(_)) {
                    return Ok(status);
                }
                status
            },
            Stock => {
                if !q.open {
                    return Ok(Status::Closed);
                }
                if q.allowance < 1 {
                    return Ok(Status::NoAllowance);
                }
                let s = common.unwrap();
                if s.joinery.reserves.spendable(Bill::available(s, held)).logs < 1 {
                    return Ok(Status::NeedLog);
                }
                cost.log = 1;
                Status::Stocked
            },
            FinishByHand(hand) => {
                if !q.open || !q.collect {
                    return Ok(Status::Closed);
                }
                if q.hand_cut() != Some(hand) {
                    return Ok(Status::Changed);
                }
                self.uncouple(tx, id, op, hand)?;
                Status::Uncoupled
            },
            Cut | Power | RiverCut => {
                if !q.open {
                    return Ok(Status::Closed);
                }
                if q.rack != Rack::Empty {
                    return Ok(Status::Reserved);
                }
                if q.logs < 1 {
                    return Ok(Status::NeedLog);
                }
                let mut cycle = Cycle::start(Tile::Bench, 0, v.sheltered);
                let target = if req.action == RiverCut {
                    let Some(g) = river::gauge(tx, id, self)?.filter(|g| g.reach.wheel && g.reach.through > 0)
                    else { return Ok(Status::NoHead) };
                    Some(g.target()?)
                } else {
                    None
                };
                if req.action == Power {
                    let Some(mut t) = common.unwrap().tank.filter(|t| {
                        Some(t.id) == self.outlet
                            && t.plan.saw() == req.pos
                            && v.sheltered
                            && self.draws > 0
                            && i32::from(t.water) > self.floor
                    }) else {
                        return Ok(Status::NoHead);
                    };
                    // The draw may expire while waiting on a busy bin. Claim
                    // it only after all locks and before spending a log.
                    if tx.execute(
                        "UPDATE orun_mill_site SET draws=draws-1 WHERE campaign=$1
                         AND site=$2::text::uuid AND draws>0
                         AND (draw_until IS NULL OR draw_until>clock_timestamp())",
                        &[&id, &self.site],
                    )? != 1
                    {
                        return Ok(Status::NoHead);
                    }
                    t.water -= 1;
                    t.milled = t.milled.checked_add(1).ok_or("mill meter exhausted")?;
                    cycle.mill = Some(t.plan.turn);
                    water = Some(t);
                    cost.water = -1;
                }
                cost.lot = Some(self.spend(tx, id, op, false)?);
                cost.log = -1;
                let timed = if target.is_none() {
                    cycle.at = saw::now(tx)?;
                    Some(serde_json::to_string(&cycle)?)
                } else { None };
                tx.execute(
                    "INSERT INTO orun_mill_cut(campaign,site,town,keeper,operation,cycle,river_end)
                    VALUES($1,$2::text::uuid,$3,$4::text::uuid,$5::text::uuid,$6::text::jsonb,$7)",
                    &[&id, &self.site, &self.town, &self.keeper, &op, &timed, &target],
                )?;
                if target.is_some() {
                    Status::Flowing
                } else if water.is_some() {
                    Status::Powered
                } else {
                    Status::Started
                }
            },
            Collect => {
                if !q.collect {
                    return Ok(Status::Closed);
                }
                match q.rack {
                    Rack::Cutting(_) | Rack::River { .. } | Rack::Finishing(_) => return Ok(Status::Working),
                    Rack::Reserved => return Ok(Status::Reserved),
                    Rack::Empty => return Ok(Status::Changed),
                    Rack::Ready => {},
                }
                // Site::read holds the site row through collection. A
                // resurvey or handoff cannot replace the quoted ready cut.
                let row = tx.query_one(
                    "DELETE FROM orun_mill_cut WHERE campaign=$1 AND site=$2::text::uuid
                    AND town=$3 AND keeper=$4::text::uuid
                    RETURNING operation::text,river_end IS NOT NULL",
                    &[&id, &self.site, &self.town, &self.keeper],
                )?;
                if !req.private && row.get::<_, bool>(1) {
                    river_batch = Some(row.get::<_, String>(0));
                }
                cost.lot = Some(row.get(0));
                cost.board = 2;
                Status::Delivered
            },
            Contribute => {
                if !q.contribute {
                    return Ok(Status::Closed);
                }
                if q.boards < 2 {
                    return Ok(Status::NeedBoards);
                }
                cost.lot = Some(self.spend(tx, id, op, true)?);
                cost.board = -2;
                Status::Contributed
            },
        };
        if matches!(req.action, Stock | Collect | Stow(_, _, None)) {
            let parent = if req.action == Collect {
                let cut = cost.lot.as_deref().ok_or("missing paid cut")?;
                Some(tx.query_one(
                    "SELECT lot::text FROM orun_mill_receipt WHERE campaign=$1
                     AND operation=$2::text::uuid AND log_delta=-1",
                    &[&id, &cut],
                )?.get::<_,String>(0))
            } else {
                None
            };
            tx.execute(
                "INSERT INTO orun_mill_lot(campaign,town,keeper,lot,boards,origin,entered,cut_from)
                VALUES($1,$2,$3::text::uuid,$4::text::uuid,$5,$4::text::uuid,$2,$6::text::uuid)",
                &[&id, &self.town, &self.keeper, &op, &(cost.board > 0), &parent],
            )?;
            if let Some(cut) = river_batch {
                tx.query_one(
                    "INSERT INTO orun_spring_batch(campaign,cut,boards,wheel,intake,farms)
                     SELECT campaign,$2::text::uuid,$3::text::uuid,wheel,intake,farms
                     FROM orun_spring_route WHERE campaign=$1 AND wheel=$4::text::uuid RETURNING 1",
                    &[&id, &cut, &op, &self.site],
                )?;
            }
        }
        tx.query_one(
            "UPDATE orun_mill_bin SET allowance=allowance-$4 WHERE campaign=$1
            AND town=$2 AND keeper=$3::text::uuid RETURNING revision",
            &[
                &id,
                &self.town,
                &self.keeper,
                &i32::from(req.action == Stock),
            ],
        )?;
        if cost.water == 0 {
            tx.query_one(
                "UPDATE orun_mill_site SET revision=revision+1 WHERE campaign=$1
                AND site=$2::text::uuid RETURNING revision",
                &[&id, &self.site],
            )?;
        }
        if let Some(s) = common {
            let rev = record_edit(
                tx,
                id,
                &v.actor.to_string(),
                s.epoch,
                s.revision,
                "orun.mill.v1",
                &req.id.to_string(),
            )?;
            if let Some(t) = water {
                tank::write(tx, id, t, rev, false)?;
            } else {
                works::apply(tx, id, Bill {
                    logs: -i64::from(cost.log),
                    boards: -i64::from(cost.board),
                    ..Default::default()
                })?;
            }
            cost.common = Some(rev);
        }
        Ok(result)
    }
}

#[cfg(test)]
pub(in crate::orun) fn apply(
    db: &mut Client,
    id: &str,
    instance: Uuid,
    epoch: i64,
    v: Visit,
    held: bool,
) -> Result<Response> {
    execute(db, id, instance, epoch, v, held, &Default::default())
}

fn projection(tx: &mut Transaction<'_>, id: &str, req: Request, reply: &Reply) -> Result<Option<Surface>> {
    if matches!(reply.result, Status::Land(common_net::msg::orun::parcel::Status::Applied(_))) {
        let site = req.accepted.ok_or("missing parcel stamp")?.site;
        return Ok(surface::load(tx, id, Some(site))?.pop());
    }
    Ok(None)
}

pub(in crate::orun) fn execute(
    db: &mut Client,
    id: &str,
    instance: Uuid,
    epoch: i64,
    v: Visit,
    held: bool,
    survey: &crate::orun::works::StationSurvey,
) -> Result<Response> {
    let mut tx = db.transaction()?;
    let response = in_transaction(&mut tx,id,instance,epoch,v,held,survey,None)?;
    tx.commit()?;
    Ok(response)
}

pub(in crate::orun) fn in_transaction(
    tx: &mut Transaction<'_>,
    id: &str,
    instance: Uuid,
    epoch: i64,
    v: Visit,
    held: bool,
    survey: &crate::orun::works::StationSurvey,
    bag: Option<&mut cargo::Stage<'_>>,
) -> Result<Response> {
    let req = v.request;
    let actor = v.actor.to_string();
    let key = req.id.to_string();
    let mut reply = req.reply(Status::Unavailable);
    if req.id.is_nil() || v.actor.is_nil() || req.action.character().is_some() != bag.is_some() {
        return Ok((reply, None, None));
    }
    tx.batch_execute("SET LOCAL lock_timeout = '650ms'")?;
    let mut guard = "SELECT 1 FROM wb_home h JOIN wb_world w USING(campaign)
        JOIN wb_world_resident r USING(campaign)
        WHERE campaign=$1 AND h.instance=$2::text::uuid AND h.generation=$3 AND h.phase='active'
        AND h.lease_until>clock_timestamp() AND NOT h.settling AND w.listed AND \
                     r.player=$4::text::uuid"
        .to_owned();
    if req.action.uses_common_store() || req.action.changes_river_order() {
        guard.push_str(" FOR UPDATE OF h FOR SHARE OF w,r");
    } else {
        guard.push_str(" FOR SHARE OF h,w,r");
    }
    if tx
        .query_opt(&guard, &[&id, &instance.to_string(), &epoch, &actor])?
        .is_none()
    {
        return Ok((reply, None, None));
    }
    let encoded = serde_json::to_string(&req)?;
    if !req.action.inspect() {
        tx.query_one("SELECT pg_advisory_xact_lock(hashtextextended($1,2))", &[
            &format!("{id}/{actor}/{key}"),
        ])?;
        if let Some(row) = tx.query_opt(
            "SELECT request=$4::text::jsonb,result::text
             FROM orun_mill_receipt
            WHERE campaign=$1 AND actor=$2::text::uuid AND command_id=$3::text::uuid",
            &[&id, &actor, &key, &encoded],
        )? {
            if row.get(0) {
                reply.result = serde_json::from_str(row.get(1))?;
                reply.replay = true;
            } else {
                reply.result = Status::Conflict;
            }
            let patch = projection(tx, id, req, &reply)?;
            return Ok((reply, None, patch));
        }
        if tx
            .query_opt(
                "SELECT 1 FROM orun_receipts WHERE campaign=$1 AND actor=$2 AND command_id=$3",
                &[&id, &actor, &key],
            )?
            .is_some()
        {
            return Ok((req.reply(Status::Conflict), None, None));
        }
    }
    let mut cost = Change::default();
    let op = Uuid::new_v4().to_string();
    if let Action::Land(task) = req.action {
        reply = land::visit(tx, id, v, task, &op, survey)?;
        if reply.result == Status::Land(common_net::msg::orun::parcel::Status::Paid) {
            cost.common = Some(snapshot(tx, id)?.revision);
        }
    } else if let Some(reason) = v.denial {
        reply.result = reason;
    } else if intersects(tx, id, req.pos, 0)? {
        reply.result = Status::Reserved;
    } else if bag.is_some() && v.tile != Tile::Bench {
        reply.result = Status::Unlisted;
    } else if v.tile == Tile::Coppice {
        reply = grove::visit(tx, id, v, &op, &mut cost)?;
    } else if let Some(site) = Site::read(tx, id, v)? {
        let p = req.pos;
        if works::installed(tx, id, p)? != Some(Tile::Bench)
            || !works::orders(tx, id, p, 0)?.is_empty()
        {
            reply.result = Status::Unlisted;
        } else {
            // A roof or feed lane may have changed after the terrain survey
            // but before this worker obtained its lease guard.
            let mut v = v;
            if v.sheltered && matches!(req.action, Action::Cut | Action::Power | Action::FinishByHand(_)) {
                let tiles = works::nearby(tx, id, p, 2)?;
                v.sheltered = common::orun::work::sheltered(p, |cell| tiles.get(&cell).copied());
            }
            let quote = site.quote(tx, id, v)?;
            reply.quote = Some(quote);
            reply.result = if req.action != Action::Inspect && req.accepted != Some(quote.stamp) {
                Status::Changed
            } else {
                site.execute(tx, id, v, quote, &op, held, &mut cost, bag)?
            };
            if cost.board != 0 || cost.log != 0 || matches!(reply.result, Status::NoHead | Status::Recalled | Status::Returning | Status::Uncoupled) {
                let new = Site::read(tx, id, v)?.ok_or("missing mill")?;
                reply.quote = Some(new.quote(tx, id, v)?);
            }
        }
    } else {
        reply.result = Status::Unlisted;
    }
    if !req.action.inspect() {
        tx.execute(
            "INSERT INTO orun_mill_receipt
            \
             (campaign,actor,command_id,operation,generation,request,result,lot,log_delta,\
             board_delta,water_delta,common_revision)
            VALUES \
             ($1,$2::text::uuid,$3::text::uuid,$4::text::uuid,$5,$6::text::jsonb,$7::text::jsonb,
              $8::text::uuid,$9,$10,$11,$12)",
            &[
                &id,
                &actor,
                &key,
                &op,
                &epoch,
                &encoded,
                &serde_json::to_string(&reply.result)?,
                &cost.lot,
                &cost.log,
                &cost.board,
                &cost.water,
                &cost.common,
            ],
        )?;
        tx.query_one(
            "SELECT 1 FROM wb_home WHERE campaign=$1 AND lease_until>clock_timestamp()",
            &[&id],
        )?;
    }
    let updated = if cost.common.is_some() || matches!(reply.result, Status::Dispatched | Status::Recalled) {
        Some(snapshot(tx, id)?)
    } else {
        None
    };
    let patch = projection(tx, id, req, &reply)?;
    Ok((reply, updated, patch))
}
