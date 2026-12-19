//! The room row serialises hand edits, supply reservations and worker
//! progress. A brace prepays soil. Freight is paid out only on delivery.
mod assembly;
use super::{
    Command, Intent, Ledger, Outcome, Receipt, Result, Snapshot, Uuid, freight, record_edit,
    snapshot, works,
};
use crate::orun::crew::Step;
use common::{
    orun::{
        crew::{Grant, Haul, LoadAxis, Order, Pause, TAPS, Yard},
        work::{self, Edit, Tile},
    },
    terrain::CoordinateConversions,
};
use postgres::Transaction;

pub(super) fn read(data: Option<&str>) -> Result<Option<Yard>> {
    let yard = data.map(serde_json::from_str::<Yard>).transpose()?;
    if yard.is_some_and(|y| !y.valid()) {
        return Err("invalid worksite".into());
    }
    Ok(yard)
}

fn save(tx: &mut Transaction<'_>, id: &str, yard: Option<Yard>) -> Result<()> {
    if yard.is_some_and(|y| !y.valid()) {
        return Err("invalid worksite transition".into());
    }
    tx.execute(
        "UPDATE orun_rooms SET yard=$2,wedge_id=COALESCE(wedge_id,$3) WHERE campaign=$1",
        &[
            &id,
            &yard.map(|y| serde_json::to_string(&y)).transpose()?,
            &yard.map(|y| y.worker.to_string()),
        ],
    )?;
    super::dew::registry::builder(tx, id)
}

/// The paid cord goes straight into the worker's kit. The common
/// stockroom supplies the board and never receives a loose cord.
pub(super) fn accept_cord(
    tx: &mut Transaction<'_>,
    id: &str,
    s: Snapshot,
    panel: Edit,
    now: i64,
) -> Result<bool> {
    let mut yard = s.yard.ok_or("missing roof yard")?;
    let mut j = yard.job.ok_or("missing roof job")?;
    if !assembly::load(tx, id, s, &mut j, panel, assembly::Funding::DeliveredCord, now)? {
        return Ok(false);
    }
    j.pause = None;
    j.epoch = s.epoch;
    j.route_revision = s.revision;
    yard.job = Some(j);
    save(tx, id, Some(yard))?;
    Ok(true)
}

fn debit(y: &mut Yard, actor: Uuid, edit: Edit) -> Result<()> {
    if !y.permits(actor, edit) {
        return Err("work outside the grant".into());
    }
    let g = y.grant.as_mut().unwrap();
    match edit.tile {
        Tile::Footing => g.footing = false,
        Tile::Deck => g.deck = false,
        _ => unreachable!(),
    }
    Ok(())
}

/// Consume the one-shot allowance and cross off the matching drawing
/// part in the same edit. Dismantling it later must not reorder it.
pub(super) fn hand_work(
    tx: &mut Transaction<'_>,
    id: &str,
    s: Snapshot,
    grant: Option<Uuid>,
    edit: Edit,
) -> Result<()> {
    let mut yard = s.yard;
    let mut changed = false;
    if let Some(actor) = grant {
        debit(yard.as_mut().ok_or("missing grant")?, actor, edit)?;
        changed = true;
    }
    if let Some(a) = yard
        .as_mut()
        .and_then(|y| y.job.as_mut()?.assembly.as_mut())
        && let Some(sheet) = s.joinery.drawing
        && let Some((bit, _)) = a.parts(&sheet).find(|(_, e)| *e == edit)
    {
        a.remaining &= !bit;
        changed = true;
    }
    if changed {
        save(tx, id, yard)?;
    }
    Ok(())
}

fn settle(
    tx: &mut Transaction<'_>,
    id: &str,
    y: Yard,
    j: Haul,
    rev: i64,
    install: bool,
) -> Result<()> {
    tx.query_one(
        "UPDATE orun_braces SET settled=$4, installed=$5 WHERE campaign=$1 AND unit=$2
        AND worker=$3 AND settled IS NULL AND picked_up=$6 RETURNING ordered",
        &[
            &id,
            &j.id.to_string(),
            &y.worker.to_string(),
            &rev,
            &install,
            &j.carrying,
        ],
    )?;
    Ok(())
}

// Quote against only the reserved pair, regardless of other users' stock.
fn with_boards(mut s: Snapshot) -> Snapshot {
    s.joinery.boards = Some(Tile::Beam.cost().boards);
    s
}

