//! Orun's opt-in, local playtest profile. All ECS reads and terrain changes
//! happen on the game thread. PostgreSQL never runs on a simulation thread.
mod irrigation;
mod ledger;
mod roster;
#[cfg(test)] mod streaming;
use crate::{Settings, client::Client, settings::Protocol};
use common::{
    comp::{self, Player, Pos, Presence},
    event::ClientDisconnectEvent,
    orun::{self, Command, Intent, Outcome, Profile, Receipt, Snapshot, Update},
    terrain::{Block, CoordinateConversions, TerrainGrid},
    uuid::Uuid,
    vol::ReadVol,
};
use common_net::msg::{OrunInvite, OrunInviteResult, ServerGeneral};
use common_state::State;
use parking_lot::Mutex;
use specs::{Entity, Join, WorldExt};
use std::{
    collections::{HashMap, HashSet},
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
    time::{Duration, Instant},
};
use tracing::{error, info};
use vek::Vec3;
use world::orun as district;

enum Job {
    Heartbeat(bool, i64),
    Action(Entity, Uuid, i64, Command, Option<Outcome>),
    Stop(i64),
}
enum Completion {
    Lease(i64, bool, bool),
    Action(Entity, Uuid, Snapshot, Receipt),
}
struct Session {
    profile: Profile,
    host: Uuid,
    channel: irrigation::Channel,
    water_dirty: bool,
    guests: roster::Guests,
    jobs: SyncSender<Job>,
    done: Mutex<Receiver<Completion>>,
    worker: Option<thread::JoinHandle<()>>,
    state: Snapshot,
    sent: HashMap<Entity, Snapshot>,
    acknowledgements: Vec<(Entity, Uuid, Receipt)>,
    online: bool,
    active: bool,
    valid_until: Instant,
    pulse: Instant,
    dirty: bool,
    trace: bool,
    drop_guest: bool,
}

impl Session {
    fn live(&self) -> bool { self.active && self.online && Instant::now() < self.valid_until }
}

#[derive(Default)]
pub struct Room(Option<Session>);

fn run_worker(
    profile: Profile,
    host: Uuid,
    jobs: Receiver<Job>,
    done: SyncSender<Completion>,
    init: SyncSender<Result<Snapshot, String>>,
) -> ledger::Result<()> {
    let dsn = std::env::var("ORUN_DATABASE")?;
    let (mut store, state) = ledger::Ledger::open(&dsn, &profile, host)?;
    init.send(Ok(state))?;
    drop(init);
    for job in jobs {
        match job {
            Job::Heartbeat(present, tick) => {
                let (epoch, suspended) = store.heartbeat(present, tick)?;
                done.send(Completion::Lease(epoch, present, suspended))?;
            },
            Job::Action(entity, actor, epoch, command, denial) => {
                let (state, ack) = store.execute(actor, epoch, command, denial)?;
                info!(id=%ack.id,expected=command.expected,revision=ack.revision,result=?ack.outcome,replay=ack.replay,logs=state.logs,"orun committed");
                done.send(Completion::Action(entity, actor, state, ack))?;
            },
            Job::Stop(tick) => {
                store.close(tick)?;
                break;
            },
        }
    }
    Ok(())
}

