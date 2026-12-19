//! Common works use the campaign writer. Local mill cuts and deliveries
//! share the world lease and lock only the affected site and bin.
pub(super) mod dew;
mod ecology;
pub(super) mod frontier;
pub(super) mod range;
mod watch;
mod pump;
mod voyage;
mod wash;
mod care;
mod works;
mod production;
pub(super) mod mill;
mod drawing;
mod freight;
mod tank;
mod crew;
use super::home;
use common::{
    orun::{
        self, Command, Intent, Outcome, PLANK_ID, Profile, Receipt, SLUICE_ID, Snapshot, TREE_ID,
        jug,
    },
    terrain::CoordinateConversions,
    uuid::Uuid,
};
use common_net::msg::{OrunTread, orun::pump::Pulse};
use postgres::{Client, GenericClient, NoTls};
use std::time::Duration;
use vek::Vec2;
use world::orun::{arch, terrace, water};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
// Only outcomes with a durable room decision belong here. Preflight
// refusals such as an occupied target may be retried after moving.
const RECEIPTS: &[(&str, Outcome)] = &[
    ("sill_cleared", Outcome::SillCleared),
    ("sill_paid", Outcome::SillPaid),
    ("sill_tended", Outcome::SillTended),
    ("tank_built", Outcome::TankBuilt),
    ("tank_lifted", Outcome::TankLifted),
    ("tank_filled", Outcome::TankFilled),
    ("tank_watered", Outcome::TankWatered),
    ("tank_drained", Outcome::TankDrained),
    ("tank_packed", Outcome::TankPacked),
    ("queued", Outcome::Queued),
    ("stocking", Outcome::Stocking),
    ("stopped", Outcome::Stopped),
    ("collected", Outcome::Collected),
    ("order_active", Outcome::OrderActive),
    ("priority_changed", Outcome::PriorityChanged),
    ("reserves_changed", Outcome::ReservesChanged),
    ("plan_saved", Outcome::PlanSaved),
    ("plan_pinned", Outcome::PlanPinned),
    ("plan_lifted", Outcome::PlanLifted),
    ("refitted", Outcome::Refitted),
    ("ordered", Outcome::Ordered),
    ("store_full", Outcome::StoreFull),
    ("felled", Outcome::Felled),
    ("opened", Outcome::Opened),
    ("closed", Outcome::Closed),
    ("stale", Outcome::Stale),
    ("filled", Outcome::Filled),
    ("watered", Outcome::Watered),
    ("excavated", Outcome::Excavated),
    ("packed", Outcome::Packed),
    ("founded", Outcome::Founded),
    ("decked", Outcome::Decked),
    ("built", Outcome::Built),
    ("pressed", Outcome::Pressed),
    ("split_tiles", Outcome::SplitTiles),
    ("need_brick", Outcome::NeedBrick),
    ("need_shingle", Outcome::NeedShingle),
    ("need_pier", Outcome::NeedPier),
    ("need_span", Outcome::NeedSpan),
    ("need_roof_seat", Outcome::NeedRoofSeat),
    ("need_base", Outcome::NeedBase),
    ("need_loft", Outcome::NeedLoft),
    ("shutters_closed", Outcome::ShuttersClosed),
    ("shutters_open", Outcome::ShuttersOpen),
    ("need_spillway", Outcome::NeedSpillway),
    ("need_dry_saw", Outcome::NeedDrySaw),
    ("saw_powered", Outcome::SawPowered),
    ("harvest_logs", Outcome::HarvestLogs),
    ("harvest_reeds", Outcome::HarvestReeds),
    ("twisted", Outcome::Twisted),
    ("sawing", Outcome::Sawing),
    ("boards_ready", Outcome::BoardsReady),
    ("need_boards", Outcome::NeedBoards),
    ("need_cord", Outcome::NeedCord),
    ("need_reeds", Outcome::NeedReeds),
    ("need_post", Outcome::NeedPost),
    ("need_stair", Outcome::NeedStair),
    ("working", Outcome::Working),
    ("collect_first", Outcome::CollectFirst),
    ("made_gutters", Outcome::MadeGutters),
    ("pressed_clay", Outcome::PressedClay),
    ("charring", Outcome::Charring),
    ("firing", Outcome::Firing),
    ("charred", Outcome::Charred),
    ("fired", Outcome::Fired),
    ("smelting", Outcome::Smelting),
    ("smelted", Outcome::Smelted),
    ("bent_elbow", Outcome::BentElbow),
    ("fitted_valve", Outcome::FittedValve),
    ("opened_valve", Outcome::OpenedValve),
    ("closed_valve", Outcome::ClosedValve),
    ("need_ore", Outcome::NeedOre),
    ("need_blank", Outcome::NeedBlank),
    ("need_elbow", Outcome::NeedElbow),
    ("need_gutter", Outcome::NeedGutter),
    ("need_sleeve", Outcome::NeedSleeve),
    ("need_coal", Outcome::NeedCoal),
    ("need_clay", Outcome::NeedClay),
    ("need_can", Outcome::NeedCan),
    ("need_vent", Outcome::NeedVent),
    ("open_top", Outcome::OpenTop),
    ("reclaimed", Outcome::Reclaimed),
    ("need_fill", Outcome::NeedFill),
    ("dug", Outcome::Dug),
    ("backfilled", Outcome::Backfilled),
    ("spilled", Outcome::Spilled),
    ("fitted", Outcome::Fitted),
    ("salvaged", Outcome::Salvaged),
    ("arch_booked", Outcome::TreadBooked),
    ("pair_returned", Outcome::ReturnedPair),
    ("need_timber", Outcome::NeedTimber),
];

pub struct Ledger {
    pub(super) coverage: common::terrain::exploration::Coverage,
    pub(super) db: Client,
    pub(super) id: String,
    pub(super) home: Option<home::Lease>,
    epoch: i64,
    pub(super) publisher: Uuid,
    // The sole publisher serializes every spend. Keep one log earmarked
    // until fitting. Losing this connection releases it without a refund.
    pub(super) builder: Option<Uuid>,
    pub(super) weather: Option<common::weather::WeatherGrid>,
    pub(super) pump: Pulse,
    director: rtsim::rule::orun::director::Director,
    pub(super) fleet: super::fleet::Fleet,
    pub(super) chart: common_net::msg::orun::voyage::Chart,
    sill: rtsim::rule::orun::seam::Seam,
    dew: dew::Carrier,
    pub(super) route_dirty: bool,
    #[cfg(test)]
    pub(super) interrupt_settlement: bool,
    colony: rtsim::rule::orun::Colony,
    active_at: Option<std::time::Instant>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) enum Phase {
    Active,
    Grace(Duration),
    Suspended,
}

fn snapshot(db: &mut impl GenericClient, id: &str) -> Result<Snapshot> {
    let row = db.query_one(
        "SELECT r.epoch,r.revision,
      EXISTS(SELECT FROM orun_edits WHERE campaign=$1 AND resource=$2),
      COALESCE((SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='log'),0),
      COALESCE((SELECT diverted FROM orun_water WHERE campaign=$1),false),
      COALESCE((SELECT crops FROM orun_water WHERE campaign=$1),0),
      p.revision IS NOT NULL,
      j.carried, j.watered, j.spilled,
      COALESCE((SELECT openings FROM orun_gallery WHERE campaign=$1),0),
      COALESCE((SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='fill'),0),r.yard,
      (SELECT balance FROM orun_tanks WHERE campaign=$1 AND NOT packed),
      (SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='brick'),
      (SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='shingle'),
      (SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='reed'),
      (SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='board'),
      (SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='cord'),
      (SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='clay'),
      (SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='charcoal'),
      (SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='gutter'),
      (SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='sleeve'),
      (SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='ore'),
      (SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='blank'),
      (SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='elbow'),
      COALESCE((SELECT mined FROM orun_gallery WHERE campaign=$1),0),r.hand_reserves,r.drawing,
      p.revision,e.actor,f.trip,paid.manifest,first_fit.revision,first_fit.actor,source.manifest
      FROM orun_rooms r LEFT JOIN orun_jug j USING (campaign)
      LEFT JOIN orun_plank p USING (campaign)
      LEFT JOIN orun_edits e ON e.campaign=p.campaign AND e.revision=p.revision
      LEFT JOIN orun_arch_freight f ON f.campaign=r.campaign AND NOT f.finished
      LEFT JOIN orun_arch_freight paid ON paid.campaign=p.campaign AND paid.installed=p.revision
      LEFT JOIN LATERAL (
          SELECT revision,actor FROM orun_edits
          WHERE campaign=r.campaign AND resource=$3 ORDER BY revision LIMIT 1
      ) first_fit ON true
      LEFT JOIN orun_arch_freight source ON source.campaign=r.campaign AND source.installed=first_fit.revision
      WHERE r.campaign=$1",
        &[&id, &TREE_ID, &PLANK_ID],
    )?;
    // A returning keeper can read a neighbour's work while they are offline.
    // The identity directory exists only in the hosted database.
    // The first change to an empty socket is always an installation. Every
    // subsequent installation and dismantling remains in the edit journal.
    let mut byline = |base: usize, source: usize| -> Result<Option<orun::ArchCredit>> {
        let (Some(revision), Some(actor)) = (row.get::<_, Option<i64>>(base), row.get::<_, Option<&str>>(base+1)) else {
            return Ok(None);
        };
        let Ok(keeper) = actor.parse() else { return Ok(None) };
        let player = if id.starts_with(home::PREFIX) {
            db.query_opt("SELECT display_name FROM wb_player WHERE id=$1::text::uuid", &[&actor])?
        } else {
            None
        };
        let mut credit = orun::ArchCredit::new(keeper, revision, player.as_ref().and_then(|p| p.get(0)));
        credit.mill = row.get::<_, Option<&str>>(source).map(serde_json::from_str).transpose()?;
        Ok(Some(credit))
    };
    let arch = byline(29, 32)?;
    let first_arch = if row.get::<_, Option<i64>>(29) == row.get::<_, Option<i64>>(33) {
        arch
    } else {
        byline(33, 35)?
    };
    Ok(Snapshot {
        epoch: row.get(0),
        revision: row.get(1),
        felled: row.get(2),
        logs: row.get(3),
        fill: row.get(11),
        bricks: row.get(14),
        shingles: row.get(15),
        joinery: orun::work::Joinery {
            drawing: drawing::read(row.get(28))?,
            reserves: row.get::<_, Option<&str>>(27).map(serde_json::from_str).transpose()?.unwrap_or_default(),
            reeds: row.get(16), boards: row.get(17), cord: row.get(18),
            clay: row.get(19), coal: row.get(20), gutters: row.get(21), sleeves: row.get(22),
            ore: row.get(23), blanks: row.get(24), elbows: row.get(25), mined: row.get::<_, i64>(26) as u64,
        },
        yard: crew::read(row.get(12))?,
        tank: tank::read(row.get(13))?,
        diverted: row.get(4),
        crop_flow: row.get(5),
        planked: row.get(6),
        arch,
        first_arch,
        arch_run: row.get::<_, Option<&str>>(31).map(serde_json::from_str).transpose()?,
        gallery: row.get::<_, i64>(10) as u64,
        jug: jug::Jug {
            carried: row.get::<_, Option<i16>>(7).unwrap_or_default(),
            watered: row.get::<_, Option<i16>>(8).unwrap_or_default(),
            spilled: row.get::<_, Option<i16>>(9).unwrap_or_default(),
        },
        route_mm: None,
    })
}