pub(super) fn order(
    tx: &mut Transaction<'_>,
    id: &str,
    actor: Uuid,
    owner: &str,
    home: Option<&crate::orun::home::Lease>,
    request: Command,
    denial: Option<Outcome>,
    ack: &mut Receipt,
    now: i64,
) -> Result<Outcome> {
    let Intent::Crew { epoch, order } = request.intent else {
        unreachable!()
    };
    let s = snapshot(tx, id)?;
    if epoch != s.epoch || request.expected != s.revision || request.id.is_nil() {
        return Ok(Outcome::Stale);
    }
    if s.arch_run.is_some() { return Ok(Outcome::TreadBooked); }
    let host = actor.to_string() == owner;
    let workshop = match home.filter(|_| !host) {
        Some(h) => h
            .verified_workshop(tx, id, actor, |site| site.permits_crew(&s, actor, order))?,
        None => None,
    };
    let dispatcher = host || workshop.is_some();
    if !dispatcher && !matches!(order, Order::Brace(_) | Order::Cancel) {
        return Ok(Outcome::HostOnly);
    }
    if let Some(reason) = denial {
        return Ok(reason);
    }
    let mut yard = s.yard;
    let mut reserve = None;
    let mut refund = None;
    let mut handoff = None;
    let resource = match (order, &mut yard) {
        (Order::Pitch(source), None) if !work::reserved(source) => {
            if home.is_some() && tx.query_opt(
                "SELECT FROM orun_rooms r JOIN wb_assignment a ON a.asset=r.wedge_id::uuid
                 WHERE campaign=$1 AND (a.principal<>r.host::uuid OR a.world IS DISTINCT FROM r.campaign
                   OR a.purpose<>'home')", &[&id])?.is_some() {
                return Ok(Outcome::Reserved);
            }
            let worker = tx
                .query_one("SELECT wedge_id FROM orun_rooms WHERE campaign=$1", &[&id])?
                .get::<_, Option<&str>>(0)
                .map(str::parse)
                .transpose()?
                .unwrap_or_else(Uuid::new_v4);
            yard = Some(Yard {
                source,
                feet: source,
                worker,
                grant: None,
                job: None,
            });
            if workshop.is_some() {
                "public_pitch"
            } else {
                "pitch"
            }
        },
        (Order::Pack, Some(y)) if y.job.is_none() => {
            yard = None;
            "pack"
        },
        (Order::Grant(guest), Some(y)) if y.grant.is_some() != guest.is_some() => {
            if guest.is_some_and(|g| g == actor || g.is_nil()) {
                return Ok(Outcome::HostOnly);
            }
            y.grant = guest.map(|builder| Grant {
                builder,
                footing: true,
                deck: true,
            });
            if let Some(j) = &mut y.job
                && j.actor != actor
                && j.pause != Some(Pause::StoreFull)
            {
                if guest == Some(j.actor) {
                    y.grant.as_mut().unwrap().footing = false;
                    j.pause = None;
                } else {
                    j.pause = Some(Pause::Permission);
                }
            }
            "grant"
        },
        (Order::Assemble | Order::AssembleFromRacks, Some(y)) if y.job.is_none() => {
            if let Some(reason) = assembly::assign(
                tx,
                id,
                s,
                y,
                actor,
                workshop,
                order == Order::AssembleFromRacks,
            )? {
                return Ok(reason);
            }
            "assemble"
        },
        (Order::Assemble | Order::AssembleFromRacks, None) => return Ok(Outcome::OutsideYard),
        (Order::Assemble | Order::AssembleFromRacks, _) => return Ok(Outcome::Reserved),
        (Order::Brace(pos), Some(y)) if y.job.is_none() => {
            let edit = Edit {
                pos,
                tile: Tile::Footing,
            };
            if !y.contains(pos) {
                return Ok(Outcome::OutsideYard);
            }
            if y.held(pos) {
                return Ok(Outcome::WorkOccupied);
            }
            if !dispatcher {
                if !y.permits(actor, edit) {
                    return Ok(Outcome::HostOnly);
                }
                debit(y, actor, edit)?;
            }
            let (result, delta) = works::price(tx, id, edit, s, false, now)?;
            if delta != common::orun::work::Bill::new(-2, 0, 0, 0) {
                return Ok(result);
            }
            let j = Haul {
                id: Uuid::new_v4(),
                actor,
                workshop,
                target: pos,
                epoch,
                route_revision: s.revision,
                cursor: 0,
                carrying: false,
                assembly: None,
                freight: None,
                taps: 0,
                pause: None,
            };
            y.job = Some(j);
            reserve = Some((y.worker, j.id));
            "reserve"
        },
        (Order::Supply { rack, .. } | Order::Frame { rack, .. }, Some(y)) if y.job.is_none() => {
            let product = match order {
                Order::Supply { product, .. } => product,
                _ => work::orders::Product::Boards,
            };
            if s.tank.is_some_and(|t| t.plan.holds(rack)) {
                return Ok(Outcome::Reserved);
            }
            let mut load = match freight::dispatch(tx, id, *y, rack, product)? {
                Ok(load) => load,
                Err(reason) => return Ok(reason),
            };
            if let Order::Frame { beam, .. } = order {
                if !y.contains(beam) {
                    return Ok(Outcome::OutsideYard);
                }
                if y.held(beam) || s.tank.is_some_and(|t| t.plan.holds(beam)) {
                    return Ok(Outcome::Reserved);
                }
                let edit = Edit {
                    pos: beam,
                    tile: Tile::Beam,
                };
                let (outcome, bill) = works::price(tx, id, edit, with_boards(s), false, now)?;
                if bill != -Tile::Beam.cost() {
                    return Ok(outcome);
                }
                load.beam = Some(beam);
                load.trips = 1;
            }
            y.job = Some(Haul {
                id: Uuid::new_v4(),
                actor,
                workshop,
                target: rack,
                epoch,
                route_revision: s.revision,
                cursor: 0,
                carrying: false,
                assembly: None,
                freight: Some(load),
                taps: 0,
                pause: None,
            });
            "dispatch"
        },
        (Order::Cancel | Order::Receive { .. }, Some(y))
            if y.job
                .is_some_and(|j| j.assembly.is_some() && j.freight.is_none()) =>
        {
            if !dispatcher {
                return Ok(Outcome::HostOnly);
            }
            let mut j = y.job.take().unwrap();
            if j.recall() != order {
                return Ok(Outcome::Stale);
            }
            let a = j.assembly.as_mut().unwrap();
            if a.remaining != 0 {
                a.remaining = 0;
                j.taps = 0;
                j.pause = None;
                if j.carrying || y.feet != y.source {
                    y.job = Some(j);
                }
                "recall_kit"
            } else if let Some(tile) = a.load {
                if !assembly::repay(tx, id, tile)? {
                    return Ok(Outcome::StoreFull);
                }
                "receive_kit"
            } else {
                "release"
            }
        },
        (Order::Cancel | Order::Receive { .. }, Some(y))
            if y.job.is_some_and(|j| j.freight.is_some()) =>
        {
            if !dispatcher {
                return Ok(Outcome::HostOnly);
            }
            let j = y.job.take().unwrap();
            if j.recall() != order {
                return Ok(Outcome::Stale);
            }
            if j.carrying {
                handoff = Some((*y, j));
                "receive"
            } else {
                "recall"
            }
        },
        (Order::Cancel, Some(y)) if y.job.is_some() => {
            let j = y.job.take().unwrap();
            if !dispatcher && (actor != j.actor || y.grant.is_none_or(|g| g.builder != actor)) {
                return Ok(Outcome::HostOnly);
            }
            if works::accepts_soil(tx, id, 2)? {
                refund = Some((*y, j));
                "return"
            } else {
                if j.pause == Some(Pause::StoreFull) {
                    return Ok(Outcome::StoreFull);
                }
                // Keep the same reservation/cargo and release the target.
                // No later grant or restart may resume installation.
                y.job = Some(Haul {
                    pause: Some(Pause::StoreFull),
                    ..j
                });
                "hold"
            }
        },
        (Order::Adopt, Some(y)) if y.job.is_some_and(|j| j.actor != actor) => {
            let j = y.job.as_mut().unwrap();
            j.actor = actor;
            j.workshop = None;
            j.epoch = epoch;
            if j.pause != Some(Pause::StoreFull) {
                j.pause = None;
            }
            "handoff"
        },
        _ => return Ok(Outcome::Stale),
    };
    let actor = actor.to_string();
    let key = request.id.to_string();
    let rev = record_edit(
        tx,
        id,
        &actor,
        s.epoch,
        s.revision,
        &format!("orun.002.{resource}"),
        &key,
    )?;
    if let Some((worker, unit)) = reserve {
        tx.query_one(
            "UPDATE orun_stock SET quantity=quantity-2 WHERE campaign=$1
            AND item='fill' AND quantity>=2 RETURNING quantity",
            &[&id],
        )?;
        tx.execute(
            "INSERT INTO orun_braces(campaign,unit,worker,ordered) VALUES ($1,$2,$3,$4)",
            &[&id, &unit.to_string(), &worker.to_string(), &rev],
        )?;
    }
    if let Some((y, j)) = handoff {
        freight::deliver(tx, id, y, j, rev)?;
    }
    if let Some((y, j)) = refund {
        settle(tx, id, y, j, rev, false)?;
        tx.query_one(
            "UPDATE orun_stock SET quantity=quantity+2 WHERE campaign=$1
            AND item='fill' RETURNING quantity",
            &[&id],
        )?;
    }
    save(tx, id, yard)?;
    ack.revision = rev;
    Ok(Outcome::Ordered)
}

