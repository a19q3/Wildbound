//! The simulation thread checks reach and collision. Two bounded workers
//! service independent bins. Only shared stock and the physical tank
//! enter the existing single-writer queue.
use super::{
    Room,
    home::Lease,
    ledger::mill::{Visit, apply},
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
type Task = (Entity, Visit, Instant);

pub(super) struct Pool {
    jobs: Option<mpsc::SyncSender<Task>>,
    results: Mutex<mpsc::Receiver<Delivery>>,
    workers: Vec<thread::JoinHandle<()>>,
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
                            let Ok((entity, v, when)) = next else { break };
                            let mut reply = v.request.reply(Status::Busy);
                            if when.elapsed() < Duration::from_secs(2) {
                                if db.is_none() {
                                    db = dsn.parse::<postgres::Config>().ok().and_then(|mut c| {
                                        c.connect_timeout(Duration::from_secs(3))
                                            .connect(postgres::NoTls)
                                            .ok()
                                    });
                                }
                                if let Some(client) = db.as_mut() {
                                    match apply(client, &id, instance, epoch, v, false) {
                                        Ok((r, None)) => reply = r,
                                        Ok((_, Some(_))) => {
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
                            if tx.send((entity, v.actor, reply)).is_err() {
                                break;
                            }
                        }
                    })?,
            );
        }
        Ok(Self {
            jobs: Some(jobs),
            results: Mutex::new(results),
            workers,
        })
    }

    pub(super) fn drain(&mut self, out: &mut Vec<Delivery>) {
        out.extend(self.results.get_mut().try_iter());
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
            || r.chart.port != common_net::msg::orun::voyage::Port::Orun
        {
            return reject(Status::Unavailable);
        }
        let pos = request.pos;
        if !common::orun::work::in_bounds(pos) || request.id.is_nil() {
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
        let denial = if !fit || !accessible {
            Some(Status::OutOfReach)
        } else if r.state.yard.is_some_and(|y| y.held(pos))
            || r.state.tank.is_some_and(|t| t.plan.holds(pos))
        {
            Some(Status::Reserved)
        } else {
            None
        };
        let sheltered = tile == Tile::Bench
            && denial.is_none()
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
        let busy = if request.action.uses_common_store() {
            r.jobs.try_send(Job::Mill(entity, visit)).is_err()
        } else {
            pool.jobs
                .as_ref()
                .unwrap()
                .try_send((entity, visit, Instant::now()))
                .is_err()
        };
        if busy {
            reject(Status::Busy)
        }
    }
}
