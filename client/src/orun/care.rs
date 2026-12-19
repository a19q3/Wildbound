//! The card and its controls share a preview. A choice of parents is local
//! until the keeper explicitly confirms the pair.
use super::{
    CharacterState, Client, Dew, DewAction, Feedback, Instant, Talk, Uuid,
    nursery::{self, Care, Family},
    pollen::{Bloom, STATIONS, Seed, Task},
    terrace::{PER_ROW, Spot, Tend},
};
use common::orun::Snapshot;
#[cfg(test)]
use common::orun::jug;
use common_net::msg::orun::{dew::Wait, firstlight::{self, Fatigue}};

pub struct PumpCard {
    pub title: &'static str,
    pub hint: &'static str,
    pub seconds: u8,
    pub(super) action: Option<Care>,
}

impl PumpCard {
    pub(super) fn preview(d: Dew, s: Snapshot, host: bool, tap: bool, sneak: bool, learned: bool) -> Option<Self> {
        if tap && host && !sneak && d.service.is_none()
            && d.cistern == Some(0) && d.crust && !d.sleeping {
            let skim = learned && Care::can_skim(d.cistern, d.crust, d.sleeping, &s);
            return Some(Self {
                title: "orun-salt-crust",
                hint: if !learned { "orun-salt-seek" } else if skim { "orun-salt-skim" }
                    else { "orun-salt-divert" },
                seconds: 0,
                action: skim.then_some(Care::Skim),
            });
        }
        if host && tap && !sneak
            && !d.service.is_some_and(|job| matches!(job.wait, Wait::Dispatch | Wait::Released))
            && let Some(action) = Care::release(d.cistern, d.sleeping, &s)
        {
            return Some(Self {
                title: "orun-cistern-reserve",
                hint: if s.jug.watered == 0 { "orun-cistern-lower" } else { "orun-cistern-upper" },
                seconds: 0,
                action: Some(action),
            });
        }
        let service = d.service?;
        let worker = s.yard.filter(|y| y.job.is_none()).map(|y| y.worker);
        let mut action = None;
        let mut seconds = 0;
        let (title, hint) = match service.wait {
            Wait::Tilted => ("orun-job-tilted", "orun-job-brace"),
            Wait::Yard => ("orun-job-worker", "orun-job-pitch"),
            Wait::Builder => ("orun-job-busy", "orun-job-finish"),
            Wait::Ready => ("orun-job-ready", "orun-job-resume"),
            wait => {
                let dispatch = matches!(wait, Wait::Dispatch | Wait::Released);
                let fired = d.family.is_some_and(|f| f.kiln.spare);
                let woven = d.family.is_some_and(|f| f.plot.screen.paired());
                let reserve = !woven && !fired && service.ration && d.family.is_some_and(|f| f.pods == 0);
                let (title, remedy) = match wait {
                    Wait::Released => ("orun-job-released", "orun-job-tap"),
                    Wait::Cycle(left) => {
                        seconds = left;
                        ("orun-job-cycle", "orun-job-water")
                    },
                    Wait::Route => ("orun-job-route", "orun-dew-blocked"),
                    Wait::Crop => ("orun-job-food", "orun-job-pick"),
                    Wait::Jug => ("orun-job-food", "orun-job-pour"),
                    Wait::Water => ("orun-job-food", "orun-job-water"),
                    _ => ("orun-job-seal", "orun-job-tap"),
                };
                let hint = if !host {
                    "orun-job-host"
                } else if tap && reserve && (sneak || !dispatch) {
                    if sneak {
                        action = worker.map(Care::Ration);
                    }
                    "orun-job-ration"
                } else if tap && dispatch {
                    action = worker.map(Care::Repair);
                    if woven {
                        "orun-screen-repair"
                    } else if fired {
                        "orun-temper-repair"
                    } else if reserve {
                        "orun-job-choice"
                    } else {
                        "orun-job-dispatch"
                    }
                } else if reserve && matches!(wait, Wait::Cycle(_) | Wait::Water) {
                    "orun-job-spare"
                } else {
                    remedy
                };
                (title, hint)
            },
        };
        Some(Self {
            title,
            hint,
            seconds,
            action,
        })
    }
}

pub struct FlowerCard {
    pub family: Family,
    pub station: Bloom,
    pub hint: &'static str,
    pub task: Option<Task>,
    pub rows: i16,
    pub opening: f32,
    in_place: bool,
}

