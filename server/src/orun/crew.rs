//! The game thread owns collision and occupancy. Resolve one edge from
//! the last committed feet every time, including after a map edit.
mod arch;
mod assembly;
use super::{Job, Room, Session, district};
use common::{
    orun::{
        self, Outcome,
        crew::{Ground, Haul, Order, Pause, STEP_MS, Yard, centre},
        work::{self, Edit, Tile},
    },
    terrain::{CoordinateConversions, TerrainGrid},
    uuid::Uuid,
};
use std::time::Duration;
use vek::{Vec2, Vec3};

// Cover the search square and the exit check on every side of the target.
// During selection any position in the yard may be next. Rendering never
// requests these chunks on behalf of the worker.
pub(super) fn footprint(y: Yard, j: Haul) -> impl Iterator<Item = Vec2<i32>> {
    let radius = Vec2::broadcast(
        // A drip on the last walkable cell may come from the next chunk.
        orun::crew::RADIUS + 1
            + if j.assembly.is_some() && !j.carrying {
                work::EXIT_RADIUS
            } else {
                0
            },
    );
    let exit = Vec2::broadcast(work::EXIT_RADIUS);
    let site = j.freight.and_then(|f| f.beam).unwrap_or(j.target);
    let lo = (y.source.xy() - radius)
        .map2(site.xy() - exit, i32::min)
        .wpos_to_cpos();
    let hi = (y.source.xy() + radius)
        .map2(site.xy() + exit, i32::max)
        .wpos_to_cpos();
    (lo.x..=hi.x).flat_map(move |x| (lo.y..=hi.y).map(move |y| Vec2::new(x, y)))
}

impl Room {
    // The procedural shoulder needs the actual WorldSim, calendar and
    // persistence layer. Keep just its active site in the native generator.
    pub(crate) fn outer_worksite(&self) -> Vec<Vec2<i32>> {
        let Some(s) = &self.0 else { return vec![] };
        let Some(y) = s.state.yard else { return vec![] };
        let Some(j) = y.job else { return vec![] };
        if !s.live() || matches!(j.pause, Some(Pause::StoreFull | Pause::Permission)) {
            return vec![];
        }
        footprint(y, j)
            .filter(|k| !orun::inside(orun::local(k.cpos_to_wpos())))
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Walk(Vec3<i32>),
    Pick,
    Load(Edit),
    Fetch(Vec3<i32>, work::orders::Product),
    ReleaseRack,
    Tap,
    Deliver,
    Home,
    Wait(Pause),
}

pub(super) fn at_face(p: Vec3<i32>, target: Vec3<i32>) -> bool {
    p.z == target.z && p.x.abs_diff(target.x) + p.y.abs_diff(target.y) == 1
}

impl Session {
    /// Use committed edits, including when nobody is streaming the route.
    fn haul_surface(
        &mut self, grid: &TerrainGrid, lo: Vec3<i32>, hi: Vec3<i32>,
    ) -> Option<TerrainGrid> {
        let mut surface = None;
        let first = (lo.xy() - 1).wpos_to_cpos();
        let last = (hi.xy() + 1).wpos_to_cpos();
        for x in first.x..=last.x {
            for y in first.y..=last.y {
                let key = Vec2::new(x, y);
                if grid.contains_key_real(key) {
                    continue;
                }
                if !self.crew_chunks.contains_key(&key) {
                    let Some(mut chunk) = district::generate(key, self.overlay()) else {
                        continue;
                    };
                    self.restore_plate(key, &mut chunk);
                    self.crew_chunks.insert(key, std::sync::Arc::new(chunk));
                }
                surface
                    .get_or_insert_with(|| grid.clone())
                    .insert(key, self.crew_chunks[&key].clone());
            }
        }
        surface
    }

