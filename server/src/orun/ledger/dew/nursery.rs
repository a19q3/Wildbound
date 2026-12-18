//! A family shares one garden, one cistern and a finite pantry. Only the
//! day keeper can start a clutch. The egg seed never goes on the wire.
pub(in crate::orun::ledger) mod registry;
use super::{
    Action, Carrier, Dew, Ledger, Result, Snapshot, Talk, Uuid, record_edit, snapshot,
};
use common_net::msg::orun::{
    firstlight::{self, Fatigue, Relay},
    nursery::{self, Birth, Care, Egg, Family, Young},
};
use postgres::Transaction;
use serde::{Deserialize, Serialize};
mod inheritance;
use common_net::msg::orun::mist::{Lane, Site, Task};
use inheritance::inherit;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(super) struct Nest {
    veilmist: Uuid,
    keeper: Option<Uuid>,
    mist_revision: i64,
    rhythm: [u8; 2],
    shaded: bool,
    pub(super) pods: u8,
    #[serde(default)]
    pub(super) plot: common_net::msg::orun::pollen::Plot,
    #[serde(default)]
    pub(super) shoal: common_net::msg::orun::wild::Shoal,
    #[serde(default)]
    pub(super) grove: common_net::msg::orun::wing::Grove,
    #[serde(default)]
    pub(super) kiln: common_net::msg::orun::temper::Kiln,
    #[serde(default)]
    pub(super) survey: common_net::msg::orun::spring::Survey,
    #[serde(default)]
    pub(super) lane: Lane,
    egg: Option<Egg>,
    young: Option<Shift>,
    #[serde(skip)]
    now_ms: i64,
}

impl Default for Nest {
    fn default() -> Self {
        Self {
            veilmist: Uuid::new_v4(),
            keeper: None,
            mist_revision: 0,
            rhythm: [1, 1],
            shaded: false,
            pods: 1,
            plot: Default::default(),
            survey: Default::default(),
            lane: Default::default(),
            shoal: Default::default(),
            grove: Default::default(),
            kiln: Default::default(),
            egg: None,
            young: None,
            now_ms: 0,
        }
    }
}

// Keep the two animals' legs and cargo independent, including at sunrise.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Shift {
    birth: Birth,
    #[serde(default)]
    relay: Relay,
    // Older rooms only recorded the original breeder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    caretaker: Option<Uuid>,
    taught: bool,
    assigned: bool,
    action: Action,
    cursor: f32,
    elapsed: f32,
    cleared: bool,
    pouch: u8,
    spills: u32,
    deliveries: u32,
}

impl Shift {
    fn keeper(&self) -> Uuid { self.caretaker.unwrap_or(self.birth.owner) }

    fn exchange(&mut self, carrier: &mut Carrier) {
        use std::mem::swap;
        carrier.routes.exchange();
        swap(&mut self.action, &mut carrier.action);
        swap(&mut self.cursor, &mut carrier.cursor);
        swap(&mut self.elapsed, &mut carrier.elapsed);
        swap(&mut self.cleared, &mut carrier.cleared);
        swap(&mut self.pouch, &mut carrier.pouch);
        swap(&mut self.spills, &mut carrier.spills);
        swap(&mut self.deliveries, &mut carrier.deliveries);
        swap(&mut self.assigned, &mut carrier.working);
    }

    fn view(self, routes: &super::route::Routes, state: Snapshot) -> Option<Young> {
        let (pos, dir) = routes.get(1, self.cleared)?.pose(self.cursor, state.planked);
        let dir = if self.action == Action::Return {
            -dir
        } else {
            dir
        };
        let day = self.relay.active().then(|| self.relay.pose());
        Some(Young {
            birth: self.birth,
            relay: self.relay,
            keeper: self.keeper(),
            taught: self.taught,
            assigned: self.assigned,
            pos: if let Some((p, _, _)) = day { p } else if self.action == Action::Home {
                pos + vek::Vec3::new(-0.65, -1.35, 0.)
            } else {
                pos
            },
            yaw: if let Some((_, heading, _)) = day { heading } else if self.action == Action::Home {
                1.1
            } else {
                (-dir.x).atan2(dir.y)
            },
            action: self.action,
            pouch: self.pouch,
            spills: self.spills,
            deliveries: self.deliveries,
        })
    }
}

impl Carrier {
    pub(super) fn family(&self, state: Snapshot) -> Option<Family> {
        let n = self.nest?;
        Some(Family {
            veilmist: n.veilmist,
            keeper: n.keeper,
            shaded: n.shaded,
            pods: n.pods,
            plot: n.plot,
            survey: n.survey,
            lane: n.lane,
            shoal: n.shoal,
            grove: n.grove,
            kiln: n.kiln,
            night: self.night,
            egg: n.egg,
            child: n.young.and_then(|y| y.view(&self.routes, state)),
            seconds: n.egg.map_or(0, |e| {
                ((e.finish_ms - n.now_ms + 999) / 1000).clamp(0, nursery::DURATION) as u16
            }),
        })
    }

