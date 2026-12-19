//! Keep the simulation running across a lost database connection. A command
//! with an uncertain outcome is never resubmitted by this worker. The player's
//! journal retries it after the room has recovered its durable projection.
use super::ledger::{Ledger, Phase, Result};
use common::{
    orun::{Command, Outcome, Profile, Receipt, Snapshot},
    uuid::Uuid,
};
use common_net::msg::{
    OrunTread,
    orun::{
        dew::{Dew, Reply, Talk},
        pump::{Operate, Pulse},
    },
};
use specs::Entity;
use std::{
    sync::mpsc::{Receiver, SyncSender},
    time::{Duration, Instant},
};
use tracing::{error, info, warn};

pub(super) const LEASE: Duration = Duration::from_secs(6);

#[cfg(test)]
pub(super) type Sample = (u64, u64, usize, u64, u64);

pub(super) type Clocks = Vec<(vek::Vec3<i32>, common::orun::work::Cycle, i64)>;
type Works = (Vec<(common::orun::work::Edit, i64)>, Clocks, Vec<super::ledger::mill::Surface>);
type Change = (common::orun::work::Edit, Clocks);

pub(super) enum Job {
    Range(i64, super::range::Batch),
    ResidentsReady(i64),
    Mill(Entity, super::ledger::mill::Visit, super::works::StationSurvey),
    Heartbeat {
        feet: common::orun::step::Feet,
        caravan: Option<rtsim::rule::orun::caravan::Proposal>,
        weather: Option<super::tank::Conditions>,
        connection: Option<Entity>,
        present: Vec<Uuid>,
        crew: Vec<Uuid>,
        tick: i64,
        sent: Instant,
    },
    Action(Entity, Uuid, i64, Command, Option<Outcome>, super::works::StationSurvey, Option<common::character::CharacterId>),
    Ground(i64, i64, common::terrain::TerrainGrid),
    Dew(i64, Duration, bool, Option<f32>, Option<super::ledger::dew::away::Sun>, common_net::msg::orun::spray::Lane),
    Talk(i64, Entity, Uuid, Talk, bool, vek::Vec3<f32>),
    Assign(OrunTread),
    Step(Snapshot, super::crew::Step, super::works::StationSurvey),
    Pump(Uuid, Operate, Instant),
    Voyage {
        actor: Uuid,
        crew: Vec<Uuid>,
        req: common_net::msg::orun::voyage::Request,
        sent: Instant,
        loft: bool,
    },
    #[cfg(test)]
    Flush(SyncSender<()>),
    #[cfg(test)]
    Inspect(SyncSender<Sample>),
    #[cfg(test)]
    InterruptSettlement,
    Stop(i64),
}
pub(super) enum Completion {
    Mill(Entity, Uuid, common_net::msg::orun::mill::Reply, Option<Snapshot>),
    Range(i64, common_net::msg::orun::voyage::Port, Vec<super::range::Reading>),
    Lease {
        epoch: i64,
        phase: Phase,
        home: Option<super::home::Lease>,
        sent: Instant,
        restored: Option<Snapshot>,
        time: Option<common::resources::TimeOfDay>,
        nursery: Option<(Snapshot, Dew)>,
        works: Option<Works>,
        progress: Clocks,
        pump: Pulse,
        chart: super::fleet::Dispatch,
    },
    Dew(Snapshot, Dew),
    Talk(Entity, Uuid, Reply, Option<(Snapshot, Dew)>, Option<common_net::msg::orun::pump::Observation>, Option<common_net::msg::orun::pump::Joint>),
    Pump(Snapshot, Pulse),
    Voyage(Snapshot, super::fleet::Dispatch, Option<Dew>, Pulse),
    Builder(Snapshot, Option<Uuid>, Option<Entity>),
    Step(Option<(Snapshot, Option<Change>)>),
    Unavailable,
    Action(Entity, Uuid, Snapshot, Receipt, (Option<common::orun::work::Edit>, Clocks), Pulse),
}

struct Worker {
    dsn: String,
    profile: Profile,
    host: Uuid,
    publisher: Uuid,
    store: Option<Ledger>,
    // A queued server pose may predate a repair or a water withdrawal.
    // Simulate against the writer's last commit, never the caller's copy.
    committed: Snapshot,
    connection: Option<Entity>,
    last_pulse: Option<Instant>,
    active_epoch: Option<i64>,
    failed_at: Option<Instant>,
}