    fn wet_eaves(
        &self, grid: &TerrainGrid, weather: &common::weather::WeatherGrid,
        lo: Vec3<i32>, hi: Vec3<i32>,
    ) -> Vec<work::eaves::Drip> {
        use work::eaves::{FALL, Survey};
        let survey = Survey { grid, tile: |p| self.work_tile(p) };
        let first = lo - Vec3::new(1, 1, 0);
        let last = hi + Vec3::new(1, 1, FALL);
        let a = first.xy().wpos_to_cpos();
        let b = last.xy().wpos_to_cpos();
        let mut drips = Vec::new();
        for x in a.x..=b.x {
            for y in a.y..=b.y {
                for band in first.z.div_euclid(4)..=last.z.div_euclid(4) {
                    if let Some(patch) = self.works.get(&(Vec2::new(x, y), band)) {
                        let edits = patch.edits().filter(|e| {
                            (first.x..=last.x).contains(&e.pos.x)
                                && (first.y..=last.y).contains(&e.pos.y)
                                && (first.z..=last.z).contains(&e.pos.z)
                        });
                        drips.extend(survey.wet(edits, weather));
                    }
                }
            }
        }
        drips
    }

    pub(super) fn caravan_step(
        &mut self, state: &common_state::State,
    ) -> Option<rtsim::rule::orun::caravan::Proposal> {
        use rtsim::rule::orun::caravan::{self, Proposal};
        use specs::{Join, WorldExt};
        use common::comp::{Player, Pos};
        let run = self.pump.river_saw?.caravan?;
        if !self.live() || !caravan::served(run.farm, run.intake) { return None; }
        let grid = state.terrain();
        let (lo, hi) = caravan::limits(run);
        let surface = self.haul_surface(&grid, lo, hi);
        let ecs = state.ecs();
        let actors: Vec<_> = (&ecs.read_storage::<Player>(), &ecs.read_storage::<Pos>())
            .join().map(|(_, p)| p.0)
            .chain(self.dew.filter(|_| !self.fleet.carrier_away()).map(|d| d.pos))
            .chain(self.dew.and_then(|d| d.family?.child).map(|c| c.pos))
            .chain(self.state.arch_run.map(|r| centre(r.feet))
                .or_else(|| self.state.yard.map(|y| centre(y.feet))))
            .collect();
        let grid = surface.as_ref().unwrap_or(&grid);
        let drips = self.wet_eaves(grid, &state.weather_grid(), lo, hi);
        let ground = Ground { drips: &drips, grid, actors: &actors };
        // A missing streamed chunk cannot open a road commission.
        let first = (lo.xy() - 1).wpos_to_cpos();
        let last = (hi.xy() + 1).wpos_to_cpos();
        for x in first.x..=last.x {
            for y in first.y..=last.y {
                let key = Vec2::new(x, y);
                if orun::inside(orun::local(key.cpos_to_wpos())) && !ground.grid.contains_key_real(key) {
                    return None;
                }
            }
        }
        Some(Proposal::survey(run, self.state.revision, &ground))
    }