impl FlowerCard {
    fn preview(family: Family, station: Bloom, in_place: bool, keeper: bool, rows: i16, sneak: bool) -> Self {
        let plot = family.plot;
        let task = plot.task(station, rows, sneak).filter(|_| keeper && in_place);
        let hint = if !keeper {
            "orun-pollen-keeper"
        } else if !in_place {
            "orun-pollen-stand"
        } else if let Some((to, _)) = plot.flight {
            if station == to { "orun-pollen-recall" } else { "orun-pollen-flying" }
        } else if station == Bloom::Wild && plot.seed.is_some() && plot.crop.is_none() {
            "orun-pollen-sow"
        } else if plot.last == Some(station) && plot.seed.is_some() && plot.crop.is_none() {
            "orun-pollen-stored"
        } else if plot.last == Some(station)
            && plot.terrace.plants > 0
            && plot.terrace.plants < plot.terrace.holes
            && plot.seed.is_some_and(|seed| plot.crop == Some((seed, 2)))
        {
            "orun-terrace-sow"
        } else if plot.last == Some(station) && let Some(seed) = plot.cross() {
            if plot.seed.is_some() { "orun-pollen-busy" }
            else if rows < seed.rows() { "orun-pollen-water" }
            else { "orun-pollen-save" }
        } else if plot.terrace.shade && station == Bloom::Bell && plot.last != Some(station) {
            "orun-terrace-blocked"
        } else if plot.rest > 0 {
            "orun-pollen-rest"
        } else if plot.last == Some(station) {
            "orun-pollen-next"
        } else if sneak {
            "orun-pollen-rise"
        } else {
            "orun-pollen-lead"
        };
        Self { family, station, hint, task, rows, opening: 0., in_place }
    }
}

pub struct TerraceCard {
    pub family: Family,
    pub spot: Spot,
    pub cistern: Option<u8>,
    pub action: Option<Tend>,
    pub hint: &'static str,
    pub rows: i16,
    pub dry_in: u16,
}

impl TerraceCard {
    fn preview(
        family: Family,
        spot: Spot,
        jug: common::orun::jug::Jug,
        cistern: Option<u8>,
        dry_in: u16,
        keeper: bool,
        sneak: bool,
    ) -> Self {
        let p = family.plot;
        let t = p.terrace;
        let held = spot == Spot::Basin && family.child.is_some_and(|y| y.relay.holds_last_pair(t.beads));
        let action = p.tend(spot, family.pods, jug, cistern, sneak).filter(|_| keeper && !held);
        let hint = if !keeper {
            "orun-pollen-keeper"
        } else {
            match (spot, action) {
                (Spot::Basin, _) if held => "orun-light-held",
                (_, Some(Tend::Turn(true))) => "orun-screen-close",
                (_, Some(Tend::Turn(false))) => "orun-screen-open",
                (Spot::Screen, None) => "orun-screen-wait",
                (_, Some(Tend::Stamp(_))) => "orun-terrace-stamp",
                (_, Some(Tend::Fill(_))) => "orun-terrace-fill",
                (_, Some(Tend::Plant(..))) => "orun-terrace-plant",
                (_, Some(Tend::Spread(true))) => "orun-terrace-cover",
                (_, Some(Tend::Spread(false))) => "orun-terrace-fold",
                (_, Some(Tend::Store(_))) => "orun-terrace-store",
                (_, Some(Tend::Decant)) => "orun-terrace-decant",
                (Spot::Basin, None) if sneak && t.beads >= PER_ROW && cistern.is_none() => "orun-terrace-no-bay",
                (Spot::Basin, None) if sneak && t.beads >= PER_ROW => "orun-terrace-full",
                (Spot::Basin, None) if p.tend(spot, family.pods, jug, cistern, true).is_some() => "orun-terrace-save",
                (Spot::Hood, None) => "orun-terrace-flight",
                (Spot::Basin, None) if t.beads >= PER_ROW => "orun-terrace-reserved",
                (Spot::Basin, None) if t.walking() => "orun-terrace-collect",
                (Spot::Basin, None) => "orun-terrace-dry",
                (Spot::Track(i), None) if i < t.plants => "orun-terrace-sprout",
                (Spot::Track(_), None) if sneak => "orun-terrace-reverse",
                (Spot::Track(i), None) if i > t.holes => "orun-terrace-east",
                (Spot::Track(i), None) if i == t.holes => "orun-terrace-food",
                (Spot::Track(i), None) if i > t.plants => "orun-terrace-east",
                (Spot::Track(_), None) if p.seed.is_none() => "orun-terrace-seed",
                (Spot::Track(_), None) => "orun-terrace-match",
            }
        };
        Self {
            family,
            spot,
            cistern,
            action,
            hint,
            rows: jug.watered,
            dry_in,
        }
    }
}

