//! Day and night carriers share the garden. The route is sampled from the
//! district even when one end is outside every player's streaming radius.
mod jobs;
mod branch;
pub(super) mod wild;
mod temper;
mod wing;
mod route;
pub(in crate::orun) mod away;
mod nursery;
pub(super) use nursery::registry;
mod schedule;
use super::{Ledger, Result, Snapshot, Uuid, record_edit, snapshot};
use common::orun::{self, SITES, jug};
use common_net::msg::orun::{
    dew::{Action, Action::*, CAPACITY, Decision, Dew, Reply, Talk},
    species,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::OnceLock};
use vek::Vec3;
use world::orun::{self as district, Overlay, terrace};

const MOISTURE: f32 = 210.;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(in crate::orun) struct Carrier {
    #[serde(skip)]
    lane: common_net::msg::orun::spray::Lane,
    schema: u16,
    simulation: u16,
    individual: Uuid,
    species: species::Id,
    appearance: u16,
    #[serde(default)]
    nest: Option<nursery::Nest>,
    // The first daytime animal is the founder.
    parents: Option<[Uuid; 2]>,
    genome: [u8; 2],
    symbiosis: u8,
    learned_irrigation: bool,
    action: Action,
    // A saved cursor is meaningful only on the exact route it travelled.
    #[serde(default)]
    routes: route::Routes,
    cursor: f32,
    cleared: bool,
    elapsed: f32,
    wet: f32,
    #[serde(default)]
    water_round: u64,
    // A branch can wet the first row before the first carrier bonds.
    #[serde(default)]
    branch_wet: bool,
    night: bool,
    pouch: u8,
    spills: u32,
    deliveries: u32,
    owner: Option<Uuid>,
    working: bool,
    sequence: i64,
    // Autonomous events use one durable stream per campaign. It survives
    // schedule changes, new keepers and replacement of either animal.
    #[serde(default)]
    next_event: u64,
    #[serde(default)]
    pump: jobs::Pump,
    #[serde(default)]
    pub(super) passage: Option<Uuid>,
    #[serde(default)]
    pub(super) reed_filter: bool,
    #[serde(default)]
    crust: bool,
    #[serde(default)]
    sun: Option<away::Sun>,
    #[serde(default)]
    away_fraction: u16,
    #[serde(default)]
    clock: schedule::Clock,
    #[serde(default)]
    pub(super) cistern: Option<u8>,
}