fn save_jug(
    tx: &mut postgres::Transaction<'_>,
    id: &str,
    revision: i64,
    j: jug::Jug,
) -> Result<()> {
    tx.execute(
        "INSERT INTO orun_jug(campaign,revision,remaining,carried,watered,spilled)
        VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT(campaign) DO UPDATE SET
        revision=excluded.revision,remaining=excluded.remaining,carried=excluded.carried,
        watered=excluded.watered,spilled=excluded.spilled,
        completed=orun_jug.completed OR orun_jug.watered=2 OR excluded.watered=2",
        &[
            &id,
            &revision,
            &j.remaining(),
            &j.carried,
            &j.watered,
            &j.spilled,
        ],
    )?;
    Ok(())
}

fn record_edit(
    tx: &mut postgres::Transaction<'_>,
    id: &str,
    actor: &str,
    epoch: i64,
    current: i64,
    resource: &str,
    key: &str,
) -> Result<i64> {
    let revision = current.checked_add(1).ok_or("revision exhausted")?;
    tx.query_one(
        "UPDATE orun_rooms SET revision=$2 WHERE campaign=$1 AND epoch=$3 RETURNING revision",
        &[&id, &revision, &epoch],
    )?;
    tx.execute(
        "INSERT INTO orun_edits(campaign,revision,resource,actor,command_id,epoch)
         VALUES($1,$2,$3,$4,$5,$6)",
        &[&id, &revision, &resource, &actor, &key, &epoch],
    )?;
    Ok(revision)
}

// DDL takes table locks even when IF NOT EXISTS finds the same index.
// Do it once per schema change, in a short transaction before taking any
// instance or campaign lock. A second room can then start during a replay.
pub(super) fn ensure_room_schema(db: &mut Client) -> Result<()> {
    ensure_schema(db, "room", concat!(include_str!("schema.sql"), "\n", include_str!("../persistence/character/official.sql")))
}

pub(super) fn ensure_schema(db: &mut Client, component: &str, sql: &str) -> Result<()> {
    let mut tx = db.transaction()?;
    tx.batch_execute(
        "SELECT pg_advisory_xact_lock(hashtextextended('wildbound.orun.schema', 1));
         CREATE TABLE IF NOT EXISTS orun_applied_schema (
             component text PRIMARY KEY, digest bytea NOT NULL
         )",
    )?;
    let digest = tx.query_opt(
        "SELECT digest=sha256(convert_to($2,'UTF8')) FROM orun_applied_schema WHERE component=$1",
        &[&component, &sql],
    )?;
    match digest {
        Some(row) if !row.get::<_, bool>(0) => {
            return Err(format!("unexpected {component} schema, use a fresh database").into());
        },
        Some(_) => {},
        None => {
            tx.batch_execute(sql)?;
            tx.execute(
                "INSERT INTO orun_applied_schema(component,digest) VALUES($1,sha256(convert_to($2,'UTF8')))",
                &[&component, &sql],
            )?;
        },
    }
    tx.commit()?;
    Ok(())
}

impl Ledger {
    pub fn open(dsn: &str, profile: &Profile, host: Uuid) -> Result<(Self, Snapshot)> {
        Self::acquire(dsn, profile, host, None, None)
    }

    pub(super) fn hosted(
        dsn: &str,
        profile: &Profile,
        host: Uuid,
        instance: Uuid,
    ) -> Result<(Self, Snapshot)> {
        Self::acquire(dsn, profile, host, None, Some(instance))
    }

    /// Recovery cannot initialise a missing campaign, migrate a save or take
    /// ownership back from another publisher, even during the same grace
    /// period.
    pub(super) fn recover(
        dsn: &str,
        profile: &Profile,
        host: Uuid,
        publisher: Uuid,
    ) -> Result<(Self, Snapshot)> {
        let instance = profile
            .campaign
            .starts_with(home::PREFIX)
            .then_some(publisher);
        Self::acquire(dsn, profile, host, Some(publisher), instance)
    }