    // Both active and catch-up pours share the fenced room transaction.
    // A waking room adopts its previous assignment in checkpoint() before
    // commit, so the campaign generation fences the edit during catch-up.
    pub(super) fn observe_shift(
        &self,
        tx: &mut Transaction<'_>,
        id: &str,
        revision: i64,
        event: &str,
        rows: i16,
        planked: bool,
    ) -> Result<()> {
        if !id.starts_with(crate::orun::home::PREFIX) {
            return Ok(());
        }
        let Some(y) = self.nest.and_then(|n| n.young) else {
            return Ok(());
        };
        let eligible = match event {
            "teach" => y.taught && y.assigned,
            "off_duty" => y.taught && !y.assigned,
            "feed" | "pour" => self.night && self.night_assigned(),
            _ => false,
        };
        if eligible {
            tx.query_one(
                "INSERT INTO orun_companion_work
                 (campaign,revision,individual,deliveries,watered,planked)
                 SELECT e.campaign,e.revision,a.asset,$4,$5,$6
                 FROM orun_edits e JOIN wb_assignment a ON a.world=e.campaign
                 JOIN wb_home h ON h.campaign=e.campaign AND h.generation=e.epoch
                 WHERE e.campaign=$1 AND e.revision=$2 AND a.asset=$3::text::uuid
                 AND a.epoch<=e.epoch AND a.principal::text=e.actor
                 AND a.purpose=CASE WHEN e.resource='orun.001.off_duty' THEN 'home' ELSE 'work' END
                 RETURNING revision",
                &[&id, &revision, &y.birth.id.to_string(), &i64::from(y.deliveries),
                  &if event == "pour" { rows } else { 0 }, &planked],
            )?;
        }
        Ok(())
    }

    pub(super) fn trip_owner(&self, event: &str) -> Option<Uuid> {
        if matches!(event, "wet_boot" | "jet_miss" | "reverse" | "screen_drop" | "keep_drop") {
            return Some(self.nest?.shoal.wheel.run?.caller);
        }
        if event.starts_with("first_light") { return Some(self.nest?.young?.keeper()); }
        if event == "mist_fruit" { return self.nest?.keeper; }
        if matches!(event, "alight" | "flutter") {
            return self.nest?.grove.courier.map(|c| c.keeper);
        }
        if matches!(event, "dew_drop" | "dew_back") {
            return self.nest?.shoal.roost.iter().flatten()
                .find(|r| r.trip == common_net::msg::orun::wild::POUR + 1)
                .map(|r| r.keeper);
        }
        if matches!(event, "repair" | "release_repair") {
            return None;
        }
        if self.night && matches!(event, "feed" | "refill" | "splash" | "pour" | "store")
            && let Some(y) = self.nest.and_then(|n| n.young)
        {
            return Some(y.keeper());
        }
        self.owner
    }

    pub(super) fn hatch_deadline(&self) -> Option<i64> { Some(self.nest?.egg?.finish_ms) }

    pub(super) fn gardener(&self) -> Option<Uuid> {
        self.owner.or_else(|| self.nest?.young.map(|y| y.keeper()))
    }

    pub(super) fn has_feed(&self) -> bool { self.nest.is_some_and(|n| n.pods > 0) }

    pub(super) fn night_assigned(&self) -> bool {
        self.nest.and_then(|n| n.young).is_some_and(|y| y.assigned && y.taught && y.birth.nocturnal())
    }

    pub(super) fn reserved(&self) -> bool { self.nest.is_some_and(|n| n.egg.is_some()) }

    pub(super) fn child_leg(&self) -> Option<(Action, bool, f32)> {
        let child = self.nest?.young?;
        Some((child.action, child.cleared, child.cursor))
    }

    pub(super) fn set_child_cursor(&mut self, cursor: f32) {
        if let Some(child) = self.nest.as_mut().and_then(|n| n.young.as_mut()) {
            child.cursor = cursor;
        }
    }

    pub(super) fn second_action(&self) -> Option<Action> { self.nest?.young.map(|y| y.action) }

    pub(super) fn route(&self, s: Snapshot, night: bool) -> bool {
        let (action, cleared) = if night && let Some(y) = self.nest.and_then(|n| n.young) {
            (y.action, y.cleared)
        } else {
            (self.action, self.cleared)
        };
        if matches!(action, Action::Home | Action::Drink) {
            s.felled
        } else {
            cleared
        }
    }

    pub(super) fn short_run(&self) -> bool {
        self.nest.and_then(|n| n.young).is_some_and(|y| y.relay.active())
    }

    // Rest only renews the short run after a night without long-haul work.
    // Dusk cancels an unfinished run. Its bead is still in the basin.
    pub(super) fn lights_out(&mut self) {
        if let Some(y) = self.nest.as_mut().and_then(|n| n.young.as_mut()) {
            y.relay.dusk(y.action != Action::Home);
        }
    }