pub struct NurseryCard {
    pub family: Family,
    pub garden: bool,
    pub trays: bool,
    pub hint: &'static str,
    pub action: Option<Care>,
    pub harvest: bool,
    pub yield_pods: u8,
    pub morning: Option<&'static str>,
}

impl NurseryCard {
    fn preview(
        d: Dew,
        f: Family,
        room: Snapshot,
        garden: bool,
        actor: Option<Uuid>,
        sneak: bool,
        host: bool,
        trays: u8,
    ) -> Self {
        let owned = actor.is_some() && actor == d.owner;
        let picking = !garden && owned && f.keeper == actor && f.egg.is_none() && f.child.is_none();
        let gardener = d.owner.or_else(|| f.child.map(|y| y.keeper));
        let yield_pods = f.plot.harvest(room.jug.watered, f.pods).unwrap_or(0);
        let harvest = !garden
            && actor.is_some()
            && (actor == gardener || (host && d.service.is_some() && f.pods == 0))
            && yield_pods > 0;
        let juvenile = f.child.filter(|y| !garden && Some(y.keeper) == actor);
        let run = juvenile.and_then(|y| y.relay.order(f.night, y.assigned, y.action,
            y.pouch, f.plot.terrace.beads, room.jug));
        let morning = juvenile.map(|y| match y.relay {
            r if r.active() => "orun-light-progress",
            r if r.fatigue == Fatigue::NightHaul => "orun-light-tired",
            _ if f.night && y.assigned => "orun-light-cost",
            _ if f.night => "orun-light-sleep",
            r if r.fatigue == Fatigue::MorningRun => "orun-light-spent",
            _ if y.assigned || y.action != DewAction::Home => "orun-light-duty",
            _ if f.plot.terrace.beads == 0 => "orun-light-empty",
            _ if run.is_none() => "orun-light-wet",
            _ => "orun-light-send",
        });
        let (hint, action) = if sneak && harvest {
            ("orun-nest-harvest", Some(Care::Harvest))
        } else if !garden && let Some(y) = f.child {
            if Some(y.keeper) != actor {
                ("orun-nest-guest", None)
            } else if y.relay.active() {
                (match y.relay.leg {
                    k if k < firstlight::BANK => "orun-light-out",
                    k if k < firstlight::LIFT => "orun-light-drink",
                    k if k < firstlight::BED => "orun-light-haul",
                    k if k <= firstlight::TIP => "orun-light-pour",
                    _ => "orun-light-back",
                }, None)
            } else if sneak && !f.night && !y.assigned {
                ("orun-light-short", run.map(Care::FirstLight))
            } else if y.assigned {
                ("orun-nest-rest", Some(Care::Rest))
            } else if y.taught {
                ("orun-nest-resume", Some(Care::Teach))
            } else {
                ("orun-nest-teach", Some(Care::Teach))
            }
        } else if d.owner.is_none() {
            ("orun-nest-first", None)
        } else if !owned {
            ("orun-nest-guest", None)
        } else if garden {
            if f.keeper.is_some() {
                ("orun-nest-back", None)
            } else if !f.shaded && f.survey.charted && sneak && f.pods > 0 {
                ("orun-spring-tie", Some(Care::Lash))
            } else if !f.shaded && room.fill == 0 {
                ("orun-nest-earth", None)
            } else if !f.shaded {
                ("orun-nest-shade", Some(Care::Shade))
            } else if f.pods == 0 {
                ("orun-nest-empty", None)
            } else if !f.night {
                ("orun-nest-wait", None)
            } else {
                ("orun-nest-bond", Some(Care::Bond))
            }
        } else if f.egg.is_some() {
            ("orun-nest-busy", None)
        } else if f.keeper.is_some() && f.keeper != actor {
            ("orun-nest-guest", None)
        } else if f.keeper.is_none() {
            ("orun-nest-find", None)
        } else if f.pods < nursery::MEAL {
            if harvest {
                ("orun-nest-harvest", Some(Care::Harvest))
            } else {
                let hint = if matches!(f.plot.crop, Some((Seed::Marsh, _))) {
                    "orun-pollen-water-one"
                } else { "orun-nest-water" };
                (hint, None)
            }
        } else if d.action != DewAction::Home || d.pouch > 0 {
            ("orun-nest-home", None)
        } else if trays != 3 {
            ("orun-nest-choose", None)
        } else {
            (
                "orun-nest-pair",
                Some(Care::Pair([d.individual, f.veilmist])),
            )
        };
        Self {
            family: f,
            garden,
            trays: picking,
            hint,
            action,
            harvest,
            yield_pods,
            morning,
        }
    }
}