impl Default for Carrier {
    fn default() -> Self {
        Self {
            lane: Default::default(),
            schema: 1,
            simulation: 2,
            routes: Default::default(),
            individual: Uuid::new_v4(),
            species: species::DEWGULLET.parse().unwrap(),
            appearance: 1,
            nest: None,
            parents: None,
            genome: [0, 0],
            symbiosis: 0,
            learned_irrigation: false,
            action: Drink,
            cursor: 0.,
            cleared: false,
            elapsed: 0.,
            wet: MOISTURE,
            water_round: 0,
            branch_wet: false,
            night: false,
            pouch: 0,
            spills: 0,
            deliveries: 0,
            owner: None,
            working: false,
            sequence: 0,
            next_event: 0,
            pump: Default::default(),
            passage: None,
            reed_filter: false,
            crust: false,
            sun: None,
            away_fraction: 0,
            clock: Default::default(),
            cistern: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Road(Vec<Vec3<f32>>);

impl Road {
    fn get(felled: bool) -> Option<&'static Self> {
        static PATHS: [OnceLock<Option<Road>>; 2] = [OnceLock::new(), OnceLock::new()];
        PATHS[usize::from(felled)]
            .get_or_init(|| route::Field::new(None, Overlay { felled, ..Default::default() }, HashMap::new()).plan())
            .as_ref()
    }

    // This also covers direct simulation probes without a live room.
    fn clear(&self, s: Snapshot) -> bool {
        let mut edits = HashMap::new();
        for &key in district::water::keys() {
            edits.extend(district::water::updates(key, s.diverted));
        }
        edits.extend(district::gallery::updates(s.gallery));
        edits.extend(district::arch::updates(s.planked));
        for key in terrace::keys() {
            edits.extend(terrace::updates(key, s.jug));
        }
        if !s.felled {
            district::tree_voxels(|p, b| {
                edits.insert(p, b);
            });
        }
        self.passable(&edits)
    }

    fn passable(&self, edits: &HashMap<Vec3<i32>, common::terrain::Block>) -> bool {
        self.0.iter().all(|v| {
            let p = v.map(|a| a.floor() as i32);
            let tread = edits
                .get(&p)
                .is_some_and(|b| b.get_sprite() == Some(common::terrain::SpriteKind::OrunTread));
            let feet = p + Vec3::unit_z() * i32::from(tread);
            [feet, feet + Vec3::unit_z()].iter().all(|pos| {
                edits
                    .get(pos)
                    .is_none_or(|b| !b.is_solid() && !b.kind().is_liquid())
            }) && edits
                .get(&(p - Vec3::unit_z()))
                .is_none_or(|b| b.is_solid())
        })
    }

    fn point(&self, index: usize, fitted: bool) -> Vec3<f32> {
        let mut p = self.0[index];
        if fitted && orun::plank_cells().contains(&p.map(|v| v.floor() as i32)) {
            p.z += 6. / 11.;
        }
        p
    }

    // A stride has two linear sections: the animal clears a rise before
    // crossing the face, and descends only after leaving the higher cell.
    // Spend time against the actual 3-D motion, including across corners.
    fn advance(&self, mut cursor: f32, mut seconds: f32, back: bool, fitted: bool) -> f32 {
        let end = (self.0.len() - 1) as f32;
        while seconds > 0. && if back { cursor > 0. } else { cursor < end } {
            let next = if back {
                ((cursor * 2.).ceil() - 1.) * 0.5
            } else {
                ((cursor * 2.).floor() + 1.) * 0.5
            };
            let (from, _) = self.pose(cursor, fitted);
            let (to, _) = self.pose(next, fitted);
            let speed = if back { 5.2 } else if to.z > from.z { 2.1 } else { 3.55 };
            let duration = from.distance(to) / speed;
            if duration > seconds {
                return cursor + (next - cursor) * (seconds / duration);
            }
            cursor = next;
            seconds -= duration;
        }
        cursor
    }

    fn pose(&self, cursor: f32, fitted: bool) -> (Vec3<f32>, Vec3<f32>) {
        let i = (cursor as usize).min(self.0.len() - 2);
        let p = self.point(i, fitted);
        let delta = self.point(i + 1, fitted) - p;
        let t = (cursor - i as f32).clamp(0., 1.);
        let mut pos = p + delta * t;
        // Clear the vertical face before crossing into the higher voxel.
        let climb = if delta.z >= 0. {
            (2. * t).min(1.)
        } else {
            (2. * t - 1.).max(0.)
        };
        pos.z = p.z + delta.z * climb;
        (pos, delta)
    }
}

impl Carrier {
    pub(super) fn validate(&self, registry: &species::Registry) -> Result<()> {
        let definition = registry.get(&self.species)?;
        if self.schema != 1
            || self.simulation != 2
            || !self.routes.valid()
            || self.individual.is_nil()
            || definition.appearance != self.appearance
            || self.pouch > 2
            || self.sequence < 0
            || self.passage.is_some_and(|id| id.is_nil() || !self.can_board(self.individual, self.owner.unwrap_or_default()))
            || self
                .cistern
                .is_some_and(|n| n > CAPACITY)
            || self.sun.is_some_and(|sun| !sun.valid())
            || self.away_fraction >= 1000
            || !self.clock.valid()
            || !self.pump.valid()
            || !self.routes.contains(0, self.cleared, self.cursor)
            || self.child_leg().is_some_and(|(_, cleared, cursor)| {
                !self.routes.contains(1, cleared, cursor)
            })
            || !self.elapsed.is_finite()
            || self.elapsed < 0.
            || !(0.0..=MOISTURE).contains(&self.wet)
            || (self.working && (!self.learned_irrigation || self.owner.is_none()))
            || self.owner.is_some_and(|id| id.is_nil())
        {
            return Err("incompatible carrier save".into());
        }
        Ok(())
    }

    pub(super) fn can_board(&self, animal: Uuid, actor: Uuid) -> bool {
        self.individual == animal && self.owner == Some(actor)
            && !self.working && !self.reserved() && self.action == Home && self.pouch == 0
    }

    pub(super) fn embark(&mut self, voyage: Option<Uuid>) -> Result<()> {
        self.settle()?;
        self.passage = voyage;
        self.sequence += 1;
        Ok(())
    }

    fn start(&mut self, action: Action) {
        self.elapsed = 0.;
        self.action = action;
        self.sequence += 1;
    }

    pub(super) fn view(&self, s: Snapshot) -> Option<Dew> {
        let (pos, mut dir) = self.routes.get(0, self.cleared)?.pose(self.cursor, s.planked);
        dir = match self.action {
            Return => -dir,
            Drink => jug::pool() - pos,
            Pour => jug::bed() - pos,
            Offer | Home => orun::feet(SITES[0].1) - pos,
            _ => dir,
        };
        Some(Dew {
            individual: self.individual,
            species: self.species,
            pos,
            yaw: (-dir.x).atan2(dir.y),
            action: self.action,
            pouch: self.pouch,
            sleeping: self.night,
            owner: self.owner,
            working: self.working,
            deliveries: self.deliveries,
            spills: self.spills,
            sequence: self.sequence,
            dry_in: (self.wet / self.dry_rate(self.night)).ceil() as u16,
            cistern: self.cistern,
            crust: self.crust,
            family: self.family(s),
            route_blocked: self.clock.blocked,
            service: self.service(&s),
        })
    }

    fn talk(&mut self, actor: Uuid, request: Talk, s: Snapshot) -> Option<&'static str> {
        if request.care.is_some() || request.id.is_nil()
            || request.individual != self.individual
            || request.epoch != s.epoch
            || request.sequence != self.sequence
            || (request.install.is_none() && !self.view(s)?.can_handle(actor))
        {
            return None;
        }
        if let Some(install) = request.install {
            // Host authority is checked under the room row lock.
            if install { self.owner?; }
            if install && s.joinery.free_elbows(s.tank.is_some(), false) <= 0 { return None; }
            let result = match (install, self.cistern) {
                (true, None) => {
                    self.cistern = Some(0);
                    "install"
                },
                (false, Some(0)) => {
                    self.cistern = None;
                    "pack"
                },
                _ => return None,
            };
            self.sequence += 1;
            return Some(result);
        }
        if self.passage.is_some() { return None; }
        if self.owner.is_none() {
            self.owner = Some(actor);
            self.symbiosis = 2;
            self.start(Home);
            Some("befriend")
        } else {
            self.working = !self.working;
            self.learned_irrigation = true;
            self.sequence += 1;
            Some(if self.working { "irrigate" } else { "rest" })
        }
    }

    fn demand(&self, s: &Snapshot) -> bool {
        s.jug.watered + s.jug.carried < jug::ROWS
            || s.tank.is_some_and(|t| t.needs_pump())
            || self.cistern.is_some_and(|n| n < CAPACITY)
    }

    fn night_water(&mut self, s: &mut Snapshot) -> Option<&'static str> {
        use common_net::msg::orun::dew::{Irrigation, night_water};
        self.crust |= common_net::msg::orun::dew::catches_reeds(s, self.cistern, self.reed_filter);
        let source = night_water(s, &mut self.cistern, self.owner.is_some(), self.reed_filter)?;
        self.wet = MOISTURE;
        Some(match source {
            Irrigation::Pipe => "outlet",
            Irrigation::Cistern => "release",
            Irrigation::Sluice => "gravity",
        })
    }