    pub(super) fn run_bead(&mut self, s: &mut Snapshot, busy: bool) -> Option<&'static str> {
        let n = self.nest.as_mut()?;
        let y = n.young.as_mut()?;
        let run = &mut y.relay;
        if !run.active() { return None; }
        if run.leg == firstlight::TIP {
            if busy { return None; }
            run.leg += 1;
            self.sequence += 1;
            if !firstlight::dry(s.jug) || n.plot.terrace.beads == 0 {
                return Some("first_light_saved");
            }
            n.plot.terrace.beads -= 1;
            s.jug.watered += 1;
            self.wet = super::MOISTURE;
            run.rows = run.rows.saturating_add(1);
            return Some("first_light_row");
        }
        run.leg += 1;
        if run.leg == firstlight::HOME {
            run.leg = 0;
            self.sequence += 1;
            return Some("first_light_home");
        }
        None
    }

    pub(super) fn night_trip(&mut self, state: &mut Snapshot, dt: f32) -> Option<&'static str> {
        let mut n = self.nest?;
        let mut child = n.young?;
        if !child.assigned || !child.taught || !child.birth.nocturnal() || self.clock.blocked {
            return None;
        }
        let departing = child.action == Action::Home && self.demand(state);
        if departing {
            if n.pods == 0 || self.pump.stalled() {
                return None;
            }
            n.pods -= 1;
        }
        if departing || child.action != Action::Home {
            child.relay.fatigue = Fatigue::NightHaul;
        }
        // A visiting night worker may share the beds with an unclaimed
        // day animal. Only the latter can enter the first-bond offer.
        let day_owner = self.owner.replace(child.keeper());
        child.exchange(self);
        let effect = self.travel(state, dt);
        child.exchange(self);
        self.owner = day_owner;
        n.young = Some(child);
        self.nest = Some(n);
        if departing { Some("feed") } else { effect }
    }

    pub(super) fn care(
        &mut self,
        actor: Uuid,
        request: Talk,
        s: &mut Snapshot,
        care: Care,
    ) -> Option<&'static str> {
        if request.id.is_nil()
            || request.install.is_some()
            || request.sequence != self.sequence
            || request.epoch != s.epoch
            || match care {
                Care::Teach | Care::Rest | Care::FirstLight(_) => self.nest?.young?.keeper() != actor,
                Care::Trail(task) => task.site() == Site::Lamp
                    && self.nest?.keeper.is_some_and(|owner| owner != actor),
                // The room host is checked under the writer lock.
                Care::Repair(_) | Care::Ration(_) | Care::Release { .. } | Care::Skim => false,
                Care::Flower(_) | Care::Terrace(_) | Care::Survey(_) => self.gardener() != Some(actor),
                Care::Harvest => self.gardener() != Some(actor)
                    && !(self.pump.stalled() && !self.has_feed()),
                _ => self.owner != Some(actor),
            }
        {
            return None;
        }
        if care == Care::Skim {
            if request.individual != self.individual || !self.reed_filter || self.pump.stalled()
                || !Care::can_skim(self.cistern, self.crust, self.night, s) { return None; }
            self.crust = false;
            self.cistern = Some(1);
            self.sequence += 1;
            return Some(care.event());
        }
        if let Care::Release { stored, .. } = care {
            if request.individual != self.individual || Care::release(self.cistern, self.night, s) != Some(care) {
                return None;
            }
            self.cistern = Some(stored - 1);
            s.jug.watered += 1;
            self.wet = super::MOISTURE;
            self.sequence += 1;
            return Some(care.event());
        }
        let mut n = self.nest?;
        let target = match care {
            Care::Shade | Care::Lash | Care::Bond | Care::Trail(_) => n.veilmist,
            Care::Teach | Care::Rest | Care::FirstLight(_) => n.young?.birth.id,
            _ => self.individual,
        };
        if request.individual != target {
            return None;
        }
        match care {
            Care::Repair(_) | Care::Ration(_) => return self.dispatch(care, s),
            Care::Survey(find) => n.survey.apply(find, self.night, &mut n.pods)?,
            Care::Trail(task) => {
                n.lane.apply(task, n.shaded, n.egg.is_some(), &mut n.pods)?;
                if task == Task::Weave {
                    n.shaded = true;
                    n.mist_revision += 1;
                }
            },
            Care::Lash if n.survey.charted && !n.shaded && n.pods > 0 => {
                n.pods -= 1;
                n.shaded = true;
                n.mist_revision += 1;
            },
            Care::Shade if !n.shaded && s.fill >= 1 => {
                n.shaded = true;
                n.mist_revision += 1;
            },
            Care::Bond if self.night && n.shaded && n.keeper.is_none() && n.pods > 0 => {
                n.lane.stop();
                n.keeper = Some(actor);
                n.pods -= 1;
                n.mist_revision += 1;
            },
            Care::FirstLight(order) => {
                let y = n.young.as_mut()?;
                if !y.birth.nocturnal() || y.relay.order(self.night, y.assigned, y.action,
                    y.pouch, n.plot.terrace.beads, s.jug) != Some(order) { return None; }
                y.relay.start();
            },
            Care::Terrace(job) => {
                if job.spot() == common_net::msg::orun::terrace::Spot::Basin
                    && n.young.is_some_and(|y| y.relay.holds_last_pair(n.plot.terrace.beads))
                { return None; }
                n.plot.work(job, &mut n.pods, &mut s.jug, &mut self.cistern)?;
                if job == common_net::msg::orun::terrace::Tend::Decant {
                    self.wet = super::MOISTURE;
                }
            },
            Care::Flower(task) => {
                s.jug.watered -= n.plot.apply(task, s.jug.watered)?;
            },
            Care::Harvest => {
                n.pods += n.plot.harvest(s.jug.watered, n.pods)?;
                n.plot.picked();
                s.jug.watered -= 1;
            },
            Care::Pair(parents)
                if self.passage.is_none() && parents == [self.individual, n.veilmist]
                    && n.keeper == Some(actor)
                    && n.egg.is_none()
                    && n.young.is_none()
                    && self.action == Action::Home
                    && self.pouch == 0
                    && n.pods >= nursery::MEAL =>
            {
                // The row lock and both reservations precede publication.
                self.working = false;
                n.lane.stop();
                n.pods -= nursery::MEAL;
                n.egg = Some(Egg {
                    job: Uuid::new_v4(),
                    rhythms: [self.genome, n.rhythm],
                    parents,
                    revisions: [self.sequence, n.mist_revision],
                    rules: nursery::RULES,
                    finish_ms: 0,
                });
            },
            Care::Teach if n.young.is_some_and(|y| !y.assigned && !y.relay.active()) => {
                let y = n.young.as_mut()?;
                y.taught = true;
                y.assigned = true;
            },
            Care::Rest if n.young.is_some_and(|y| y.assigned) => {
                n.young.as_mut()?.assigned = false;
            },
            _ => return None,
        }
        self.nest = Some(n);
        self.sequence += 1;
        Some(care.event())
    }

    pub(super) fn reserve(
        &mut self,
        tx: &mut Transaction<'_>,
        id: &str,
        revision: i64,
        care: Care,
    ) -> Result<()> {
        if matches!(care, Care::Shade | Care::Lash | Care::Trail(Task::Weave)) {
            let k = world::orun_nursery::garden_key();
            tx.execute(
                "INSERT INTO orun_chunks(campaign,x,y,revision) VALUES($1,$2,$3,$4)
                 ON CONFLICT(campaign,x,y) DO UPDATE SET revision=excluded.revision",
                &[&id, &k.x, &k.y, &revision],
            )?;
            if care != Care::Shade { return Ok(()); }
            tx.query_one(
                "UPDATE orun_stock SET quantity=quantity-1 WHERE campaign=$1 AND item='fill'
                AND quantity>0 RETURNING quantity",
                &[&id],
            )?;
        }
        if !matches!(care, Care::Pair(_)) {
            return Ok(());
        }
        let n = self.nest.as_mut().ok_or("missing family")?;
        let egg = n.egg.as_mut().ok_or("missing nursery reservation")?;
        n.now_ms = now(tx)?;
        egg.finish_ms = n.now_ms + nursery::DURATION * 1000;
        let owner = n.keeper.ok_or("unclaimed parent")?.to_string();
        let job = egg.job.to_string();
        tx.execute(
            "INSERT INTO \
             orun_incubations(campaign,job,owner_id,seed,rules,start_ms,finish_ms,pods,revision,\
             egg)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
            &[
                &id,
                &job,
                &owner,
                &Uuid::new_v4().to_string(),
                &(egg.rules as i16),
                &n.now_ms,
                &egg.finish_ms,
                &(nursery::MEAL as i16),
                &revision,
                &serde_json::to_string(&egg)?,
            ],
        )?;
        let mut parents = [0, 1];
        parents.sort_by_key(|&i| egg.parents[i]);
        for i in parents {
            tx.execute("INSERT INTO orun_nursery_parents VALUES ($1,$2,$3,$4)", &[
                &id,
                &job,
                &egg.parents[i].to_string(),
                &egg.revisions[i],
            ])?;
        }
        Ok(())
    }
}