impl Worker {
    #[cfg(test)]
    fn open(dsn: String, profile: Profile, host: Uuid) -> Result<(Self, Snapshot)> {
        Self::start(dsn, profile, host, None)
    }

    fn start(
        dsn: String,
        profile: Profile,
        host: Uuid,
        instance: Option<Uuid>,
    ) -> Result<(Self, Snapshot)> {
        let (mut store, snapshot) = match instance {
            Some(i) => Ledger::hosted(&dsn, &profile, host, i)?,
            None => Ledger::open(&dsn, &profile, host)?,
        };
        let snapshot = store.expire_grant(host)?.unwrap_or(snapshot);
        Ok((
            Self {
                dsn,
                profile,
                host,
                publisher: store.publisher,
                store: Some(store),
                committed: snapshot,
                connection: None,
                last_pulse: None,
                active_epoch: None,
                failed_at: None,
            },
            snapshot,
        ))
    }

    fn reconnect(&mut self) -> Result<Snapshot> {
        let (store, state) = Ledger::recover(&self.dsn, &self.profile, self.host, self.publisher)?;
        self.store = Some(store);
        Ok(state)
    }

    fn handle(&mut self, job: Job) -> Result<Option<Completion>> {
        // A home input may still be queued directly behind a departure.
        // Worker ticks and committed labour keep running, player edits do not.
        let at_home = match &job {
            Job::Assign(..) => Some(self.host),
            Job::Pump(actor, ..) => Some(*actor),
            Job::Action(_, actor, ..) => Some(*actor),
            Job::Mill(_, v, _) => Some(v.actor),
            _ => None,
        };
        if let (Some(actor), Some(store)) = (at_home, &self.store)
            && store.fleet.position(&store.chart, actor).0 != common_net::msg::orun::voyage::Port::Orun
        {
            return Ok(None);
        }
        match job {
            Job::Heartbeat {
                caravan,
                feet,
                weather,
                connection,
                present,
                crew,
                tick,
                sent,
            } => {
                // Heartbeats already in the queue when the connection died
                // cannot reopen a session on behalf of a departed host.
                if self.failed_at.is_some_and(|at| sent <= at) || sent.elapsed() >= LEASE {
                    return Ok(None);
                }
                if self.last_pulse.is_some_and(|at| at.elapsed() >= LEASE) {
                    self.store = None;
                }
                let reconnecting = self.store.is_none();
                let mut restored = if reconnecting {
                    Some(self.reconnect()?)
                } else {
                    None
                };
                if sent.elapsed() >= LEASE {
                    return Err("stale recovery heartbeat".into());
                }
                let store = self.store.as_mut().unwrap();
                let rain = weather.as_ref().and_then(|c| c.rain);
                store.weather = weather.map(|c| c.weather);
                let changed = store.refresh_members()?;
                if changed || (store.home.is_some() && restored.is_some()) || self.connection != connection {
                    if let Some(expired) = store.expire_grant(self.host)? {
                        restored = Some(expired);
                    }
                    store.builder = None;
                    self.connection = connection;
                }
                let staying = connection.is_some() || store.home.as_ref().is_some_and(|h| h.runs(&present));
                let (epoch, phase, delivered, progress) = store.heartbeat_with_feet(
                    staying, tick, sent, if reconnecting { Default::default() } else { feet },
                    if reconnecting { None } else { caravan },
                    if reconnecting { None } else { rain },
                )?;
                if store.reconcile_crew(self.host, &crew, sent)? {
                    restored = Some(store.resumed_garden()?.0);
                }
                if self.committed.epoch != epoch && let Some(expired) = store.expire_grant(self.host)? {
                    restored = Some(expired);
                }
                if let Some(state) = &mut restored {
                    state.epoch = epoch;
                    info!(epoch, revision = state.revision, "orun ledger recovered");
                }
                self.failed_at = None;
                self.last_pulse = Some(sent);
                let waking = (reconnecting || self.active_epoch.is_none()) && phase == Phase::Active;
                self.active_epoch = (phase == Phase::Active).then_some(epoch);
                Ok(Some(Completion::Lease {
                    epoch,
                    phase,
                    sent,
                    home: store.home.clone(),
                    time: waking.then(|| store.resumed_time()).flatten(),
                    nursery: if phase != Phase::Active {
                        // Grace and suspended heartbeats already accounted for
                        // absolute events and labour inside the room lock.
                        Some(store.resumed_garden()?)
                    } else {
                        let nursery = if waking {
                            Some(store.resumed_garden()?)
                        } else { store.nursery_pulse()? };
                        let latest = store.move_pulse()?.or(nursery);
                        if delivered { Some(store.resumed_garden()?) } else { latest }
                    },
                    progress,
                    works: if restored.is_some() { Some((store.public_works()?,store.cycles(None)?,store.surfaces()?)) } else { None },
                    restored,
                    pump: store.pump,
                    chart: (store.chart.clone(), store.fleet.clone()),
                }))
            },
            Job::Talk(epoch, entity, actor, request, eligible, pos) => {
                if self.active_epoch != Some(epoch)
                    || self.last_pulse.is_none_or(|at| at.elapsed() >= LEASE) {
                    return Ok(None);
                }
                let store = self.store.as_mut().unwrap();
                let eligible = eligible && if request.at_tap() {
                    actor == self.host && common_net::msg::orun::dew::by_tap(pos)
                } else if let Some(common_net::msg::orun::nursery::Care::Wild(call)) = request.care {
                    call.near(pos)
                } else if let Some(care) = request.care {
                    common_net::msg::orun::nursery::near(care.target(), pos)
                } else {
                    store.still_near(self.committed, pos)?
                };
                let (ack, changed) = store.handle_carrier(self.committed, actor, request, eligible)?;
                let colony = (ack.result == common_net::msg::orun::dew::Decision::Captured
                    && matches!(request.care, Some(common_net::msg::orun::nursery::Care::Wild(_))))
                    .then_some(store.pump.colony);
                let joint = matches!(request.care, Some(common_net::msg::orun::nursery::Care::Temper(
                    common_net::msg::orun::temper::Task::Fire { .. }
                ))).then_some(store.pump.joint);
                Ok(Some(Completion::Talk(entity,actor,ack,changed,colony,joint)))
            },
            Job::Range(epoch, batch) => {
                let port = batch.port;
                let updates = if self.active_epoch == Some(epoch)
                    && self.last_pulse.is_some_and(|at| at.elapsed() < LEASE)
                    && batch.sent.elapsed() < LEASE
                {
                    self.store.as_mut().unwrap().range(epoch, batch)?
                } else { vec![] };
                Ok(Some(Completion::Range(epoch, port, updates)))
            },
            Job::Mill(entity, visit, survey) => {
                if self.active_epoch.is_none() || self.last_pulse.is_none_or(|t| t.elapsed() >= LEASE) {
                    return Ok(None);
                }
                let store = self.store.as_mut().unwrap();
                let (reply, update, local) = store.mill_surveyed(visit, &survey)?;
                debug_assert!(local.is_none());
                Ok(Some(Completion::Mill(entity, visit.actor, reply, update)))
            },
            Job::ResidentsReady(seen) => {
                if let Some(store) = self.store.as_mut() {
                    store.publish_residents(seen)?;
                }
                Ok(None)
            },
            Job::Ground(epoch, revision, grid) => {
                if self.active_epoch == Some(epoch) && self.committed.revision == revision {
                    self.store.as_mut().unwrap().prepare_routes(self.committed, Some(&grid))?;
                }
                Ok(None)
            },
            Job::Dew(epoch, dt, night, nearest, sun, lane) => {
                if self.active_epoch != Some(epoch)
                    || self.last_pulse.is_none_or(|at| at.elapsed() >= LEASE)
                {
                    return Ok(None);
                }
                // A committed edit may still be waiting for live collision
                // to catch up. Never take a stride on the previous surface.
                let store = self.store.as_mut().unwrap();
                if store.route_dirty { return Ok(None); }
                store.observe(sun);
                store.set_lane(lane);
                Ok(store.run_carrier(self.committed, dt, night, nearest)?
                    .map(|(state, dew)| Completion::Dew(state, dew)))
            },
            Job::Voyage { actor, crew, req, sent, loft } => {
                if self.active_epoch != Some(req.epoch)
                    || self.last_pulse.is_none_or(|at| at.elapsed() >= LEASE)
                    || sent.elapsed() >= LEASE
                {
                    return Ok(None);
                }
                let store = self.store.as_mut().unwrap();
                // A sluice edit can have won the queue without changing the chart.
                if loft && !store.loft_open(sent) { return Ok(None); }
                Ok(store.sail(actor, &crew, sent, Some(req))?
                    .map(|(s, chart)| Completion::Voyage(s, (chart, store.fleet.clone()), store.voyage_carrier(s), store.pump)))
            },
            Job::Pump(actor, request, sent) => {
                if self.active_epoch != Some(request.epoch)
                    || self.last_pulse.is_none_or(|at| at.elapsed() >= LEASE)
                    || sent.elapsed() >= LEASE
                {
                    return Ok(None);
                }
                Ok(self
                    .store
                    .as_mut()
                    .unwrap()
                    .operate(actor, request, sent)?
                    .map(|(state, pump)| Completion::Pump(state, pump)))
            },
            Job::Assign(request) => {
                if self.active_epoch != Some(request.epoch)
                    || self.last_pulse.is_none_or(|at| at.elapsed() >= LEASE)
                {
                    return Ok(None);
                }
                Ok(self
                    .store
                    .as_mut()
                    .unwrap()
                    .assign_tread(self.host, request)?
                    .map(|(state, builder)| Completion::Builder(state, builder, self.connection)))
            },
            Job::Step(expected, step, survey) => {
                let applied = if self.active_epoch == Some(expected.epoch)
                    && self.last_pulse.is_some_and(|at| at.elapsed() < LEASE)
                {
                    self.store.as_mut().unwrap().progress(expected, step, &survey)?
                } else { None };
                let result = match applied {
                    Some((s, Some(edit))) => Some((s, Some((edit, self.store.as_mut().unwrap().cycles(Some(s.revision))?)))),
                    Some((s, None)) => Some((s,None)),
                    None => None,
                };
                Ok(Some(Completion::Step(result)))
            },
            Job::Action(entity, actor, epoch, command, denial, survey, keeper) => {
                if self.active_epoch != Some(epoch)
                    || self.last_pulse.is_none_or(|at| at.elapsed() >= LEASE)
                {
                    return Ok(None);
                }
                let (state, ack) = self
                    .store
                    .as_mut()
                    .unwrap()
                    .execute_surveyed(actor, epoch, command, denial, &survey, keeper)?;
                info!(id=%ack.id,expected=command.expected,revision=ack.revision,result=?ack.outcome,replay=ack.replay,logs=state.logs,jug=?state.jug,"orun committed");
                let edit = match command.intent {
                    common::orun::Intent::Reclaim(part) if !ack.replay && ack.outcome == Outcome::Reclaimed =>
                        Some(part.removal()),
                    common::orun::Intent::Refit(op) if !ack.replay && ack.outcome == Outcome::Refitted =>
                        Some(op.edit),
                    common::orun::Intent::Production(req) if !ack.replay && matches!(ack.outcome,
                        Outcome::Queued | Outcome::Stocking | Outcome::Collected | Outcome::Stopped | Outcome::PriorityChanged
                        | Outcome::ShuttersClosed | Outcome::ShuttersOpen | Outcome::SawPowered
                    ) => Some(req.site()),
                    common::orun::Intent::Work(edit) | common::orun::Intent::FitPart(edit) if !ack.replay && matches!(ack.outcome,
                        Outcome::Excavated | Outcome::Packed | Outcome::Founded |
                        Outcome::Decked | Outcome::Built | Outcome::Reclaimed |
                        Outcome::Sawing | Outcome::BoardsReady | Outcome::HarvestLogs | Outcome::HarvestReeds |
                        Outcome::Charring | Outcome::Firing | Outcome::Charred | Outcome::Fired |
                        Outcome::Smelting | Outcome::Smelted | Outcome::BentElbow |
                        Outcome::FittedValve | Outcome::OpenedValve | Outcome::ClosedValve
                    ) => Some(edit.site(ack.outcome)),
                    _ => None,
                };
                let tank_changed = !ack.replay && !survey.is_empty()
                    && matches!(ack.outcome, Outcome::TankBuilt | Outcome::TankPacked);
                let clocks = if edit.is_some() || tank_changed {
                    self.store.as_mut().unwrap().cycles(Some(ack.revision))?
                } else {
                    Vec::new()
                };
                let work = (edit, clocks);
                let pump = self.store.as_ref().unwrap().pump;
                Ok(Some(Completion::Action(entity, actor, state, ack, work, pump)))
            },
            #[cfg(test)]
            Job::InterruptSettlement => {
                self.store.as_mut().unwrap().interrupt_settlement = true;
                Ok(None)
            },
            #[cfg(test)]
            Job::Inspect(send) => {
                send.send(self.store.as_ref().ok_or("missing writer")?.schedule_sample())?;
                Ok(None)
            },
            #[cfg(test)]
            Job::Flush(done) => {
                done.send(()).unwrap();
                Ok(None)
            },
            Job::Stop(tick) => {
                // A socket can fail after the last pulse. Explicit shutdown
                // should still skip grace if a fresh connection is available.
                if let Some(mut store) = self.store.take()
                    && store.close(tick).is_ok()
                {
                    return Ok(None);
                }
                self.reconnect()?;
                self.store.as_mut().unwrap().close(tick)?;
                Ok(None)
            },
        }
    }

