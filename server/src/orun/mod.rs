//! Orun's local campaigns and operator-hosted homes. All ECS reads and terrain
//! changes happen on the game thread. PostgreSQL never runs on a simulation
//! thread.
mod carry;
mod checks;
mod crew;
#[cfg(test)] mod crossing;
mod home;
mod footing;
pub(crate) mod freight;
mod irrigation;
mod ledger;
mod mill;
mod pollen;
pub(crate) mod range;
mod roster;
pub(crate) mod solo;
#[cfg(test)] mod streaming;
mod tank;
pub(crate) mod tide;
mod travel;
mod voyage;
mod fleet;
use common_net::msg::orun::voyage::Port;
mod works;
pub(crate) use travel::constrain_keepers;
mod worker;
use crate::{Settings, client::Client};
use common::{
    comp::{self, Player, Pos, Presence},
    event::ClientDisconnectEvent,
    orun::{self, Command, Intent, Outcome, Profile, Receipt, Snapshot, Update},
    terrain::{Block, CoordinateConversions, TerrainChunk, TerrainGrid},
    uuid::Uuid,
    vol::ReadVol,
};
use common_net::msg::{
    OrunInvite, OrunInviteResult, OrunStatus, OrunTread, ServerGeneral,
    orun::{
        dew::{Dew, Reply, Talk},
        pump::{self, Operate, Pulse},
    },
};
use common_state::State;
use ledger::Phase;

/// Short-lived operator reservation. Settle one ticket through exactly
/// the gameplay ledger, without opening a listener or ticking production.
pub(crate) fn settle_home() -> ledger::Result<()> {
    let dsn = std::env::var("WILDBOUND_HOME_DATABASE")?;
    let id = std::env::var("ORUN_CAMPAIGN")?;
    let instance = std::env::var("WILDBOUND_HOME_INSTANCE")?.parse()?;
    let admin = home::administrator(&dsn, &id, instance)?;
    let profile = common_net::msg::orun_profile(id.clone());
    let (mut store, _) = ledger::Ledger::hosted(&dsn, &profile, admin, instance)?;
    store.move_pulse()?;
    let mut tx = store.db.transaction()?;
    store.home.as_ref().ok_or("missing operator lease")?.release(&mut tx, &id)?;
    tx.commit()?;
    Ok(())
}
use parking_lot::Mutex;
use specs::{Entity, Join, WorldExt};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Weak,
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};
use tracing::{error, info};
use vek::Vec3;
use worker::{Completion, Job, LEASE};
use world::orun as district;

#[derive(Default)]
struct Published {
    bands: HashMap<works::Band, u64>,
    window: Option<(vek::Vec2<i32>, u32)>,
    workshops: Vec<orun::work::Workshop>,
    state: Option<Snapshot>,
    status: Option<OrunStatus>,
    builder: Option<Option<Uuid>>,
    pump: Option<Pulse>,
    dew: Option<Dew>,
    chart: Option<i64>,
}

/// The disconnect event is handled after the room publishes this tick.
/// Block the whole old connection, including retries already in the worker.
/// A returning player has a different ECS generation and can replay normally.
#[derive(PartialEq)]
enum VisitorDrop {
    Off,
    Armed,
    Disconnected(Entity),
}

struct Session {
    profile: Profile,
    coverage: common::terrain::exploration::Coverage,
    host: Uuid,
    home: Option<home::Lease>,
    keepers: Option<crate::persistence::Scope>,
    present: Vec<Uuid>,
    chart: common_net::msg::orun::voyage::Chart,
    fleet: fleet::Fleet,
    home_deadline: Option<Instant>,
    channel: irrigation::Channel,
    works: HashMap<works::Band, common_net::msg::orun::work::Patch>,
    changed_bands: HashSet<works::Band>,
    checks: Vec<common_net::msg::orun::Check>,
    water_dirty: bool,
    terrace_dirty: bool,
    plate_dirty: bool,
    crossing: carry::Crossing,
    guests: roster::Guests,
    jobs: SyncSender<Job>,
    done: Mutex<Receiver<Completion>>,
    worker: Option<thread::JoinHandle<()>>,
    state: Snapshot,
    sent: HashMap<Entity, Published>,
    carrier_replies: Vec<(Entity, Uuid, Reply)>,
    mills: Option<mill::Pool>,
    mill_replies: Vec<mill::Delivery>,
    surfaces: HashMap<Uuid, ledger::mill::Surface>,
    acknowledgements: Vec<(Entity, Uuid, Receipt)>,
    connection: Option<Entity>,
    builder: Option<Uuid>,
    pump: Pulse,
    pump_sampled: Instant,
    dew: Option<Dew>,
    dew_dt: Duration,
    jet_lane: common_net::msg::orun::spray::Lane,
    flower_watch: pollen::Watch,
    step_watch: footing::Watch,
    ranges: [range::Projection; 3],
    ramp: Option<tide::Ramp>,
    sun: Option<ledger::dew::away::Sun>,
    ground_sent: Option<(i64, i64)>,
    crew_time: Duration,
    crew_pending: bool,
    crew_chunks: HashMap<vek::Vec2<i32>, Arc<TerrainChunk>>,
    phase: Option<Phase>,
    published: bool,
    retired_tank: Option<orun::tank::Plan>,
    presence_changed: Instant,
    valid_until: Instant,
    pulse: Instant,
    #[cfg(test)]
    scripted_pulse: bool,
    dirty: bool,
    orchard_chunks: [Weak<TerrainChunk>; 2],
    trace: bool,
    drop_guest: VisitorDrop,
}

impl Session {
    fn new(
        profile: Profile,
        host: Uuid,
        guests: HashSet<Uuid>,
        channel: irrigation::Channel,
        state: Snapshot,
        jobs: SyncSender<Job>,
        done: Receiver<Completion>,
    ) -> Self {
        let now = Instant::now();
        Self {
            host,
            home: None,
            keepers: None,
            present: Vec::new(),
            chart: Default::default(),
            fleet: Default::default(),
            home_deadline: None,
            guests: roster::Guests::new(guests),
            profile,
            coverage: Default::default(),
            channel,
            works: HashMap::new(),
            changed_bands: HashSet::new(),
            checks: checks::build(),
            water_dirty: true,
            terrace_dirty: true,
            plate_dirty: false,
            crossing: carry::Crossing::default(),
            jobs,
            done: Mutex::new(done),
            worker: None,
            state,
            sent: HashMap::new(),
            carrier_replies: vec![],
            mills: None,
            mill_replies: vec![],
            surfaces: HashMap::new(),
            acknowledgements: vec![],
            connection: None,
            builder: None,
            pump: Pulse::default(),
            pump_sampled: now,
            dew: None,
            dew_dt: Duration::ZERO,
            jet_lane: Default::default(),
            ranges: Default::default(),
            ramp: None,
            flower_watch: Default::default(),
            step_watch: Default::default(),
            sun: None,
            ground_sent: None,
            crew_time: Duration::ZERO,
            crew_pending: false,
            crew_chunks: HashMap::new(),
            phase: None,
            published: false,
            retired_tank: None,
            presence_changed: now,
            valid_until: now,
            pulse: now,
            #[cfg(test)]
            scripted_pulse: false,
            dirty: true,
            orchard_chunks: Default::default(),
            trace: std::env::var_os("ORUN_TRACE").is_some(),
            drop_guest: if cfg!(debug_assertions)
                && std::env::var_os("ORUN_TEST_DROP_GUEST").is_some()
            {
                VisitorDrop::Armed
            } else {
                VisitorDrop::Off
            },
        }
    }

    fn overlay(&self) -> district::Overlay {
        district::Overlay {
            felled: self.state.felled,
            jug: self.state.jug,
            planked: self.state.planked,
            gallery: self.state.gallery,
            diverted: self.state.diverted,
            ..Default::default()
        }
    }