impl Room {
    pub fn open(settings: &Settings) -> Result<Self, crate::error::Error> {
        use crate::error::Error::Other;
        if !settings.orun {
            return Ok(Self::default());
        }
        if !cfg!(feature = "worldgen")
            || settings.auth_server_address.is_some()
            || settings.query_address.is_some()
            || settings.max_players > 4
            || settings
                .gameserver_protocols
                .iter()
                .any(|p| !matches!(p, Protocol::Tcp{address} if address.ip().is_loopback()))
        {
            return Err(Other(
                "Orun playtests require worldgen, loopback TCP, 1–4 JoyID accounts, no public \
                 query or auth server"
                    .into(),
            ));
        }
        let campaign = std::env::var("ORUN_CAMPAIGN")
            .map_err(|_| Other("Set ORUN_CAMPAIGN for a fresh local save".into()))?;
        if campaign.is_empty()
            || campaign.len() > 64
            || !campaign
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        {
            return Err(Other("Invalid campaign name".into()));
        }
        let profile = Profile::new(campaign);
        let host = std::env::var("ORUN_HOST_ID")
            .ok()
            .and_then(|s| s.parse::<Uuid>().ok())
            .filter(|id| !id.is_nil())
            .ok_or_else(|| Other("Set ORUN_HOST_ID to the host player ID".into()))?;
        let guests = std::env::var("ORUN_GUEST_IDS")
            .unwrap_or_default()
            .split(',')
            .filter(|s| !s.is_empty())
            .map(str::parse::<Uuid>)
            .collect::<Result<HashSet<_>, _>>()
            .map_err(|_| Other("Invalid guest player ID".into()))?;
        if guests.len() > 3 || guests.contains(&host) || guests.contains(&Uuid::nil()) {
            return Err(Other("Invalid Orun roster".into()));
        }
        let channel = irrigation::Channel::new().map_err(Other)?;
        let (jobs, rx) = mpsc::sync_channel(32);
        let (tx, done) = mpsc::sync_channel(64);
        let (init, ready) = mpsc::sync_channel(1);
        let copy = profile.clone();
        let worker = thread::Builder::new()
            .name("orun-ledger".to_string())
            .spawn(move || {
                if let Err(err) = run_worker(copy, host, rx, tx, init.clone())
                    && init.try_send(Err(err.to_string())).is_err()
                {
                    error!(%err,"orun worker stopped, campaign writes disabled");
                }
            })
            .map_err(|e| Other(e.to_string()))?;
        let state = ready
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| Other("Orun ledger unavailable".into()))?
            .map_err(Other)?;
        let package = profile
            .package
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        info!(%package,?state,"orun loaded");
        let now = Instant::now();
        Ok(Self(Some(Session {
            host,
            guests: roster::Guests::new(guests),
            profile,
            channel,
            water_dirty: true,
            jobs,
            done: Mutex::new(done),
            worker: Some(worker),
            state,
            sent: HashMap::new(),
            acknowledgements: vec![],
            online: false,
            active: false,
            valid_until: now,
            pulse: now,
            dirty: true,
            trace: std::env::var_os("ORUN_TRACE").is_some(),
            drop_guest: cfg!(debug_assertions)
                && std::env::var_os("ORUN_TEST_DROP_GUEST").is_some(),
        })))
    }

    pub fn profile(&self) -> Option<&Profile> { self.0.as_ref().map(|r| &r.profile) }

    pub(crate) fn tracks(&self, key: vek::Vec2<i32>) -> bool {
        self.0.is_some() && (district::at_tree(key) || district::water::keys().contains(&key))
    }

    pub fn admitted(&self, actor: Uuid) -> bool {
        self.0
            .as_ref()
            .is_none_or(|r| r.host == actor || (r.live() && r.guests.contains(actor)))
    }

    pub(crate) fn invite(&self, actor: Uuid, request: OrunInvite) -> OrunInviteResult {
        let Some(r) = &self.0 else {
            return OrunInviteResult::Denied;
        };
        r.guests
            .invite(r.host, actor, r.live(), r.state.epoch, request)
    }

    pub fn overlay(&self) -> district::Overlay {
        district::Overlay {
            felled: self.0.as_ref().is_some_and(|r| r.state.felled),
            diverted: self.0.as_ref().is_some_and(|r| r.state.diverted),
            ..Default::default()
        }
    }

    pub fn submit(
        &self,
        entity: Entity,
        player: &Player,
        client: &Client,
        position: Vec3<f32>,
        fit: bool,
        terrain: &TerrainGrid,
        request: Command,
    ) {
        let Some(r) = &self.0 else { return };
        let actor = player.uuid();
        let reject = |outcome| {
            client.send_fallible(ServerGeneral::Orun(Update {
                state: r.state,
                can_divert: actor == r.host,
                receipt: Some(Receipt {
                    id: request.id,
                    revision: r.state.revision,
                    outcome,
                    replay: false,
                }),
            }))
        };
        if !r.live() || !self.admitted(actor) {
            return reject(Outcome::Unavailable);
        }
        let eye = position + Vec3::unit_z();
        let target = match request.intent {
            Intent::FellOrchardTree => orun::trunk(),
            Intent::SetSluice { .. } if actor != r.host => return reject(Outcome::HostOnly),
            Intent::SetSluice { .. } => orun::board(),
        };
        let delta = target - eye;
        let denial = if !fit {
            Some(Outcome::Exhausted)
        } else if !delta.magnitude_squared().is_finite() || delta.magnitude() > orun::REACH {
            Some(Outcome::OutOfReach)
        } else {
            match request.intent {
                Intent::FellOrchardTree if !r.state.felled && !clear_cut(terrain, eye, delta) => {
                    Some(Outcome::Obstructed)
                },
                Intent::SetSluice { .. }
                    if !r.channel.reachable(terrain, eye, r.state.diverted) =>
                {
                    Some(Outcome::Obstructed)
                },
                _ => None,
            }
        };
        let job = Job::Action(entity, actor, r.state.epoch, request, denial);
        if let Err(e) = r.jobs.try_send(job) {
            reject(match e {
                mpsc::TrySendError::Full(_) => Outcome::Busy,
                _ => Outcome::Unavailable,
            });
        }
    }

    /// Drain before applying native block changes. Do not send an
    /// acknowledgement until collision, the route and the stock projection
    /// have been refreshed.
    pub fn drain(&mut self, state: &State, tick: u64) {
        let Some(r) = &mut self.0 else { return };
        let ecs = state.ecs();
        let players = ecs.read_storage::<Player>();
        let clients = ecs.read_storage::<Client>();
        let online = (&players, &clients).join().any(|(p, _)| p.uuid() == r.host);
        let now = Instant::now();
        if online != r.online || r.pulse.elapsed() >= Duration::from_secs(1) {
            if r.jobs.try_send(Job::Heartbeat(online, tick as i64)).is_ok() {
                r.online = online;
                r.pulse = now;
                if !online {
                    r.active = false;
                }
            } else {
                r.active = false;
            }
        }
        let rx = r.done.lock();
        loop {
            match rx.try_recv() {
                Ok(Completion::Lease(epoch, present, suspended)) => {
                    if epoch != r.state.epoch || present != r.active {
                        info!(epoch, present, suspended, "orun lease");
                    }
                    // The host can return just after the grace deadline but
                    // before the next heartbeat reports suspension.
                    let expired = suspended || epoch != r.state.epoch;
                    r.state.epoch = epoch;
                    r.active = present && r.online && !suspended;
                    r.valid_until = now + Duration::from_secs(6);
                    if expired {
                        r.guests.clear_session();
                        for (entity, _, p) in (&ecs.entities(), &clients, &players).join() {
                            if p.uuid() != r.host {
                                state.emit_event_now(ClientDisconnectEvent(
                                    entity,
                                    comp::DisconnectReason::Kicked,
                                ));
                            }
                        }
                    }
                },
                Ok(Completion::Action(entity, actor, snapshot, ack)) => {
                    // A delayed completion is still a durable edit. The lease
                    // deadline gates new submissions, not committed revisions.
                    if snapshot.epoch != r.state.epoch {
                        continue;
                    }
                    if snapshot.revision > r.state.revision {
                        if snapshot.felled && !r.state.felled {
                            district::tree_voxels(|p, _| state.set_block(p, Block::empty()));
                        }
                        if snapshot.diverted != r.state.diverted {
                            let terrain = state.terrain();
                            let mut updated = 0;
                            for &key in district::water::keys() {
                                if terrain.contains_key_real(key) {
                                    for (pos, block) in
                                        district::water::updates(key, snapshot.diverted)
                                    {
                                        state.set_block(pos, block);
                                        updated += 1;
                                    }
                                }
                            }
                            r.water_dirty = true;
                            info!(
                                tick,
                                revision = snapshot.revision,
                                diverted = snapshot.diverted,
                                crops = snapshot.crop_flow,
                                updated,
                                "orun water changed"
                            );
                        }
                        r.state = snapshot;
                        r.dirty = true;
                    }
                    if r.drop_guest
                        && actor != r.host
                        && ack.outcome == Outcome::Felled
                        && !ack.replay
                    {
                        r.drop_guest = false;
                        info!(id=%ack.id,"orun fault: disconnect visitor before ack");
                        state.emit_event_now(ClientDisconnectEvent(
                            entity,
                            comp::DisconnectReason::Kicked,
                        ));
                    } else {
                        r.acknowledgements.push((entity, actor, ack));
                    }
                },
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    r.active = false;
                    break;
                },
            }
        }
    }

    pub fn publish(&mut self, state: &State, tick: u64) {
        let Some(r) = &mut self.0 else { return };
        let ecs = state.ecs();
        let terrain = state.terrain();
        if r.water_dirty {
            if !r.channel.matches(&terrain, r.state.diverted) {
                if tick % 30 == 0 {
                    error!(tick, "waiting for committed Orun channel blocks");
                }
                return;
            }
            r.water_dirty = false;
        }
        let tree = orun::world(orun::TREE);
        let loaded = [tree, tree + vek::Vec2::unit_y()]
            .into_iter()
            .all(|p| terrain.contains_key_real(p.wpos_to_cpos()));
        if !loaded {
            r.state.route_mm = None;
            r.dirty = true;
        }
        if loaded && r.dirty && tick % 5 == 0 || loaded && r.dirty && !r.acknowledgements.is_empty()
        {
            let start = Instant::now();
            let mut complete = true;
            district::tree_voxels(|p, b| {
                if terrain.get(p).ok().copied()
                    != Some(if r.state.felled { Block::empty() } else { b })
                {
                    complete = false;
                }
            });
            if complete {
                r.state.route_mm =
                    district::crossing(r.state.felled, |p| terrain.get(p).ok().copied());
                r.dirty = r.state.route_mm.is_none();
                if !r.dirty {
                    info!(tick,route_mm=?r.state.route_mm,elapsed_us=start.elapsed().as_micros(),revision=r.state.revision,logs=r.state.logs,"orun route");
                }
            }
        }
        let players = ecs.read_storage::<Player>();
        let positions = ecs.read_storage::<Pos>();
        let presences = ecs.read_storage::<Presence>();
        let clients = ecs.read_storage::<Client>();
        r.sent
            .retain(|e, _| clients.contains(*e) && presences.contains(*e));
        if loaded && r.dirty {
            return;
        }
        for (e, c, p, _, pos) in
            (&ecs.entities(), &clients, &players, &presences, &positions).join()
        {
            if r.trace && tick % 3 == 0 {
                info!(
                    tick,
                    host = p.uuid() == r.host,
                    x = pos.0.x,
                    y = pos.0.y,
                    z = pos.0.z,
                    "orun position"
                );
            }
            if r.sent.get(&e) != Some(&r.state) {
                c.send_fallible(ServerGeneral::Orun(Update {
                    state: r.state,
                    can_divert: p.uuid() == r.host,
                    receipt: None,
                }));
                r.sent.insert(e, r.state);
            }
        }
        for (entity, actor, ack) in r.acknowledgements.drain(..) {
            if let Some(client) = clients.get(entity)
                && players.get(entity).is_some_and(|p| p.uuid() == actor)
                && presences.contains(entity)
            {
                client.send_fallible(ServerGeneral::Orun(Update {
                    state: r.state,
                    can_divert: actor == r.host,
                    receipt: Some(ack),
                }));
                info!(tick,id=%ack.id,"orun acknowledged");
            }
        }
    }

    pub fn trace(&self) -> bool { self.0.as_ref().is_some_and(|r| r.trace) }

    pub fn stop(&mut self, tick: u64) {
        if let Some(r) = self.0.take() {
            let Session {
                jobs, done, worker, ..
            } = r;
            // A full completion queue can stall the worker before it frees
            // space for Stop. Keep draining while the job queue is full.
            let done = done.into_inner();
            let mut stop = Job::Stop(tick as i64);
            while let Err(mpsc::TrySendError::Full(job)) = jobs.try_send(stop) {
                if done.recv().is_err() {
                    break;
                }
                stop = job;
            }
            drop(jobs);
            while done.recv().is_ok() {}
            if let Some(handle) = worker {
                let _ = handle.join();
            }
        }
    }
}

/// Sight stops at the first trunk block. Require all affected cells to be
/// loaded and unchanged, and check the proposed opening against real blocks.
fn clear_cut(terrain: &TerrainGrid, eye: Vec3<f32>, delta: Vec3<f32>) -> bool {
    let mut footprint = HashSet::new();
    let mut complete = true;
    district::tree_voxels(|p, b| {
        if terrain.get(p).ok() != Some(&b) {
            complete = false;
        }
        footprint.insert(p);
    });
    if !complete {
        return false;
    }
    for i in 0..=48 {
        let p = (eye + delta * (i as f32 / 48.)).map(|v| v.floor() as i32);
        let Ok(block) = terrain.get(p) else {
            return false;
        };
        if block.is_solid() {
            let d = orun::local(p.xy()) - orun::TREE;
            let trunk = d.x.abs() <= 1
                && (-1..=0).contains(&d.y)
                && (0..7).contains(&(p.z - orun::TRUNK_HEIGHT));
            return trunk
                && district::crossing(true, |cell| {
                    if footprint.contains(&cell) {
                        Some(Block::empty())
                    } else {
                        terrain.get(cell).ok().copied()
                    }
                }) == Some(26_000);
        }
    }
    false
}