/// Compare one refill under the current layout. Rows dry at dusk. Keep the
/// jug reservation and exclude future trips, refills and construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NightPlan {
    pub rows: i16,
    pub draw: Option<i16>,
    pub store: Option<i16>,
}

impl NightPlan {
    fn read(d: Dew, room: Snapshot, screen: bool) -> Self {
        let rows = |mut bay| {
            let mut s = room;
            s.jug.watered = 0;
            common_net::msg::orun::dew::night_water(&mut s, &mut bay, d.owner.is_some(), screen);
            s.jug.watered
        };
        let draw = Care::release(d.cistern, d.sleeping, &room)
            .and_then(|_| d.cistern)
            .map(|stored| rows(Some(stored - 1)));
        let store = d.family.and_then(|f| {
            if f.child.is_some_and(|y| y.relay.holds_last_pair(f.plot.terrace.beads)) {
                return None;
            }
            match f.plot.tend(Spot::Basin, f.pods, room.jug, d.cistern, true) {
                Some(Tend::Store(stored)) => Some(rows(Some(stored + 1))),
                _ => None,
            }
        });
        Self { rows: rows(d.cistern), draw, store }
    }
}

impl Client {
    pub fn night_plan(&self) -> Option<NightPlan> {
        if self.expedition_chart().port != common_net::msg::orun::voyage::Port::Orun {
            return None;
        }
        Some(NightPlan::read(self.dewgullet()?, self.orun?, self.expedition_chart().filter))
    }

    pub fn pump_card(&self) -> Option<PumpCard> {
        let sneak = self
            .current::<CharacterState>()
            .is_some_and(|s| s.is_stealthy());
        PumpCard::preview(
            self.dewgullet()?,
            self.orun?,
            self.orun_is_host,
            self.at_cistern(),
            sneak,
            self.expedition_chart().lesson.is_some(),
        )
    }

    pub fn nursery_card(&self, trays: u8) -> Option<NurseryCard> {
        let pos = self.position()?;
        let garden = nursery::near(nursery::garden(), pos);
        if !garden && !nursery::near(nursery::bench(), pos) {
            return None;
        }
        let d = self.dewgullet()?;
        if d.service.is_some() && self.orun_is_host && self.at_bed() && self.orun?.jug.carried > 0 {
            return None;
        }
        let actor = self
            .uid()
            .and_then(|uid| self.player_list.get(&uid))
            .map(|p| p.uuid);
        let sneak = self
            .current::<CharacterState>()
            .is_some_and(|s| s.is_stealthy());
        Some(NurseryCard::preview(
            d,
            d.family?,
            self.orun?,
            garden,
            actor,
            sneak,
            self.orun_is_host,
            trays,
        ))
    }

    pub fn terrace_card(&self) -> Option<TerraceCard> {
        let spot = Spot::at(self.position()?)?;
        let d = self.dewgullet()?;
        let f = d.family?;
        let actor = self
            .uid()
            .and_then(|u| self.player_list.get(&u))
            .map(|p| p.uuid);
        let keeper = actor.is_some() && actor == d.owner.or_else(|| f.child.map(|y| y.keeper));
        let sneak = self
            .current::<CharacterState>()
            .is_some_and(|s| s.is_stealthy());
        Some(TerraceCard::preview(
            f,
            spot,
            self.orun?.jug,
            d.cistern,
            d.dry_in,
            keeper,
            sneak,
        ))
    }

    pub fn flower_card(&self) -> Option<FlowerCard> {
        let pos = self.position()?;
        let here = Bloom::at(pos);
        let station = here.or_else(|| STATIONS.into_iter().find(|b| b.root().distance(pos) <= 2.2))?;
        let dew = self.dewgullet()?;
        let family = dew.family?;
        let actor = self.uid().and_then(|u| self.player_list.get(&u)).map(|p| p.uuid);
        let keeper = actor.is_some() && actor == dew.owner.or_else(|| family.child.map(|y| y.keeper));
        let sneak = self.current::<CharacterState>().is_some_and(|s| s.is_stealthy());
        let mut card = FlowerCard::preview(family, station, here.is_some(), keeper, self.orun?.jug.watered, sneak);
        if matches!(card.task, Some(Task::Lead(_)))
            && !(station == Bloom::Wild && family.plot.seed.is_some() && family.plot.crop.is_none())
        {
            card.opening = self.flower_visit.map_or(0., |a| a.opening(pos, Instant::now()));
            if card.opening >= 1. {
                card.hint = if family.plot.tempted(station, card.rows) {
                    "orun-screen-call"
                } else {
                    "orun-pollen-ready"
                };
            }
        }
        Some(card)
    }