    fn restore_plate(&self, key: vek::Vec2<i32>, chunk: &mut TerrainChunk) {
        if world::mordane::contains(key) {
            world::mordane::restore(key, chunk, self.fleet.coast(&self.chart, Port::Mordane).face());
            return;
        }
        if world::pelagos::contains(key) {
            let chart = self.fleet.coast(&self.chart, Port::Pelagos);
            world::pelagos::restore(key, chunk, chart.flowing(self.pump.ms), chart.sample.is_some());
            world::pelagos::restore_crossing(key, chunk, chart.walk(), chart.installed_span());
            if chart.intake() != common_net::msg::orun::voyage::Intake::Hidden {
                world::pelagos::restore_intake(key, chunk, chart.intake());
            }
            return;
        }
        self.restore_work(key, chunk);
        world::orun_sill::restore_ridge(key, chunk, self.pump.joint.bank.ridge);
        voyage::mark(key, chunk, &self.chart, self.pump);
        tank::restore(key, chunk, self.state.tank);
        let shaded = self.dew.and_then(|d| d.family).is_some_and(|f| f.shaded);
        world::orun_nursery::restore(key, chunk, shaded);
        if key == world::orun_cistern::key() {
            world::orun_cistern::restore(chunk, self.dew.and_then(|d| d.cistern));
        }
        if key == world::orun_plate::key() {
            world::orun_plate::restore(chunk, self.pump.plate);
            use common::vol::WriteVol;
            for (p,b) in world::orun_plate::surface(self.pump) {
                chunk.set(p-key.cpos_to_wpos().with_z(0),b).expect("pump path");
            }
        }
    }

    fn always_on(&self) -> bool { self.home.as_ref().is_some_and(|h| h.always_on) }

    fn runs_world(&self) -> bool {
        self.connection.is_some()
            || self
                .home
                .as_ref()
                .is_some_and(|h| h.runs(&self.present))
    }

    fn status(&self, now: Instant) -> OrunStatus {
        if !self.published || now >= self.valid_until {
            return OrunStatus::Recovering;
        }
        match self.phase {
            Some(Phase::Active) if self.runs_world() => OrunStatus::Active,
            Some(Phase::Grace(remaining)) if !self.runs_world() => {
                // Start at the observed pulse, never the time it left the queue.
                let deadline = self.valid_until - LEASE + remaining;
                let left = deadline.saturating_duration_since(now);
                let seconds = left.as_millis().div_ceil(1000).min(90) as u8;
                OrunStatus::HostAway { seconds }
            },
            _ => OrunStatus::Recovering,
        }
    }

    fn project_dew(&mut self, dew: Dew, state: &State) {
        if self.dew.and_then(|d| d.cistern) != dew.cistern {
            self.crew_chunks.remove(&world::orun_cistern::key());
        }
        if self.dew.and_then(|d| d.family).is_some_and(|f| f.shaded)
            != dew.family.is_some_and(|f| f.shaded)
        {
            self.crew_chunks.remove(&world::orun_nursery::garden_key());
        }
        if dew.family.is_some_and(|family| family.shaded)
            && self.dew.and_then(|d| d.family).is_none_or(|family| !family.shaded)
            && state.terrain().contains_key_real(world::orun_nursery::garden_key())
        {
            for (p, b) in world::orun_nursery::blind() { state.set_block(p, b); }
        }
        if self.dew.map(|old| old.cistern) != Some(dew.cistern)
            && state.terrain().contains_key_real(world::orun_cistern::key()) {
            for (pos, block) in world::orun_cistern::cells(dew.cistern) {
                state.set_block(pos, block);
            }
        }
        self.dew = Some(dew);
    }

    fn project_ridge(&mut self, raised: bool, state: &State) {
        if raised != self.pump.joint.bank.ridge {
            let key = orun::gallery::key();
            self.crew_chunks.remove(&key);
            if state.terrain().contains_key_real(key) {
                let (p, b) = world::orun_sill::ridge(raised);
                state.set_block(p, b);
            }
        }
    }

    fn project_pump(&mut self, pump: Pulse, state: &State) {
        self.project_ridge(pump.joint.bank.ridge, state);
        if state.terrain().contains_key_real(voyage::key())
            && self.chart.basin(self.pump.ms) != self.chart.basin(pump.ms)
        {
            for (pos, block) in self.chart.basin(pump.ms) {
                state.set_block(pos, block);
            }
        }
        if self.pump.refuge() != pump.refuge() && state.terrain().contains_key_real(voyage::key()) {
            for (pos, lamp) in voyage::lanterns(pump) {
                state.set_block(pos, lamp);
            }
        }
        if self.pump.plate != pump.plate
            || self.pump.colony.moving != pump.colony.moving
            || self.pump.colony.southbound != pump.colony.southbound
            || self.pump.door_flow().wet() != pump.door_flow().wet()
        {
            self.crew_chunks.remove(&world::orun_plate::key());
            if state.terrain().contains_key_real(world::orun_plate::key()) {
                for (p, block) in world::orun_plate::surface(pump) {
                    state.set_block(p, block);
                }
                self.plate_dirty = true;
            }
        }
        let delta = self.fleet.coast(&self.chart, Port::Pelagos);
        if delta.flowing(self.pump.ms) != delta.flowing(pump.ms) {
            self.project_channel(&delta, pump.ms, state);
        }
        if pump.ms != self.pump.ms {
            self.pump_sampled = Instant::now();
        }
        self.pump = pump;
    }

    fn live(&self) -> bool { self.status(Instant::now()) == OrunStatus::Active }

    /// Ordinary commits and a recovered baseline must change exactly the
    /// same loaded blocks before the next collision/route check.
    fn project(&mut self, mut snapshot: Snapshot, state: &State, tick: u64) {
        if snapshot.revision != self.state.revision || snapshot.epoch != self.state.epoch {
            self.crew_chunks.clear();
        }
        if snapshot.revision == self.state.revision && snapshot.epoch == self.state.epoch {
            self.state.arch_run = snapshot.arch_run;
        }
        if snapshot.revision > self.state.revision {
            if let Some(old) = self.state.tank
                && !snapshot.tank.is_some_and(|t| t.plan == old.plan)
            {
                self.retired_tank = Some(old.plan);
            }
            tank::project(state, self.state.tank, snapshot.tank);
            if snapshot.felled && !self.state.felled {
                district::tree_voxels(|p, _| state.set_block(p, Block::empty()));
            }
            if snapshot.jug != self.state.jug {
                use district::terrace;
                let before = self.state.jug;
                let after = snapshot.jug;
                let terrain = state.terrain();
                if before.spilled > 0 && after.spilled == 0
                    && terrain.contains_key_real(district::arch::key())
                {
                    for (p, _) in terrace::updates(district::arch::key(), before) {
                        state.set_block(p, Block::empty());
                    }
                }
                for (key, changed) in [
                    (terrace::pool_key(), before.remaining() != after.remaining()),
                    (terrace::bed_key(), before.watered != after.watered),
                    (district::arch::key(), before.spilled != after.spilled),
                ] {
                    if changed && terrain.contains_key_real(key) {
                        for (p, b) in terrace::updates(key, after) {
                            state.set_block(p, b);
                        }
                    }
                }
                self.terrace_dirty = true;
                info!(
                    tick,
                    revision = snapshot.revision,
                    ?after,
                    "orun hand watering"
                );
            }
            if snapshot.gallery != self.state.gallery
                && state.terrain().contains_key_real(orun::gallery::key())
            {
                let changed = snapshot.gallery ^ self.state.gallery;
                for (i, (p, b)) in district::gallery::updates(snapshot.gallery).enumerate() {
                    if changed & (1 << i) != 0 {
                        state.set_block(p, b);
                    }
                }
            }
            if snapshot.planked != self.state.planked
                && state.terrain().contains_key_real(district::arch::key())
            {
                for (pos, block) in district::arch::updates(snapshot.planked) {
                    state.set_block(pos, block);
                }
            }
            if snapshot.diverted != self.state.diverted {
                let terrain = state.terrain();
                let mut updated = 0;
                for &key in district::water::keys() {
                    if terrain.contains_key_real(key) {
                        for (pos, block) in district::water::updates(key, snapshot.diverted) {
                            state.set_block(pos, block);
                            updated += 1;
                        }
                    }
                }
                self.water_dirty = true;
                info!(
                    tick,
                    revision = snapshot.revision,
                    diverted = snapshot.diverted,
                    crops = snapshot.crop_flow,
                    updated,
                    "orun water changed"
                );
            }
            if snapshot.planked {
                self.builder = None;
            }
            // Only the tree can change the orchard route. A reservation
            // must not put the room into recovery until the next path check.
            if snapshot.felled == self.state.felled {
                snapshot.route_mm = self.state.route_mm;
            } else {
                self.dirty = true;
            }
            self.state = snapshot;
            self.published = false;
        }
    }
}

#[derive(Default)]
pub struct Room(Option<Session>);

