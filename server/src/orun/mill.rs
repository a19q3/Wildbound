//! The simulation thread checks reach and collision. Two bounded workers
//! service independent bins and parcel construction. Shared stock,
//! the tank and public terrain still use the single-writer queue.
use super::{
    Room,
    home::Lease,
    ledger::mill::{Surface, Visit, execute, pulse},
    worker::Job,
};
use crate::client::Client;
use common::{
    orun::work::{Bill, Edit, Tile, orders},
    terrain::TerrainGrid,
    uuid::Uuid,
};
use common_net::msg::{
    ServerGeneral,
    orun::mill::{Reply, Request, Result as Status},
};
use parking_lot::Mutex;
use specs::Entity;
use std::{
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};
use vek::Vec3;

pub(super) type Delivery = (Entity, Uuid, Reply);
enum Task {
    Visit(Entity, Visit, Instant, super::works::StationSurvey),
    Clock,
}

pub(super) struct Pool {
    pub(super) freight: super::freight::Desk,
    jobs: Option<mpsc::SyncSender<Task>>,
    results: Mutex<mpsc::Receiver<(Delivery, Option<Surface>)>>,
    workers: Vec<thread::JoinHandle<()>>,
    next_clock: Instant,
}

impl Pool {
    pub(super) fn new(dsn: String, campaign: String, lease: &Lease) -> std::io::Result<Self> {
        let (jobs, rx) = mpsc::sync_channel::<Task>(64);
        let rx = Arc::new(Mutex::new(rx));
        let (tx, results) = mpsc::sync_channel(64);
        let mut workers = vec![];
        for i in 0..2 {
            let (dsn, id, instance, epoch) = (
                dsn.clone(),
                campaign.clone(),
                lease.instance,
                lease.generation,
            );
            let (rx, tx) = (rx.clone(), tx.clone());
            workers.push(
                thread::Builder::new()
                    .name(format!("mill-{i}"))
                    .spawn(move || {
                        let mut db = None;
                        loop {
                            let next = rx.lock().recv();
                            let Ok(task) = next else { break };
                            if db.is_none() {
                                db = dsn.parse::<postgres::Config>().ok().and_then(|mut c| {
                                    c.connect_timeout(Duration::from_secs(3))
                                        .connect(postgres::NoTls)
                                        .ok()
                                });
                            }
                            let Task::Visit(entity, v, when, survey) = task else {
                                if let Some(client) = db.as_mut()
                                    && let Err(err) = pulse(client, &id, instance, epoch)
                                {
                                    tracing::warn!(%err,"parcel clock waiting for next pass");
                                    if client.is_closed() {
                                        db = None;
                                    }
                                }
                                continue;
                            };
                            let mut reply = v.request.reply(Status::Busy);
                            let mut surface = None;
                            if when.elapsed() < Duration::from_secs(2) {
                                if let Some(client) = db.as_mut() {
                                    match execute(client, &id, instance, epoch, v, false, &survey) {
                                        Ok((r, None, patch)) => {
                                            reply = r;
                                            surface = patch;
                                        },
                                        Ok((_, Some(_), _)) => {
                                            unreachable!("common store on district queue")
                                        },
                                        Err(err) => {
                                            tracing::warn!(%err,"mill command waiting for retry");
                                            if client.is_closed() {
                                                db = None;
                                            }
                                        },
                                    }
                                }
                            }
                            if tx.send(((entity, v.actor, reply), surface)).is_err() {
                                break;
                            }
                        }
                    })?,
            );
        }
        Ok(Self {
            freight: Default::default(),
            jobs: Some(jobs),
            results: Mutex::new(results),
            workers,
            next_clock: Instant::now(),
        })
    }

    pub(super) fn drain(&mut self) -> Vec<(Delivery, Option<Surface>)> {
        self.results.get_mut().try_iter().collect()
    }