fn now(tx: &mut Transaction<'_>) -> Result<i64> {
    Ok(tx
        .query_one(
            "SELECT floor(extract(epoch FROM clock_timestamp())*1000)::bigint",
            &[],
        )?
        .get(0))
}

impl Carrier {
    // Reconcile the private seed and the public save before exposing a
    // family. Old saves acquire a stable night encounter under the same lock.
    pub(in crate::orun::ledger) fn reconcile(
        &mut self,
        tx: &mut Transaction<'_>,
        id: &str,
        s: Snapshot,
    ) -> Result<bool> {
        let at = now(tx)?;
        self.reconcile_at(tx, id, s, at)
    }

    pub(super) fn reconcile_at(
        &mut self,
        tx: &mut Transaction<'_>,
        id: &str,
        s: Snapshot,
        at: i64,
    ) -> Result<bool> {
        let hosted = id.starts_with(crate::orun::home::PREFIX);
        let created = self.nest.is_none();
        let mut n = self.nest.unwrap_or_default();
        if self.genome != [0, 0]
            || n.rhythm != [1, 1]
            || n.veilmist.is_nil()
            || n.veilmist == self.individual
            || n.pods > nursery::PANTRY
            || !n.plot.valid()
            || !n.survey.valid()
            || !n.lane.valid(n.shaded, n.egg.is_some())
            || !n.shoal.valid()
            || !n.grove.valid()
            || !n.kiln.valid()
            || n.keeper.is_some_and(|p| !n.shaded || p.is_nil() || (!hosted && self.owner != Some(p)))
            || (n.young.is_some() && n.egg.is_some())
        {
            return Err("incompatible nursery save".into());
        }
        let mut born = false;
        if let Some(egg) = n.egg.or(n.young.map(|y| y.birth.egg)) {
            let job = egg.job.to_string();
            // A relocated child keeps its original birth, independent of
            // the adults now living in either garden.
            let origin = if hosted && let Some(y) = n.young {
                tx.query_opt("SELECT issuer FROM wb_origin WHERE asset=$1::text::uuid AND kind='young'",
                    &[&y.birth.id.to_string()])?.map(|r| r.get::<_, String>(0))
            } else { None };
            let row = tx.query_one(
                "SELECT j.owner_id,j.seed,j.rules,j.finish_ms,b.birth,j.egg
                 FROM orun_incubations j LEFT JOIN orun_births b USING(campaign,job)
                 WHERE campaign=$1 AND job=$2",
                &[&origin.as_deref().unwrap_or(id), &job],
            )?;
            let owner: Uuid = row.get::<_, &str>(0).parse()?;
            if serde_json::from_str::<Egg>(row.get(5))? != egg
                || ((!hosted || n.egg.is_some())
                    && (egg.parents != [self.individual, n.veilmist]
                        || egg.rhythms != [self.genome, n.rhythm]
                        || n.keeper != Some(owner) || self.owner != Some(owner)))
                || row.get::<_, i16>(2) != egg.rules as i16
                || row.get::<_, i64>(3) != egg.finish_ms
            {
                return Err("nursery lineage mismatch".into());
            }
            let birth = inherit(egg, owner, row.get::<_, &str>(1).parse()?)?;
            if let Some(y) = n.young {
                let recorded: Birth = serde_json::from_str(
                    row.get::<_, Option<&str>>(4).ok_or("missing birth event")?,
                )?;
                if y.keeper().is_nil()
                    || (!hosted && y.keeper() != owner)
                    || recorded != y.birth
                    || birth != recorded
                    || y.pouch > 2
                    || !y.relay.valid(self.night, y.assigned, y.action, y.pouch, n.plot.terrace.beads)
                    || y.assigned && !y.taught
                {
                    return Err("invalid nursery output".into());
                }
            } else {
                let locks = tx.query(
                    "SELECT individual,state_revision FROM orun_nursery_parents
                     WHERE campaign=$1 AND job=$2 FOR UPDATE",
                    &[&id, &job],
                )?;
                if locks.len() != 2
                    || !(0..2).all(|i| {
                        locks.iter().any(|r| {
                            r.get::<_, &str>(0) == egg.parents[i].to_string()
                                && r.get::<_, i64>(1) == egg.revisions[i]
                        })
                    })
                {
                    return Err("nursery reservation mismatch".into());
                }
                n.now_ms = at;
                if n.now_ms >= egg.finish_ms {
                    self.settle()?;
                    let rev = record_edit(
                        tx,
                        id,
                        &owner.to_string(),
                        s.epoch,
                        s.revision,
                        "orun.001.birth",
                        &format!("birth:{job}"),
                    )?;
                    tx.execute("INSERT INTO orun_births VALUES ($1,$2,$3,$4,$5)", &[
                        &id,
                        &job,
                        &birth.id.to_string(),
                        &rev,
                        &serde_json::to_string(&birth)?,
                    ])?;
                    if tx.execute(
                        "DELETE FROM orun_nursery_parents WHERE campaign=$1 AND job=$2",
                        &[&id, &job],
                    )? != 2
                    {
                        return Err("incomplete parent reservations".into());
                    }
                    let end = self.routes.get(1, s.felled).ok_or("missing route")?.0.len() - 1;
                    n.egg = None;
                    n.young = Some(Shift {
                        birth,
                        caretaker: None,
                        relay: Relay::default(),
                        taught: false,
                        assigned: false,
                        action: Action::Home,
                        cursor: end as f32,
                        elapsed: 0.,
                        cleared: s.felled,
                        pouch: 0,
                        spills: 0,
                        deliveries: 0,
                    });
                    self.sequence += 1;
                    born = true;
                }
            }
        }
        self.nest = Some(n);
        if created || born {
            tx.execute("UPDATE orun_rooms SET dew=$2 WHERE campaign=$1", &[
                &id,
                &serde_json::to_string(&self)?,
            ])?;
        }
        Ok(born)
    }
}