    pub(super) fn order_denial(
        &self,
        actor: Uuid,
        epoch: i64,
        order: Order,
        grid: &TerrainGrid,
        feet: Vec3<f32>,
        keepers: &[Vec3<f32>],
    ) -> Option<Outcome> {
        if epoch != self.state.epoch {
            return Some(Outcome::Stale);
        }
        let ground = Ground {
            drips: &[],
            grid,
            actors: keepers,
        };
        let dispatcher = actor == self.host
            || self
                .home
                .as_ref()
                .and_then(|h| h.workshop(actor))
                .is_some_and(|site| site.permits_crew(&self.state, actor, order));
        match order {
            Order::Grant(Some(guest)) if !self.guests.contains(guest) => Some(Outcome::HostOnly),
            Order::Pitch(pos) => self
                .placement_denial(
                    Edit {
                        pos,
                        tile: Tile::Footing,
                    },
                    grid,
                    feet,
                    keepers,
                    Tile::Footing.cost(),
                )
                .or_else(|| (!ground.stands(pos)).then_some(Outcome::NoApproach)),
            Order::Frame { rack, beam } => {
                if !dispatcher {
                    return Some(Outcome::HostOnly);
                }
                let Some(y) = self
                    .state
                    .yard
                    .filter(|y| y.contains(rack) && y.contains(beam))
                else {
                    return Some(Outcome::OutsideYard);
                };
                if y.job.is_some() || y.held(beam) || y.held(rack) {
                    return Some(Outcome::Reserved);
                }
                // Only the proposed installation must be in the keeper's reach.
                // The carrier must physically reach the named bench to take a pair.
                self.placement_denial(
                    Edit {
                        pos: beam,
                        tile: Tile::Beam,
                    },
                    grid,
                    feet,
                    keepers,
                    Tile::Beam.cost(),
                )
            },
            Order::Supply { rack, product } => {
                if !dispatcher {
                    return Some(Outcome::HostOnly);
                }
                let Some(y) = self.state.yard.filter(|y| y.contains(rack)) else {
                    return Some(Outcome::OutsideYard);
                };
                if y.job.is_some() {
                    return Some(Outcome::Reserved);
                }
                let req = work::orders::Request {
                    pos: rack,
                    product,
                    action: work::orders::Action::Collect,
                };
                self.production_denial(req, grid, feet)
            },
            Order::Receive { .. } => {
                let Some(y) = self
                    .state
                    .yard
                    .filter(|y| y.job.is_some_and(|j| j.recall() == order))
                else {
                    return Some(Outcome::Stale);
                };
                // A handoff must happen beside the carrier, even when its
                // return walk is blocked. A diagonal can cut through a wall.
                let cell = feet.map(|v| v.floor() as i32);
                if cell != y.feet
                    && (cell.z.abs_diff(y.feet.z) > 1 || !at_face(cell.with_z(y.feet.z), y.feet))
                {
                    return Some(Outcome::OutOfReach);
                }
                let low = if cell.z < y.feet.z { cell } else { y.feet };
                (!ground.stands(cell)
                    || !ground.stands(y.feet)
                    || (cell.z != y.feet.z && !ground.clear(low + Vec3::unit_z() * 2)))
                .then_some(Outcome::Obstructed)
            },
            Order::Brace(pos) => {
                let Some(y) = self.state.yard else {
                    return Some(Outcome::OutsideYard);
                };
                if !y.contains(pos) {
                    return Some(Outcome::OutsideYard);
                }
                let edit = Edit {
                    pos,
                    tile: Tile::Footing,
                };
                if !dispatcher && !y.permits(actor, edit) {
                    return Some(Outcome::HostOnly);
                }
                if y.job.is_some() {
                    return Some(Outcome::Reserved);
                }
                if let Some(reason) = self.work_denial(edit, grid, feet, keepers) {
                    return Some(reason);
                }
                let fetched = Yard {
                    feet: y.source,
                    ..y
                };
                (ground.path(y, |q| q == y.source, pos, false).is_none()
                    || ground.path(fetched, |q| at_face(q, pos), pos, true).is_none())
                .then_some(Outcome::NoApproach)
            },
            Order::Pack if self.state.yard.is_some_and(|y| y.job.is_some()) => {
                Some(Outcome::Reserved)
            },
            _ => None,
        }
    }

