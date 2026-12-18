//! The room row serialises hand edits, supply reservations and worker
//! progress. A brace prepays soil. Freight is paid out only on delivery.
use super::{
    Command, Intent, Ledger, Outcome, Receipt, Result, Snapshot, Uuid, freight, record_edit,
    snapshot, works,
};
use crate::orun::crew::Step;
use common::{
    orun::{
        crew::{Grant, Haul, Order, Pause, TAPS, Yard},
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

pub(super) fn spend(
    tx: &mut Transaction<'_>,
    id: &str,
    s: Snapshot,
    actor: Uuid,
    edit: Edit,
) -> Result<()> {
    let mut y = s.yard.ok_or("missing grant")?;
    debit(&mut y, actor, edit)?;
    save(tx, id, Some(y))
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
    let host = actor.to_string() == owner;
    if !host && !matches!(order, Order::Brace(_) | Order::Cancel) {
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
            "pitch"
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
            if !host {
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
                target: pos,
                epoch,
                route_revision: s.revision,
                cursor: 0,
                carrying: false,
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
                target: rack,
                epoch,
                route_revision: s.revision,
                cursor: 0,
                carrying: false,
                freight: Some(load),
                taps: 0,
                pause: None,
            });
            "dispatch"
        },
        (Order::Cancel | Order::Receive { .. }, Some(y))
            if y.job.is_some_and(|j| j.freight.is_some()) =>
        {
            if !host {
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
            if !host && (actor != j.actor || y.grant.is_none_or(|g| g.builder != actor)) {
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
        survey: &crate::orun::works::BenchSurvey,
    ) -> Result<Option<(Snapshot, Option<Edit>)>> {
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
        if j.actor.to_string() != row.get::<_, &str>(0)
            && y.grant.is_none_or(|g| g.builder != j.actor)
        {
            return Ok(None);
        }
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
                y.feet = p;
                j.cursor = j.cursor.checked_add(1).ok_or("work cursor exhausted")?;
                j.taps = 0;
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
                    &format!("drop:{}:{}", j.id, load.trips),
                )?;
                freight::deliver(&mut tx, id, y, j, rev)?;
                completed = load.trips == 1;
                if !completed {
                    j.carrying = false;
                    j.freight.as_mut().unwrap().trips -= 1;
                }
            },
            Step::Pick if j.freight.is_none() && !j.carrying && y.feet == y.source => {
                tx.query_one(
                    "UPDATE orun_braces SET picked_up=true WHERE campaign=$1 AND unit=$2 AND
                     worker=$3 AND NOT picked_up AND settled IS NULL RETURNING ordered",
                    &[id, &j.id.to_string(), &y.worker.to_string()],
                )?;
                j.carrying = true;
            },
            Step::Tap if j.carrying => {
                let (edit, paid, kind) = match j.freight {
                    None if crate::orun::crew::at_face(y.feet, j.target) => (
                        Edit {
                            pos: j.target,
                            tile: Tile::Footing,
                        },
                        Snapshot { fill: 2, ..s },
                        "brace",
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
                            with_boards(s),
                            "beam",
                        )
                    },
                    _ => return Ok(None),
                };
                if j.taps < TAPS {
                    j.taps += 1;
                } else {
                    let (outcome, bill) = works::price(&mut tx, id, edit, paid, false, now)?;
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
                    if j.freight.is_some() {
                        freight::arrive(&mut tx, id, y, j, rev)?;
                        j.freight.as_mut().unwrap().trips = 0;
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