    fn acquire(
        dsn: &str,
        profile: &Profile,
        host: Uuid,
        previous: Option<Uuid>,
        instance: Option<Uuid>,
    ) -> Result<(Self, Snapshot)> {
        if *profile != Profile::new(profile.campaign.clone()) {
            return Err("unexpected Orun protocol or package".into());
        }
        if instance.is_some() != profile.campaign.starts_with(home::PREFIX) {
            return Err("wrong home trust domain".into());
        }
        let registry = common_net::msg::orun::species::registry()?;
        let mut db = dsn
            .parse::<postgres::Config>()?
            .connect_timeout(Duration::from_secs(3))
            .connect(NoTls)?;
        db.batch_execute("SET statement_timeout='3s'; SET lock_timeout='2s'")?;
        let id = profile.campaign.clone();
        // Local saves have one connection-scoped writer. A hosted worker
        // must also be replaceable while its old socket is still open.
        if instance.is_none() && !db
            .query_one("SELECT pg_try_advisory_lock(hashtextextended($1, 0))", &[
                &id,
            ])?
            .get::<_, bool>(0)
        {
            return Err("campaign is already served".into());
        }
        if previous.is_none() {
            ensure_room_schema(&mut db)?;
        }
        let mut tx = db.transaction()?;
        let host = host.to_string();
        let package = profile.package.as_slice();
        let publisher = instance.or(previous).unwrap_or_else(Uuid::new_v4);
        let home = instance
            .map(|i| home::claim(&mut tx, &id, &host, i, previous.is_some()))
            .transpose()?;
        let created = previous.is_none()
            && tx.execute(
                "INSERT INTO orun_rooms(campaign,district,package,host,official)
                VALUES($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING",
                &[&id, &orun::DISTRICT, &package, &host, &home.is_some()],
            )? == 1;
        let row = tx.query_one(
            "SELECT district,package,host,publisher,official,epoch FROM orun_rooms WHERE campaign=$1 FOR UPDATE",
            &[&id],
        )?;
        let saved_package: [u8; 32] = row.get::<_, &[u8]>(1).try_into()?;
        if row.get::<_, String>(0) != orun::DISTRICT
            || saved_package != profile.package
            || row.get::<_, String>(2) != host
            || row.get::<_, bool>(4) != home.is_some()
        {
            return Err("saved package or host mismatch".into());
        }
        let coverage = frontier::resolve(&mut tx, &id, &saved_package, created)?;
        let saved = tx.query_one(
            "SELECT dew,carrier_manifest,habitat,spring_sill,director FROM orun_rooms WHERE campaign=$1",
            &[&id],
        )?;
        if home.is_some() { dew::registry::verify(&mut tx, &id)?; }
        let mut dew: dew::Carrier = match (
            saved.get::<_, Option<&str>>(0),
            saved.get::<_, Option<&[u8]>>(1),
        ) {
            (None, None) if previous.is_none() => {
                let first = dew::Carrier::default();
                tx.execute(
                    "UPDATE orun_rooms SET dew=$2,carrier_manifest=$3 WHERE campaign=$1",
                    &[&id, &serde_json::to_string(&first)?, &&registry.digest[..]],
                )?;
                first
            },
            (Some(raw), Some(digest)) if digest == registry.digest => serde_json::from_str(raw)?,
            _ => return Err("incompatible carrier manifest".into()),
        };
        dew.validate(registry)?;
        let writer = publisher.to_string();
        if previous.is_some() {
            if row.get::<_, Option<&str>>(3) != Some(writer.as_str()) {
                return Err("campaign publisher changed".into());
            }
            if home.as_ref().is_some_and(|h| h.generation != row.get::<_,i64>(5)) {
                return Err("home lease changed".into());
            }
        } else if let Some(h) = &home {
            tx.query_one("UPDATE orun_rooms SET publisher=$2,epoch=$3,home_tick_base=last_tick
                WHERE campaign=$1 AND epoch<$3 RETURNING epoch", &[&id,&writer,&h.generation])?;
        } else {
            tx.execute("UPDATE orun_rooms SET publisher=$2 WHERE campaign=$1", &[
                &id, &writer,
            ])?;
        }
        // Crashing without a persisted disconnect never extends the cutoff.
        tx.execute(
            "UPDATE orun_rooms SET state='grace',spring_away=heartbeat,grace_end=heartbeat+interval '90 s'
            WHERE campaign=$1 AND state='active'",
            &[&id],
        )?;
        tx.execute(
            "UPDATE orun_rooms SET state='suspended',suspended_at=grace_end
            WHERE campaign=$1 AND state='grace' AND grace_end<=clock_timestamp()",
            &[&id],
        )?;
        if home.is_some() {
            mill::arch::recover(&mut tx, &id)?;
        }
        let mut state = snapshot(&mut tx, &id)?;
        if state.joinery.free_elbows(state.tank.is_some(), dew.cistern.is_some()) < 0 {
            return Err("installed water fittings exceed forged stock".into());
        }
        if let Some(t) = state.tank && tank::trace(&mut tx, &id, t.plan)? != t.line {
            return Err("cistern route disagrees with installed sections".into());
        }
        let mut pump = pump::load(&mut tx, &id)?;
        let director: rtsim::rule::orun::director::Director = saved.get::<_, Option<&str>>(4)
            .map(serde_json::from_str).transpose()?.unwrap_or_default();
        pump.watch = director.watch;
        let saved_sill = wash::read(saved.get(3), pump.ms, state)?;
        wash::verify(&mut tx, &id, saved_sill)?;
        let mut sill = saved_sill;
        if let Some(after) = dew::away::settle(&mut tx, &id, &mut dew, &mut sill, false)? {
            state = after;
        } else if dew.reconcile(&mut tx, &id, state)? {
            state = snapshot(&mut tx, &id)?;
        }
        wash::record(&mut tx, &id, saved_sill, sill)?;
        // Keep the origin recorded in a voyage, including an in-flight return.
        let (chart, fleet) = voyage::restore(&mut tx, &id, saved_package, &mut dew, &mut state,
            home.as_ref().is_some_and(|h| h.world))?;
        dew.checkpoint(&mut tx, &id)?;
        dew::registry::builder(&mut tx, &id)?;
        let colony = ecology::read(saved.get(2), pump.ms)?;
        dew::wild::verify(&mut tx, &id, colony.captured)?;
        dew.verify_grove(&mut tx, &id)?;
        dew.verify_kiln(&mut tx, &id)?;
        pump.colony = ecology::view(colony);
        ecology::supply(pump.plate)?;
        pump.joint = wash::view(sill);
        tx.commit()?;
        Ok((
            Self {
                db,
                home,
                id,
                epoch: state.epoch,
                coverage,
                builder: None,
                weather: None,
                pump,
                director,
                chart,
                fleet,
                sill,
                dew,
                route_dirty: true,
                #[cfg(test)]
                interrupt_settlement: false,
                colony,
                active_at: None,
                publisher,
            },
            state,
        ))
    }

    #[cfg(test)]
    pub(super) fn fail_writes(&mut self) -> Result<()> {
        self.db
            .batch_execute("SET default_transaction_read_only = on")?;
        Ok(())
    }

    #[cfg(test)]
    pub fn heartbeat(&mut self, host_online: bool, tick: i64) -> Result<(i64, Phase)> {
        self.heartbeat_at(host_online, tick, std::time::Instant::now())
    }

    #[cfg(test)]
    pub(super) fn heartbeat_at(
        &mut self,
        host_online: bool,
        tick: i64,
        sent: std::time::Instant,
    ) -> Result<(i64, Phase)> {
        self.heartbeat_with_feet(host_online, tick, sent, Default::default(), None, None).map(|(e, phase, ..)| (e, phase))
    }

    pub(super) fn heartbeat_with_feet(
        &mut self, host_online: bool, tick: i64, sent: std::time::Instant, feet: orun::step::Feet,
        caravan: Option<rtsim::rule::orun::caravan::Proposal>,
        rain: Option<super::tank::Gauge>,
    ) -> Result<(i64, Phase, bool, super::worker::Clocks)> {
        let ms = self.pump_time(sent);
        let colony = self.colony_at(ms)?;
        let mut sill = self.sill_at(ms);
        let mut tx = home::write(&mut self.db, &self.id, self.home.as_ref())?;
        // A member arriving after grace has expired needs a fresh
        // instance. Never clear the cutoff on the last retiring heartbeat.
        let host_online = if self.home.as_ref().is_some_and(|h| h.always_on) {
            true
        } else if host_online && self.home.is_some() && self.active_at.is_none() {
            tx.query_one(
                "SELECT state<>'grace' OR grace_end>now()
                FROM orun_rooms WHERE campaign=$1",
                &[&self.id],
            )?
            .get(0)
        } else {
            host_online
        };
        let mut pending = self.active_at.is_none().then(|| self.dew.clone());
        if let Some(dew) = &mut pending {
            // A returning resident consumes the existing window before the
            // heartbeat clears its start. Empty listeners never close it.
            dew::away::settle(&mut tx, &self.id, dew, &mut sill, host_online)?;
        }
        let mut director = self.director;
        let mut progress = Vec::new();
        let mut delivered = false;
        let on_orun = self.chart.port == common_net::msg::orun::voyage::Port::Orun;
        if host_online && (on_orun || rain.is_some()) {
            let mut s = snapshot(&mut tx, &self.id)?;
            delivered |= tank::collect(&mut tx, &self.id, &mut s, self.pump.ms, ms, rain)?;
            if on_orun {
                if self.active_at.is_some() {
                    let beat = ms / orun::BEAT_MS;
                    let drive = self.pump.stage == common_net::msg::orun::pump::Stage::Running
                        && !self.pump.plate.tilted();
                    let free = drive && !sill.flex && sill.irritation < 3
                        && !sill.step.branch.driving(beat);
                    sill.step.observe(beat, self.pump.plate.load() as u8, free, feet);
                    if let Some(changed) = self.dew.takeoff(&mut tx, &self.id, &mut sill.step, beat, drive, &mut s)? {
                        pending = Some(changed);
                        delivered = true;
                    }
                }
                progress = production::tick(&mut tx, &self.id, &mut s, ms, self.builder.is_some(), self.weather.as_ref(), self.home.as_ref())?;
                delivered |= !progress.is_empty();
                if let Some(d) = pending.as_ref().unwrap_or(&self.dew).view(s) {
                    watch::observe(&mut director, ms, s, d, wash::view(sill), colony, ecology::supply(self.pump.plate)?);
                }
            }
        }
        let row = tx.query_one(
            "UPDATE orun_rooms SET director=$10,
          spring_away=CASE WHEN $2 THEN NULL WHEN state='active' THEN now() ELSE spring_away END,
          spring_sill=$9, habitat=$8, dew=$7, pulse_ms=$6, epoch=epoch+CASE WHEN NOT official AND $2 AND (state='suspended' OR
             (state='grace' AND grace_end<=now())) THEN 1 ELSE 0 END,
          state=CASE WHEN $2 THEN 'active' WHEN state='active' THEN 'grace'
             WHEN state='grace' AND grace_end<=now() THEN 'suspended' ELSE state END,
          grace_end=CASE WHEN $2 THEN NULL WHEN state='active' THEN now()+interval '90 s' ELSE \
             grace_end END,
          suspended_at=CASE WHEN $2 THEN NULL WHEN state='grace' AND grace_end<=now() THEN \
             grace_end ELSE suspended_at END,
          heartbeat=CASE WHEN state='suspended' AND NOT $2 THEN heartbeat ELSE now() END,
          last_tick=CASE WHEN state='suspended' AND NOT $2 THEN last_tick
            WHEN official THEN greatest(last_tick,home_tick_base+$3) ELSE $3 END
          WHERE campaign=$1 AND epoch=$4 AND publisher=$5
          RETURNING epoch,state,ceil(extract(epoch FROM grace_end-now())*1000)::bigint,
            EXISTS(SELECT FROM orun_jug WHERE campaign=$1 AND (completed OR watered=2)),revision",
            &[
                &self.id,
                &host_online,
                &tick,
                &self.epoch,
                &self.publisher.to_string(),
                &ms,
                &serde_json::to_string(pending.as_ref().unwrap_or(&self.dew))?,
                &serde_json::to_string(&colony)?,
                &serde_json::to_string(&sill)?,
                &serde_json::to_string(&director)?,
            ],
        )?;
        let phase = match row.get::<_, &str>(1) {
            "active" => Phase::Active,
            "grace" => Phase::Grace(Duration::from_millis(
                row.get::<_, i64>(2).clamp(0, 90_000) as u64
            )),
            "suspended" => Phase::Suspended,
            _ => return Err("invalid Orun room state".into()),
        };
        // Irrigation can be the last observation even without an operator at
        // the pump. Commit the rise on the same beat as its first reading.
        let irrigated: bool = row.get(3);
        let mut survey = self.pump.survey;
        if irrigated && !self.pump.irrigated && self.pump.sight.is_some() && self.pump.notes > 0 {
            tx.execute("UPDATE orun_rooms SET answer_ms=$2 WHERE campaign=$1", &[&self.id, &ms])?;
            survey.answer_ms = Some(ms);
        }
        if !host_online && self.active_at.is_some() {
            dew::away::begin(&mut tx, &self.id)?;
        }
        if let Some(h) = &mut self.home {
            h.draining = h.renew(&mut tx, &self.id, phase)?;
            pending.as_ref().unwrap_or(&self.dew).checkpoint(&mut tx, &self.id)?;
        }
        let road = if phase == Phase::Active && let Some(leg) = caravan {
            mill::caravan::advance(&mut tx, &self.id, ms, row.get(4), leg)?
        } else { None };
        wash::record(&mut tx, &self.id, self.sill, sill)?;
        let mut river_saw = mill::river::wheel(&mut tx, &self.id)?;
        // A route belongs to one committed step. A restart, obstruction or
        // handoff leaves the board blank until the next successful walk.
        if let (Some(saw), Some((run, path))) = (&mut river_saw, road)
            && saw.caravan == Some(run)
        {
            saw.road = Some(path);
        }
        let arrival = if phase == Phase::Active {
            voyage::settle_relay(&mut tx, &self.id, &self.chart, &self.fleet,
                pending.as_ref().unwrap_or(&self.dew), ms)?
        } else { None };
        tx.commit()?;
        if let Some((chart, fleet)) = arrival {
            self.chart = chart;
            self.fleet = fleet;
            delivered = true;
        }
        self.director = director;
        self.pump.river_saw = river_saw;
        self.pump.watch = director.watch;
        self.pump.irrigated = irrigated;
        self.pump.survey = survey;
        if let Some(dew) = pending { self.dew = dew; }
        self.sill = sill;
        self.pump.joint = wash::view(sill);
        self.colony = colony;
        self.pump.colony = ecology::view(colony);
        self.pump.ms = ms;
        self.active_at = host_online.then_some(sent);
        if !host_online || self.epoch != row.get::<_, i64>(0) {
            self.builder = None;
        }
        self.epoch = row.get(0);
        Ok((self.epoch, phase, delivered, progress))
    }

    pub fn close(&mut self, tick: i64) -> Result<()> {
        self.builder = None;
        let ms = self.pump_time(std::time::Instant::now());
        let colony = self.colony_at(ms)?;
        let mut sill = self.sill_at(ms);
        self.active_at = None;
        let mut tx = self.db.transaction()?;
        // Lock and release the matching instance in the same transaction as
        // the final checkpoint. A stale close cannot release a successor.
        if let Some(h) = &self.home {
            h.release(&mut tx, &self.id)?;
        }
        if tx.execute(
            "UPDATE orun_rooms SET state='suspended', suspended_at=LEAST(grace_end,now()),
            spring_away=COALESCE(spring_away,now()),
            grace_end=NULL,last_tick=CASE WHEN official THEN greatest(last_tick,home_tick_base+$3) ELSE $3 END,
            pulse_ms=$5,dew=$6,habitat=$7,spring_sill=$8 WHERE campaign=$1 AND epoch=$2 AND publisher=$4
            AND state<>'suspended'",
            &[
                &self.id,
                &self.epoch,
                &tick,
                &self.publisher.to_string(),
                &ms,
                &serde_json::to_string(&self.dew)?,
                &serde_json::to_string(&colony)?,
                &serde_json::to_string(&sill)?,
            ],
        )? == 1
        {
            let mut next = self.dew.clone();
            dew::away::settle(&mut tx, &self.id, &mut next, &mut sill, false)?;
            wash::record(&mut tx, &self.id, self.sill, sill)?;
            next.checkpoint(&mut tx, &self.id)?;
            tx.commit()?;
            self.dew = next;
            self.sill = sill;
            self.pump.joint = wash::view(sill);
            self.pump.ms = ms;
            self.pump.colony = ecology::view(colony);
            self.colony = colony;
            tracing::info!(epoch = self.epoch, tick, "orun suspended");
        } else {
            tx.commit()?;
        }
        Ok(())
    }

    // Advance the revision even for a revocation. An old preview cannot
    // spend a fresh grant, including after a reconnect in the same epoch.
    pub(super) fn assign_tread(
        &mut self,
        host: Uuid,
        request: OrunTread,
    ) -> Result<Option<(Snapshot, Option<Uuid>)>> {
        let id = &self.id;
        let mut tx = crate::orun::home::write(&mut self.db, &self.id, self.home.as_ref())?;
        let actor = host.to_string();
        let Some(row) = tx.query_opt(
            "SELECT revision FROM orun_rooms WHERE campaign=$1 AND epoch=$2
             AND publisher=$3 AND host=$4 AND state='active'
             AND heartbeat>now()-interval '8 s' FOR UPDATE",
            &[id, &request.epoch, &self.publisher.to_string(), &actor],
        )?
        else {
            return Ok(None);
        };
        if row.get::<_, i64>(0) != request.expected
            || self.builder.is_some() == request.builder.is_some()
            || request.builder.is_some_and(|id| id.is_nil() || id == host)
        {
            return Ok(None);
        }
        let mut state = snapshot(&mut tx, id)?;
        if request.builder.is_some() && (state.planked || state.logs < 1) {
            return Ok(None);
        }
        let resource = match request.builder {
            Some(guest) => format!("{PLANK_ID}.assign.{guest}"),
            None => format!("{PLANK_ID}.release"),
        };
        state.revision = record_edit(
            &mut tx,
            id,
            &actor,
            request.epoch,
            request.expected,
            &resource,
            &Uuid::new_v4().to_string(),
        )?;
        tx.commit()?;
        self.builder = request.builder;
        Ok(Some((state, self.builder)))
    }

    #[cfg(test)]
    pub fn execute(
        &mut self, actor: Uuid, epoch: i64, request: Command, denial: Option<Outcome>,
    ) -> Result<(Snapshot, Receipt)> {
        self.execute_surveyed(actor, epoch, request, denial, &Default::default(), None)
    }

    pub(super) fn execute_surveyed(
        &mut self,
        actor: Uuid,
        epoch: i64,
        request: Command,
        denial: Option<Outcome>,
        survey: &crate::orun::works::StationSurvey,
        keeper: Option<common::character::CharacterId>,
    ) -> Result<(Snapshot, Receipt)> {
        let sent = std::time::Instant::now();
        let now = self.pump_time(sent);
        let shock = self.chart.tools.shock(now);
        let timed = matches!(request.intent, Intent::TendSill { task, .. } if task.west());
        let colony = timed.then(|| self.colony_at(now)).transpose()?;
        let id = &self.id;
        let mut tx = crate::orun::home::write(&mut self.db, &self.id, self.home.as_ref())?;
        let row = tx.query_one(
            "SELECT revision,host FROM orun_rooms WHERE campaign=$1 AND epoch=$2
            AND state='active' AND heartbeat>now()-interval '8 s' AND publisher=$3 FOR UPDATE",
            &[id, &epoch, &self.publisher.to_string()],
        )?;
        let current: i64 = row.get(0);
        let owner: &str = row.get(1);
        let fitting = matches!(request.intent, Intent::SetPlank { fitted: true });
        let actor_id = actor;
        // Bind the receipt to the original intent. Fitting uses the hand
        // placement path, with an extra check against the locked plan.
        let digest = request.digest();
        let planned = matches!(request.intent, Intent::FitPart(_));
        let reclaim = if let Intent::Reclaim(part) = request.intent { Some(part) } else { None };
        let refit = if let Intent::Refit(op) = request.intent { Some(op) } else { None };
        let request = match request.intent {
            Intent::Reclaim(part) => Command { intent: Intent::Work(part.removal()), ..request },
            Intent::Refit(op) => Command { intent: Intent::Work(op.edit), ..request },
            Intent::FitPart(edit) => Command { intent: Intent::Work(edit), ..request },
            _ => request,
        };
        let shared_work = match (&self.home, request.intent) {
            (Some(h), Intent::Work(edit)) => {
                let installed = match edit.tile {
                    orun::work::Tile::Cut | orun::work::Tile::Sleeve => works::installed(&mut tx, id, edit.pos)?,
                    _ => None,
                };
                h.verified_workshop(&mut tx, id, actor, |site| {
                    site.permits_change(edit, installed)
                        && refit.is_none_or(|op| op.permits(site))
                        && reclaim.is_none_or(|e| site.permits(e))
                })?.is_some()
            },
            _ => false,
        };
        let waterwork = (matches!(request.intent, Intent::Gallery(_) | Intent::SetSluice { .. } | Intent::ClearSill { .. })
            || matches!(request.intent, Intent::TendSill { task, .. } if task.public_service()))
            && self.home.as_ref().is_some_and(|h| h.always_on);
        let public_tread = matches!(request.intent, Intent::SetPlank { .. })
            && self.home.as_ref().is_some_and(|h| h.always_on);
        let assigned = fitting && self.builder == Some(actor);
        let actor = actor.to_string();
        let key = request.id.to_string();
        let mut tended = None;
        let mut bound_cast = false;
        let mut ack = Receipt {
            id: request.id,
            revision: current,
            outcome: Outcome::Stale,
            replay: false,
        };
        if let Some(row) = tx.query_opt(
            "SELECT digest,revision,result FROM orun_receipts
            WHERE campaign=$1 AND actor=$2 AND command_id=$3",
            &[id, &actor, &key],
        )? {
            if row.get::<_, Vec<u8>>(0) != digest {
                ack.outcome = Outcome::IdConflict;
            } else {
                ack.replay = true;
                ack.revision = row.get(1);
                let result = row.get::<_, &str>(2);
                ack.outcome = RECEIPTS.iter()
                    .find_map(|&(name, outcome)| (name == result).then_some(outcome))
                    .ok_or("invalid saved receipt")?;
            }
        } else if self.home.as_ref().is_some_and(|h| h.always_on)
            && tx.query_opt("SELECT 1 FROM orun_mill_receipt WHERE campaign=$1
                AND actor=$2::text::uuid AND command_id=$3::text::uuid", &[id,&actor,&key])?.is_some()
        {
            ack.outcome = Outcome::IdConflict;
        } else if self.home.as_ref().is_some_and(|h| h.always_on) && match request.intent {
            Intent::Work(e) => mill::intersects(&mut tx, id, e.pos, 0)?,
            Intent::Production(req) => mill::intersects(&mut tx, id, req.pos, 0)?,
            Intent::Crew { order: orun::crew::Order::Pitch(p), .. } if orun::work::in_bounds(p) =>
                mill::intersects(&mut tx, id, p, orun::crew::RADIUS)?,
            Intent::Tank { op: orun::tank::Op::Place(plan), .. } if plan.valid() =>
                mill::intersects(&mut tx, id, plan.outlet, 4)?,
            _ => false,
        } {
            // Legacy drawings, public workshops and crews cannot charge
            // common stock to modify a protected parcel or its access lane.
            ack.outcome = Outcome::Reserved;
        } else if let Intent::Drawing(req) = request.intent {
            ack.outcome = if request.expected != current || request.id.is_nil() { Outcome::Stale }
                else if let Some(reason) = denial { reason }
                else { drawing::apply(&mut tx, id, actor_id, actor == owner, self.home.as_ref(), req, &mut ack)? };
        } else if let Intent::Production(req) = request.intent {
            let workshop = match self.home.as_ref().filter(|_| actor != owner) {
                Some(h) => h.verified_workshop(&mut tx, id, actor_id, |w| w.covers(req.pos))?,
                None => None,
            };
            ack.outcome = if actor != owner && workshop.is_none() { Outcome::HostOnly }
                else if request.expected != current || request.id.is_nil() { Outcome::Stale }
                else if let Some(reason) = denial { reason }
                else if mill::registered(&mut tx, id, req.pos)? { Outcome::Reserved }
                else { production::act(&mut tx, id, actor_id, workshop, req, &mut ack, now, self.builder.is_some(), self.weather.as_ref(),
                    survey.get(&req.pos).copied().unwrap_or(false))? };
        } else if let Intent::Tank { op, .. } = request.intent {
            let permitted = if actor == owner {
                true
            } else if let Some(home) = &self.home {
                let plan = match op {
                    orun::tank::Op::Place(p) => Some(p),
                    _ => snapshot(&mut tx, id)?.tank.map(|t| t.plan),
                };
                home.verified_workshop(&mut tx, id, actor_id, |w| plan.is_some_and(|p| p.permitted(w)))?
                    .is_some()
            } else {
                false
            };
            ack.outcome = if !permitted { Outcome::HostOnly }
                else if let Some(reason) = denial { reason }
                else { tank::act(&mut tx, id, actor_id, request, &mut ack, self.builder.is_some(), self.dew.cistern.is_some(), now, survey)? };
        } else if matches!(request.intent, Intent::Crew { .. }) {
            ack.outcome = crew::order(&mut tx, id, actor_id, owner, self.home.as_ref(), request, denial, &mut ack, now)?;
        } else if matches!(request.intent, Intent::Work(_)) && request.expected != current {
            ack.outcome = Outcome::Stale;
        } else if public_tread && fitting && mill::arch::booked(&mut tx, id)? {
            ack.outcome = Outcome::TreadBooked;
        } else if public_tread && !home::public_resident(&mut tx, id, &actor)? {
            ack.outcome = Outcome::TreadDenied;
        } else if waterwork && !home::public_resident(&mut tx, id, &actor)? {
            ack.outcome = Outcome::HostOnly;
        } else if !waterwork && !public_tread && request.intent != Intent::FellOrchardTree && actor != owner && !assigned && !shared_work
            && !matches!(request.intent, Intent::TendSill { task, .. } if task.carry())
            && !matches!(request.intent, Intent::Work(e)
                if refit.is_none() && snapshot(&mut tx,id)?.yard.is_some_and(|y|y.permits(actor_id,e)))
        {
            ack.outcome = Outcome::HostOnly;
        } else if fitting && self.builder.is_some() && !assigned {
            ack.outcome = Outcome::NeedTimber;
        } else if let Some(reason) = denial {
            ack.outcome = reason;
        } else {
            let previous = snapshot(&mut tx, id)?;
            // A carrier can leave a wet track before anyone takes the jug.
            // Restore that splash on a new draw, otherwise the full hand
            // jug could never register its own spill on the same step.
            let mut reserve = previous.jug;
            let renew = request.intent == Intent::DrawWater && reserve.spilled > 0
                && reserve.watered == 0 && reserve.carried == 0;
            if renew { reserve.spilled = 0; }
            let transfer = reserve.change(request.intent);
            let mut bill = orun::work::Bill::default();
            let change = match request.intent {
                Intent::Work(e) if let Some(part) = reclaim
                    && (request.id.is_nil() || part.tile == orun::work::Tile::Cut
                        || works::installed(&mut tx, id, e.pos)? != Some(part.tile)) =>
                {
                    // A delayed review cannot turn into an excavation or
                    // salvage a different keeper's replacement.
                    ack.outcome = Outcome::Stale;
                    None
                },
                Intent::Work(_) if refit.is_some() && request.id.is_nil() => {
                    ack.outcome = Outcome::Stale;
                    None
                },
                Intent::Work(e) if planned && (request.id.is_nil()
                    || !previous.joinery.drawing.is_some_and(|d| d.includes(e))
                    || works::installed(&mut tx, id, e.pos)?.is_some_and(|t| t != orun::work::Tile::Cut)) =>
                {
                    // Never turn a racing placement into a machine operation.
                    ack.outcome = Outcome::Stale;
                    None
                },
                Intent::Work(e) if previous.tank.is_some_and(|t| t.plan.holds(e.pos)) => {
                    ack.outcome = Outcome::Reserved;
                    None
                },
                Intent::Work(e) if previous.yard.is_some_and(|y| y.held(e.pos)) => {
                    ack.outcome = Outcome::Stale;
                    None
                },
                Intent::Work(edit) if matches!(works::installed(&mut tx,id,edit.pos)?,Some(orun::work::Tile::Bench | orun::work::Tile::Coppice))
                    && mill::registered(&mut tx,id,edit.pos)? => {
                    ack.outcome = Outcome::Reserved;
                    None
                },
                Intent::Work(edit) if request.expected == current => {
                    let (result, delta) = if let Some(op) = refit {
                        works::refit(&mut tx, id, op, previous, self.builder.is_some())?
                    } else {
                        works::price(&mut tx, id, edit, previous, self.builder.is_some(), now)?
                    };
                    bill = delta;
                    if result == Outcome::Refitted {
                        Some(("orun.refit.v1", result))
                    } else if delta == orun::work::Bill::default()
                        && !matches!(result, Outcome::OpenedValve | Outcome::ClosedValve)
                    {
                        ack.outcome = result;
                        None
                    } else {
                        Some(("orun.work.v1", result))
                    }
                },
                Intent::TendSill { epoch: seen, event, task }
                    if seen == epoch && !request.id.is_nil() && request.expected == current =>
                {
                    let rev = current.checked_add(1).ok_or("room revision overflow")?;
                    if task.west() {
                        if self.fleet.position(&self.chart, actor_id).0 != common_net::msg::orun::voyage::Port::Orun {
                            None
                        } else {
                            use orun::sill::Task;
                            tended = self.sill.west(rev, event, now, task, actor_id);
                            if tended.is_some() && matches!(task, Task::FitFlume | Task::Shore)
                                && previous.logs <= i64::from(self.builder.is_some())
                            {
                                ack.outcome = Outcome::NeedTimber;
                                None
                            } else if tended.is_some() && task == Task::CastHead && {
                                bound_cast = care::use_clay(&mut tx, id, actor_id, keeper, rev)?;
                                !bound_cast && (actor != owner || previous.fill == 0)
                            }
                            {
                                ack.outcome = Outcome::NeedFill;
                                None
                            } else {
                                tended.map(|_| (match task {
                                    Task::TraceHead => "orun.d.head.trace",
                                    Task::CastHead => "orun.d.head.cast",
                                    Task::Shore => "orun.d.shore.fit",
                                    Task::Unshore => "orun.d.shore.pack",
                                    Task::Strut => "orun.d.strut",
                                    Task::Groove => "orun.d.groove",
                                    Task::FitFlume => "orun.d.flume.fit",
                                    Task::PackFlume => "orun.d.flume.pack",
                                    Task::LiftEggs => "orun.d.eggs.lift",
                                    Task::NestEggs => "orun.d.eggs.roof",
                                    Task::ReturnEggs => "orun.d.eggs.return",
                                    _ => "orun.d.knock",
                                }, Outcome::SillTended))
                            }
                        }
                    } else {
                        tended = self.sill.tended(rev, event, task, previous.jug);
                        if tended.is_some() && task == orun::sill::Task::Patch
                            && !care::use_clay(&mut tx, id, actor_id, keeper, rev)?
                        {
                            ack.outcome = Outcome::NeedFill;
                            None
                        } else {
                            tended.map(|_| ("orun.d.bank.v1", Outcome::SillTended))
                        }
                    }
                },
                Intent::ClearSill { epoch: seen, event, mineral }
                    if seen == epoch && !request.id.is_nil()
                        && self.sill.can_clear(event, mineral) =>
                {
                    Some(("orun.d.clear.v1", Outcome::SillCleared))
                },
                Intent::Gallery(edit) => edit.apply(previous.gallery).map(|_| {
                    (
                        orun::gallery::ID,
                        if edit.dig {
                            Outcome::Dug
                        } else {
                            Outcome::Backfilled
                        },
                    )
                }),
                Intent::DrawWater => transfer.map(|(_, outcome)| (jug::DRAW_ID, outcome)),
                Intent::WaterHerbs => transfer.map(|(_, outcome)| (jug::POUR_ID, outcome)),
                Intent::Spill => transfer.map(|(_, outcome)| (jug::SPILL_ID, outcome)),
                Intent::FellOrchardTree if !previous.felled => Some((TREE_ID, Outcome::Felled)),
                Intent::SetSluice { diverted } if previous.diverted != diverted => Some((
                    SLUICE_ID,
                    if diverted {
                        Outcome::Opened
                    } else {
                        Outcome::Closed
                    },
                )),
                Intent::SetPlank { fitted: true } if !previous.planked && previous.logs == 0 => {
                    if request.expected == current {
                        ack.outcome = Outcome::NeedTimber;
                    }
                    None
                },
                Intent::SetPlank { fitted: true } if !previous.planked => {
                    Some((PLANK_ID, Outcome::Fitted))
                },
                Intent::SetPlank { fitted: false } if previous.planked => {
                    let funded = previous.arch.is_some_and(|a| a.mill.is_some());
                    Some((PLANK_ID, if funded { Outcome::ReturnedPair } else { Outcome::Salvaged }))
                },
                _ => None,
            };
            if request.expected == current
                && let Some((resource, outcome)) = change
            {
                ack.revision = record_edit(&mut tx, id, &actor, epoch, current, resource, &key)?;
                ack.outcome = outcome;
                if waterwork && outcome == Outcome::SillCleared
                    && mill::river::settle(&mut tx, id, actor_id, ack.revision, wash::view(self.sill))?
                {
                    ack.outcome = Outcome::SillPaid;
                }
                let tree = orun::world(orun::TREE);
                let tree_chunks = [tree.wpos_to_cpos(), (tree + Vec2::unit_y()).wpos_to_cpos()];
                let arch_chunks = [arch::key()];
                let transfer_chunk;
                let renewed_chunks;
                let chunks = match request.intent {
                    Intent::Crew { .. } | Intent::Tank { .. } | Intent::Production(_) |
                    Intent::Drawing(_) | Intent::FitPart(_) | Intent::Refit(_) | Intent::Reclaim(_) => unreachable!(),
                    Intent::TendSill { task: orun::sill::Task::Haul, .. } => {
                        let mut next = previous.jug;
                        next.carried -= 1;
                        next.spilled += 1;
                        save_jug(&mut tx, id, ack.revision, next)?;
                        renewed_chunks = [orun::gallery::key(), arch::key()];
                        &renewed_chunks[..]
                    },
                    Intent::TendSill { task, .. } if task.flume() || task.at_rack() => {
                        use orun::sill::Task;
                        let delta = match task {
                            Task::FitFlume | Task::Shore => (0, -1),
                            Task::PackFlume | Task::Unshore => (0, 1),
                            Task::CastHead => (-i64::from(!bound_cast), 0),
                            Task::TraceHead => (0, 0),
                            _ => unreachable!(),
                        };
                        works::stock(&mut tx, id, delta)?;
                        transfer_chunk = [orun::gallery::key()];
                        &transfer_chunk[..]
                    },
                    Intent::ClearSill { .. } | Intent::TendSill { .. } => {
                        transfer_chunk = [orun::gallery::key()];
                        &transfer_chunk[..]
                    },
                    Intent::Work(edit) => {
                        works::commit(&mut tx, id, edit, ack.revision, bill, now, survey, outcome)?;
                        tank::after_work(&mut tx, id, previous.tank, ack.revision, bill, outcome)?;
                        crew::hand_work(&mut tx, id, previous,
                            (actor != owner && !shared_work).then_some(actor_id), edit)?;
                        transfer_chunk = [edit.pos.xy().wpos_to_cpos()];
                        &transfer_chunk[..]
                    },
                    Intent::Gallery(edit) => {
                        let mask = edit.apply(previous.gallery).ok_or("invalid gallery edit")?;
                        tx.execute(
                            "INSERT INTO orun_gallery_edits(campaign,revision,cell,dig)
                             VALUES($1,$2,$3,$4)",
                            &[id, &ack.revision, &i16::from(edit.index), &edit.dig],
                        )?;
                        let mut mined = previous.joinery.mined;
                        if edit.dig && orun::gallery::unmined(edit.index, mined) {
                            mined |= 1 << edit.index;
                            works::apply(&mut tx, id, orun::work::Bill { ore: 1, ..Default::default() })?;
                        }
                        tx.execute(
                            "INSERT INTO orun_gallery(campaign,revision,openings,mined)
                             VALUES($1,$2,$3,$4) ON CONFLICT(campaign) DO UPDATE
                             SET revision=excluded.revision, openings=excluded.openings, mined=excluded.mined",
                            &[id, &ack.revision, &(mask as i64), &(mined as i64)],
                        )?;
                        transfer_chunk = [orun::gallery::key()];
                        &transfer_chunk[..]
                    },
                    Intent::DrawWater | Intent::WaterHerbs | Intent::Spill => {
                        let (next, _) = transfer.ok_or("invalid hand watering transition")?;
                        save_jug(&mut tx,id,ack.revision,next)?;
                        if renew {
                            renewed_chunks = [terrace::pool_key(),arch::key()];
                            &renewed_chunks[..]
                        } else {
                            transfer_chunk = [match request.intent {
                                Intent::DrawWater => terrace::pool_key(),
                                Intent::WaterHerbs => terrace::bed_key(),
                                _ => arch::key(),
                            }];
                            &transfer_chunk[..]
                        }
                    },
                    Intent::FellOrchardTree => {
                        tx.execute(
                            "INSERT INTO orun_stock(campaign,item,quantity) VALUES($1,'log',1)
                            ON CONFLICT(campaign,item) DO UPDATE SET quantity=orun_stock.quantity+1",
                            &[id],
                        )?;
                        &tree_chunks[..]
                    },
                    Intent::SetPlank { fitted } => {
                        if fitted {
                            tx.query_one(
                                "UPDATE orun_stock SET quantity=quantity-1
                                 WHERE campaign=$1 AND item='log' AND quantity>=1 RETURNING \
                                 quantity",
                                &[id],
                            )?;
                            tx.execute(
                                "INSERT INTO orun_plank(campaign,revision,timber) VALUES($1,$2,1)",
                                &[id, &ack.revision],
                            )?;
                        } else {
                            let paid: i64 = tx
                                .query_one(
                                    "DELETE FROM orun_plank WHERE campaign=$1 RETURNING timber",
                                    &[id],
                                )?
                                .get(0);
                            if outcome == Outcome::ReturnedPair {
                                if paid != 0 { return Err("inconsistent plank shipment".into()); }
                                mill::arch::salvage(&mut tx, id, previous.arch.ok_or("missing installer")?.revision)?;
                            } else {
                                if paid != 1 { return Err("missing plank shipment".into()); }
                                tx.query_one(
                                    "UPDATE orun_stock SET quantity=quantity+$2
                                     WHERE campaign=$1 AND item='log' RETURNING quantity",
                                    &[id, &paid],
                                )?;
                            }
                        }
                        &arch_chunks[..]
                    },
                    Intent::SetSluice { diverted } => {
                        // Prototype rates, independent of elapsed time or how
                        // often a keeper toggles the board.
                        let flow = water::spring(diverted);
                        tx.execute(
                            "INSERT INTO \
                             orun_water(campaign,revision,diverted,inflow,wash,crops,spill)
                             VALUES($1,$2,$3,$4,$5,$6,$7)
                             ON CONFLICT(campaign) DO UPDATE SET revision=excluded.revision,
                             diverted=excluded.diverted,inflow=excluded.inflow,wash=excluded.wash,
                             crops=excluded.crops,spill=excluded.spill",
                            &[
                                id,
                                &ack.revision,
                                &diverted,
                                &(water::INFLOW as i32),
                                &(flow.wash as i32),
                                &(flow.crops as i32),
                                &(flow.spill as i32),
                            ],
                        )?;
                        water::keys()
                    },
                };
                let (xs, ys): (Vec<i32>, Vec<i32>) = chunks.iter().map(|k| (k.x, k.y)).unzip();
                tx.execute(
                    "INSERT INTO orun_chunks(campaign,x,y,revision)
                     SELECT $1,x,y,$2 FROM unnest($3::integer[], $4::integer[]) AS keys(x,y)
                     ON CONFLICT(campaign,x,y) DO UPDATE SET revision=excluded.revision",
                    &[id, &ack.revision, &xs, &ys],
                )?;
            }
        }
        // Persist the loser of a same-revision race too. A reconnect must
        // replay the original decision, even if the budget has since changed.
        if !ack.replay
            && let Some((result, _)) = RECEIPTS.iter().find(|(_, outcome)| *outcome == ack.outcome)
        {
            tx.execute(
                "INSERT INTO orun_receipts(campaign,actor,command_id,digest,revision,result)
                VALUES($1,$2,$3,$4,$5,$6)",
                &[id, &actor, &key, &digest.as_slice(), &ack.revision, &result],
            )?;
        }
        let state = snapshot(&mut tx, id)?;
        #[cfg(test)]
        if matches!(request.intent, Intent::Crew { order: orun::crew::Order::Cancel, .. })
            && !ack.replay && ack.outcome == Outcome::Ordered
            && state.yard.is_some_and(|y| y.job.is_none())
            && std::mem::take(&mut self.interrupt_settlement)
        {
            return Err("test interrupted refund before commit".into());
        }
        let mut sill = self.sill;
        if !ack.replay {
            match ack.outcome {
                Outcome::Dug | Outcome::Backfilled | Outcome::Opened | Outcome::Closed => {
                    let (exposed, wet) = wash::inputs(state)?;
                    sill.cut(state.revision, exposed, wet, orun::sill::rib_load(state.gallery), shock);
                },
                Outcome::SillCleared | Outcome::SillPaid => sill.clear(state.revision),
                Outcome::SillTended => sill = tended.ok_or("missing channel work")?,
                _ => {},
            }
            if sill != self.sill {
                care::observe(&mut tx, id, state.revision, actor_id, keeper, self.sill, sill)?;
                wash::record(&mut tx, id, self.sill, sill)?;
                tx.execute("UPDATE orun_rooms SET spring_sill=$2 WHERE campaign=$1",
                    &[id, &serde_json::to_string(&sill)?])?;
            }
        }
        let clock = colony.filter(|_| !ack.replay && ack.outcome == Outcome::SillTended);
        if let Some(c) = clock {
            tx.execute("UPDATE orun_rooms SET pulse_ms=$2,habitat=$3 WHERE campaign=$1",
                &[id, &now, &serde_json::to_string(&c)?])?;
        }
        tx.commit()?;
        if let Some(c) = clock {
            self.colony = c;
            self.pump.colony = ecology::view(c);
            self.pump.ms = now;
            self.active_at = self.active_at.map(|at| at.max(sent));
        }
        self.sill = sill;
        self.pump.joint = wash::view(sill);
        if !ack.replay && matches!(ack.outcome,
            Outcome::TankBuilt | Outcome::TankPacked | Outcome::Refitted | Outcome::Excavated | Outcome::Packed | Outcome::Founded | Outcome::Decked | Outcome::Built | Outcome::Reclaimed |
            Outcome::Felled | Outcome::Fitted | Outcome::Salvaged | Outcome::ReturnedPair | Outcome::Dug | Outcome::Backfilled |
            Outcome::Opened | Outcome::Closed)
        {
            self.route_dirty = true;
        }
        if !ack.replay && ack.outcome == Outcome::Fitted {
            self.builder = None;
        }
        Ok((state, ack))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
    fn failed_publisher_cannot_take_back_a_campaign_or_renew_grace() -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|s| s.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let profile = Profile::new(format!("grace-{host}"));
        let id = &profile.campaign;
        let (mut first, _) = Ledger::open(&dsn, &profile, host)?;
        let (epoch, _) = first.heartbeat(true, 100)?;
        let publisher = first.publisher;
        // Lose the connection while active. Base the cutoff on the last
        // durable heartbeat, not on the time at which a new server starts.
        first.db.execute(
            "UPDATE orun_rooms SET heartbeat=now()-interval '54 s' WHERE campaign=$1",
            &[id],
        )?;
        drop(first);
        let (mut recovered, _) = Ledger::recover(&dsn, &profile, host, publisher)?;
        let cutoff = |store: &mut Ledger| -> Result<String> {
            Ok(store
                .db
                .query_one(
                    "SELECT grace_end::text FROM orun_rooms WHERE campaign=$1",
                    &[id],
                )?
                .get(0))
        };
        let deadline = cutoff(&mut recovered)?;
        let (still, Phase::Grace(remaining)) = recovered.heartbeat(false, 101)? else {
            panic!("not in grace")
        };
        assert_eq!(still, epoch);
        assert!(remaining > Duration::ZERO && remaining <= Duration::from_secs(36));
        assert_eq!(cutoff(&mut recovered)?, deadline);
        drop(recovered);
        let (mut next, _) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!(cutoff(&mut next)?, deadline);
        let current = next.publisher;
        assert_ne!(publisher, current);
        drop(next);
        assert!(Ledger::recover(&dsn, &profile, host, publisher).is_err());
        let (mut next, _) = Ledger::recover(&dsn, &profile, host, current)?;
        assert_eq!(cutoff(&mut next)?, deadline);
        next.db.execute(
            "UPDATE orun_rooms SET grace_end=now()-interval '4 s' WHERE campaign=$1",
            &[id],
        )?;
        let expired = cutoff(&mut next)?;
        drop(next);
        let (mut reopened, _) = Ledger::recover(&dsn, &profile, host, current)?;
        assert_eq!(reopened.heartbeat(false, 102)?, (epoch, Phase::Suspended));
        let row = reopened.db.query_one(
            "SELECT suspended_at::text,last_tick FROM orun_rooms WHERE campaign=$1",
            &[id],
        )?;
        assert_eq!(row.get::<_, String>(0), expired);
        assert_eq!(row.get::<_, i64>(1), 101);
        assert_eq!(reopened.heartbeat(true, 103)?, (epoch + 1, Phase::Active));
        reopened.close(104)?;
        Ok(())
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
    fn competing_cuts_and_lost_ack_survive_reopen() -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        let config = dsn.parse::<postgres::Config>()?;
        assert!(
            config
                .get_dbname()
                .is_some_and(|name| name.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let visitor = Uuid::new_v4();
        let profile = Profile::new(format!("test-{host}"));
        let id = &profile.campaign;
        let (mut ledger, start) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!((start.revision, start.logs, start.felled), (0, 0, false));
        assert!(Ledger::open(&dsn, &profile, host).is_err());
        let (epoch, phase) = ledger.heartbeat(true, 1)?;
        assert_eq!(phase, Phase::Active);
        let cut = Command {
            id: Uuid::new_v4(),
            expected: start.revision,
            intent: Intent::FellOrchardTree,
        };
        let competing = Command {
            id: Uuid::new_v4(),
            ..cut
        };
        let (before, rejected) =
            ledger.execute(host, epoch, competing, Some(Outcome::OutOfReach))?;
        assert_eq!((before.logs, rejected.outcome), (0, Outcome::OutOfReach));

        // The room serializes both submissions. Lose the visitor's first reply.
        let (committed, receipt) = ledger.execute(visitor, epoch, cut, None)?;
        assert_eq!(
            (committed.revision, committed.logs, committed.felled),
            (1, 1, true)
        );
        assert_eq!((receipt.outcome, receipt.replay), (Outcome::Felled, false));
        let (unchanged, stale) = ledger.execute(host, epoch, competing, None)?;
        assert_eq!(unchanged, committed);
        assert_eq!((stale.outcome, stale.replay), (Outcome::Stale, false));
        let (unchanged, replay) = ledger.execute(visitor, epoch, cut, Some(Outcome::OutOfReach))?;
        assert_eq!(unchanged, committed);
        assert_eq!((replay.outcome, replay.replay), (Outcome::Felled, true));
        let (_, conflict) = ledger.execute(visitor, epoch, Command { expected: 1, ..cut }, None)?;
        assert_eq!(conflict.outcome, Outcome::IdConflict);
        assert!(ledger.execute(host, epoch - 1, competing, None).is_err());

        // A crash before a clean shutdown must retain the original grace cutoff.
        drop(ledger);
        assert!(Ledger::open(&dsn, &profile, visitor).is_err());
        let mut incompatible = profile.clone();
        incompatible.protocol += 1;
        assert!(Ledger::open(&dsn, &incompatible, host).is_err());
        incompatible.protocol = profile.protocol;
        incompatible.package[0] ^= 1;
        let Err(err) = Ledger::open(&dsn, &incompatible, host) else {
            panic!("mismatched package admitted");
        };
        assert!(err.to_string().contains("unexpected Orun protocol or package"));
        let (mut ledger, restored) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!(restored, committed);
        assert!(ledger.execute(host, epoch, competing, None).is_err());
        assert_eq!(ledger.heartbeat(true, 2)?, (epoch, Phase::Active));
        assert_eq!(
            ledger.heartbeat(false, 3)?,
            (epoch, Phase::Grace(Duration::from_secs(90)))
        );
        ledger.db.execute(
            "UPDATE orun_rooms SET grace_end=now()-interval '1 second' WHERE campaign=$1",
            &[id],
        )?;
        let (resumed, phase) = ledger.heartbeat(true, 4)?;
        assert_eq!((resumed, phase), (epoch + 1, Phase::Active));
        assert!(ledger.execute(host, epoch, competing, None).is_err());
        ledger.close(5)?;
        drop(ledger);

        let (mut ledger, restored) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!(restored, Snapshot {
            epoch: resumed,
            ..committed
        });
        let (fresh, _) = ledger.heartbeat(true, 6)?;
        assert_eq!(fresh, resumed + 1);
        for (actor, command, outcome) in [
            (visitor, cut, Outcome::Felled),
            (host, competing, Outcome::Stale),
        ] {
            let (state, receipt) = ledger.execute(actor, fresh, command, None)?;
            assert_eq!(state, Snapshot {
                epoch: fresh,
                ..committed
            });
            assert_eq!(
                (receipt.outcome, receipt.replay, receipt.revision),
                (outcome, true, 1)
            );
        }
        let rows = ledger.db.query_one(
            "SELECT (SELECT count(*) FROM orun_edits WHERE campaign=$1),
             (SELECT count(*) FROM orun_chunks WHERE campaign=$1 AND revision=1),
             (SELECT count(*) FROM orun_receipts WHERE campaign=$1)",
            &[id],
        )?;
        assert_eq!(
            (
                rows.get::<_, i64>(0),
                rows.get::<_, i64>(1),
                rows.get::<_, i64>(2)
            ),
            (1, 2, 2)
        );
        println!(
            "campaign={id} visitor_command={} host_command={} revision=1 logs=1 chunks=2 \
             epochs={epoch},{resumed},{fresh}",
            cut.id, competing.id
        );
        ledger.close(7)?;
        Ok(())
    }
    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
    fn sluice_is_scoped_idempotent_and_survives_recovery() -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|n| n.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let guest = Uuid::new_v4();
        let profile = Profile::new(format!("water-{host}"));
        let (mut ledger, initial) = Ledger::open(&dsn, &profile, host)?;
        let (epoch, _) = ledger.heartbeat(true, 1)?;
        assert_eq!((initial.diverted, initial.crop_flow), (false, 0));
        let open = Command {
            id: Uuid::new_v4(),
            expected: 0,
            intent: Intent::SetSluice { diverted: true },
        };
        let (state, denied) = ledger.execute(guest, epoch, open, None)?;
        assert_eq!((state.revision, denied.outcome), (0, Outcome::HostOnly));
        let (state, denied) = ledger.execute(host, epoch, open, Some(Outcome::Obstructed))?;
        assert_eq!((state.revision, denied.outcome), (0, Outcome::Obstructed));
        let (flow, ack) = ledger.execute(host, epoch, open, None)?;
        assert_eq!(
            (
                ack.outcome,
                flow.revision,
                flow.diverted,
                flow.crop_flow,
                flow.logs
            ),
            (Outcome::Opened, 1, true, 2, 0)
        );
        let row = ledger.db.query_one(
            "SELECT inflow,wash,crops,spill,(SELECT count(*) FROM orun_chunks WHERE campaign=$1 \
             AND revision=1)
             FROM orun_water WHERE campaign=$1 AND revision=1",
            &[&profile.campaign],
        )?;
        assert_eq!(
            (
                row.get::<_, i32>(0),
                row.get::<_, i32>(1),
                row.get::<_, i32>(2),
                row.get::<_, i32>(3)
            ),
            (9, 6, 2, 1)
        );
        assert_eq!(row.get::<_, i64>(4), water::keys().len() as i64);
        drop(ledger);
        let (mut ledger, restored) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!(restored, flow);
        assert_eq!(ledger.heartbeat(true, 2)?, (epoch, Phase::Active));
        let close = Command {
            id: Uuid::new_v4(),
            expected: 1,
            intent: Intent::SetSluice { diverted: false },
        };
        let (same, conflict) = ledger.execute(
            host,
            epoch,
            Command {
                id: open.id,
                ..close
            },
            None,
        )?;
        assert_eq!((same, conflict.outcome), (flow, Outcome::IdConflict));
        let (same, stale) = ledger.execute(
            host,
            epoch,
            Command {
                id: Uuid::new_v4(),
                expected: 0,
                ..close
            },
            None,
        )?;
        assert_eq!((same, stale.outcome), (flow, Outcome::Stale));
        let (dry, ack) = ledger.execute(host, epoch, close, None)?;
        assert_eq!(
            (
                ack.outcome,
                dry.revision,
                dry.diverted,
                dry.crop_flow,
                dry.logs
            ),
            (Outcome::Closed, 2, false, 0, 0)
        );
        let (current, old) = ledger.execute(host, epoch, open, None)?;
        assert_eq!(
            (current, old.outcome, old.replay, old.revision),
            (dry, Outcome::Opened, true, 1)
        );
        let (felled, ack) = ledger.execute(
            guest,
            epoch,
            Command {
                id: Uuid::new_v4(),
                expected: 2,
                intent: Intent::FellOrchardTree,
            },
            None,
        )?;
        assert_eq!(
            (ack.outcome, felled.logs, felled.revision),
            (Outcome::Felled, 1, 3)
        );
        let (wet, ack) = ledger.execute(
            host,
            epoch,
            Command {
                id: Uuid::new_v4(),
                expected: 3,
                ..open
            },
            None,
        )?;
        assert_eq!(
            (ack.outcome, wet.logs, wet.crop_flow, wet.felled),
            (Outcome::Opened, 1, 2, true)
        );
        ledger.close(3)?;
        drop(ledger);
        let (_, restored) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!(restored, wet);
        println!(
            "sluice campaign={} chunks={} revision={} logs={} crop_flow={}",
            profile.campaign,
            water::keys().len(),
            restored.revision,
            restored.logs,
            restored.crop_flow
        );
        Ok(())
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
    fn gallery_survives_reopen_and_backfill_without_creating_stock() -> Result<()> {
        use orun::gallery::{self, Edit};
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|n| n.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let profile = Profile::new(format!("gallery-{host}"));
        let (mut ledger, initial) = Ledger::open(&dsn, &profile, host)?;
        let (epoch, _) = ledger.heartbeat(true, 1)?;
        let command = |expected, index, dig| Command {
            id: Uuid::new_v4(),
            expected,
            intent: Intent::Gallery(Edit { index, dig }),
        };
        let first = command(0, 19, true);
        let (_, denied) = ledger.execute(Uuid::new_v4(), epoch, first, None)?;
        assert_eq!(denied.outcome, Outcome::HostOnly);
        let (_, denied) = ledger.execute(host, epoch, first, Some(Outcome::Obstructed))?;
        assert_eq!(denied.outcome, Outcome::Obstructed);
        let mut mask = 0;
        for (n, index) in [19, 7, 31, 18, 6, 30, 16, 4, 28, 17, 5, 29]
            .into_iter()
            .enumerate()
        {
            let edit = if n == 0 {
                first
            } else {
                command(n as i64, index, true)
            };
            let (s, ack) = ledger.execute(host, epoch, edit, None)?;
            mask |= 1u64 << index;
            assert_eq!(
                (s.gallery, ack.outcome, ack.replay),
                (mask, Outcome::Dug, false)
            );
        }
        let (_, stale) = ledger.execute(host, epoch, command(12, 19, true), None)?;
        assert_eq!(stale.outcome, Outcome::Stale);
        let (_, conflict) = ledger.execute(
            host,
            epoch,
            Command {
                id: first.id,
                ..command(0, 7, true)
            },
            None,
        )?;
        assert_eq!(conflict.outcome, Outcome::IdConflict);
        ledger.close(2)?;
        drop(ledger);
        let (mut ledger, saved) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!(
            (saved.revision, saved.gallery, saved.logs),
            (12, mask, initial.logs)
        );
        let (epoch, _) = ledger.heartbeat(true, 3)?;
        let (_, replay) = ledger.execute(host, epoch, first, Some(Outcome::OutOfReach))?;
        assert_eq!(
            (replay.revision, replay.outcome, replay.replay),
            (1, Outcome::Dug, true)
        );
        let fill = command(12, 7, false);
        let (s, denied) = ledger.execute(host, epoch, fill, Some(Outcome::GalleryOccupied))?;
        assert_eq!(
            (s.gallery, denied.outcome),
            (mask, Outcome::GalleryOccupied)
        );
        let (s, ack) = ledger.execute(host, epoch, fill, None)?;
        assert_eq!(
            (s.revision, s.gallery, ack.outcome),
            (13, mask ^ (1 << 7), Outcome::Backfilled)
        );
        let (same, replay) = ledger.execute(host, epoch, fill, None)?;
        assert_eq!(
            (same, replay.replay, replay.outcome),
            (s, true, Outcome::Backfilled)
        );
        let k = gallery::key();
        let row = ledger.db.query_one(
            "SELECT count(*), (SELECT revision FROM orun_chunks WHERE campaign=$1 AND x=$2 AND \
             y=$3)
             FROM orun_gallery_edits WHERE campaign=$1",
            &[&profile.campaign, &k.x, &k.y],
        )?;
        assert_eq!((row.get::<_, i64>(0), row.get::<_, i64>(1)), (13, 13));
        ledger.close(4)?;
        drop(ledger);
        let (_, restored) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!(
            (restored.gallery, restored.logs, restored.jug),
            (s.gallery, initial.logs, initial.jug)
        );
        Ok(())
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
    fn one_tread_grant_expires_without_duplicating_the_reserve() -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|s| s.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let guest = Uuid::new_v4();
        let profile = Profile::new(format!("grant-{host}"));
        let (mut db, _) = Ledger::open(&dsn, &profile, host)?;
        let (epoch, _) = db.heartbeat(true, 1)?;
        let assign = |expected| OrunTread {
            epoch,
            expected,
            builder: Some(guest),
        };
        let cmd = |expected, intent| Command {
            id: Uuid::new_v4(),
            expected,
            intent,
        };
        let fit = |r| cmd(r, Intent::SetPlank { fitted: true });
        assert!(db.assign_tread(host, assign(0))?.is_none());
        db.execute(guest, epoch, cmd(0, Intent::FellOrchardTree), None)?;
        assert!(db.assign_tread(guest, assign(1))?.is_none());
        assert!(db.assign_tread(host, assign(1))?.is_some());
        assert!(db.assign_tread(host, assign(1))?.is_none());
        assert!(db.assign_tread(host, assign(2))?.is_none());
        assert_eq!(
            db.execute(host, epoch, fit(2), None)?.1.outcome,
            Outcome::NeedTimber
        );
        assert_eq!(
            db.execute(Uuid::new_v4(), epoch, fit(2), None)?.1.outcome,
            Outcome::HostOnly
        );
        assert_eq!(
            db.execute(
                guest,
                epoch,
                cmd(2, Intent::SetSluice { diverted: true }),
                None
            )?
            .1
            .outcome,
            Outcome::HostOnly
        );
        let release = OrunTread {
            builder: None,
            ..assign(2)
        };
        assert_eq!(db.assign_tread(host, release)?.unwrap().0.logs, 1);
        assert_eq!(
            db.execute(guest, epoch, fit(2), None)?.1.outcome,
            Outcome::HostOnly
        );
        assert!(db.assign_tread(host, assign(3))?.is_some());
        assert_eq!(
            db.execute(guest, epoch, fit(2), None)?.1.outcome,
            Outcome::Stale
        );
        db.heartbeat(false, 2)?;
        assert_eq!(db.heartbeat(true, 3)?.0, epoch);
        assert_eq!(
            db.execute(guest, epoch, fit(4), None)?.1.outcome,
            Outcome::HostOnly
        );
        assert!(db.assign_tread(host, assign(4))?.is_some());
        let (state, blocked) = db.execute(guest, epoch, fit(5), Some(Outcome::Occupied))?;
        assert_eq!((state.logs, blocked.outcome), (1, Outcome::Occupied));
        let publisher = db.publisher;
        drop(db);
        let (mut db, _) = Ledger::recover(&dsn, &profile, host, publisher)?;
        db.heartbeat(true, 4)?;
        assert_eq!(
            db.execute(guest, epoch, fit(5), None)?.1.outcome,
            Outcome::HostOnly
        );
        let (state, ack) = db.execute(host, epoch, fit(5), None)?;
        assert_eq!((state.logs, ack.outcome), (0, Outcome::Fitted));
        Ok(())
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
    fn arch_spends_and_returns_the_same_log_once_across_restart() -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|n| n.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let guest = Uuid::new_v4();
        let profile = Profile::new(format!("arch-{host}"));
        let (mut ledger, _) = Ledger::open(&dsn, &profile, host)?;
        let (epoch, _) = ledger.heartbeat(true, 1)?;
        let plank = |expected, fitted| Command {
            id: Uuid::new_v4(),
            expected,
            intent: Intent::SetPlank { fitted },
        };
        let empty = plank(0, true);
        let (before, ack) = ledger.execute(host, epoch, empty, None)?;
        assert_eq!(
            (before.revision, before.planked, ack.outcome),
            (0, false, Outcome::NeedTimber)
        );
        let (stock, _) = ledger.execute(
            guest,
            epoch,
            Command {
                id: Uuid::new_v4(),
                expected: 0,
                intent: Intent::FellOrchardTree,
            },
            None,
        )?;
        assert_eq!((stock.logs, stock.revision), (1, 1));
        let (_, old) = ledger.execute(host, epoch, empty, None)?;
        assert_eq!((old.outcome, old.replay), (Outcome::NeedTimber, true));
        let fit = plank(1, true);
        let (same, denied) = ledger.execute(guest, epoch, fit, None)?;
        assert_eq!((same, denied.outcome), (stock, Outcome::HostOnly));
        let (same, denied) = ledger.execute(host, epoch, fit, Some(Outcome::Occupied))?;
        assert_eq!((same, denied.outcome), (stock, Outcome::Occupied));
        let (built, ack) = ledger.execute(host, epoch, fit, None)?;
        assert_eq!(
            (built.logs, built.planked, built.revision, ack.outcome),
            (0, true, 2, Outcome::Fitted)
        );
        let (same, stale) = ledger.execute(host, epoch, plank(1, true), None)?;
        assert_eq!((same, stale.outcome), (built, Outcome::Stale));
        let (_, conflict) = ledger.execute(
            host,
            epoch,
            Command {
                intent: Intent::SetPlank { fitted: false },
                ..fit
            },
            None,
        )?;
        assert_eq!(conflict.outcome, Outcome::IdConflict);
        ledger.close(2)?;
        drop(ledger);
        let (mut ledger, restored) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!(restored, built);
        let (fresh, _) = ledger.heartbeat(true, 3)?;
        let (same, replay) = ledger.execute(host, fresh, fit, Some(Outcome::OutOfReach))?;
        assert_eq!(
            (same.logs, same.planked, replay.outcome, replay.replay),
            (0, true, Outcome::Fitted, true)
        );
        let remove = plank(2, false);
        let (_, denied) = ledger.execute(guest, fresh, remove, None)?;
        assert_eq!(denied.outcome, Outcome::HostOnly);
        let (returned, ack) = ledger.execute(host, fresh, remove, None)?;
        assert_eq!(
            (
                returned.logs,
                returned.planked,
                returned.revision,
                ack.outcome
            ),
            (1, false, 3, Outcome::Salvaged)
        );
        for (command, outcome) in [(remove, Outcome::Salvaged), (fit, Outcome::Fitted)] {
            let (same, replay) = ledger.execute(host, fresh, command, None)?;
            assert_eq!(
                (same, replay.outcome, replay.replay),
                (returned, outcome, true)
            );
        }
        let key = arch::key();
        let revision: i64 = ledger
            .db
            .query_one(
                "SELECT revision FROM orun_chunks WHERE campaign=$1 AND x=$2 AND y=$3",
                &[&profile.campaign, &key.x, &key.y],
            )?
            .get(0);
        assert_eq!(revision, returned.revision);
        ledger.close(4)?;
        drop(ledger);
        let (_, restored) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!(restored, returned);
        Ok(())
    }
}