    pub(super) fn tick(&mut self) {
        let now = Instant::now();
        if now >= self.next_clock {
            self.next_clock = now + Duration::from_secs(1);
            let _ = self.jobs.as_ref().unwrap().try_send(Task::Clock);
        }
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        drop(self.jobs.take());
        while self.results.get_mut().recv().is_ok() {}
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

impl Room {
    pub(crate) fn mill(
        &self,
        entity: Entity,
        actor: Uuid,
        client: &Client,
        feet: Vec3<f32>,
        fit: bool,
        keepers: &[Vec3<f32>],
        grid: &TerrainGrid,
        request: Request,
    ) {
        let Some(r) = self.0.as_ref() else { return };
        let reject = |status| client.send_fallible(ServerGeneral::OrunMill(request.reply(status)));
        let Some(pool) = &r.mills else {
            return reject(Status::Unlisted);
        };
        if !r.live()
            || !self.admitted(actor)
            || !r.always_on()
            || r.fleet.position(&r.chart, actor).0 != common_net::msg::orun::voyage::Port::Orun
        {
            return reject(Status::Unavailable);
        }
        let pos = request.pos;
        if !r.coverage.includes(pos) || request.id.is_nil() {
            return reject(Status::OutOfReach);
        }
        let req = orders::Request {
            pos,
            product: orders::Product::Boards,
            action: orders::Action::MakeTwo,
        };
        let tile = r.work_tile(pos).unwrap_or(Tile::Cut);
        let accessible = match tile {
            Tile::Bench => r.production_denial(req, grid, feet).is_none(),
            Tile::Coppice => Edit { pos, tile }
                .check(
                    grid,
                    feet,
                    Bill::default(),
                    r.work_clock(pos),
                    |p| r.work_tile(p),
                    |p| r.checks.iter().any(|c| c.covers(p)),
                )
                .is_ok(),
            _ => false,
        };
        let mut stations = super::works::StationSurvey::new();
        let denial = if let common_net::msg::orun::mill::Action::Land(task) = request.action {
            use common_net::msg::orun::parcel::{Action::*, Area, Status as Land, SupplyItem};
            let range = (feet + Vec3::unit_z()).distance(pos.as_::<f32>() + Vec3::broadcast(0.5));
            if !fit || !range.is_finite() || range > common::orun::REACH {
                Some(Status::OutOfReach)
            } else {
                let reason = match task {
                    Look | Claim => field(r, grid, Area::new(pos), None),
                    Extend(old, up) if old.valid() && old.covers(pos) => old
                        .extended(up)
                        .map_or(Some(Land::Limit), |a| field(r, grid, a, Some(old))),
                    Extend(..) => Some(Land::Outside),
                    Helpers | Bridge(_) => None,
                    Roof(site, _) => (!site.at_flag(pos) || !r.roof_access(site, grid, keepers))
                        .then_some(Land::Changed),
                    Fund(span, turn) => {
                        let site = common::orun::work::plan::Site { anchor: pos, turn };
                        span.compile(actor)
                            .and_then(|sheet| {
                                sheet.allowed(site)?;
                                for e in sheet.edits(site) {
                                    if r.work_tile(e.pos) == Some(e.tile) {
                                        continue;
                                    }
                                    let base = e.pos - Vec3::unit_z();
                                    let support = sheet
                                        .edits(site)
                                        .find(|p| p.pos == base)
                                        .map(|p| p.tile)
                                        .or_else(|| r.work_tile(base));
                                    common_net::msg::orun::parcel::check_socket(
                                        e,
                                        grid,
                                        support,
                                        r.checks.iter().any(|c| c.covers(base)),
                                    )?;
                                }
                                Ok(())
                            })
                            .err()
                            .map(Land::Refused)
                    },
                    Shop(_) if !SupplyItem::offered_at(tile).is_empty() => Edit { pos, tile }
                        .check_station(
                            grid,
                            feet,
                            r.work_clock(pos),
                            |p| r.work_tile(p),
                            |p| r.checks.iter().any(|c| c.covers(p)),
                        )
                        .err()
                        .map(Land::Refused),
                    Shop(_) => Some(Land::Station),
                    Work(tile) | Fit(tile, _) => {
                        let edit = Edit { pos, tile };
                        let stock = Bill {
                            fill: 100,
                            logs: 100,
                            boards: 100,
                            cord: 100,
                            reeds: 100,
                            ..Default::default()
                        };
                        if !common_net::msg::orun::parcel::allowed(tile) {
                            Some(Land::Station)
                        } else if r.state.yard.is_some_and(|y| y.held(pos)) {
                            Some(Land::Protected)
                        } else if let Some(reason) =
                            r.placement_denial(edit, grid, feet, keepers, stock)
                        {
                            Some(Land::Refused(reason))
                        } else {
                            stations = r.survey_stations(edit, grid);
                            None
                        }
                    },
                };
                reason.map(Status::Land)
            }
        } else if !fit || !accessible {
            Some(Status::OutOfReach)
        } else if r.state.yard.is_some_and(|y| y.held(pos))
            || r.state.tank.is_some_and(|t| t.plan.holds(pos))
        {
            Some(Status::Reserved)
        } else {
            None
        };
        let sheltered = tile == Tile::Bench
            && (denial.is_none()
                || matches!(
                    request.action,
                    common_net::msg::orun::mill::Action::Land(
                        common_net::msg::orun::parcel::Action::Look
                    )
                ))
            && r.survey_stations(req.site(), grid)
                .get(&pos)
                .copied()
                .unwrap_or(false);
        let visit = Visit {
            actor,
            tile,
            clock: r.pump.ms,
            request,
            denial,
            sheltered,
        };
        let busy = if request.action.character().is_some() {
            !pool.freight.submit(entity, visit)
        } else if request.action.uses_common_store() || request.action.arch() {
            r.jobs.try_send(Job::Mill(entity, visit, stations)).is_err()
        } else {
            pool.jobs
                .as_ref()
                .unwrap()
                .try_send(Task::Visit(entity, visit, Instant::now(), stations))
                .is_err()
        };
        if busy {
            reject(Status::Busy)
        }
    }
}

// Check the actual native columns, including the public perimeter. A claim
// cannot rely on an unloaded chunk being empty or bridge a cave opening.
pub(super) fn field(
    r: &super::Session,
    grid: &TerrainGrid,
    a: common_net::msg::orun::parcel::Area,
    prior: Option<common_net::msg::orun::parcel::Area>,
) -> Option<common_net::msg::orun::parcel::Status> {
    use common::{
        orun::{self, work},
        terrain::{BlockKind as K, CoordinateConversions},
        vol::ReadVol,
    };
    use common_net::msg::orun::parcel::Status::*;
    if !a.valid() || !r.coverage.includes(a.ground - Vec3::broadcast(4))
        || !r.coverage.includes(a.ground + Vec3::broadcast(10)) {
        return Some(Protected);
    }
    let edge = a.radius + 1;
    for dx in -edge..=edge {
        for dy in -edge..=edge {
            let c = a.ground + Vec3::new(dx, dy, 0);
            if !grid.contains_key_real(c.xy().wpos_to_cpos()) {
                return Some(Terrain);
            }
            if world::orun::audit::public_way(orun::local(c.xy()))
                || work::reserved(c)
                || r.state.yard.is_some_and(|y| y.contains(c))
            {
                return Some(Protected);
            }
            for dz in -2..=a.height {
                let p = c + Vec3::unit_z() * dz;
                if r.checks.iter().any(|set| set.covers(p))
                    || r.state.tank.is_some_and(|t| t.plan.holds(p))
                {
                    return Some(Protected);
                }
                if prior.is_some_and(|b| b.covers(p)) {
                    continue;
                }
                let Ok(block) = grid.get(p) else {
                    return Some(Terrain);
                };
                if block.kind().is_liquid() {
                    return Some(Water);
                }
                let ground = matches!(
                    block.kind(),
                    K::Grass | K::Earth | K::Rock | K::WeakRock | K::Sand | K::Snow
                );
                if dz <= -1 && !ground
                    || p == a.ground && !ground
                    || dz >= 2 && block.is_solid()
                    || (block.is_solid() && !ground)
                {
                    return Some(Terrain);
                }
            }
        }
    }
    None
}