impl Ledger {
    // A guest's unused budget expires with the granting connection. Cargo
    // remains with the same worker, including over a publisher restart.
    pub(in crate::orun) fn expire_grant(&mut self, host: Uuid) -> Result<Option<Snapshot>> {
        let mut tx = crate::orun::home::write(&mut self.db, &self.id, self.home.as_ref())?;
        let id = &self.id;
        tx.query_one(
            "SELECT revision FROM orun_rooms WHERE campaign=$1 AND publisher=$2 AND epoch=$3 FOR \
             UPDATE",
            &[id, &self.publisher.to_string(), &self.epoch],
        )?;
        let s = snapshot(&mut tx, id)?;
        let Some(mut y) = s.yard else { return Ok(None) };
        if y.grant.take().is_none() {
            return Ok(None);
        }
        if let Some(j) = &mut y.job
            && j.actor != host
            && j.pause != Some(Pause::StoreFull)
        {
            j.pause = Some(Pause::Permission);
        }
        record_edit(
            &mut tx,
            id,
            &host.to_string(),
            s.epoch,
            s.revision,
            "orun.002.expire",
            &Uuid::new_v4().to_string(),
        )?;
        save(&mut tx, id, Some(y))?;
        let after = snapshot(&mut tx, id)?;
        tx.commit()?;
        Ok(Some(after))
    }