    fn step(&self, y: Yard, j: Haul, ground: &Ground<'_>, authorised: bool) -> Step {
        if !authorised {
            return Step::Wait(Pause::Permission);
        }
        let target = j.target;
        if footprint(y, j).any(|key| !ground.grid.contains_key_real(key)) {
            return Step::Wait(Pause::Unloaded);
        }
        if let Some(a) = j.assembly {
            let Some(f) = j.freight else {
                return self.assemble(y, j, a, ground);
            };
            if !j.carrying {
                let stock = work::Bill::available(self.state, self.builder.is_some());
                if !self
                    .state
                    .joinery
                    .drawing
                    .is_some_and(|d| a.needs(&d, stock, f.product))
                {
                    return Step::ReleaseRack;
                }
            }
        }
        if let Some(freight) = j.freight {
            if !j.carrying && freight.trips > 0 {
                let Some(rack) = self
                    .work_clock(target)
                    .and_then(|c| c.order)
                    .filter(|o| o.product == freight.product)
                else {
                    return Step::Wait(Pause::Obstacle);
                };
                if rack.ready == 0 {
                    return Step::Wait(Pause::Rack);
                }
            }
            if ground.taken(y.feet) {
                return Step::Wait(Pause::Occupied);
            }
            if let Some(beam) = freight.beam {
                let returning = freight.trips == 0;
                let Some(path) = ground.frame(y, target, beam, j.carrying, returning) else {
                    let empty = Ground {
                        drips: ground.drips,
                        grid: ground.grid,
                        actors: &[],
                    };
                    return Step::Wait(
                        if empty
                            .frame(y, target, beam, j.carrying, returning)
                            .is_some()
                        {
                            Pause::Occupied
                        } else {
                            Pause::Obstacle
                        },
                    );
                };
                if returning {
                    return path.home.get(1).copied().map_or(Step::Home, Step::Walk);
                }
                if ground.taken(beam) {
                    return Step::Wait(Pause::Occupied);
                }
                let edit = Edit {
                    pos: beam,
                    tile: Tile::Beam,
                };
                // Inspect from the proposed working face before withdrawing boards,
                // then repeat from the current position before every hammer stroke.
                let face = *path.loaded.last().unwrap();
                if let Some(reason) = self.placement_denial(
                    edit,
                    ground.grid,
                    centre(face),
                    ground.actors,
                    Tile::Beam.cost(),
                ) {
                    return Step::Wait(match reason {
                        Outcome::WorkOccupied => Pause::Occupied,
                        Outcome::NoExit => Pause::NoExit,
                        Outcome::NeedPost | Outcome::Bearing => Pause::Bearing,
                        _ => Pause::Obstacle,
                    });
                }
                return if j.carrying {
                    path.loaded.get(1).copied().map_or(Step::Tap, Step::Walk)
                } else {
                    path.approach.get(1).copied().map_or(Step::Pick, Step::Walk)
                };
            }
            let Some(route) = ground.delivery(y, target, j.carrying) else {
                let empty = Ground {
                    drips: ground.drips,
                    grid: ground.grid,
                    actors: &[],
                };
                return Step::Wait(if empty.delivery(y, target, j.carrying).is_some() {
                    Pause::Occupied
                } else {
                    Pause::Obstacle
                });
            };
            if j.carrying {
                return route
                    .loaded
                    .get(1)
                    .copied()
                    .map_or(Step::Deliver, Step::Walk);
            }
            return route
                .approach
                .get(1)
                .copied()
                .map_or(Step::Pick, Step::Walk);
        }
        if ground.taken(target) || ground.taken(y.feet) {
            return Step::Wait(Pause::Occupied);
        }
        if !ground.clear(target) || !ground.stands(y.feet) {
            return Step::Wait(Pause::Obstacle);
        }
        if !j.carrying && y.feet == y.source {
            return Step::Pick;
        }
        if j.carrying && at_face(y.feet, target) {
            let edit = Edit {
                pos: target,
                tile: Tile::Footing,
            };
            return match self.placement_denial(
                edit,
                ground.grid,
                centre(y.feet),
                ground.actors,
                Tile::Footing.cost(),
            ) {
                None => Step::Tap,
                Some(Outcome::WorkOccupied) => Step::Wait(Pause::Occupied),
                Some(Outcome::NoExit) => Step::Wait(Pause::NoExit),
                _ => Step::Wait(Pause::Bearing),
            };
        }
        ground
            .path(
                y,
                |p| {
                    if j.carrying {
                        at_face(p, target)
                    } else {
                        p == y.source
                    }
                },
                target,
                j.carrying,
            )
            .map_or(Step::Wait(Pause::Obstacle), Step::Walk)
    }