    // The spring replenishes the shallows between rounds. The keeper's
    // carried water is reserved even if this animal arrives first.
    fn step(&mut self, s: &mut Snapshot, dt: f32, night: bool) -> Option<&'static str> {
        let crossing = self.nest.as_mut().and_then(|n| n.grove.tick());
        let landed = self.nest.as_mut().is_some_and(|n| n.plot.tick());
        let caught = self.nest.as_mut().is_some_and(|n| n.plot.terrace.tick());
        let fruit = self.nest.as_mut().is_some_and(|n| n.lane.tick(night));
        if fruit { self.sequence += 1; }
        let surfaced = self.nest.as_mut().is_some_and(|n| n.survey.tick(night));
        let interrupted = night && !self.night && self.short_run();
        let event = self.garden(s, dt, night, true);
        let relay = self.run_ledge(s, event.is_some());
        let bead = self.run_bead(s, event.is_some() || relay.is_some());
        // Preserve a concurrent water or shift event. Both states are saved
        // by the same transaction, including the stamp on the receiving bed.
        event
            .or(relay)
            .or(bead)
            .or(interrupted.then_some("first_light_dusk"))
            .or(crossing)
            .or(landed.then_some("land"))
            .or(caught.then_some("bead"))
            .or(surfaced.then_some("surface"))
            .or(fruit.then_some("mist_fruit"))
    }

    fn dry_rate(&self, night: bool) -> f32 {
        if !night && self.nest.is_some_and(|n| n.plot.terrace.shade) {
            0.5
        } else {
            1.
        }
    }

    fn dry_ticks(&mut self, ticks: i64, night: bool) {
        // Half ticks preserve exactly the same remaining moisture after a fold
        // or an offline interval, including a fold on an odd tick.
        let used = ticks as f32 * self.dry_rate(night);
        self.wet = ((self.wet * 60.).round() - 2. * used).max(0.) / 60.;
    }

    fn garden(&mut self, s: &mut Snapshot, dt: f32, night: bool, present: bool) -> Option<&'static str> {
        let dusk = night && !self.night;
        if !present && !night && let Some(n) = &mut self.nest { n.lane.sunrise(); }
        if dusk {
            self.lights_out();
            self.condense();
        }
        self.night = night;
        // A previously watered save must still have a first delivery.
        // Let a full garden dry before an unbonded carrier pours.
        if (self.branch_wet || self.owner.is_some() || self.second_action().is_some() || self.cistern.is_some()
            || s.tank.is_some() || self.has_runners() || self.action == Pour) && s.jug.watered > 0
        {
            // Keep the legacy seconds representation, but subtract whole
            // ticks on the native clock so an idle interval can be skipped
            // without changing the exact drying step.
            if dt == 1. / 30. {
                self.dry_ticks(1, night);
            } else {
                self.wet = (self.wet - dt * self.dry_rate(night)).max(0.);
            }
            if dusk || self.wet == 0. {
                self.wet = MOISTURE;
                self.water_round = self.water_round.saturating_add(1);
                self.branch_wet = false;
                s.jug.spilled = 0;
                if let Some(nest) = self.nest.as_mut() {
                    nest.plot.donor = None;
                    nest.plot.terrace.dry(s.jug.watered);
                }
                s.jug.watered = 0;
                return Some(if night {
                    self.night_water(s).unwrap_or("dry")
                } else {
                    "dry"
                });
            }
        } else if s.jug.watered == 0 {
            self.branch_wet = false;
            self.wet = MOISTURE;
        }
        if night && let Some(event) = self.night_water(s) {
            return Some(event);
        }
        if let Some(event) = self.work_order(s, dt) {
            return Some(event);
        }
        if night {
            return self.night_trip(s, dt);
        }
        if self.reserved() || (!present && self.owner.is_none()) { return None; }
        self.travel(s, dt)
    }

    fn travel(&mut self, s: &mut Snapshot, dt: f32) -> Option<&'static str> {
        if self.clock.blocked || (self.owner.is_some() && !self.working) {
            return None;
        }

        // A tripped return pump cannot start a new lift. A loaded
        // carrier can finish its delivery and the wild spring stays open.
        if self.owner.is_some() && self.pump.stalled() && matches!(self.action, Home | Drink) {
            return None;
        }
        if self.action == Home && !self.demand(s) { return None; }
        self.elapsed += dt;
        match self.action {
            Drink if self.elapsed >= 2.5 => {
                self.routes.arrive(0);
                self.cleared = s.felled;
                self.pouch = 2;
                self.start(Haul);
                if s.jug.spilled > 0 && s.jug.carried == 0 && s.jug.watered == 0 {
                    s.jug.spilled = 0;
                    return Some("refill");
                }
            },
            Haul | Return => {
                let road = self.routes.get(0, self.cleared)?;
                let back = self.action == Return;
                let (pos, _) = road.pose(self.cursor, s.planked);
                let end = (road.0.len() - 1) as f32;
                self.cursor = road.advance(self.cursor, dt, back, s.planked);
                let (to, _) = road.pose(self.cursor, s.planked);
                if back && self.cursor <= 0. {
                    self.pouch = 0;
                    self.start(Drink);
                } else if !back && !s.planked && jug::crossed_lip(pos, to) {
                    self.pouch = 1;
                    self.spills = self.spills.saturating_add(1);
                    self.start(Sulk);
                    // A single marked splash cell, shared with the hand route.
                    // Never mask the penalty for a keeper carrying a full jug.
                    if s.jug.carried < jug::ROWS {
                        s.jug.spilled = 1;
                    }
                    return Some("splash");
                } else if !back && self.cursor >= end {
                    self.start(Pour);
                }
            },
            Sulk if self.elapsed >= 3.5 => self.start(Return),
            Pour if self.demand(s) => {
                // At A the carrier works the return stroke for surplus only.
                // One additional second per unit per metre of lift.
                let rows = (jug::ROWS - s.jug.watered - s.jug.carried).min(i16::from(self.pouch));
                let surplus = self.pouch - rows as u8;
                let pumped = s.tank.map_or(0, |t| surplus.min(t.pump_space()));
                let lift = s.tank.map_or(0, |t| i32::from(pumped) * t.plan.head());
                if self.elapsed < 2. + lift as f32 {
                    return None;
                }
                if rows > 0 {
                    s.jug.watered += rows;
                    self.wet = MOISTURE;
                }
                // A deposit alone never resets the beds' drying clock.
                if let Some(tank) = &mut s.tank {
                    tank.pumped += u64::from(pumped);
                    tank.store(pumped);
                }
                if let Some(n) = &mut self.cistern {
                    *n += (surplus - pumped).min(CAPACITY - *n);
                }
                if self.owner.is_none() {
                    self.symbiosis = 1;
                }
                self.deliveries = self.deliveries.saturating_add(1);
                self.pouch = 0;
                self.start(if self.owner.is_none() { Offer } else { Home });
                return Some(if rows > 0 { "pour" } else { "store" });
            },
            Home if self.working && self.demand(s) => {
                self.routes.arrive(0);
                self.cleared = s.felled;
                self.cursor = (self.routes.get(0, self.cleared)?.0.len() - 1) as f32;
                self.start(Return);
            },
            _ => {},
        }
        None
    }
}