impl Ledger {
    pub(in crate::orun) fn nursery_pulse(&mut self) -> Result<Option<(Snapshot, Dew)>> {
        if !self.dew.reserved() {
            return Ok(None);
        }
        let mut tx = crate::orun::home::write(&mut self.db, &self.id, self.home.as_ref())?;
        tx.query_one(
            "SELECT revision FROM orun_rooms WHERE campaign=$1 AND epoch=$2
            AND publisher=$3 FOR UPDATE",
            &[&self.id, &self.epoch, &self.publisher.to_string()],
        )?;
        let mut s = snapshot(&mut tx, &self.id)?;
        let mut next = self.dew.clone();
        if next.reconcile(&mut tx, &self.id, s)? {
            next.checkpoint(&mut tx, &self.id)?;
            s = snapshot(&mut tx, &self.id)?;
        }
        tx.commit()?;
        self.dew = next;
        Ok(self.dew.view(s).map(|d| (s, d)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::Road;
    use super::*;
    use common::orun::{
        self, Command, Intent,
        work::{Edit, Tile},
    };
    use common_net::msg::orun::dew::Decision;

    #[test]
    fn seed_replays_the_cross_and_only_parent_alleles_are_inherited() -> Result<()> {
        let egg = Egg {
            job: Uuid::new_v4(),
            parents: [Uuid::new_v4(), Uuid::new_v4()],
            revisions: [7, 2],
            rhythms: [[0, 0], [1, 1]],
            rules: 1,
            finish_ms: 100_000,
        };
        let owner = Uuid::new_v4();
        let mut colours = std::collections::HashSet::new();
        for byte in 0..64 {
            let seed = Uuid::from_bytes([byte; 16]);
            let child = inherit(egg, owner, seed)?;
            assert_eq!(child, inherit(egg, owner, seed)?);
            assert!(child.nocturnal() && child.look.supported());
            assert_eq!(child.rhythm, [0, 1]);
            colours.insert(child.look.palette);
            let day = Egg {
                rhythms: [[0, 0]; 2],
                ..egg
            };
            assert!(!inherit(day, owner, seed)?.nocturnal());
        }
        assert_eq!(colours.len(), 2);
        assert!(inherit(Egg { rules: 2, ..egg }, owner, Uuid::new_v4()).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE and the real 90-second incubation"]
    fn free_clutch_survives_absence_and_irrigates_on_the_night_shift() -> Result<()> {
        clutch(true, false)
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE and the real 90-second incubation"]
    fn free_clutch_hatches_on_the_active_heartbeat() -> Result<()> { clutch(false, false) }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE"]
    fn away_day_long_incubation_outlives_the_work_cutoff() -> Result<()> { clutch(true, true) }

    fn clutch(close_room: bool, day_long: bool) -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|s| s.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let owner = Uuid::new_v4();
        let profile = common_net::msg::orun_profile(format!("nest-{host}"));
        let (mut db, mut s) = Ledger::open(&dsn, &profile, host)?;
        s.epoch = db.heartbeat(true, 1)?.0;
        for intent in [
            Intent::FellOrchardTree,
            Intent::SetPlank { fitted: true },
            Intent::Work(Edit {
                pos: orun::world(vek::Vec2::new(124, 383)).with_z(163),
                tile: Tile::Cut,
            }),
        ] {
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
        for _ in 0..1800 {
            s = db.dew_tick(s, 0.1, false, None)?.unwrap().0;
            if db.dew.action == Action::Offer {
                break;
            }
        }
        let day = db.dew.individual;
        let mist = db.dew.nest.unwrap().veilmist;
        let talk = |db: &Ledger, who, care| Talk {
            id: Uuid::new_v4(),
            individual: who,
            epoch: db.epoch,
            sequence: db.dew.sequence,
            install: None,
            care,
        };
        let begin = talk(&db, day, None);
        s = db.handle_carrier(s, owner, begin, true)?.1.unwrap().0;
        let perform = |db: &mut Ledger, s: &mut Snapshot, who, care: Care| -> Result<Talk> {
            let req = talk(db, who, Some(care));
            let (ack, change) = db.handle_carrier(*s, owner, req, true)?;
            assert_eq!(ack.result, care.result());
            *s = change.unwrap().0;
            let (retry, dup) = db.handle_carrier(*s, owner, req, false)?;
            assert!(retry.replay && dup.is_none());
            assert_eq!(retry.result, ack.result);
            Ok(req)
        };
        perform(&mut db, &mut s, day, Care::Harvest)?;
        assert_eq!(s.jug.watered, 1);
        perform(&mut db, &mut s, mist, Care::Shade)?;
        assert_eq!(s.fill, 0);
        let bond = talk(&db, mist, Some(Care::Bond));
        assert_eq!(
            db.handle_carrier(s, owner, bond, true)?.0.result,
            Decision::Declined
        );
        s = db.dew_tick(s, 0.1, true, None)?.unwrap().0;
        assert_eq!(
            db.handle_carrier(s, host, bond, true)?.0.result,
            Decision::Declined
        );
        perform(&mut db, &mut s, mist, Care::Bond)?;
        assert_eq!(db.dew.nest.unwrap().pods, 3);
        let pair = perform(&mut db, &mut s, day, Care::Pair([day, mist]))?;
        let egg = db.dew.nest.unwrap().egg.unwrap();
        let mut frames = vec![db.dew.view(s).unwrap()];
        assert_eq!(db.dew.nest.unwrap().pods, 1);
        let competing = talk(&db, day, pair.care);
        assert!(db.handle_carrier(s, owner, competing, true)?.1.is_none());
        assert!(
            db.handle_carrier(s, owner, talk(&db, day, None), true)?
                .1
                .is_none()
        );
        let reserved = |db: &mut Ledger| -> Result<i64> {
            Ok(db
                .db
                .query_one(
                    "SELECT count(*) FROM orun_nursery_parents WHERE campaign=$1",
                    &[&profile.campaign],
                )?
                .get(0))
        };
        assert_eq!(reserved(&mut db)?, 2);
        db.close(2)?;
        if day_long {
            // Keep the actual parent reservations, private seed and job.
            // Age this disposable local save and give its clutch a one-day
            // absolute duration without changing the playable 90 s recipe.
            let id = &profile.campaign;
            let mut tx = db.db.transaction()?;
            let (_, start, _) = super::super::away::age(&mut tx, id, 24 * 3600)?;
            let adjusted = Egg { finish_ms: start + 86_400_000, ..egg };
            db.dew.nest.as_mut().unwrap().egg = Some(adjusted);
            tx.execute("UPDATE orun_incubations SET start_ms=$2, finish_ms=$3, egg=$4 WHERE campaign=$1",
                &[id, &start, &adjusted.finish_ms, &serde_json::to_string(&adjusted)?])?;
            tx.execute("UPDATE orun_rooms SET dew=$2 WHERE campaign=$1",
                &[id, &serde_json::to_string(&db.dew)?])?;
            tx.commit()?;
            drop(db);
            for _ in 0..2 {
                let (mut db, state) = Ledger::open(&dsn, &profile, host)?;
                let nest = db.dew.nest.unwrap();
                let young = nest.young.unwrap();
                assert_eq!((young.birth.egg, young.birth.owner), (adjusted, owner));
                assert_eq!((young.taught, young.assigned, young.deliveries, nest.pods), (false,false,0,1));
                assert_eq!(state.revision, s.revision + 1);
                assert_eq!(reserved(&mut db)?,0);
                let deadline = db.db.query_one(
                    "SELECT due_ms-start_ms, cutoff_ms-start_ms, cursor_ms>=due_ms
                     FROM orun_absences JOIN orun_absence_events USING(campaign, absence)
                     WHERE campaign=$1", &[id])?;
                assert_eq!(deadline.get::<_,i64>(0),86_400_000);
                assert_eq!(deadline.get::<_,i64>(1),28_800_000);
                assert!(deadline.get::<_,bool>(2));
            }
            return Ok(());
        }
        drop(db);
        let (mut db, mut s) = Ledger::open(&dsn, &profile, host)?;
        s.epoch = db.heartbeat(true, 3)?.0;
        assert_eq!(db.dew.nest.unwrap().egg, Some(egg));
        assert_eq!(
            db.nursery_pulse()?.unwrap().1.family.unwrap().egg,
            Some(egg)
        );
        assert!(db.handle_carrier(s, owner, pair, false)?.0.replay);
        if !close_room {
            let mut seconds = nursery::DURATION as u16;
            let before = s.revision;
            for tick in 4..=110 {
                std::thread::sleep(std::time::Duration::from_secs(1));
                db.heartbeat(true, tick)?;
                let (after, dew) = db.nursery_pulse()?.unwrap();
                let f = dew.family.unwrap();
                assert!(f.valid_for(&dew) && f.seconds <= seconds);
                seconds = f.seconds;
                if let Some(y) = f.child {
                    assert_eq!(after.revision, before + 1);
                    assert_eq!(y.birth.egg, egg);
                    assert_eq!(reserved(&mut db)?, 0);
                    assert!(db.nursery_pulse()?.is_none());
                    db.close(tick + 1)?;
                    return Ok(());
                }
                assert_eq!(after.revision, before);
            }
            panic!("nursery failed to hatch while active");
        }
        let wait = (egg.finish_ms - db.dew.nest.unwrap().now_ms).max(0);
        db.close(4)?;
        drop(db);
        println!("Orun nursery suspended for {wait} ms with two reserved parents");
        std::thread::sleep(std::time::Duration::from_millis(wait as u64 + 100));
        let (mut db, mut s) = Ledger::open(&dsn, &profile, host)?;
        s.epoch = db.heartbeat(true, 5)?.0;
        assert_eq!(reserved(&mut db)?, 0);
        let born = db.dew.nest.unwrap().young.unwrap();
        assert_eq!((born.birth.owner, born.birth.egg), (owner, egg));
        assert!(!born.taught && !born.assigned && born.birth.nocturnal());
        assert_eq!((born.deliveries, s.jug.watered), (0, 0));
        assert!(db.handle_carrier(s, owner, pair, false)?.0.replay);
        assert!(db.nursery_pulse()?.is_none());
        frames.push(db.dew.view(s).unwrap());
        perform(&mut db, &mut s, born.birth.id, Care::Teach)?;
        perform(&mut db, &mut s, born.birth.id, Care::Rest)?;
        assert!(db.dew.nest.unwrap().young.unwrap().taught);
        perform(&mut db, &mut s, born.birth.id, Care::Teach)?;
        let run = |db: &mut Ledger, s: &mut Snapshot, night, steps| -> Result<()> {
            for _ in 0..steps {
                if let Some((new, _)) =
                    db.run_carrier(*s, std::time::Duration::from_millis(100), night, Some(2.))?
                {
                    *s = new;
                }
            }
            Ok(())
        };
        run(&mut db, &mut s, false, 50)?;
        assert_eq!(db.dew.nest.unwrap().young.unwrap().action, Action::Home);
        assert_eq!(db.dew.nest.unwrap().pods, 1);
        // Removing the intake floor itself leaves no valid destination.
        // A hole in the middle of the trail can now be bypassed.
        let road = &Road::get(true).unwrap().0;
        let pos = road[0].map(|v| v.floor() as i32) - vek::Vec3::unit_z();
        assert!(!orun::work::reserved(pos));
        for tile in [Tile::Cut, Tile::Fill] {
            s = db
                .execute(
                    host,
                    s.epoch,
                    Command {
                        expected: s.revision,
                        id: Uuid::new_v4(),
                        intent: Intent::Work(Edit { pos, tile }),
                    },
                    None,
                )?
                .0;
            if tile == Tile::Cut {
                run(&mut db, &mut s, true, 50)?;
                assert_eq!(db.dew.nest.unwrap().young.unwrap().action, Action::Home);
                assert_eq!(db.dew.nest.unwrap().pods, 1);
            }
        }
        for _ in 0..120 {
            run(&mut db, &mut s, true, 10)?;
            if db.dew.nest.unwrap().young.unwrap().action == Action::Haul {
                break;
            }
        }
        let hauling = db.dew.nest.unwrap().young.unwrap();
        assert_eq!((hauling.pouch, db.dew.pouch), (2, 0));
        assert_eq!(db.dew.nest.unwrap().pods, 0);
        frames.push(db.dew.view(s).unwrap());
        let mut reference = db.dew.clone();
        reference.settle()?;
        let carry = i64::from(reference.away_fraction);
        db.close(6)?;
        drop(db);
        let (mut db, mut s) = Ledger::open(&dsn, &profile, host)?;
        s.epoch = db.heartbeat(true, 7)?.0;
        let elapsed: i64 = db.db.query_one(
            "SELECT cursor_ms-start_ms FROM orun_absences WHERE campaign=$1 AND returned
             ORDER BY cursor_ms DESC LIMIT 1", &[&profile.campaign],
        )?.get(0);
        let mut ground = s;
        for _ in 0..((elapsed * 30 + carry) / 1000) {
            assert!(reference.step(&mut ground, 1. / 30., true).is_none());
        }
        let restored = db.dew.nest.unwrap().young.unwrap();
        let expected = reference.nest.unwrap().young.unwrap();
        assert_eq!(
            (restored.birth, restored.pouch, restored.cursor),
            (born.birth, 2, expected.cursor)
        );
        assert_eq!(db.dew.nest.unwrap().pods, 0);
        run(&mut db, &mut s, true, 1150)?;
        assert_eq!(s.jug.watered, 2);
        let done = db.dew.nest.unwrap().young.unwrap();
        assert_eq!((done.deliveries, done.pouch, db.dew.deliveries), (1, 0, 1));
        frames.push(db.dew.view(s).unwrap());
        run(&mut db, &mut s, true, 2300)?;
        assert_eq!(
            (
                s.jug.watered,
                db.dew.nest.unwrap().young.unwrap().deliveries
            ),
            (0, 1)
        );
        let row = db.db.query_one(
            "SELECT count(*), sum(pods),count(b.individual) FROM orun_incubations j
             JOIN orun_births b USING(campaign,job) WHERE campaign=$1",
            &[&profile.campaign],
        )?;
        assert_eq!(
            (
                row.get::<_, i64>(0),
                row.get::<_, i64>(1),
                row.get::<_, i64>(2)
            ),
            (1, 2, 1)
        );
        if let Some(dir) = std::env::var_os("ORUN_NURSERY_DIR") {
            let path = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&path)?;
            std::fs::write(path.join("family.ron"), ron::to_string(&frames)?)?;
            std::fs::write(
                path.join("family.json"),
                serde_json::to_string_pretty(&frames)?,
            )?;
        }
        db.close(8)?;
        Ok(())
    }
}