    pub(in crate::orun) fn progress(
        &mut self,
        expected: Snapshot,
        step: Step,
        survey: &crate::orun::works::StationSurvey,
    ) -> Result<Option<(Snapshot, Option<Edit>)>> {
        if expected.arch_run.is_some() {
            return self.advance_arch(expected, step).map(|state| state.map(|s| (s, None)));
        }
        let now = self.pump_time(std::time::Instant::now());
        let mut tx = crate::orun::home::write(&mut self.db, &self.id, self.home.as_ref())?;
        let id = &self.id;
        let Some(row) = tx.query_opt(
            "SELECT host FROM orun_rooms WHERE campaign=$1 AND publisher=$2 AND epoch=$3
            AND revision=$4 AND state='active' AND heartbeat>now()-interval '8 s' FOR UPDATE",
            &[
                id,
                &self.publisher.to_string(),
                &expected.epoch,
                &expected.revision,
            ],
        )?
        else {
            return Ok(None);
        };
        let s = snapshot(&mut tx, id)?;
        let Some(mut y) = s.yard.filter(|_| s.yard == expected.yard) else {
            return Ok(None);
        };
        let Some(mut j) = y.job else { return Ok(None) };
        if j.pause == Some(Pause::StoreFull) {
            return Ok(None);
        }
        // An operator can move or withdraw the survey between the path
        // check and this transaction. Pause in place, retaining paid cargo.
        let step = if j.workshop.is_some() {
            let current = match &self.home {
                Some(h) => h.verified_workshop(&mut tx, id, j.actor, |w| w.permits_flag(y.source))?,
                None => None,
            };
            if current.is_some_and(|site| {
                site.permits_flag(y.source)
                    && site.permits_job(j, s.joinery.drawing.as_ref())
                    && match step {
                        Step::Fetch(rack, product) => site.permits_station(rack, product),
                        Step::Load(edit) => site.permits(edit),
                        _ => true,
                    }
            }) {
                step
            } else if j.pause == Some(Pause::Permission) {
                return Ok(None);
            } else {
                Step::Wait(Pause::Permission)
            }
        } else {
            if j.actor.to_string() != row.get::<_, &str>(0)
                && (j.assembly.is_some() || y.grant.is_none_or(|g| g.builder != j.actor))
            {
                return Ok(None);
            }
            step
        };
        j.epoch = s.epoch;
        j.route_revision = s.revision;
        j.pause = None;
        let mut installed = None;
        let mut completed = false;
        match step {
            Step::Wait(reason) => j.pause = Some(reason),
            Step::Walk(p)
                if y.contains(p)
                    && (y.feet - p).xy().map(i32::abs).sum() == 1
                    && y.feet.z.abs_diff(p.z) <= 1 =>
            {
                if j.carrying && let Some(f) = &mut j.freight && f.axis != LoadAxis::Free {
                    f.axis = LoadAxis::along(y.feet, p);
                }
                y.feet = p;
                j.cursor = j.cursor.checked_add(1).ok_or("work cursor exhausted")?;
                j.taps = 0;
            },
            Step::Fetch(rack, product)
                if j.freight.is_none() && !j.carrying && y.feet == y.source =>
            {
                let (Some(a), Some(sheet)) = (j.assembly, s.joinery.drawing) else {
                    return Ok(None);
                };
                if !a.needs(
                    &sheet,
                    work::Bill::available(s, self.builder.is_some()),
                    product,
                ) || s.tank.is_some_and(|t| t.plan.holds(rack))
                {
                    return Ok(None);
                }
                let Ok(mut load) = freight::dispatch(&mut tx, id, y, rack, product)? else {
                    return Ok(None);
                };
                record_edit(
                    &mut tx,
                    id,
                    &y.worker.to_string(),
                    s.epoch,
                    s.revision,
                    "orun.002.fetch",
                    &format!("fetch:{}", j.freight_id()),
                )?;
                load.trips = 1;
                j.freight = Some(load);
                j.target = rack;
            },
            Step::ReleaseRack if j.assembly.is_some() && j.freight.is_some() && !j.carrying => {
                record_edit(
                    &mut tx,
                    id,
                    &y.worker.to_string(),
                    s.epoch,
                    s.revision,
                    "orun.002.release_rack",
                    &format!("release:{}", j.freight_id()),
                )?;
                j.assembly.as_mut().unwrap().supply = Some(Uuid::new_v4());
                j.freight = None;
                j.target = y.source;
            },
            Step::Load(edit)
                if j.assembly.is_some()
                    && j.freight.is_none()
                    && !j.carrying
                    && y.feet == y.source =>
            {
                let funding = assembly::Funding::Stock { held: self.builder.is_some() };
                if !assembly::load(&mut tx, id, s, &mut j, edit, funding, now)? {
                    return Ok(None);
                }
            },
            Step::Home if j.assembly.is_some() && j.freight.is_none() && y.feet == y.source => {
                completed = assembly::home(&mut tx, id, s, &mut j)?;
            },
            Step::Pick
                if !j.carrying
                    && j.freight.is_some_and(|f| f.trips > 0)
                    && common::orun::crew::at_rack(y.feet, j.target) =>
            {
                let Some(site) = freight::pick(&mut tx, id, s, y, j, now)? else {
                    return Ok(None);
                };
                installed = Some(site);
                let load = j.freight.as_mut().unwrap();
                load.axis = load.pickup_axis(j.target, y.feet);
                j.carrying = true;
            },
            Step::Home
                if !j.carrying && y.feet == y.source && j.freight.is_some_and(|f| f.trips == 0) =>
            {
                record_edit(
                    &mut tx,
                    id,
                    &y.worker.to_string(),
                    s.epoch,
                    s.revision,
                    "orun.002.home",
                    &format!("home:{}", j.id),
                )?;
                completed = true;
            },
            Step::Deliver
                if j.carrying
                    && y.feet == y.source
                    && j.freight.is_some_and(|f| f.beam.is_none()) =>
            {
                let load = j.freight.unwrap();
                let rev = record_edit(
                    &mut tx,
                    id,
                    &y.worker.to_string(),
                    s.epoch,
                    s.revision,
                    "orun.002.deliver",
                    &format!("drop:{}:{}", j.freight_id(), load.trips),
                )?;
                freight::deliver(&mut tx, id, y, j, rev)?;
                j.carrying = false;
                if let Some(a) = &mut j.assembly {
                    a.supply = Some(Uuid::new_v4());
                    j.target = y.source;
                    j.freight = None;
                } else if load.trips > 1 {
                    let load = j.freight.as_mut().unwrap();
                    load.trips -= 1;
                    load.axis = LoadAxis::Free;
                } else {
                    completed = true;
                }
            },
            Step::Pick
                if j.assembly.is_none()
                    && j.freight.is_none()
                    && !j.carrying
                    && y.feet == y.source =>
            {
                tx.query_one(
                    "UPDATE orun_braces SET picked_up=true WHERE campaign=$1 AND unit=$2 AND
                     worker=$3 AND NOT picked_up AND settled IS NULL RETURNING ordered",
                    &[id, &j.id.to_string(), &y.worker.to_string()],
                )?;
                j.carrying = true;
            },
            Step::Tap if j.carrying => {
                let (edit, kind) = match j.freight {
                    None if j.assembly.is_some() => {
                        let Some((bit, edit)) = assembly::slot(s, j) else {
                            return Ok(None);
                        };
                        if !common::orun::crew::at_rack(y.feet, edit.pos)
                            || s.tank.is_some_and(|t| t.plan.holds(edit.pos))
                            || works::installed(&mut tx, id, edit.pos)?
                                .is_some_and(|t| t != Tile::Cut)
                        {
                            return Ok(None);
                        }
                        (edit, format!("part:{bit}"))
                    },
                    None if crate::orun::crew::at_face(y.feet, j.target) => (
                        Edit {
                            pos: j.target,
                            tile: Tile::Footing,
                        },
                        "brace".to_owned(),
                    ),
                    Some(f)
                        if f.beam
                            .is_some_and(|p| common::orun::crew::at_rack(y.feet, p)) =>
                    {
                        (
                            Edit {
                                pos: f.beam.unwrap(),
                                tile: Tile::Beam,
                            },
                            "beam".to_owned(),
                        )
                    },
                    _ => return Ok(None),
                };
                if j.taps < TAPS {
                    j.taps += 1;
                } else {
                    let (outcome, bill) = works::quote(&mut tx, id, edit, edit.tile.cost(), now)?;
                    if bill != -edit.tile.cost() {
                        return Ok(None);
                    }
                    let rev = record_edit(
                        &mut tx,
                        id,
                        &j.actor.to_string(),
                        s.epoch,
                        s.revision,
                        "orun.002.install",
                        &format!("{kind}:{}", j.id),
                    )?;
                    if let Some(mut a) = j.assembly {
                        let (bit, _) = assembly::slot(s, j).unwrap();
                        a.remaining &= !bit;
                        a.load = None;
                        j.assembly = Some(a);
                        j.target = y.source;
                        j.carrying = false;
                        j.taps = 0;
                    } else if j.freight.is_some() {
                        freight::arrive(&mut tx, id, y, j, rev)?;
                        let load = j.freight.as_mut().unwrap();
                        load.trips = 0;
                        load.axis = LoadAxis::Free;
                        j.carrying = false;
                        j.taps = 0;
                    } else {
                        settle(&mut tx, id, y, j, rev, true)?;
                        completed = true;
                    }
                    works::record(&mut tx, id, edit, rev, bill, now, survey, outcome)?;
                    let k = edit.pos.xy().wpos_to_cpos();
                    tx.execute(
                        "INSERT INTO orun_chunks(campaign,x,y,revision) VALUES($1,$2,$3,$4)
                        ON CONFLICT(campaign,x,y) DO UPDATE SET revision=excluded.revision",
                        &[id, &k.x, &k.y, &rev],
                    )?;
                    installed = Some(edit);
                }
            },
            _ => return Ok(None),
        }
        y.job = (!completed).then_some(j);
        save(&mut tx, id, Some(y))?;
        let after = snapshot(&mut tx, id)?;
        #[cfg(test)]
        if (installed.is_some() || step == Step::Deliver)
            && std::mem::take(&mut self.interrupt_settlement)
        {
            return Err("test interrupted placement before commit".into());
        }
        tx.commit()?;
        self.route_dirty |= installed.is_some() && step == Step::Tap;
        Ok(Some((after, installed)))
    }
}