impl Carrier {
    fn event_id(&mut self) -> Result<String> {
        let id = self.next_event;
        self.next_event = id.checked_add(1).ok_or("carrier event stream exhausted")?;
        Ok(format!("carrier:{id}"))
    }

    pub(super) fn receive_draw(&mut self) -> Result<bool> {
        self.settle()?;
        let Some(n) = self.cistern.as_mut().filter(|v| **v < CAPACITY) else { return Ok(false) };
        *n += 1;
        self.sequence += 1;
        Ok(true)
    }

    pub(super) fn project_water(
        &self,
        tx: &mut postgres::Transaction<'_>,
        id: &str,
        state: Snapshot,
        before: jug::Jug,
        cistern: Option<u8>,
        event: &str,
    ) -> Result<()> {
        let rev = state.revision;
        if cistern != self.cistern {
            let k = world::orun_cistern::key();
            tx.execute(
                "INSERT INTO orun_chunks(campaign,x,y,revision) VALUES($1,$2,$3,$4)
                 ON CONFLICT(campaign,x,y) DO UPDATE SET revision=excluded.revision",
                &[&id, &k.x, &k.y, &rev],
            )?;
        }
        if let Some(tank) = state.tank
            && matches!(event,"outlet"|"store"|"pour") {
            super::tank::write(tx,id,tank,rev,false)?;
        }
        if before != state.jug {
            super::save_jug(tx,id,rev,state.jug)?;
            for k in [
                terrace::pool_key(),
                terrace::bed_key(),
                district::arch::key(),
            ] {
                tx.execute(
                    "INSERT INTO orun_chunks(campaign,x,y,revision) VALUES($1,$2,$3,$4)
                    ON CONFLICT(campaign,x,y) DO UPDATE SET revision=excluded.revision",
                    &[&id, &k.x, &k.y, &rev],
                )?;
            }
        }
        Ok(())
    }
}

impl Ledger {
    /// Repeat the same dusk on a copy of the saved carrier. Only the
    /// voyage can supply the screen. Keep local storage as a control.
    #[cfg(test)]
    pub(in crate::orun) fn dusk_rows(&self, mut s: Snapshot, reserve: u8) -> i16 {
        let mut carrier = self.dew.clone();
        carrier.night = false;
        carrier.cistern = Some(reserve);
        s.tank = None;
        s.diverted = true;
        s.crop_flow = 2;
        s.jug = Default::default();
        s.jug.watered = 2;
        carrier.step(&mut s, 1. / 30., true);
        assert_eq!(s.jug.carried, 0);
        s.jug.watered
    }

    pub(in crate::orun) fn still_near(&self, state: Snapshot, pos: Vec3<f32>) -> Result<bool> {
        let mut now = self.dew.clone();
        now.promote()?;
        Ok(now.view(state).is_some_and(|dew| dew.nearby(pos)))
    }

    /// Resolve a lost response by account and exact request before checking
    /// present-day reach. A replay cannot run the interaction again.
    pub(in crate::orun) fn handle_carrier(
        &mut self,
        state: Snapshot,
        actor: Uuid,
        request: Talk,
        eligible: bool,
    ) -> Result<(Reply, Option<(Snapshot, Dew)>)> {
        let mut reply = Reply {
            id: request.id,
            revision: state.revision,
            result: Decision::Declined,
            replay: false,
        };
        let previous = self.db.query_opt(
            "SELECT revision,resource,carrier_request FROM orun_edits
              WHERE campaign=$1 AND actor=$2 AND command_id=$3",
            &[&self.id, &actor.to_string(), &format!("dew:{}", request.id)],
        )?;
        if let Some(row) = previous {
            if row
                .get::<_, Option<&str>>(2)
                .map(serde_json::from_str::<Talk>)
                .transpose()?
                == Some(request)
            {
                reply.revision = row.get(0);
                reply.replay = true;
                reply.result = match row.get::<_, &str>(1) {
                    "orun.001.befriend" => Decision::Befriend,
                    "orun.001.irrigate" => Decision::Irrigate,
                    "orun.001.rest" => Decision::Rest,
                    "orun.001.install" => Decision::Installed,
                    "orun.001.pack" => Decision::Packed,
                    event if request.care.is_some_and(|care|
                        event == format!("orun.{}.{}",care.species(),care.event())) =>
                        request.care.unwrap().result(),
                    _ => return Err("invalid carrier receipt".into()),
                };
            }
            return Ok((reply, None));
        }
        if !eligible {
            return Ok((reply, None));
        }
        let unowned = self.dew.owner.is_none();
        let changed = self.dew_tick(state, 0., false, Some((actor, request)))?;
        if let Some((next, animal)) = changed {
            reply.revision = next.revision;
            reply.result = if let Some(care) = request.care {
                care.result()
            } else if let Some(install) = request.install {
                if install {
                    Decision::Installed
                } else {
                    Decision::Packed
                }
            } else if unowned {
                Decision::Befriend
            } else if animal.working {
                Decision::Irrigate
            } else {
                Decision::Rest
            };
        }
        Ok((reply, changed))
    }