    pub fn tend_nursery(&mut self, trays: u8) -> bool {
        if self.prime_rinse() { return true; }
        let wild = self.wild_card();
        let wing = self.wing_card();
        let action = if let Some(card) = &wild {
            card.action.map(Care::Wild)
        } else if let Some(card) = &wing {
            card.action.map(Care::Wing)
        } else if let Some(card) = self.mist_card() {
            card.action.map(Care::Trail)
        } else if let Some(card) = self.spring_card() {
            card.action.map(Care::Survey)
        } else if let Some(card) = self.terrace_card() {
            card.action.map(Care::Terrace)
        } else if let Some(card) = self.flower_card().filter(|f| f.in_place) {
            card.task.map(Care::Flower)
        } else if let Some(card) = self.nursery_card(trays) {
            card.action
        } else { return false; };
        if let Some(care) = action
            && match self.orun_feedback() {
                None | Some(Feedback::Result(_)) => true,
                // A call made too early can be retried as soon as the keeper settles.
                Some(Feedback::Declined) => matches!(care, Care::Flower(_) | Care::Terrace(_) | Care::Survey(_) | Care::Trail(_) | Care::FirstLight(_) | Care::Lash | Care::Wild(_) | Care::Wing(_)),
                _ => false,
            }
            && let Some(dew) = self.dewgullet()
            && let Some(family) = dew.family
            && let Some(room) = self.orun
        {
            let individual = match care {
                Care::Wing(_) => {
                    let Some(card) = wing else { return true };
                    card.individual
                },
                Care::Wild(_) => {
                    let Some(card) = wild else { return true };
                    card.individual
                },
                Care::Shade | Care::Lash | Care::Bond | Care::Trail(_) => family.veilmist,
                Care::Teach | Care::Rest | Care::FirstLight(_) => family.child.unwrap().birth.id,
                _ => dew.individual,
            };
            let talk = Talk {
                id: Uuid::new_v4(),
                individual,
                epoch: room.epoch,
                sequence: dew.sequence,
                install: None,
                care: Some(care),
            };
            let now = Instant::now();
            if let Some(journal) = &mut self.orun_journal
                && let Err(err) = journal.stage_carrier(talk, now)
            {
                self.storage_error(err, now);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamp_controls_keep_the_garden_and_the_claim_separate() {
        use common_net::msg::orun::mist::{Site::*, Task::*};
        let mut f = garden_fixture().0.family.unwrap();
        let visit = |f, spot, keeper, sneak| super::super::MistCard::preview(f, spot, keeper, true, sneak).action;
        assert_eq!(visit(f, Pool, false, false), Some(Print));
        assert_eq!(visit(f, Lamp, true, false), None);
        f.lane.pool = true;
        f.lane.saddle = true;
        assert_eq!(visit(f, Lamp, true, false), Some(Weave));
        f.shaded = true;
        assert_eq!(visit(f, Lamp, true, false), Some(Screen));
        f.lane.covered = true;
        f.lane.ripe = true;
        assert_eq!(visit(f, Lamp, false, false), None);
        assert_eq!(visit(f, Lamp, true, false), Some(Pick));
        assert_eq!(visit(f, Lamp, true, true), Some(Light));
        f.pods = nursery::PANTRY;
        assert_eq!(visit(f, Lamp, true, false), None);
    }

    fn garden_fixture() -> (Dew, Snapshot) {
        let owner = Uuid::new_v4();
        let f = Family {
            plot: Default::default(),
            survey: Default::default(),
            shoal: Default::default(),
            grove: Default::default(),
            kiln: Default::default(),
            lane: Default::default(),
            veilmist: Uuid::new_v4(),
            keeper: None,
            shaded: false,
            pods: 1,
            night: false,
            egg: None,
            seconds: 0,
            child: None,
        };
        let room = Snapshot {
            yard: None,
            tank: None,
            epoch: 1,
            revision: 10,
            felled: true,
            logs: 1,
            fill: 1,
            bricks: None,
            shingles: None,
            joinery: Default::default(),
            arch: None,
            first_arch: None,
            arch_run: None,
            planked: true,
            gallery: 0,
            jug: jug::Jug {
                watered: 2,
                ..Default::default()
            },
            diverted: false,
            crop_flow: 0,
            route_mm: None,
        };
        let day = Dew {
            individual: Uuid::new_v4(),
            species: common_net::msg::orun::species::DEWGULLET.parse().unwrap(),
            owner: Some(owner),
            pos: jug::bed(),
            yaw: 0.,
            action: DewAction::Home,
            pouch: 0,
            sleeping: false,
            working: false,
            deliveries: 1,
            spills: 0,
            sequence: 14,
            dry_in: 100,
            cistern: None,
            crust: false,
            family: Some(f),
            route_blocked: false,
            service: None,
        };
        (day, room)
    }

    #[test]
    fn the_keeper_can_send_a_hatchling_without_buying_a_lesson_or_spending_a_harvest() {
        use common_net::msg::orun::nursery::{Birth, Egg, Look, Young};
        let (day, mut room) = garden_fixture();
        let mut f = day.family.unwrap();
        let keeper = day.owner.unwrap();
        f.plot.terrace.beads = 2;
        f.child = Some(Young {
            birth: Birth {
                egg: Egg {
                    job: Uuid::new_v4(), parents: [day.individual, f.veilmist],
                    revisions: [1, 2], rhythms: [[0, 0], [1, 1]], rules: nursery::RULES,
                    finish_ms: 1,
                },
                id: Uuid::new_v4(), owner: keeper, rhythm: [0, 1], markings: [0, 0],
                look: Look::resolve(2),
            },
            keeper, taught: false, assigned: false, pos: day.pos, yaw: 0.,
            action: DewAction::Home, pouch: 0, deliveries: 0, spills: 0,
            relay: Default::default(),
        });
        let preview = |f, room, actor, sneak| NurseryCard::preview(
            day, f, room, false, Some(actor), sneak, false, 0,
        );
        assert_eq!(preview(f, room, keeper, true).action, Some(Care::Harvest));
        room.jug.watered = 1;
        assert_eq!(preview(f, room, keeper, false).action, Some(Care::Teach));
        assert_eq!(preview(f, room, keeper, false).morning, Some("orun-light-send"));
        assert_eq!(preview(f, room, Uuid::new_v4(), true).action, None);
        assert_eq!(preview(f, room, keeper, true).action,
            Some(Care::FirstLight(firstlight::Order { beads: 2, watered: 1 })));
        f.child.as_mut().unwrap().relay.start();
        assert_eq!(preview(f, room, keeper, false).action, None);
        let basin = TerraceCard::preview(f, Spot::Basin, room.jug, Some(0), 0, true, true);
        assert_eq!((basin.hint, basin.action), ("orun-light-held", None));
        let forecast = |f| NightPlan::read(Dew { family: Some(f), cistern: Some(0), ..day }, room, false);
        assert_eq!(forecast(f).store, None);
        f.plot.terrace.beads += 1;
        assert_eq!(forecast(f).store, Some(1));
        let spare = TerraceCard::preview(f, Spot::Basin, room.jug, Some(0), 0, true, true);
        assert_eq!(spare.action, Some(Tend::Store(0)));
        f.child.as_mut().unwrap().relay.dusk(true);
        assert_eq!(preview(f, room, keeper, true).action, None);
        assert_eq!(preview(f, room, keeper, false).morning, Some("orun-light-tired"));
    }

    #[test]
    fn a_dry_night_preview_preserves_every_reservation_and_counts_the_screen_once() {
        let (mut d, mut s) = garden_fixture();
        d.cistern = Some(1);
        d.family.as_mut().unwrap().plot.terrace.beads = PER_ROW;
        s.jug.watered = 1;
        assert_eq!(NightPlan::read(d, s, false), NightPlan { rows: 1, draw: Some(0), store: Some(2) });
        assert_eq!((d.cistern, d.family.unwrap().plot.terrace.beads, s.jug.watered), (Some(1), 2, 1));
        s.diverted = true;
        s.crop_flow = 2;
        assert_eq!(NightPlan::read(d, s, false).draw, Some(1));
        assert_eq!(NightPlan::read(d, s, true).draw, Some(2));
        s.jug.carried = 1;
        assert_eq!(NightPlan::read(d, s, true), NightPlan { rows: 1, draw: None, store: Some(1) });
        s.jug.carried = 0;
        s.crop_flow = 1;
        assert_eq!(NightPlan::read(d, s, true).rows, 1);
        d.cistern = None;
        assert_eq!(NightPlan::read(d, s, true), NightPlan { rows: 0, draw: None, store: None });
    }

    #[test]
    fn the_outlook_uses_the_actual_outlet_head_and_never_spends_the_portable_tank() {
        use common::orun::tank::{self, Plan, Tank};
        let (d, mut s) = garden_fixture();
        for height in 1..=2 {
            let outlet = tank::header() + vek::Vec3::new(0, 1, height);
            let plan = Plan { outlet, turn: 0, recipe: tank::RECIPE };
            let mut t = Tank::new(Uuid::new_v4(), plan, true);
            t.store(2);
            s.tank = Some(t);
            assert_eq!(NightPlan::read(d, s, false).rows, height as i16);
            assert_eq!(s.tank, Some(t));
        }
    }

    #[test]
    fn salt_at_the_inlet_points_to_the_study_then_the_spring_and_leaves_packing_alone() {
        let (mut d, mut s) = garden_fixture();
        d.cistern = Some(0);
        d.crust = true;
        let card = |d, s, learned| PumpCard::preview(d, s, true, true, false, learned).unwrap();
        assert_eq!(card(d, s, false).hint, "orun-salt-seek");
        assert_eq!(card(d, s, true).hint, "orun-salt-divert");
        s.diverted = true;
        s.crop_flow = 2;
        assert_eq!(card(d, s, false).action, None);
        assert_eq!(card(d, s, true).action, Some(Care::Skim));
        assert!(PumpCard::preview(d, s, true, true, true, true).is_none());
        assert!(PumpCard::preview(d, s, false, true, false, true).is_none());
        d.sleeping = true;
        assert!(PumpCard::preview(d, s, true, true, false, true).is_none());
    }

    #[test]
    fn emergency_tap_respects_the_jug_and_dusk() {
        let (mut d, mut s) = garden_fixture();
        d.cistern = Some(2);
        let offer = |d, s, host, tap| PumpCard::preview(d, s, host, tap, false, false).and_then(|v| v.action);
        assert_eq!(offer(d, s, true, true), None);
        s.jug.watered = 1;
        assert_eq!(offer(d, s, true, true), Some(Care::Release { stored: 2, watered: 1 }));
        assert_eq!(offer(d, s, true, false), None);
        assert_eq!(offer(d, s, false, true), None);
        s.jug.carried = 1;
        assert_eq!(offer(d, s, true, true), None);
        s.jug.carried = 0;
        d.sleeping = true;
        assert_eq!(offer(d, s, true, true), None);
    }

    #[test]
    fn repair_preview_requires_a_host_at_the_tap_and_an_explicit_spare_gesture() {
        use common_net::msg::orun::dew::Service;
        let (mut d, mut s) = garden_fixture();
        let worker = Uuid::new_v4();
        s.yard = Some(common::orun::crew::Yard {
            source: Default::default(),
            feet: Default::default(),
            worker,
            job: None,
            grant: None,
        });
        d.family.as_mut().unwrap().pods = 0;
        d.service = Some(Service {
            wait: Wait::Dispatch,
            ration: true,
        });
        let action =
            |d, host, tap, sneak| PumpCard::preview(d, s, host, tap, sneak, false).unwrap().action;
        assert_eq!(action(d, false, true, true), None);
        assert_eq!(action(d, true, false, true), None);
        assert_eq!(action(d, true, true, false), Some(Care::Repair(worker)));
        assert_eq!(action(d, true, true, true), Some(Care::Ration(worker)));
        d.family.as_mut().unwrap().kiln.spare = true;
        let seal = PumpCard::preview(d, s, true, true, true, false).unwrap();
        assert_eq!(seal.action, Some(Care::Repair(worker)));
        assert_eq!(seal.hint, "orun-temper-repair");
        d.family.as_mut().unwrap().kiln.spare = false;
        d.service.as_mut().unwrap().wait = Wait::Cycle(9);
        assert_eq!(action(d, true, true, false), None);
        assert_eq!(
            PumpCard::preview(d, s, true, false, false, false).unwrap().seconds,
            9
        );
        d.service.as_mut().unwrap().ration = false;
        assert_eq!(action(d, true, true, true), None);
        let host = Some(Uuid::new_v4());
        let pick = |host_rights| {
            NurseryCard::preview(d, d.family.unwrap(), s, false, host, true, host_rights, 0).action
        };
        assert_eq!(pick(true), Some(Care::Harvest));
        assert_eq!(pick(false), None);
    }

    #[test]
    fn the_seed_and_harvest_prompts_show_the_committed_cost() {
        let (day, mut room) = garden_fixture();
        let mut f = day.family.unwrap();
        f.plot.last = Some(Bloom::Sun);
        f.plot.donor = Some(Bloom::Bell);
        let save = |near, owner, wet| FlowerCard::preview(f, Bloom::Sun, near, owner, wet, true).task;
        assert_eq!(save(false, true, 2), None);
        assert_eq!(save(true, false, 2), None);
        assert_eq!(save(true, true, 1), None);
        assert_eq!(save(true, true, 2), Some(Task::Save(Bloom::Sun, Seed::Honey)));
        f.plot.crop = Some((Seed::Marsh, 1));
        room.jug.watered = 1;
        let card = NurseryCard::preview(day, f, room, false, day.owner, true, false, 0);
        assert_eq!(card.action, Some(Care::Harvest));
        assert_eq!(card.yield_pods, 2);
    }

    #[test]
    fn seed_terrace_uses_the_same_target_and_carries_the_selected_seed() {
        let (d, room) = garden_fixture();
        let mut f = d.family.unwrap();
        f.plot.terrace.holes = 1;
        f.plot.seed = Some(Seed::Honey);
        let spot = Spot::Track(0);
        let card =
            |near, keeper, sneak| TerraceCard::preview(f, near, room.jug, None, 100, keeper, sneak);
        assert_eq!(
            card(spot, true, false).action,
            Some(Tend::Plant(0, Seed::Honey))
        );
        assert_eq!(card(spot, true, true).action, Some(Tend::Fill(0)));
        assert_eq!(card(spot, false, false).action, None);
        for spot in [
            spot,
            Spot::Track(1),
            Spot::Track(2),
            Spot::Hood,
            Spot::Basin,
        ] {
            assert_eq!(Spot::at(spot.feet()), Some(spot));
        }
    }

    #[test]
    fn survey_lashing_is_a_choice_and_never_spends_the_last_pod_implicitly() {
        let (day, mut room) = garden_fixture();
        let mut f = day.family.unwrap();
        let preview = |f, room, sneak| {
            NurseryCard::preview(day, f, room, true, day.owner, sneak, false, 0).action
        };
        f.survey.stops = common_net::msg::orun::spring::FINISH;
        f.survey.charted = true;
        assert_eq!(preview(f, room, false), Some(Care::Shade));
        assert_eq!(preview(f, room, true), Some(Care::Lash));
        room.fill = 0;
        assert_eq!(preview(f, room, false), None);
        assert_eq!(preview(f, room, true), Some(Care::Lash));
        f.pods = 0;
        assert_eq!(preview(f, room, true), None);
    }

    #[test]
    fn tray_preview_requires_a_keeper_both_parents_and_food() {
        let (day, room) = garden_fixture();
        let mut f = day.family.unwrap();
        let owner = day.owner.unwrap();
        let preview = |f, garden, owned: bool, sneak, trays| {
            NurseryCard::preview(
                day,
                f,
                room,
                garden,
                owned.then_some(owner),
                sneak,
                false,
                trays,
            )
            .action
        };
        assert_eq!(preview(f, true, true, false, 0), Some(Care::Shade));
        assert_eq!(preview(f, false, true, true, 0), Some(Care::Harvest));
        f.shaded = true;
        assert_eq!(preview(f, true, true, false, 0), None);
        f.night = true;
        assert_eq!(preview(f, true, true, false, 0), Some(Care::Bond));
        f.keeper = Some(owner);
        assert_eq!(preview(f, false, true, false, 3), Some(Care::Harvest));
        f.pods = 3;
        for trays in 0..3 {
            assert_eq!(preview(f, false, true, false, trays), None);
        }
        assert_eq!(preview(f, false, false, false, 3), None);
        assert_eq!(
            preview(f, false, true, false, 3),
            Some(Care::Pair([day.individual, f.veilmist]))
        );
        assert!(f.valid_for(&day));
        assert!(
            !Family {
                veilmist: day.individual,
                ..f
            }
            .valid_for(&day)
        );
        assert!(
            !Family {
                pods: nursery::PANTRY + 1,
                ..f
            }
            .valid_for(&day)
        );
    }
}