    // The authored district can reconstruct missing collision without
    // streaming entities or drawing terrain. Never replace a live block.
    fn worksite(&mut self, grid: &TerrainGrid, y: Yard, j: Haul) -> Option<TerrainGrid> {
        let mut surface = None;
        for key in footprint(y, j) {
            if grid.contains_key_real(key) {
                continue;
            }
            if !self.crew_chunks.contains_key(&key) {
                let Some(mut chunk) = district::generate(key, self.overlay()) else {
                    continue;
                };
                self.restore_plate(key, &mut chunk);
                self.crew_chunks.insert(key, std::sync::Arc::new(chunk));
            }
            surface
                .get_or_insert_with(|| grid.clone())
                .insert(key, std::sync::Arc::clone(&self.crew_chunks[&key]));
        }
        surface
    }

    pub(super) fn advance_crew(
        &mut self,
        grid: &TerrainGrid,
        keepers: &[Vec3<f32>],
        visitors: &[Uuid],
        weather: &common::weather::WeatherGrid,
    ) {
        let Some(y) = self.state.yard else { return };
        if let Some(trip) = self.state.arch_run {
            self.walk_arch(grid, keepers, y, trip, weather);
            return;
        }
        let Some(j) = y.job else { return };
        if j.pause == Some(Pause::StoreFull) {
            return;
        }
        if self.crew_pending || self.crew_time < Duration::from_millis(STEP_MS) || !self.live() {
            return;
        }
        self.crew_time = Duration::ZERO;
        let authorised = j.actor == self.host
            || self
                .home
                .as_ref()
                .and_then(|h| h.workshop(j.actor))
                .is_some_and(|site| {
                    site.permits_flag(y.source)
                        && site.permits_job(j, self.state.joinery.drawing.as_ref())
                })
            || (y.grant.is_some_and(|g| g.builder == j.actor)
                && self.guests.contains(j.actor)
                && visitors.contains(&j.actor));
        let actors: Vec<_> = keepers
            .iter()
            .copied()
            .chain(self.dew.filter(|_| !self.fleet.carrier_away()).map(|d| d.pos))
            .chain(self.dew.and_then(|d| d.family?.child).map(|y| y.pos))
            .collect();
        let surface = self.worksite(grid, y, j);
        let grid = surface.as_ref().unwrap_or(grid);
        let extent = Vec3::new(orun::crew::RADIUS, orun::crew::RADIUS, orun::crew::HEIGHT);
        let drips = self.wet_eaves(grid, weather, y.source - extent, y.source + extent);
        let ground = Ground { grid, actors: &actors, drips: &drips };
        let step = match self.step(y, j, &ground, authorised) {
            // Only a real loaded step into a drip costs a beat. Keep the
            // coordinate in the saved pause so reconnect cannot restart it.
            Step::Walk(p) if j.carrying && ground.wet(p) && j.pause != Some(Pause::Drip(p)) =>
                Step::Wait(Pause::Drip(p)),
            step => step,
        };
        if matches!(step,Step::Wait(reason) if j.pause==Some(reason)) {
            return;
        }
        let survey = if matches!(step, Step::Tap) {
            self.survey_stations(
                match j.freight.and_then(|f| f.beam) {
                    Some(pos) => Edit {
                        pos,
                        tile: Tile::Beam,
                    },
                    None => Edit {
                        pos: j.target,
                        tile: j.assembly.and_then(|a| a.load).unwrap_or(Tile::Footing),
                    },
                },
                grid,
            )
        } else {
            Default::default()
        };
        self.crew_pending = self
            .jobs
            .try_send(Job::Step(self.state, step, survey))
            .is_ok();
    }
}