    pub(in crate::orun) fn voyage_carrier(&self, s: Snapshot) -> Option<Dew> {
        self.dew.view(s)
    }

    pub(in crate::orun) fn dew_tick(
        &mut self,
        mut state: Snapshot,
        dt: f32,
        night: bool,
        talk: Option<(Uuid, Talk)>,
    ) -> Result<Option<(Snapshot, Dew)>> {
        let mut next = self.dew.clone();
        let before = state.jug;
        let event = if let Some((actor, request)) = talk {
            use common_net::msg::orun::{nursery::Care, temper::Task, voyage::Port};
            let chart = self.fleet.view(&self.chart, actor);
            if chart.port != Port::Orun && !matches!(request.care, Some(Care::Temper(Task::Bond { .. }))) {
                return Ok(None);
            }
            if request.install.is_some() {
                next.settle()?;
            } else {
                next.promote()?;
            }
            let result = if let Some(common_net::msg::orun::nursery::Care::Wild(call)) = request.care {
                next.encounter(&self.id, self.pump, actor, request, &state, call)
            } else if let Some(common_net::msg::orun::nursery::Care::Wing(task)) = request.care {
                next.visit(&self.id, actor, request, &mut state, task)
            } else if let Some(Care::Temper(task)) = request.care {
                next.temper(&self.id, actor, request, &state, task, &chart,
                    self.pump_time(std::time::Instant::now()), self.pump.joint)
            } else if let Some(care) = request.care {
                if care == common_net::msg::orun::nursery::Care::Skim
                    && (chart.lesson.is_none() || chart.port != common_net::msg::orun::voyage::Port::Orun)
                { return Ok(None); }
                next.care(actor, request, &mut state, care)
            } else {
                next.talk(actor, request, state)
            };
            let Some(event) = result else {
                return Ok(None);
            };
            if matches!(event, "stamp" | "fill") {
                // Rebase both day and night legs before committing a change to the trail.
                next.prepare_ground(state, None, self.works()?)?;
                if event == "stamp" && (next.routes.blocked(0) || next.routes.blocked(1)) {
                    return Ok(None);
                }
            }
            Some(event)
        } else {
            next.step(&mut state, dt, night)
        };
        self.commit_carrier(state, before, next, event, talk)
    }