impl Room {
    pub fn open(settings: &Settings) -> Result<Self, crate::error::Error> {
        use crate::error::Error::Other;
        settings.check_orun()?;
        let campaign = std::env::var("ORUN_CAMPAIGN")
            .map_err(|_| Other("Set ORUN_CAMPAIGN for a fresh local save".into()))?;
        if campaign.is_empty()
            || common_net::msg::orun::is_solo(&campaign)
            || campaign.len() > 64
            || !campaign
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        {
            return Err(Other("Invalid campaign name".into()));
        }
        let profile = common_net::msg::orun_profile(campaign);
        if profile.campaign.starts_with(home::PREFIX) {
            let instance = std::env::var("WILDBOUND_HOME_INSTANCE")
                .ok()
                .and_then(|s| s.parse().ok())
                .filter(|id: &Uuid| !id.is_nil())
                .ok_or_else(|| Other("Missing home reservation".into()))?;
            let dsn = std::env::var("WILDBOUND_HOME_DATABASE")
                .ok()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| Other("Missing home database".into()))?;
            return Self::hosted(profile, instance, dsn);
        }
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
        Self::launch(profile, host, guests, Self::database()?)
    }

    fn database() -> Result<String, crate::Error> {
        std::env::var("ORUN_DATABASE")
            .ok()
            .filter(|dsn| !dsn.trim().is_empty())
            .ok_or_else(|| crate::Error::Other("Set ORUN_DATABASE for Orun".into()))
    }

    fn launch(
        profile: Profile,
        host: Uuid,
        guests: HashSet<Uuid>,
        dsn: String,
    ) -> Result<Self, crate::Error> {
        Self::start(profile, host, guests, dsn, None)
    }

    fn hosted(profile: Profile, instance: Uuid, dsn: String) -> Result<Self, crate::Error> {
        let host = home::administrator(&dsn, &profile.campaign, instance)
            .map_err(|_| crate::Error::Other("Home reservation unavailable".into()))?;
        Self::start(profile, host, HashSet::new(), dsn, Some(instance))
    }

    fn start(
        profile: Profile,
        host: Uuid,
        guests: HashSet<Uuid>,
        dsn: String,
        instance: Option<Uuid>,
    ) -> Result<Self, crate::Error> {
        use crate::error::Error::Other;
        let channel = irrigation::Channel::new().map_err(Other)?;
        let (jobs, rx) = mpsc::sync_channel(32);
        let (tx, done) = mpsc::sync_channel(64);
        let (init, ready) = mpsc::sync_channel(1);
        let ledger = common_base::startup::phase("ledger_open");
        let copy = profile.clone();
        let mill_dsn = dsn.clone();
        let worker = thread::Builder::new()
            .name("orun-ledger".to_string())
            .spawn(move || worker::run(dsn, copy, host, instance, rx, tx, init))
            .map_err(|e| Other(e.to_string()))?;
        let (state, works, home, chart, coverage) = ready
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| Other("Orun ledger unavailable".into()))?
            .map_err(Other)?;
        drop(ledger);
        let package = profile
            .package
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        info!(%package,?state,"orun loaded");
        let mut session = Session::new(profile, host, guests, channel, state, jobs, done);
        for (edit, rev) in works.0 { session.put_work(edit, rev, None); }
        session.put_cycles(works.1);
        for surface in works.2 { session.install_surface(surface, None); }
        (session.chart, session.fleet) = chart;
        session.coverage = coverage;
        session.worker = Some(worker);
        if let Some(h) = home {
            if h.world {
                session.keepers = Some(crate::persistence::Scope::new(
                    mill_dsn.clone(), session.profile.campaign.clone(), h.instance, h.generation,
                ));
            }
            if h.always_on {
                session.mills = Some(mill::Pool::new(mill_dsn, session.profile.campaign.clone(), &h)
                    .map_err(|e| Other(e.to_string()))?);
            }
            session.guests = roster::Guests::new(h.members.clone());
            session.home = Some(h);
        }
        Ok(Self(Some(session)))
    }

    pub(crate) fn handle_reeds(&self, ecs: &specs::World,
        writer: &mut crate::persistence::character_updater::CharacterUpdater) {
        if let Some(r) = self.0.as_ref().filter(|r| r.keepers.is_some())
            && let Some(outcome) = r.pump.joint.restoration.last
        {
            let j = r.pump.joint;
            writer.reeds(ecs, outcome.start.number, (j.trial.rack.head, j.bank.seal != orun::sill::Seal::Bare));
        }
    }

    pub(crate) fn keeper_scope(&self) -> Option<crate::persistence::Scope> {
        self.0.as_ref()?.keepers.clone()
    }

    pub(crate) fn instance(&self) -> Option<(Uuid, i64)> {
        self.0
            .as_ref()?
            .home
            .as_ref()
            .map(|h| (h.instance, h.generation))
    }

    pub(crate) fn retired(&self) -> bool {
        self.0.as_ref().is_some_and(|r| {
            r.home.as_ref().is_some_and(|h| {
                h.draining || r.home_deadline.is_some_and(|end| Instant::now() >= end)
            })
        })
    }

    pub(crate) fn coverage(&self) -> common::terrain::exploration::Coverage {
        self.0.as_ref().map(|r| r.coverage).unwrap_or_default()
    }

    pub fn profile(&self) -> Option<&Profile> { self.0.as_ref().map(|r| &r.profile) }

    pub(crate) fn tracks(&self, key: vek::Vec2<i32>) -> bool {
        self.0
            .as_ref()
            .is_some_and(|r| r.checks.iter().any(|c| c.key == key)
                || world::pelagos::contains(key)
                || world::mordane::contains(key)
                || key == voyage::key()
                || key == world::orun_nursery::garden_key()
                || key == world::orun_nursery::bench_key()
                || key == orun::tank::header().xy().wpos_to_cpos()
                || r.state.tank.is_some_and(|t| t.plan.keys().contains(&key))
                || r.works.keys().any(|(k, _)| *k == key))
    }

    pub(crate) fn player_limit(&self, settings: &Settings) -> usize {
        usize::from(if self.0.as_ref().is_some_and(Session::always_on) {
            settings.world_max_players
        } else {
            settings.max_players
        })
    }

    pub(crate) fn may_barter(&self, a: Uuid, b: Uuid) -> bool {
        self.0.as_ref().is_some_and(|r| {
            r.fleet.listed && r.live() && a != b && self.admitted(a) && self.admitted(b)
                && r.fleet.position(&r.chart, a).0 == r.fleet.position(&r.chart, b).0
        })
    }

    pub fn admitted(&self, actor: Uuid) -> bool {
        self.0.as_ref().is_none_or(|r| {
            if !r.fleet.listed && !r.chart.allowed(actor) { return false; }
            if let Some(h)=&r.home {
                return !h.draining && (r.host==actor || h.residents.contains(&actor)
                   || (r.live() && h.members.contains(&actor)));
            }
            r.host == actor
                || (!common_net::msg::orun::is_solo(&r.profile.campaign)
                    && r.live()
                    && r.guests.contains(actor))
        })
    }

    pub(crate) fn invite(&self, actor: Uuid, request: OrunInvite) -> OrunInviteResult {
        let Some(r) = &self.0 else {
            return OrunInviteResult::Denied;
        };
        if r.home.is_some() || common_net::msg::orun::is_solo(&r.profile.campaign) {
            return OrunInviteResult::Denied;
        }
        r.guests
            .invite(r.host, actor, r.live(), r.state.epoch, request)
    }

    pub(crate) fn advance_garden(&mut self, dt: Duration, time: common::resources::TimeOfDay, speed: f64) {
        if let Some(r) = &mut self.0 {
            r.sun = Some(ledger::dew::away::Sun::sample(time, speed));
        }
        self.advance_dew(dt, time.day_period().is_dark());
    }

    pub(crate) fn advance_dew(&mut self, dt: Duration, night: bool) {
        // The hosted replay found no overall saving from distance sampling
        // once it included transfer checkpoints. Resolve every active tick.
        let away = self.0.as_ref().is_some_and(|r|
            r.chart.port != common_net::msg::orun::voyage::Port::Orun);
        self.advance_carriers(dt, night, (!away).then_some(0.));
    }

    fn advance_carriers(&mut self, dt: Duration, night: bool, nearest: Option<f32>) {
        let Some(r) = &mut self.0 else { return };
        if !r.live() {
            r.dew_dt = Duration::ZERO;
            r.crew_time = Duration::ZERO;
            return;
        }
        if r.state.arch_run.is_some() || r.state.yard.is_some_and(|y| y.job.is_some()) {
            r.crew_time = (r.crew_time + dt.min(Duration::from_millis(200)))
                .min(Duration::from_millis(orun::crew::STEP_MS));
        } else {
            r.crew_time = Duration::ZERO;
        }
        r.dew_dt = (r.dew_dt + dt).min(Duration::from_millis(200));
        // A warm reconnect can retain both the epoch and a distant wake
        // tick, but the new session has no pose to measure distance from.
        let nearest = if r.dew.is_some() { nearest } else { Some(0.) };
        if r.jobs.try_send(Job::Dew(r.state.epoch, r.dew_dt, night, nearest, r.sun, r.jet_lane)).is_ok() {
            r.dew_dt = Duration::ZERO;
        }
    }

    pub(crate) fn talk(
        &self,
        entity: Entity,
        actor: Uuid,
        pos: Vec3<f32>,
        terrain: &TerrainGrid,
        request: Talk,
        keepers: &[Vec3<f32>],
    ) {
        let Some(r) = &self.0 else { return };
        if !r.live() || !self.admitted(actor) {
            return;
        }
        let Some(dew) = r.dew else {
            return;
        };
        use common_net::msg::orun::nursery::Care;
        let (near, target) = if request.at_tap() {
            use common_net::msg::orun::dew::{by_tap, tap};
            (r.host == actor && by_tap(pos), tap())
        } else if let Some(care @ Care::Temper(task)) = request.care {
            use common_net::msg::orun::{temper::Task, voyage::Station};
            let point = care.target();
            let loaded = match task {
                Task::Bond { .. } => {
                    let water = point.floor().as_::<i32>() + Vec3::new(0, 3, 1);
                    r.fleet.view(&r.chart, actor).at(pos) == Some(Station::Vent)
                        && (pos.z - point.z).abs() <= 0.8
                        && terrain.contains_key_real(water.xy().wpos_to_cpos())
                        && terrain.get(water).is_ok_and(|b| b.kind() == common::terrain::BlockKind::Water)
                },
                Task::Fire { .. } => r.pump.joint.bank.ridge
                    && clear_sill_target(terrain, pos + Vec3::unit_z(), point),
            };
            (loaded && common_net::msg::orun::nursery::near(point, pos),
                point + Vec3::unit_z() * 0.85)
        } else if let Some(care @ Care::Wing(task)) = request.care {
            (r.flower_watch.wing(entity, pos, task, Instant::now()), care.target() + Vec3::unit_z() * 0.8)
        } else if let Some(Care::Wild(call)) = request.care {
            use common_net::msg::orun::wild::Gesture;
            let present = matches!(call.gesture, Gesture::Send | Gesture::Screen) || r.pump.wild(call.slot).is_some();
            (present && call.near(pos), call.target() + Vec3::unit_z() * 0.48)
        } else if let Some(Care::Trail(task)) = request.care {
            use common_net::msg::orun::mist::{Site, Task};
            let site = task.site();
            let loaded = site.supported(|p| {
                if !terrain.contains_key_real(p.xy().wpos_to_cpos()) { return None; }
                terrain.get(p).ok().copied()
            });
            (Site::at(pos) == Some(site) && (loaded || task == Task::Light),
                site.feet() + Vec3::unit_z() * 0.7)
        } else if let Some(Care::Survey(find)) = request.care {
            (find.near(pos) && find.supported(|p| terrain.get(p).ok().copied()),
                find.point() + Vec3::unit_z() * 0.6)
        } else if let Some(Care::Terrace(job)) = request.care {
            (job.spot().near(pos), job.spot().feet() + Vec3::unit_z() * 0.55)
        } else if let Some(common_net::msg::orun::nursery::Care::Flower(task)) = request.care {
            (r.flower_watch.allows(entity, pos, task, Instant::now()), task.flower().root() + Vec3::unit_z() * 0.8)
        } else if let Some(care) = request.care {
            let point = care.target();
            (common_net::msg::orun::nursery::near(point, pos), point + Vec3::unit_z() * 1.25)
        } else {
            (!r.fleet.carrier_away() && dew.can_handle(actor) && dew.nearby(pos), dew.pos + Vec3::unit_z() * 0.8)
        };
        let blocked = matches!(request.care, Some(Care::Shade | Care::Lash | Care::Trail(common_net::msg::orun::mist::Task::Weave)))
            && world::orun_nursery::blind().any(|(p, _)|
                keepers.iter().any(|feet| common::orun::work::occupied(p, *feet)));
        let eligible = !blocked
            && request.epoch == r.state.epoch
            && request.sequence == dew.sequence
            && near
            && terrain.contains_key_real(target.xy().map(|v| v.floor() as i32).wpos_to_cpos())
            && matches!(
                terrain
                    .ray(pos + Vec3::unit_z(), target)
                    .until(Block::is_solid)
                    .cast()
                    .1,
                Ok(None)
            );
        let _ = r
            .jobs
            .try_send(Job::Talk(r.state.epoch, entity, actor, request, eligible, pos));
    }

    pub(crate) fn operate_pump(
        &self, actor: Uuid, pos: Vec3<f32>, terrain: &TerrainGrid, request: Operate,
    ) {
        let Some(r) = &self.0 else { return };
        let eye = pos + Vec3::unit_z();
        let target = request.control.target();
        let range = eye.distance(target);
        let shared = !request.control.branch() && r.fleet.listed
            && r.home.as_ref().is_some_and(|home| home.residents.contains(&actor));
        if r.live() && (actor == r.host || shared) && self.admitted(actor)
            && r.fleet.position(&r.chart, actor).0 == Port::Orun
            && request.epoch == r.state.epoch && request.expected == r.state.revision
            && (request.control != pump::Control::Sight || pump::aligned(pos))
            && range.is_finite() && range <= request.control.reach()
            && terrain.contains_key_real(target.xy().map(|v| v.floor() as i32).wpos_to_cpos())
            && matches!(terrain.ray(eye, target).until(Block::is_solid).cast().1, Ok(None))
        {
            let _ = r.jobs.try_send(Job::Pump(actor, request, Instant::now()));
        }
    }

    pub(crate) fn assign_tread(&self, actor: Uuid, request: OrunTread) {
        if let Some(r) = &self.0
            && actor == r.host
            && r.live()
            && r.chart.port == common_net::msg::orun::voyage::Port::Orun
            && !common_net::msg::orun::is_solo(&r.profile.campaign)
            && request.epoch == r.state.epoch
            && request.expected == r.state.revision
            && request.builder.is_none_or(|guest| r.guests.contains(guest))
        {
            let _ = r.jobs.try_send(Job::Assign(request));
        }
    }

    pub(crate) fn restore_plate(&self, key: vek::Vec2<i32>, chunk: &mut TerrainChunk) {
        if let Some(r) = &self.0 {
            r.restore_plate(key, chunk);
        }
    }

    pub fn overlay(&self) -> district::Overlay {
        self.0.as_ref().map(Session::overlay).unwrap_or_default()
    }

    pub fn submit(
        &self,
        entity: Entity,
        player: &Player,
        keeper: Option<common::character::CharacterId>,
        client: &Client,
        position: Vec3<f32>,
        fit: bool,
        plank_occupied: bool,
        gallery_occupied: bool,
        keepers: &[Vec3<f32>],
        terrain: &TerrainGrid,
        request: Command,
    ) {
        let Some(r) = &self.0 else { return };
        if r.drop_guest == VisitorDrop::Disconnected(entity) {
            return;
        }
        let actor = player.uuid();
        let reject = |outcome| {
            client.send_fallible(ServerGeneral::Orun(Update {
                state: r.state,
                is_host: actor == r.host,
                land_registry: r.always_on(),
                coverage: r.coverage,
                workshops: r.home.as_ref().map_or_else(Vec::new, |h| h.workshops(actor).to_vec()),
                receipt: Some(Receipt {
                    id: request.id,
                    revision: r.state.revision,
                    outcome,
                    replay: false,
                }),
            }))
        };
        if !r.live() {
            // Only publish() can send a new status. Never include a
            // half-applied snapshot in a rejection. The player journal
            // keeps the original command until the room is active again.
            return;
        }
        if !self.admitted(actor) || r.fleet.position(&r.chart, actor).0 != Port::Orun {
            return reject(Outcome::Unavailable);
        }
        let eye = position + Vec3::unit_z();
        let target = match request.intent {
            Intent::FellOrchardTree => orun::trunk(),
            Intent::Spill => return reject(Outcome::Unavailable),
            // Replays must reach the saved receipt even after the grant is spent.
            Intent::SetPlank { .. } => orun::plank_rim(),
            Intent::Work(edit) | Intent::FitPart(edit) | Intent::Reclaim(edit) => edit.target(),
            Intent::Drawing(_) => eye,
            Intent::Refit(op) => op.edit.target(),
            Intent::Production(req) => req.site().target(),
            Intent::Tank { .. } => eye, // The operation determines the working face.
            Intent::Crew { order, .. } => match order {
                orun::crew::Order::Frame { beam: p, .. } |
                orun::crew::Order::Supply { rack: p, .. } |
                orun::crew::Order::Pitch(p) | orun::crew::Order::Brace(p) =>
                    orun::crew::centre(p) + Vec3::unit_z() * 0.5,
                orun::crew::Order::Assemble | orun::crew::Order::AssembleFromRacks => r.state.joinery.drawing.and_then(|s| s.pin)
                    .map_or(eye, |site| orun::crew::centre(site.anchor) + Vec3::unit_z() * 0.5),
                orun::crew::Order::Pack => r.state.yard.map_or(eye, |y| orun::crew::centre(y.source)),
                _ => eye,
            },
            // Any admitted keeper can rescue the wild clutch. Only the host
            // can install the diversion or reclaim its timber.
            Intent::TendSill { task, .. } if task.carry() =>
                orun::clutch::target(task == orun::sill::Task::NestEggs),
            Intent::Gallery(_) | Intent::ClearSill { .. } | Intent::SetSluice { .. }
                if actor != r.host && !r.home.as_ref().is_some_and(|h| h.always_on) =>
                    return reject(Outcome::HostOnly),
            Intent::TendSill { task, .. } if actor != r.host && !(r.always_on() && task.public_service()) =>
                return reject(Outcome::HostOnly),
            Intent::DrawWater | Intent::WaterHerbs if actor != r.host => {
                return reject(Outcome::HostOnly);
            },
            Intent::WaterHerbs | Intent::TendSill { task: orun::sill::Task::Haul, .. }
                if r.crossing.pending() => return reject(Outcome::Busy),
            Intent::TendSill { task, .. } if task.flume() => orun::clutch::target(false),
            Intent::TendSill { task, .. } if task.at_rack() => orun::sounding::target(task),
            Intent::TendSill { task, .. } if task.at_post() => orun::warning::target(),
            Intent::TendSill { task: orun::sill::Task::Scatter, .. } => orun::sill::ridge_target(),
            Intent::ClearSill { .. } | Intent::TendSill { .. } => orun::sill::brush_target(),
            Intent::DrawWater => orun::jug::pool(),
            Intent::WaterHerbs => orun::jug::bed(),
            Intent::SetSluice { .. } => orun::board(),
            Intent::Gallery(edit) => {
                let Some(p) = edit.target() else { return reject(Outcome::Obstructed) };
                p
            },
        };
        let delta = target - eye;
        let off_chart = !r.coverage.includes(target.map(|v| v.floor() as i32))
            || matches!(request.intent, Intent::Tank { op: orun::tank::Op::Place(plan), .. }
                if !r.coverage.includes(plan.outlet)
                    || !plan.cells().all(|(p, _, _)| r.coverage.includes(p)));
        let denial = if off_chart {
            Some(Outcome::OutOfReach)
        } else if !fit {
            Some(Outcome::Exhausted)
        } else if !delta.magnitude_squared().is_finite() || delta.magnitude() > orun::REACH {
            Some(Outcome::OutOfReach)
        } else {
            match request.intent {
                Intent::Tank { epoch, op } => r.tank_denial(actor, epoch, op, terrain, position, keepers),
                Intent::Crew { epoch, order } =>
                    r.order_denial(actor, epoch, order, terrain, position, keepers),
                Intent::Production(req) => r.production_denial(req, terrain, position),
                Intent::Drawing(_) | Intent::Refit(_) | Intent::Reclaim(_) if request.expected != r.state.revision => Some(Outcome::Stale),
                Intent::Reclaim(part) if part.tile == orun::work::Tile::Cut
                    || r.work_tile(part.pos) != Some(part.tile) => Some(Outcome::Stale),
                Intent::Reclaim(part) if actor != r.host
                    && !r.home.as_ref().is_some_and(|h| h.permits(actor, |w| w.permits(part))) =>
                    Some(Outcome::HostOnly),
                Intent::Reclaim(part) => r.work_denial(part.removal(), terrain, position, keepers),
                Intent::Refit(op) => r.refit_denial(actor, op, terrain, position, keepers),
                Intent::Drawing(op) => r.drawing_denial(op, terrain, position),
                Intent::FitPart(e) if !r.state.joinery.drawing.is_some_and(|d| d.includes(e))
                    || r.works.get(&(e.pos.xy().wpos_to_cpos(), e.pos.z.div_euclid(4)))
                        .and_then(|patch| patch.tile(e.pos)).is_some_and(|t| t != orun::work::Tile::Cut) =>
                    Some(Outcome::Stale),
                Intent::Work(e) | Intent::FitPart(e) if actor != r.host
                    && !r.home.as_ref().is_some_and(|h| h.permits(actor, |site| site.permits(e)))
                    && !r.state.yard.is_some_and(|y|y.permits(actor,e)) =>
                    Some(Outcome::HostOnly),
                Intent::Work(_) | Intent::FitPart(_) if request.expected != r.state.revision => Some(Outcome::Stale),
                Intent::Work(edit) | Intent::FitPart(edit) => r.work_denial(edit, terrain, position, keepers),
                Intent::DrawWater | Intent::WaterHerbs
                    if !carry::reachable(
                        terrain,
                        eye,
                        request.intent == Intent::DrawWater,
                        r.state.jug,
                    ) =>
                {
                    Some(Outcome::Obstructed)
                },
                Intent::TendSill { task: orun::sill::Task::NestEggs, .. }
                    if position.z < target.z - 0.1 => Some(Outcome::Obstructed),
                Intent::TendSill { task, .. }
                    if task.west() && task != orun::sill::Task::NestEggs
                        && eye.x >= target.x - 0.5 => Some(Outcome::Obstructed),
                Intent::TendSill { task: orun::sill::Task::Rake, .. }
                    if keepers.iter().any(|&feet| orun::work::occupied(orun::sill::ridge(), feet)) =>
                    Some(Outcome::WorkOccupied),
                Intent::ClearSill { .. } | Intent::TendSill { .. }
                    if !clear_sill_target(terrain, eye, target) => Some(Outcome::Obstructed),
                Intent::Gallery(edit) if !edit.dig && gallery_occupied => {
                    Some(Outcome::GalleryOccupied)
                },
                Intent::Gallery(edit) if !clear_gallery(terrain, eye, r.state.gallery, edit) => {
                    Some(Outcome::Obstructed)
                },
                Intent::SetPlank { .. } if plank_occupied => Some(Outcome::Occupied),
                Intent::SetPlank { fitted }
                    if !clear_plank(terrain, eye, r.state.planked, fitted) =>
                {
                    Some(Outcome::Obstructed)
                },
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
        let survey = match request.intent {
            Intent::Tank { op, .. } if denial.is_none() => r.survey_tank(op, terrain),
            Intent::Production(req) if denial.is_none() => r.survey_stations(req.site(), terrain),
            Intent::Reclaim(part) if denial.is_none() => r.survey_stations(part.removal(), terrain),
            Intent::Refit(op) if denial.is_none() => r.survey_stations(op.edit, terrain),
            Intent::Work(e) | Intent::FitPart(e) if denial.is_none() => r.survey_stations(e, terrain),
            _ => Default::default(),
        };
        let job = Job::Action(entity, actor, r.state.epoch, request, denial, survey, keeper);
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
        if let Some(pool) = &mut r.mills {
            pool.tick();
            for (delivery, surface) in pool.drain() {
                if let Some(s) = surface {
                    r.install_surface(s, Some(state));
                }
                r.mill_replies.push(delivery);
            }
        }
        let ecs = state.ecs();
        let players = ecs.read_storage::<Player>();
        let clients = ecs.read_storage::<Client>();
        let connection = (&ecs.entities(), &players, &clients)
            .join()
            .find_map(|(e, p, _)| (p.uuid() == r.host).then_some(e));
        let now = Instant::now();
        r.flower_watch.sample(now, (&ecs.entities(), &players, &clients, &ecs.read_storage::<Pos>())
            .join().map(|(e, _, _, p)| (e, p.0)));
        let mut present = Vec::new();
        if r.home.is_some() {
            r.home_deadline.get_or_insert(now + LEASE);
            present.extend((&players, &clients).join().map(|(p, _)| p.uuid()));
            present.sort_unstable();
        }
        if connection != r.connection || present != r.present {
            if connection != r.connection {
                r.builder = None;
            }
            // A listed world's lease does not depend on its observers.
            // Joining or leaving must not suspend unrelated residents.
            if !r.always_on() || connection != r.connection || r.phase.is_none() {
                r.phase = None;
                r.presence_changed = now;
            }
            r.connection = connection;
            r.present = present;
        }
        if r.live() && r.chart.port == common_net::msg::orun::voyage::Port::Orun {
            let ground = ecs.read_storage::<comp::PhysicsState>();
            let hp = ecs.read_storage::<comp::Health>();
            r.step_watch.sample(now, r.pump,
                r.dew.and_then(|dew| dew.family.map(|f| f.shoal)),
                (&ecs.entities(), &players, &clients, &ecs.read_storage::<Presence>(), &ecs.read_storage::<Pos>())
                    .join().filter(|(e, _, _, presence, _)| {
                        matches!(presence.kind, comp::PresenceKind::Character(_))
                            && ground.get(*e).is_some_and(|g| g.on_ground.is_some())
                            && !hp.get(*e).is_some_and(|h| h.is_dead)
                    }).map(|(e, _, _, _, pos)| (e, pos.0)));
        } else {
            r.step_watch = Default::default();
        }
        let due = r.pulse.elapsed() >= Duration::from_secs(1);
        #[cfg(test)]
        let due = due && !r.scripted_pulse;
        if r.pulse < r.presence_changed || due {
            let caravan = r.caravan_step(state);
            let weather = Some(r.conditions(state));
            if r.jobs
                .try_send(Job::Heartbeat {
                    caravan,
                    feet: r.step_watch.take(),
                    weather,
                    connection,
                    present: r.present.clone(),
                    crew: (&players, &clients, &ecs.read_storage::<Presence>()).join()
                        .filter(|(_, _, p)| matches!(p.kind, comp::PresenceKind::Character(_)))
                        .map(|(p, _, _)| p.uuid()).collect(),
                    tick: tick as i64,
                    sent: now,
                })
                .is_ok()
            {
                r.pulse = now;
            } else if !r.always_on() {
                // Listed worlds retry next tick under the existing lease.
                // Only a completed heartbeat may extend its deadline.
                r.phase = None;
            }
        }
        loop {
            match r.done.get_mut().try_recv() {
                Ok(Completion::Mill(entity, actor, reply, update)) => {
                    if let Some(snapshot) = update && snapshot.epoch == r.state.epoch {
                        r.project(snapshot,state,tick);
                    }
                    r.mill_replies.push((entity,actor,reply));
                },
                Ok(Completion::Range(epoch, port, readings)) => {
                    r.ranges[port as usize].receive(epoch, port, readings);
                },
                Ok(Completion::Step(result)) => {
                    r.crew_pending = false;
                    if let Some((snapshot, installed)) = result && snapshot.epoch == r.state.epoch {
                        if let Some((edit, clocks)) = installed {
                            r.put_work(edit, snapshot.revision, Some(state));
                            r.put_cycles(clocks);
                        }
                        if snapshot.revision == r.state.revision {
                            r.state.yard = snapshot.yard;
                        }
                        r.project(snapshot, state, tick);
                    }
                },
                Ok(Completion::Talk(entity,actor,reply,changed,colony,joint)) => {
                    if let Some((snapshot,dew)) = changed && snapshot.epoch == r.state.epoch {
                        if let Some(joint) = joint {
                            r.project_pump(Pulse { joint, ..r.pump }, state);
                        }
                        if let Some(mut c) = colony {
                            c.live = r.pump.colony.live & (c.banks[0] | c.banks[1] | c.moving);
                            r.pump.colony = c;
                        }
                        r.project(snapshot,state,tick);
                        r.project_dew(dew, state);
                    }
                    r.carrier_replies.push((entity,actor,reply));
                },
                Ok(Completion::Dew(snapshot, dew)) => {
                    if snapshot.epoch == r.state.epoch {
                        r.project(snapshot, state, tick);
                        r.project_dew(dew, state);
                    }
                },
                Ok(Completion::Voyage(snapshot, chart, dew, pump)) => {
                    if snapshot.epoch == r.state.epoch {
                        r.project(snapshot, state, tick);
                        r.project_pump(pump, state);
                        r.project_chart(chart, state);
                        if let Some(d) = dew { r.project_dew(d, state); }
                    }
                },
                Ok(Completion::Pump(snapshot, pump)) => {
                    if snapshot.epoch == r.state.epoch {
                        r.project(snapshot, state, tick);
                        r.project_pump(pump, state);
                    }
                },
                Ok(Completion::Builder(snapshot, builder, connection)) => {
                    if snapshot.epoch == r.state.epoch {
                        r.project(snapshot, state, tick);
                        if r.connection == connection {
                            r.builder = builder;
                        }
                    }
                },
                Ok(Completion::Unavailable) => {
                    for range in &mut r.ranges { range.disconnect(); }
                    r.crew_pending = false;
                    r.ground_sent = None;
                    r.dew = None;
                    r.builder = None;
                    r.phase = None;
                    r.published = false;
                },
                Ok(Completion::Lease {
                    epoch,
                    home,
                    phase,
                    sent,
                    restored,
                    time,
                    nursery,
                    progress,
                    works,
                    pump,
                    chart,
                }) => {
                    r.project_chart(chart, state);
                    if let Some(h)=home {
                        let changed = r.home.as_ref().is_none_or(|old| old.roster != h.roster);
                        if changed || r.home.as_ref().is_none_or(|old| old.resident_seq != h.resident_seq) {
                            r.guests = roster::Guests::new(h.members.clone());
                        }
                        if changed {
                            r.builder=None;
                            for (entity,_,p) in (&ecs.entities(), &clients, &players).join() {
                                if p.uuid()!=r.host && !h.members.contains(&p.uuid()) {
                                    state.emit_event_now(ClientDisconnectEvent(entity,comp::DisconnectReason::Kicked));
                                }
                            }
                        }
                        r.home_deadline=Some(sent+LEASE);
                        let ready = h.always_on && h.resident_seq > h.resident_ready;
                        let seen = h.resident_seq;
                        r.home=Some(h);
                        if ready && phase == Phase::Active {
                            // A full queue retries on the next heartbeat.
                            let _ = r.jobs.try_send(Job::ResidentsReady(seen));
                        }
                    }
                    r.project_pump(pump, state);
                    if epoch != r.state.epoch
                        || r.phase.as_ref().map(std::mem::discriminant)
                            != Some(std::mem::discriminant(&phase))
                    {
                        info!(epoch, ?phase, "orun lease");
                    }
                    // The host can return just after the grace deadline but
                    // before the next heartbeat reports suspension.
                    let expired = (phase == Phase::Suspended && r.home.as_ref().is_none_or(|h|h.draining))
                        || epoch != r.state.epoch;
                    if expired || restored.is_some() || phase != Phase::Active {
                        r.builder = None;
                    }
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
                    if let Some(works) = works {
                        r.crew_chunks.clear();
                        r.works.clear();
                        r.changed_bands.clear();
                        for (edit, rev) in works.0 { r.put_work(edit, rev, Some(state)); }
                        r.put_cycles(works.1);
                        // A district worker can commit while the public writer
                        // reloads. Preserve a newer local delivery in that race.
                        let applied = std::mem::take(&mut r.surfaces);
                        for s in works.2.into_iter().chain(applied.into_values()) {
                            r.install_surface(s, Some(state));
                        }
                    } else {
                        r.put_cycles(progress);
                    }
                    if let Some(snapshot) = restored {
                        r.ground_sent = None;
                        r.project(snapshot, state, tick);
                        r.sent.clear();
                        r.water_dirty = true;
                        r.terrace_dirty = true;
                        r.dirty = true;
                        r.published = false;
                    }
                    if epoch != r.state.epoch {
                        r.published = false;
                        r.state.epoch = epoch;
                    }
                    if let Some((snapshot, dew)) = nursery {
                        r.project(snapshot, state, tick);
                        r.project_dew(dew, state);
                    }
                    if sent >= r.presence_changed {
                        if let Some(time) = time {
                            *ecs.write_resource::<common::resources::TimeOfDay>() = time;
                        }
                        r.phase = Some(phase);
                        r.valid_until = sent + LEASE;
                    }
                },
                Ok(Completion::Action(entity, actor, snapshot, ack, work, pump)) => {
                    // A delayed completion is still a durable edit. The lease
                    // deadline gates new submissions, not committed revisions.
                    if snapshot.epoch != r.state.epoch {
                        continue;
                    }
                    r.project_pump(pump, state);
                    let (edit, clocks) = work;
                    if let Some(edit) = edit {
                        r.put_work(edit, snapshot.revision, Some(state));
                    }
                    r.put_cycles(clocks);
                    r.project(snapshot, state, tick);
                    if r.drop_guest == VisitorDrop::Armed
                        && actor != r.host
                        && ack.outcome == Outcome::Felled
                        && !ack.replay
                    {
                        r.drop_guest = VisitorDrop::Disconnected(entity);
                        r.acknowledgements.retain(|(e, _, _)| *e != entity);
                        info!(id=%ack.id,"orun fault: disconnect visitor before ack");
                        state.emit_event_now(ClientDisconnectEvent(
                            entity,
                            comp::DisconnectReason::Kicked,
                        ));
                    } else if r.drop_guest != VisitorDrop::Disconnected(entity) {
                        r.acknowledgements.push((entity, actor, ack));
                    }
                },
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    r.phase = None;
                    break;
                },
            }
        }
    }

    pub fn publish(&mut self, state: &State, tick: u64) {
        let Some(r) = &mut self.0 else { return };
        let land_registry = r.always_on();
        let coverage = r.coverage;
        let ecs = state.ecs();
        let terrain = state.terrain();
        if r.water_dirty {
            r.water_dirty = !r.channel.matches(&terrain, r.state.diverted);
            if r.water_dirty && tick % 30 == 0 {
                error!(tick, "waiting for committed Orun channel blocks");
            }
        }
        // A replacement can arrive in the very tick an old chunk leaves.
        // Weak pointers also change on copy-on-write terrain edits without
        // pinning a chunk outside the players' view distance.
        let tree = orun::world(orun::TREE);
        let chunks =
            [tree, tree + vek::Vec2::unit_y()].map(|p| terrain.get_key_arc_real(p.wpos_to_cpos()));
        let loaded = chunks.iter().all(Option::is_some);
        let replaced = chunks
            .iter()
            .zip(&r.orchard_chunks)
            .any(|(chunk, old)| chunk.is_some_and(|c| Arc::as_ptr(c) != old.as_ptr()));
        if !loaded || replaced {
            r.orchard_chunks = chunks.map(|c| c.map(Arc::downgrade).unwrap_or_default());
            r.state.route_mm = None;
            r.dirty = true;
        }
        if loaded && r.dirty && (replaced || tick % 5 == 0 || !r.acknowledgements.is_empty()) {
            let start = Instant::now();
            let complete = r
                .checks
                .iter()
                .filter(|c| c.layer == common_net::msg::orun::Layer::Orchard)
                .all(|c| {
                    terrain
                        .get_key_real(c.key)
                        .is_some_and(|chunk| c.matches(chunk, c.layer.index(&r.state)))
                });
            if complete {
                r.state.route_mm =
                    district::crossing(r.state.felled, |p| terrain.get(p).ok().copied());
                r.dirty = r.state.route_mm.is_none();
                if !r.dirty {
                    info!(tick,route_mm=?r.state.route_mm,elapsed_us=start.elapsed().as_micros(),revision=r.state.revision,logs=r.state.logs,"orun route");
                }
            } else if replaced || tick % 30 == 0 {
                error!(
                    tick,
                    revision = r.state.revision,
                    "waiting for committed Orun orchard blocks"
                );
            }
        }
        let players = ecs.read_storage::<Player>();
        let positions = ecs.read_storage::<Pos>();
        let presences = ecs.read_storage::<Presence>();
        let clients = ecs.read_storage::<Client>();
        r.sent
            .retain(|e, _| clients.contains(*e) && presences.contains(*e));
        let arch_ready = !terrain.contains_key_real(district::arch::key())
            || district::arch::updates(r.state.planked)
                .all(|(pos, b)| terrain.get(pos).ok() == Some(&b));
        if r.terrace_dirty {
            r.terrace_dirty = district::terrace::keys().into_iter().any(|key| {
                terrain.contains_key_real(key)
                    && !district::terrace::matches(key, r.state.jug, |p| {
                        terrain.get(p).ok().copied()
                    })
            });
        }
        let gallery_ready = !terrain.contains_key_real(orun::gallery::key())
            || district::gallery::updates(r.state.gallery)
                .chain([world::orun_sill::ridge(r.pump.joint.bank.ridge)])
                .all(|(pos, b)| terrain.get(pos).ok() == Some(&b));
        if r.plate_dirty {
            r.plate_dirty = terrain.contains_key_real(world::orun_plate::key())
                && !world::orun_plate::surface(r.pump).all(|(p,b)| terrain.get(p).ok() == Some(&b));
        }
        let work_ready = r.works.values().all(|patch|
            terrain.get_key_real(patch.key).is_none_or(|chunk| patch.under(chunk, r.state.tank)));
        if let Some(old) = r.retired_tank
            && old.cells().all(|(p, _, _)| {
                let key = p.xy().wpos_to_cpos();
                r.state.tank.is_some_and(|t| t.plan.contains(p))
                    || !terrain.contains_key_real(key)
                    || terrain.get(p).ok()
                        == Some(
                            &r.works
                                .get(&(key, p.z.div_euclid(4)))
                                .and_then(|patch| patch.tile(p))
                                .map_or(Block::empty(), |tile| tile.block()),
                        )
            })
        {
            r.retired_tank = None;
        }
        let tank_ready = r.retired_tank.is_none()
            && r.state.tank.is_none_or(|t| {
                t.blocks().all(|(p, b)| {
                    !terrain.contains_key_real(p.xy().wpos_to_cpos())
                        || terrain.get(p).ok() == Some(&b)
                })
            });
        let shade_ready = r.dew.and_then(|d| d.family).is_none_or(|f| !f.shaded)
            || !terrain.contains_key_real(world::orun_nursery::garden_key())
            || world::orun_nursery::blind().all(|(p,b)| terrain.get(p).ok() == Some(&b));
        r.published = tank_ready && shade_ready && work_ready && arch_ready && gallery_ready && !r.terrace_dirty && !r.water_dirty
            && !r.plate_dirty && !(loaded && r.dirty);
        // Publish a copy-on-write snapshot only after the native patch
        // checks above pass. The worker releases it after pathfinding.
        let key = (r.state.epoch, r.state.revision);
        if r.live() && r.ground_sent != Some(key)
            && r.jobs.try_send(Job::Ground(key.0, key.1, (*terrain).clone())).is_ok()
        {
            r.ground_sent = Some(key);
        }
        if (r.state.arch_run.is_some() || r.state.yard.is_some_and(|y|y.job.is_some())) && r.crew_time >= Duration::from_millis(orun::crew::STEP_MS) {
            let (feet, actors): (Vec<_>, Vec<_>) = (&clients, &presences, &positions, &players)
                .join().map(|(_, _, p, player)| (p.0, player.uuid())).unzip();
            r.advance_crew(&terrain, &feet, &actors, &state.weather_grid());
        }
        r.jet_lane = r.dew.and_then(|d| d.family).and_then(|f| f.shoal.wheel.run)
            .map(|run| common_net::msg::orun::spray::Lane::sample(run.caller,
                (&clients, &presences, &positions, &players).join()
                    .map(|(_, _, p, player)| (player.uuid(), p.0))))
            .unwrap_or_default();
        let mut keeper = None;
        let status = r.status(Instant::now());
        // RTSim owns one materialization shared by every observer. An
        // unloaded ledge is still advanced by the campaign pulse.
        #[cfg(feature = "worldgen")]
        if let Some(sim) = ecs.try_fetch::<crate::rtsim::RtSim>() {
            let nearest = (&presences, &positions, &players)
                .join()
                .map(|(_, pos, _)| pos.0.distance(pump::doorway()))
                .min_by(f32::total_cmp);
            let active =
                status == OrunStatus::Active && terrain.contains_key_real(world::orun_plate::key());
            let c = &mut r.pump.colony;
            c.live = sim
                .state()
                .observe_orun(nearest, active, c.banks[0] | c.banks[1] | c.moving);
        }
        for (e, c, p, presence, pos) in
            (&ecs.entities(), &clients, &players, &presences, &positions).join()
        {
            if r.drop_guest == VisitorDrop::Disconnected(e) {
                continue;
            }
            if p.uuid() == r.host {
                keeper = Some((e, pos.0));
            }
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
            let last = r.sent.entry(e).or_default();
            if status == OrunStatus::Active && last.chart != Some(r.chart.sequence)
                && c.send(ServerGeneral::OrunChart(
                    r.fleet.view(&r.chart, p.uuid()).into_owned(), r.fleet.board(),
                )).is_ok()
            {
                last.chart = Some(r.chart.sequence);
            }
            if status == OrunStatus::Active && let Some(dew) = r.dew
                && last.dew != Some(dew) && c.send(ServerGeneral::OrunDew(dew)).is_ok()
            {
                last.dew = Some(dew);
            }
            if status == OrunStatus::Active && last.pump != Some(r.pump)
                && c.send(ServerGeneral::OrunPulse(r.pump)).is_ok()
            {
                last.pump = Some(r.pump);
            }
            let workshops = r.home.as_ref().map_or(&[][..], |h| h.workshops(p.uuid()));
            if status != OrunStatus::Recovering {
                if last.state.is_none()
                    && c.send(ServerGeneral::OrunChecks(r.checks.clone())).is_err()
                {
                    continue;
                }
                let window = if land_registry {
                    (pos.0.xy().map(|v| v.floor() as i32).wpos_to_cpos(),
                     presence.terrain_view_distance.current().saturating_add(1))
                } else {
                    (vek::Vec2::zero(), u32::MAX)
                };
                if !last.send_work(&r.works, &r.changed_bands, window,
                    |patch| c.send(ServerGeneral::OrunWork(patch.clone())).is_ok()) {
                    continue;
                }
            }
            if status != OrunStatus::Recovering && (last.state != Some(r.state) || last.workshops != workshops) {
                let update = Update {
                    state: r.state,
                    is_host: p.uuid() == r.host,
                    land_registry,
                    coverage,
                    workshops: workshops.to_vec(),
                    receipt: None,
                };
                if c.send(ServerGeneral::Orun(update)).is_err() {
                    continue;
                }
                last.state = Some(r.state);
                last.workshops = workshops.to_vec();
            }
            let builder = r.builder.filter(|id| p.uuid() == r.host || p.uuid() == *id);
            if last.builder != Some(builder) && c.send(ServerGeneral::OrunBuilder(builder)).is_ok() {
                last.builder = Some(builder);
            }
            if last.status != Some(status) && c.send(ServerGeneral::OrunStatus(status)).is_ok() {
                last.status = Some(status);
            }
        }
        if status != OrunStatus::Recovering { r.changed_bands.clear(); }
        r.crossing.observe(keeper, r.state, &terrain);
        if status == OrunStatus::Active
            && let Some(job) = r.crossing.poll(r.host, r.state, Instant::now())
        {
            // A full queue leaves the same command pending for retry.
            let _ = r.jobs.try_send(job);
        }
        if status == OrunStatus::Recovering {
            return;
        }
        for (entity, actor, reply) in r.mill_replies.drain(..) {
            if let Some(client) = clients.get(entity)
                && players.get(entity).is_some_and(|p| p.uuid() == actor)
                && presences.contains(entity)
                && r.home.as_ref().is_some_and(|h| h.always_on && h.residents.contains(&actor))
            {
                let _ = client.send(ServerGeneral::OrunMill(reply));
            }
        }
        for (entity, actor, ack) in r.carrier_replies.drain(..) {
            if let Some(client) = clients.get(entity)
                && players.get(entity).is_some_and(|p| p.uuid() == actor)
                && presences.contains(entity)
            {
                let _ = client.send(ServerGeneral::OrunDewReceipt(ack));
            }
        }
        for (entity, actor, ack) in r.acknowledgements.drain(..) {
            if let Some(client) = clients.get(entity)
                && players.get(entity).is_some_and(|p| p.uuid() == actor)
                && presences.contains(entity)
            {
                if client
                    .send(ServerGeneral::Orun(Update {
                        state: r.state,
                        is_host: actor == r.host,
                        land_registry,
                        coverage,
                        workshops: r.home.as_ref().map_or_else(Vec::new, |h| h.workshops(actor).to_vec()),
                        receipt: Some(ack),
                    }))
                    .is_ok()
                {
                    info!(tick, id=%ack.id, host=actor==r.host, revision=ack.revision, replay=ack.replay, "orun receipt queued");
                }
            }
        }
    }

    pub fn trace(&self) -> bool { self.0.as_ref().is_some_and(|r| r.trace) }

    pub fn stop(&mut self, tick: u64) {
        if let Some(r) = self.0.take() {
            let Session {
                jobs, done, worker, mills, ..
            } = r;
            drop(mills);
            // A full completion queue can stall the worker before it frees
            // space for Stop. Keep draining while the job queue is full.
            let done = done.into_inner();
            let mut stop = Job::Stop(tick as i64);
            while let Err(mpsc::TrySendError::Full(job)) = jobs.try_send(stop) {
                // An expired job may be discarded without a completion.
                if matches!(
                    done.recv_timeout(Duration::from_millis(20)),
                    Err(mpsc::RecvTimeoutError::Disconnected)
                ) {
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

/// A camera can peek around a corner. Only the keeper's own line of
/// sight reaches the cut. Refill against a solid face, never in midair.
fn clear_sill_target(grid: &TerrainGrid, eye: Vec3<f32>, target: Vec3<f32>) -> bool {
    use orun::gallery;
    let mut first = None;
    let (_, hit) = grid.ray(eye, target)
        .for_each(|b, p| if b.is_solid() { first = Some(p) })
        .until(Block::is_solid).cast();
    grid.contains_key_real(gallery::key()) && first == Some(target.map(|v| v.floor() as i32))
        && matches!(hit, Ok(Some(_)))
}

fn clear_gallery(
    terrain: &TerrainGrid,
    eye: Vec3<f32>,
    mask: u64,
    edit: orun::gallery::Edit,
) -> bool {
    let Some(p) = orun::gallery::cell(edit.index) else { return false };
    if edit.apply(mask).is_none()
        || !terrain.contains_key_real(orun::gallery::key())
        || terrain.get(p).ok() != Some(&district::gallery::block(edit.index, !edit.dig))
    {
        return false;
    }
    let mut first = None;
    let (_, hit) = terrain.ray(eye, p.as_::<f32>() + Vec3::broadcast(0.5))
        .for_each(|b, k| {
            if b.is_solid() { first = Some(k); }
        })
        .until(Block::is_solid)
        .cast();
    if edit.dig {
        first == Some(p) && matches!(hit, Ok(Some(_)))
    } else {
        matches!(hit, Ok(None)) && [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()]
            .into_iter().any(|d| [p + d, p - d].into_iter()
                .any(|k| terrain.get(k).is_ok_and(Block::is_solid)))
    }
}

/// Sample all keepers together before handling this tick's input. Allow
/// standing on either landing, but not in the three seats or on the deck.
pub(crate) fn on_plank(pos: Vec3<f32>) -> bool {
    let d = pos - orun::feet(orun::PLANK);
    d.x.abs() < 0.95 && d.y.abs() < 1.95 && (-0.15..=0.9).contains(&d.z)
}

fn clear_plank(terrain: &TerrainGrid, eye: Vec3<f32>, current: bool, fitted: bool) -> bool {
    use district::arch;
    let (_, hit) = terrain
        .ray(eye, orun::plank_rim())
        .until(Block::is_solid)
        .cast();
    let get = |p| terrain.get(p).ok().copied();
    let seats = orun::plank_cells();
    matches!(hit, Ok(None))
        && arch::matches(current, get)
        && arch::matches(fitted, |p| {
            if seats.contains(&p) {
                Some(arch::surface(fitted))
            } else {
                get(p)
            }
        })
}