    fn process(&mut self, job: Job) -> Option<Completion> {
        match self.handle(job) {
            Ok(result) => {
                match &result {
                    Some(Completion::Lease { epoch, restored, nursery, .. }) => {
                        self.committed = nursery.map(|(s, _)| s).or(*restored).unwrap_or(self.committed);
                        self.committed.epoch = *epoch;
                    },
                    Some(Completion::Mill(_, _, _, Some(s)) | Completion::Voyage(s, ..) | Completion::Step(Some((s, _))) | Completion::Dew(s, _) | Completion::Pump(s, _)
                        | Completion::Builder(s, _, _) | Completion::Action(_, _, s, _, _, _)
                        | Completion::Talk(_, _, _, Some((s, _)), _, _)) => self.committed = *s,
                    _ => {},
                }
                result
            },
            Err(err) => {
                if self.failed_at.is_none() {
                    warn!(%err, "orun ledger unavailable, waiting for a fresh heartbeat");
                }
                self.store = None;
                self.active_epoch = None;
                self.failed_at = Some(Instant::now());
                Some(Completion::Unavailable)
            },
        }
    }
}

pub(super) fn run(
    dsn: String,
    profile: Profile,
    host: Uuid,
    instance: Option<Uuid>,
    jobs: Receiver<Job>,
    done: SyncSender<Completion>,
    init: SyncSender<std::result::Result<(Snapshot, Works, Option<super::home::Lease>, super::fleet::Dispatch, common::terrain::exploration::Coverage), String>>,
) {
    let (mut worker, state) = match Worker::start(dsn, profile, host, instance) {
        Ok(pair) => pair,
        Err(err) => {
            let _ = init.send(Err(err.to_string()));
            return;
        },
    };
    let store = worker.store.as_mut().unwrap();
    let works = match store.public_works().and_then(|edits| Ok((edits, store.cycles(None)?, store.surfaces()?))) {
        Ok(works) => works,
        Err(err) => {
            let _ = init.send(Err(err.to_string()));
            return;
        },
    };
    let home = worker.store.as_ref().unwrap().home.clone();
    let store = worker.store.as_ref().unwrap();
    let chart = (store.chart.clone(), store.fleet.clone());
    if init.send(Ok((state, works, home, chart, store.coverage))).is_err() {
        return;
    }
    drop(init);
    for job in jobs {
        if matches!(job, Job::Stop(_)) {
            if let Err(err) = worker.handle(job) {
                error!(%err, "could not close Orun, retaining the last durable heartbeat");
            }
            break;
        }
        if let Some(result) = worker.process(job)
            && done.send(result).is_err()
        {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        client::Client,
        orun::{Room, Session, district, irrigation::Channel},
    };
    use common::{
        orun::{self, Intent},
        resources::GameMode,
        terrain::{CoordinateConversions, MapSizeLg, TerrainChunk},
        vol::ReadVol,
    };
    use common_state::State;
    use specs::{Builder, WorldExt};
    use std::sync::{Arc, mpsc};
    use vek::Vec2;

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
    fn missed_commits_restore_live_collision_and_replay_without_a_second_yield() -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|s| s.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let guest = Uuid::new_v4();
        let profile = Profile::new(format!("recover-{host}"));
        let mut state = State::server(
            State::pools(GameMode::Server),
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(0)),
            |_| {},
        );
        state.ecs_mut().register::<Client>();
        state.ecs_mut().register::<common::comp::Presence>();
        crate::events::register_event_busses(state.ecs_mut());
        let entity = state.ecs_mut().create_entity().build();
        let tree = orun::world(orun::TREE);
        let tree_keys = [tree, tree + Vec2::unit_y()].map(|p| p.wpos_to_cpos());
        for key in tree_keys
            .into_iter()
            .chain(district::water::keys().iter().copied())
            .chain(district::terrace::keys())
            .collect::<std::collections::HashSet<_>>()
        {
            state.insert_chunk(
                key,
                Arc::new(district::generate(key, Default::default()).unwrap()),
            );
        }
        let route =
            |felled| district::crossing(felled, |pos| state.terrain().get(pos).ok().copied());
        assert_eq!(route(false), Some(31796));
        let (mut worker, baseline) = Worker::open(dsn, profile.clone(), host)?;
        let pulse = |online: bool, tick| Job::Heartbeat {
            caravan: None,
            weather: None,
            feet: Default::default(),
            crew: vec![],
            connection: online.then_some(entity),
            present: Vec::new(),
            tick,
            sent: Instant::now(),
        };
        let Some(Completion::Lease {
            epoch,
            phase: Phase::Active,
            ..
        }) = worker.process(pulse(true, 1))
        else {
            panic!("host lease")
        };
        let cut = Command {
            id: Uuid::new_v4(),
            expected: 0,
            intent: Intent::FellOrchardTree,
        };
        let gate = Command {
            id: Uuid::new_v4(),
            expected: 1,
            intent: Intent::SetSluice { diverted: true },
        };
        let fit = Command {
            id: Uuid::new_v4(),
            expected: 3,
            intent: Intent::SetPlank { fitted: true },
        };
        let draw = Command {
            id: Uuid::new_v4(),
            expected: 4,
            intent: Intent::DrawWater,
        };
        let pour = Command {
            id: Uuid::new_v4(),
            expected: 5,
            intent: Intent::WaterHerbs,
        };
        let dig = Command {
            id: Uuid::new_v4(),
            expected: 6,
            intent: Intent::Gallery(orun::gallery::Edit {
                index: 19,
                dig: true,
            }),
        };
        let commands = [
            (guest, cut),
            (host, gate),
            (guest, fit),
            (host, draw),
            (host, pour),
            (host, dig),
        ];
        // Lose all completions after PostgreSQL commits, before the server
        // thread gets a chance to project any change onto loaded chunks.
        for (actor, command) in commands {
            if command == fit {
                let request = OrunTread {
                    epoch,
                    expected: 2,
                    builder: Some(guest),
                };
                assert!(matches!(
                    worker.process(Job::Assign(request)),
                    Some(Completion::Builder(s, Some(id), _)) if s.revision == 3 && id == guest
                ));
            }
            let Some(Completion::Action(_, _, _, ack, _, _)) =
                worker.process(Job::Action(entity, actor, epoch, command, None, Default::default(), None))
            else {
                panic!("missing commit")
            };
            assert!(!ack.replay);
            assert_eq!(ack.revision, command.expected + 1);
        }
        // Finish both rows of the lower passage and answer the pump in
        // this very campaign. Lose every reply, including the field note.
        let mut mask = 1 << 19;
        let mut revision = 7;
        for index in [7, 18, 6, 17, 5, 16, 4] {
            let dig = Command {
                id: Uuid::new_v4(),
                expected: revision,
                intent: Intent::Gallery(orun::gallery::Edit { index, dig: true }),
            };
            let Some(Completion::Action(_, _, _, ack, _, _)) =
                worker.process(Job::Action(entity, host, epoch, dig, None, Default::default(), None))
            else {
                panic!("missing dig")
            };
            assert_eq!(ack.outcome, Outcome::Dug);
            mask |= 1 << index;
            revision = ack.revision;
        }
        use common_net::msg::orun::pump::Stage;
        let start = Instant::now();
        for (ms, stage) in [
            (0, Stage::Still),
            (250, Stage::Dipped),
            (500, Stage::Open),
            (1500, Stage::Echo),
            (3100, Stage::Running),
        ] {
            let request = Operate {
                epoch,
                expected: revision,
                control: common_net::msg::orun::pump::Control::Bowl,
            };
            let Some(Completion::Pump(state, pump)) =
                worker.process(Job::Pump(host, request, start + Duration::from_millis(ms)))
            else {
                panic!("missing pump action")
            };
            assert_eq!(pump.stage, stage);
            revision = state.revision;
        }
        assert_eq!(revision, 19);
        use common_net::msg::orun::pump::Control::{Brace, Transfer};
        for (control, load, tilted) in [
            (Transfer, 6, true), (Brace, 3, false), (Transfer, 1, false),
            (Brace, 2, false), (Transfer, 6, true),
        ] {
            let action = Operate { epoch, expected: revision, control };
            let Some(Completion::Pump(state, pump)) =
                worker.process(Job::Pump(host, action, start + Duration::from_millis(3200)))
            else { panic!("missing load response") };
            assert_eq!((pump.plate.load(), pump.plate.tilted()), (load, tilted));
            assert_eq!((state.logs, state.jug.watered, state.crop_flow, pump.notes), (0, 2, 2, 1));
            assert_eq!(pump.plate.cells().filter(|(_, wet)| *wet).count(), 7);
            assert!(worker.process(Job::Pump(host, action, start + Duration::from_millis(3201))).is_none());
            revision = state.revision;
        }
        assert_eq!(revision, 24);
        // A committed dig was never delivered to the game thread.
        let cell = orun::world(Vec2::new(124, 383)).with_z(orun::SEA + 23);
        let edit = orun::work::Edit { pos: cell, tile: orun::work::Tile::Cut };
        let dig = Command { id: Uuid::new_v4(), expected: revision, intent: Intent::Work(edit) };
        assert!(matches!(worker.process(Job::Action(entity, host, epoch, dig, None, Default::default(), None)),
            Some(Completion::Action(_, _, _, ack, (Some(e), _), _)) if e == edit
                && ack.outcome == Outcome::Excavated && !ack.replay));
        revision += 1;
        worker.store.as_mut().unwrap().fail_writes()?;
        let stale = pulse(true, 2);
        assert!(matches!(
            worker.process(pulse(true, 2)),
            Some(Completion::Unavailable)
        ));
        assert!(worker.process(stale).is_none());
        assert!(
            worker
                .process(Job::Action(entity, guest, epoch, cut, None, Default::default(), None))
                .is_none()
        );
        let (jobs, _rx) = mpsc::sync_channel(2);
        let (tx, done) = mpsc::sync_channel(2);
        let mut room = Room(Some(Session::new(
            profile,
            host,
            [guest].into_iter().collect(),
            Channel::new()?,
            baseline,
            jobs,
            done,
        )));
        let recovery = worker.process(pulse(false, 3)).expect("reconnect");
        assert!(matches!(recovery, Completion::Lease {
            phase: Phase::Grace(_),
            restored: Some(_),
            ..
        }));
        tx.send(recovery)?;
        room.drain(&state, 3);
        assert!(!room.admitted(guest));
        let room_state = room.0.as_ref().unwrap().state;
        assert_eq!(
            (
                room_state.epoch,
                room_state.revision,
                room_state.logs,
                room_state.crop_flow
            ),
            (epoch, revision, 0, 2)
        );
        assert!(room_state.planked);
        let face = orun::gallery::cell(19).unwrap();
        assert_eq!(room_state.gallery, mask);
        assert_eq!(room.0.as_ref().unwrap().pump.notes, 1);
        assert_eq!(
            state.get_block(face),
            Some(district::gallery::block(19, false))
        );
        assert_eq!((room_state.jug.watered, room_state.jug.remaining()), (2, 1));
        for key in district::terrace::keys() {
            assert!(district::terrace::matches(key, baseline.jug, |p| state.get_block(p)));
        }
        assert!(district::arch::matches(false, |p| state.get_block(p)));
        room.publish(&state, 4);
        assert!(!room.0.as_ref().unwrap().published);
        state.apply_terrain_changes(|_, _| {});
        room.publish(&state, 5);
        let restored = room.0.as_ref().unwrap();
        assert!(restored.published);
        assert_eq!(restored.state.fill, 1);
        assert_eq!(state.get_block(cell), Some(edit.tile.block()));
        assert_eq!(
            state.get_block(face),
            Some(district::gallery::block(19, true))
        );
        use common_net::msg::OrunStatus;
        let sent = restored.valid_until - LEASE;
        let OrunStatus::HostAway { seconds } = restored.status(sent) else {
            panic!("missing grace countdown")
        };
        assert!((1..=90).contains(&seconds));
        assert_eq!(
            restored.status(sent + Duration::from_secs(2)),
            OrunStatus::HostAway {
                seconds: seconds.saturating_sub(2)
            }
        );
        assert_eq!(restored.status(sent + LEASE), OrunStatus::Recovering);
        for index in (4..8).chain(16..20) {
            assert_eq!(
                state.get_block(orun::gallery::cell(index).unwrap()),
                Some(district::gallery::block(index, true))
            );
        }
        assert!(restored.pump.plate.tilted());
        // The wet tread contains one parcel taken from a source. Verify
        // the entire published surface, including the downstream cell.
        let mut water = 0;
        for (p, block) in world::orun_plate::surface(restored.pump) {
            let actual = state.get_block(p).expect("loaded pump surface");
            assert_eq!(actual, block, "recovered pump surface at {p:?}");
            water += usize::from(actual.kind().is_liquid());
        }
        assert_eq!(water, 7);
        let tread = common_net::msg::orun::pump::doorway().map(|v| v.floor() as i32);
        assert_eq!(state.get_block(tread).unwrap().kind().is_liquid(), restored.pump.door_flow().wet());
        assert!(restored.channel.matches(&state.terrain(), true));
        for key in district::terrace::keys() {
            assert!(district::terrace::matches(key, restored.state.jug, |p| {
                state.get_block(p)
            }));
        }
        assert!(district::arch::matches(true, |p| state.get_block(p)));
        assert_eq!(restored.state.route_mm, Some(26000));
        assert_eq!(route(true), Some(26000));
        assert!(!room.admitted(guest));
        assert!(matches!(
            worker.process(pulse(true, 6)),
            Some(Completion::Lease {
                phase: Phase::Active,
                ..
            })
        ));
        for (actor, command) in commands.into_iter().chain([(host, dig)]) {
            let Some(Completion::Action(_, _, current, ack, _, _)) = worker.process(Job::Action(
                entity,
                actor,
                epoch,
                command,
                Some(Outcome::OutOfReach), Default::default(), None,
            )) else {
                panic!("missing replay")
            };
            assert!(ack.replay);
            assert_eq!(ack.revision, command.expected + 1);
            assert_eq!(
                (current.revision, current.logs, current.crop_flow),
                (revision, 0, 2)
            );
        }
        worker.store.as_mut().unwrap().fail_writes()?;
        worker.handle(Job::Stop(7))?;
        drop(worker.store.take());
        let (mut last, final_state) = Ledger::open(&worker.dsn, &worker.profile, host)?;
        assert_eq!(last.pump.notes, 1);
        assert_eq!(last.pump.plate, restored.pump.plate);
        let key = world::orun_plate::key();
        let mut chunk = district::generate(key, room.overlay()).unwrap();
        world::orun_plate::restore(&mut chunk, last.pump.plate);
        let origin = key.cpos_to_wpos().with_z(0);
        for (p, b) in world::orun_plate::updates(last.pump.plate) {
            assert_eq!(chunk.get(p - origin).ok(), Some(&b));
        }
        assert_eq!(final_state.jug, room_state.jug);
        assert_eq!(final_state.gallery, room_state.gallery);
        assert_eq!(final_state.fill, 1);
        assert_eq!(last.heartbeat(false, 8)?, (epoch, Phase::Suspended));
        assert_eq!(
            (final_state.revision, final_state.logs, final_state.planked),
            (revision, 0, true)
        );
        Ok(())
    }
}