    fn commit_carrier(
        &mut self,
        mut state: Snapshot,
        before: jug::Jug,
        mut next: Carrier,
        event: Option<&str>,
        talk: Option<(Uuid, Talk)>,
    ) -> Result<Option<(Snapshot, Dew)>> {
        if let Some(event) = event {
            let mut tx = crate::orun::home::write(&mut self.db, &self.id, self.home.as_ref())?;
            let id = &self.id;
            let Some(row) = tx.query_opt(
                "SELECT host FROM orun_rooms WHERE campaign=$1 AND epoch=$2 AND publisher=$3
                 AND revision=$4 AND state='active' AND heartbeat>now()-interval '8 s' FOR UPDATE",
                &[
                    id,
                    &state.epoch,
                    &self.publisher.to_string(),
                    &state.revision,
                ],
            )?
            else {
                return Ok(None);
            };
            let actor = talk
                .map(|(actor, _)| actor)
                .or_else(|| next.trip_owner(event))
                .map(|a| a.to_string())
                .unwrap_or_else(|| row.get(0));
            use common_net::msg::orun::nursery::Care;
            if talk.is_some_and(|(keeper, request)| {
                request.at_tap()
                    || (request.care == Some(Care::Harvest)
                        && self.dew.gardener() != Some(keeper))
            }) && actor != row.get::<_, &str>(0)
            {
                return Ok(None);
            }
            let mut colony = self.colony;
            if let Some(Care::Wild(call)) = talk.and_then(|(_, t)| t.care)
                && call.gesture == common_net::msg::orun::wild::Gesture::Bond
            {
                if !colony.capture(call.slot, call.south) { return Ok(None); }
                tx.execute("UPDATE orun_rooms SET habitat=$2 WHERE campaign=$1",
                    &[id, &serde_json::to_string(&colony)?])?;
            }
            if matches!(event, "repair" | "ration") {
                jobs::claim(&mut tx, id, &state)?;
            }
            let key = if let Some((_, t)) = talk {
                format!("dew:{}", t.id)
            } else {
                next.event_id()?
            };
            let species = match event {
                "land" | "alight" | "flutter" => "003",
                "bead" => "026",
                "surface" => "033",
                _ => talk.and_then(|(_, t)| t.care).map_or("001", Care::species),
            };
            let rev = record_edit(
                &mut tx,
                id,
                &actor,
                state.epoch,
                state.revision,
                &format!("orun.{species}.{event}"),
                &key,
            )?;
            let fired = if let Some(Care::Temper(common_net::msg::orun::temper::Task::Fire { event })) =
                talk.and_then(|(_, t)| t.care)
            {
                let Some(seam) = self.sill.tended(rev, event, common::orun::sill::Task::Scatter, state.jug)
                else { return Ok(None); };
                tx.execute("UPDATE orun_rooms SET spring_sill=$2 WHERE campaign=$1",
                    &[id, &serde_json::to_string(&seam)?])?;
                let key = common::orun::gallery::key();
                tx.execute("INSERT INTO orun_chunks(campaign,x,y,revision) VALUES($1,$2,$3,$4)
                    ON CONFLICT(campaign,x,y) DO UPDATE SET revision=excluded.revision",
                    &[id, &key.x, &key.y, &rev])?;
                Some(seam)
            } else { None };
            if let Some((_, request)) = talk {
                if let Some(care) = request.care { next.reserve(&mut tx, id, rev, care)?; }
                tx.execute(
                    "UPDATE orun_edits SET carrier_request=$3 WHERE campaign=$1 AND revision=$2",
                    &[id, &rev, &serde_json::to_string(&request)?],
                )?;
            }
            tx.execute("UPDATE orun_rooms SET dew=$2 WHERE campaign=$1", &[
                id,
                &serde_json::to_string(&next)?,
            ])?;
            next.checkpoint(&mut tx, id)?;
            state.revision = rev;
            next.project_water(&mut tx, id, state, before, self.dew.cistern, event)?;
            next.observe_shift(&mut tx, id, rev, event, state.jug.watered - before.watered, state.planked)?;
            state = snapshot(&mut tx, id)?;
            tx.commit()?;
            if let Some(seam) = fired {
                self.sill = seam;
                self.pump.joint = super::wash::view(seam);
            }
            if colony != self.colony {
                self.colony = colony;
                self.pump.colony = super::ecology::view(colony);
            }
        } else {
            self.checkpoint_transfer(state, &next)?;
        }
        self.dew = next;
        Ok(self.dew.view(state).map(|v| (state, v)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::orun::{Command, Intent, Profile};
    #[test]
    fn a_full_jug_cannot_be_spent_by_the_carrier() {
        let mut s = Snapshot {
            yard: None,
            tank: None,
            epoch: 1,
            revision: 0,
            felled: true,
            fill: 0,
            bricks: None,
            shingles: None,
            joinery: Default::default(),
            logs: 0,
            arch: None,
            first_arch: None,
            arch_run: None,
            planked: true,
            diverted: false,
            crop_flow: 0,
            route_mm: None,
            jug: jug::Jug {
                carried: 2,
                ..Default::default()
            },
            gallery: 0,
        };
        let mut c = Carrier {
            action: Pour,
            pouch: 2,
            ..Default::default()
        };
        for _ in 0..60 {
            c.step(&mut s, 0.1, false);
        }
        assert_eq!((s.jug.carried, c.deliveries, c.pouch), (2, 0, 2));
        s.jug = s.jug.change(Intent::WaterHerbs).unwrap().0;
        for _ in 0..1000 {
            c.step(&mut s, 0.1, false);
        }
        assert_eq!((s.jug.watered, c.deliveries, c.pouch), (2, 0, 2));
        for _ in 0..1200 {
            c.step(&mut s, 0.1, false);
        }
        assert_eq!((s.jug.watered, c.deliveries, c.action), (2, 1, Offer));
    }

    #[test]
    fn sixty_minutes_on_the_native_day_cycle() {
        use common::{consts::DAY_LENGTH_DEFAULT, resources::TimeOfDay};
        let owner = Uuid::new_v4();
        let mut s = Snapshot {
            yard: None,
            tank: None,
            epoch: 1,
            revision: 0,
            felled: false,
            fill: 0,
            bricks: None,
            shingles: None,
            joinery: Default::default(),
            logs: 0,
            arch: None,
            first_arch: None,
            arch_run: None,
            planked: false,
            diverted: false,
            crop_flow: 0,
            route_mm: None,
            jug: Default::default(),
            gallery: 0,
        };
        let mut c = Carrier::default();
        let mut dusk = 0;
        let mut wake = 0;
        let mut sleeping_for = 0;
        let mut handovers = 0;
        let mut frames = Vec::new();
        for tick in 0..108000 {
            let hour = TimeOfDay(8. * 3600. + tick as f64 / 30. * 1440. / DAY_LENGTH_DEFAULT);
            let night = hour.day_period().is_dark();
            let before = c.clone();
            c.scheduled_step(&mut s, night, Some(0.)).unwrap();
            assert!(!c.clock.blocked, "route blocked at tick {tick}");
            // Sample the very same simulation before the scripted player reacts.
            let animal = c.view(s).unwrap();
            let capture = match frames.len() {
                0 => c.action == Drink,
                1 => c.action == Sulk,
                2 => {
                    s.planked && c.action == Haul && animal.pos.x < orun::feet(orun::PLANK).x - 0.5
                },
                3 => c.action == Pour,
                4 => c.action == Offer,
                5 => night,
                6 => c.cistern == Some(0),
                7 => c.cistern == Some(CAPACITY),
                8 => night,
                _ => false,
            };
            if capture {
                frames.push((tick, hour.0 % 86400., animal, s));
            }
            if c.action == Sulk && c.elapsed > 2. {
                s.felled = true;
                s.planked = true;
            }
            if c.action == Offer {
                handovers += 1;
                for _ in 0..2 {
                    let claim = Talk {
                        care: None,
                        install: None,
                        id: Uuid::new_v4(),
                        individual: c.individual,
                        epoch: s.epoch,
                        sequence: c.sequence,
                    };
                    c.talk(owner, claim, s).unwrap();
                }
            }
            if night {
                sleeping_for += 1;
                assert_eq!((c.cursor, c.deliveries), (before.cursor, before.deliveries));
                if !before.night {
                    dusk += 1;
                    if dusk == 1 {
                        assert_eq!(s.jug.watered, 0);
                    } else {
                        assert_eq!((s.jug.watered, c.cistern), (2, Some(2)));
                        s.diverted = true;
                        s.crop_flow = 2;
                    }
                } else if dusk == 2 {
                    assert!(s.jug.watered >= 1);
                }
            } else if before.night {
                wake += 1;
                if wake == 1 {
                    let kit = Talk {
                        care: None,
                        install: Some(true),
                        id: Uuid::new_v4(),
                        individual: c.individual,
                        epoch: s.epoch,
                        sequence: c.sequence,
                    };
                    assert_eq!(c.talk(owner, kit, s), Some("install"));
                } else {
                    assert_eq!((s.jug.watered, c.cistern), (1, Some(0)));
                }
                s.diverted = false;
                s.crop_flow = 0;
            }
            assert!((0..=3).contains(&s.jug.remaining()));
            assert!(c.pouch <= 2);
        }
        assert_eq!(frames.len(), 9);
        assert_eq!((frames[1].2.pouch, frames[2].2.pouch), (1, 2));
        assert_eq!((frames[3].3.jug.watered, frames[4].3.jug.watered), (0, 2));
        assert!(frames[5].2.sleeping);
        if let Some(dir) = std::env::var_os("ORUN_DEW_DIR") {
            let dir = std::path::Path::new(&dir);
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("journey.ron"), ron::to_string(&frames).unwrap()).unwrap();
        }
        assert_eq!((dusk, wake, handovers, c.spills), (2, 2, 1, 1));
        assert!(c.deliveries >= 5 && c.working && c.owner == Some(owner));
        println!(
            "Dewgullet 3600s deliveries={} spilled={} sleep_s={} dusk={} dawn={}",
            c.deliveries,
            c.spills,
            sleeping_for / 30,
            dusk,
            wake
        );
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE"]
    fn first_carrier_retries_bonds_resumes_and_sleeps() -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|s| s.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let player = Uuid::new_v4();
        let profile = Profile::new(format!("dew-{host}"));
        let (mut db, mut s) = Ledger::open(&dsn, &profile, host)?;
        s.epoch = db.heartbeat(true, 1)?.0;
        let reach = |db: &mut Ledger, s: &mut Snapshot, goal: Action| -> Result<Dew> {
            for _ in 0..1800 {
                let (new, d) = db.dew_tick(*s, 0.1, false, None)?.expect("native route");
                *s = new;
                if d.action == goal {
                    return Ok(d);
                }
            }
            panic!("did not reach {goal:?}, {:?}", db.dew)
        };
        for n in 1..=2 {
            let failed = reach(&mut db, &mut s, Sulk)?;
            assert_eq!((failed.pouch, failed.spills, s.jug.watered), (1, n, 0));
            assert!(failed.pos.distance(orun::feet(orun::PLANK)) < 2.);
            assert_eq!(s.jug.spilled, 1);
            assert_eq!(terrace::updates(district::arch::key(), s.jug).len(), 1);
            reach(&mut db, &mut s, Return)?;
        }
        for intent in [Intent::FellOrchardTree, Intent::SetPlank { fitted: true }] {
            s = db
                .execute(
                    host,
                    s.epoch,
                    Command {
                        id: Uuid::new_v4(),
                        expected: s.revision,
                        intent,
                    },
                    None,
                )?
                .0;
        }
        let trusted = reach(&mut db, &mut s, Offer)?;
        assert_eq!(
            (s.jug.watered, trusted.deliveries, trusted.pouch),
            (2, 1, 0)
        );
        let claim = Talk {
            care: None,
            install: None,
            id: Uuid::new_v4(),
            individual: trusted.individual,
            epoch: s.epoch,
            sequence: trusted.sequence,
        };
        let (receipt, change) = db.handle_carrier(s, player, claim, true)?;
        assert_eq!(receipt.result, Decision::Befriend);
        let (after, pet) = change.unwrap();
        assert_eq!(pet.owner, Some(player));
        assert!(
            db.dew_tick(after, 0., false, Some((host, claim)))?
                .is_none()
        );
        let work = Talk {
            id: Uuid::new_v4(),
            sequence: pet.sequence,
            ..claim
        };
        assert!(db.dew_tick(after, 0., false, Some((host, work)))?.is_none());
        let (order, change) = db.handle_carrier(after, player, work, true)?;
        let (mut s, pet) = change.unwrap();
        assert_eq!(order.result, Decision::Irrigate);
        assert!(pet.working);
        let altered = Talk {
            sequence: pet.sequence,
            ..work
        };
        assert_eq!(
            db.handle_carrier(s, player, altered, true)?.0.result,
            Decision::Declined
        );
        for _ in 0..2101 {
            s = db.dew_tick(s, 0.1, false, None)?.unwrap().0;
        }
        assert_eq!(s.jug.watered, 0);
        let carrying = reach(&mut db, &mut s, Haul)?;
        db.prepare_routes(s, None)?;
        let mut reference = db.dew.clone();
        let rev = s.revision;
        db.close(2)?;
        drop(db);
        let (mut db, mut s) = Ledger::open(&dsn, &profile, host)?;
        s.epoch = db.heartbeat(true, 3)?.0;
        let elapsed: i64 = db.db.query_one(
            "SELECT cursor_ms-start_ms FROM orun_absences WHERE campaign=$1 AND returned",
            &[&profile.campaign],
        )?.get(0);
        let mut ground = s;
        for _ in 0..(elapsed * 30 / 1000) {
            assert!(reference.step(&mut ground, 1. / 30., false).is_none());
        }
        assert_eq!(db.dew.view(s), reference.view(ground));
        assert_eq!((db.dew.pouch, db.dew.owner), (carrying.pouch, carrying.owner));
        for (original, request) in [(receipt, claim), (order, work)] {
            let (reply, changed) = db.handle_carrier(s, player, request, false)?;
            assert_eq!(reply, Reply {
                replay: true,
                ..original
            });
            assert!(changed.is_none());
        }
        assert_eq!(
            db.handle_carrier(s, host, claim, false)?.0.result,
            Decision::Declined
        );
        assert_eq!(snapshot(&mut db.db, &profile.campaign)?.revision, rev);
        let done = reach(&mut db, &mut s, Home)?;
        assert_eq!(
            (done.owner, s.jug.watered, done.deliveries),
            (Some(player), 2, 2)
        );
        let (mut s, sleep) = db.dew_tick(s, 0.1, true, None)?.unwrap();
        assert!(sleep.sleeping);
        assert_eq!(s.jug.watered, 0);
        s = db
            .execute(
                host,
                s.epoch,
                Command {
                    id: Uuid::new_v4(),
                    expected: s.revision,
                    intent: Intent::SetSluice { diverted: true },
                },
                None,
            )?
            .0;
        let (s, sleep) = db.dew_tick(s, 0.1, true, None)?.unwrap();
        assert_eq!((s.jug.watered, sleep.deliveries), (1, 2));
        let kit = Talk {
            care: None,
            install: Some(true),
            id: Uuid::new_v4(),
            individual: sleep.individual,
            epoch: s.epoch,
            sequence: sleep.sequence,
        };
        // Owning the animal does not confer the host's construction grant.
        assert_eq!(
            db.handle_carrier(s, player, kit, true)?.0.result,
            Decision::Declined
        );
        let (installed, change) = db.handle_carrier(s, host, kit, true)?;
        let (mut s, animal) = change.unwrap();
        assert_eq!(
            (installed.result, animal.cistern),
            (Decision::Installed, Some(0))
        );
        for _ in 0..1300 {
            if let Some((next, _)) =
                db.run_carrier(s, std::time::Duration::from_millis(200), false, None)?
            {
                s = next;
            }
            if db.dew.cistern.is_some_and(|n| n >= 2) {
                break;
            }
        }
        let stored = db.dew.cistern.unwrap();
        assert!(stored >= 2);
        let pack = Talk {
            id: Uuid::new_v4(),
            sequence: db.dew.sequence,
            install: Some(false),
            ..kit
        };
        assert_eq!(
            db.handle_carrier(s, host, pack, true)?.0.result,
            Decision::Declined
        );
        db.close(4)?;
        drop(db);
        let (mut db, mut s) = Ledger::open(&dsn, &profile, host)?;
        s.epoch = db.heartbeat(true, 5)?.0;
        let (receipt, change) = db.handle_carrier(s, host, kit, false)?;
        assert!(receipt.replay && change.is_none());
        assert_eq!(db.dew.cistern, Some(stored));
        let (s, asleep) = db
            .run_carrier(s, std::time::Duration::from_millis(100), true, None)?
            .unwrap();
        assert_eq!((s.jug.watered, asleep.cistern), (2, Some(stored - 1)));
        db.close(6)?;
        Ok(())
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE"]
    fn a_wet_step_still_charges_the_keeper_and_wrong_content_cannot_rewrite_the_save() -> Result<()>
    {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|s| s.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let profile = Profile::new(format!("dew-tracks-{host}"));
        let id = &profile.campaign;
        let (mut store, mut s) = Ledger::open(&dsn, &profile, host)?;
        s.epoch = store.heartbeat(true, 1)?.0;
        for _ in 0..1500 {
            s = store.dew_tick(s, 0.1, false, None)?.unwrap().0;
            if s.jug.spilled == 1 {
                break;
            }
        }
        assert_eq!(s.jug.spilled, 1);
        for (intent, expected) in [(Intent::DrawWater, (2, 0)), (Intent::Spill, (1, 1))] {
            s = store
                .execute(
                    host,
                    s.epoch,
                    Command {
                        id: Uuid::new_v4(),
                        expected: s.revision,
                        intent,
                    },
                    None,
                )?
                .0;
            assert_eq!((s.jug.carried, s.jug.spilled), expected);
        }
        store.close(2)?;
        drop(store);
        let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
        let save = |db: &mut postgres::Client| -> Result<String> {
            Ok(db
                .query_one(
                    "SELECT row_to_json(r)::text FROM orun_rooms r WHERE campaign=$1",
                    &[id],
                )?
                .get(0))
        };
        let raw: String = db
            .query_one("SELECT dew FROM orun_rooms WHERE campaign=$1", &[id])?
            .get(0);
        for (field, unknown) in [
            ("species", serde_json::json!("gone:carrier")),
            ("simulation", serde_json::json!(99)),
            ("appearance", serde_json::json!(99)),
        ] {
            let mut value: serde_json::Value = serde_json::from_str(&raw)?;
            value[field] = unknown;
            db.execute("UPDATE orun_rooms SET dew=$2 WHERE campaign=$1", &[
                id,
                &value.to_string(),
            ])?;
            let before = save(&mut db)?;
            assert!(Ledger::open(&dsn, &profile, host).is_err());
            assert_eq!(save(&mut db)?, before);
        }
        db.execute(
            "UPDATE orun_rooms SET dew=$2,carrier_manifest=$3 WHERE campaign=$1",
            &[id, &raw, &&[0u8; 32][..]],
        )?;
        let before = save(&mut db)?;
        assert!(Ledger::open(&dsn, &profile, host).is_err());
        assert_eq!(save(&mut db)?, before);
        Ok(())
    }
}
