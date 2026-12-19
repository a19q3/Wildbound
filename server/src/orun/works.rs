//! Publish the durable overlay through native chunk loads and BlockChange.
//! A patch describes what to verify. It never asks a client to set a block.
use super::Session;
use common::{
    orun::{
        Outcome,
        work::{self, Edit},
    },
    terrain::{CoordinateConversions, TerrainChunk, TerrainGrid},
    vol::{ReadVol, WriteVol},
};
use common_net::msg::orun::work::Patch;
use common_state::State;
use vek::{Vec2, Vec3};

pub(super) type Band = (Vec2<i32>, i32);
fn address(pos: Vec3<i32>) -> Band { (pos.xy().wpos_to_cpos(), pos.z.div_euclid(4)) }

pub(super) use work::clearance::Survey as StationSurvey;

impl Session {
    pub(super) fn install_surface(&mut self, surface: super::ledger::mill::Surface, state: Option<&State>) {
        if self.surfaces.get(&surface.site).is_some_and(|s| s.revision >= surface.revision) {
            return;
        }
        for &(edit, cycle) in &surface.cells {
            if self.work_tile(edit.pos) == Some(edit.tile) && self.work_clock(edit.pos) == cycle {
                continue;
            }
            // The patch's common revision still orders tank retirement.
            // Its own sequence orders consecutive changes within the band.
            self.crew_chunks.remove(&address(edit.pos).0);
            self.put_work(edit, 1, None);
            if let Some(state) = state && state.terrain().contains_key_real(address(edit.pos).0) {
                // The last delivery can restore the value still in the
                // grid while a different block is queued for this tick.
                state.set_block(edit.pos, edit.tile.block());
            }
            if let Some(clock) = cycle {
                self.works.get_mut(&address(edit.pos)).unwrap().update_cycle(edit.pos, clock, 1);
            }
            self.ground_sent = None;
        }
        self.surfaces.insert(surface.site, surface);
    }

    pub(super) fn put_work(&mut self, edit: Edit, revision: i64, state: Option<&State>) {
        let key = address(edit.pos);
        self.changed_bands.insert(key);
        self.works
            .entry(key)
            .and_modify(|patch| patch.set(edit, revision))
            .or_insert_with(|| Patch::new(edit, revision));
        if let Some(state) = state
            && state.terrain().contains_key_real(key.0)
            && state.terrain().get(edit.pos).ok() != Some(&edit.tile.block())
        {
            state.set_block(edit.pos, edit.tile.block());
        }
    }

    pub(super) fn put_cycles(&mut self, clocks: Vec<(Vec3<i32>, work::Cycle, i64)>) {
        for (pos,cycle,rev) in clocks {
            if let Some(patch) = self.works.get_mut(&address(pos)) {
                patch.update_cycle(pos,cycle,rev);
                self.changed_bands.insert(address(pos));
            }
        }
    }

    pub(super) fn restore_work(&self, key: Vec2<i32>, chunk: &mut TerrainChunk) {
        let origin = key.cpos_to_wpos().with_z(0);
        for patch in self.works.values().filter(|p| p.key == key) {
            for edit in patch.edits() {
                chunk
                    .set(edit.pos - origin, edit.tile.block())
                    .expect("validated work cell");
            }
        }
    }

    // Measure the proposed shape against loaded native collision. A rock
    // wall, deep water or an unloaded lane cannot qualify for faster work.
    // Only the server supplies this survey, alongside a revision-bound edit.
    pub(super) fn survey_stations(&self, edit: Edit, grid: &TerrainGrid) -> StationSurvey {
        work::clearance::survey([edit.pos], |p| self.work_tile(p), |p| {
            if p == edit.pos {
                Some(edit.tile)
            } else {
                work::loft::contact(grid, p, self.work_tile(p))
            }
        })
    }

    pub(super) fn survey_tank(&self, op: common::orun::tank::Op, grid: &TerrainGrid) -> StationSurvey {
        use common::orun::tank::Op;
        let (plan, placing) = match (op, self.state.tank) {
            (Op::Place(plan), None) => (plan, true),
            (Op::Pack(_), Some(t)) => (t.plan, false),
            _ => return StationSurvey::new(),
        };
        work::clearance::cistern(plan, placing, |p| self.work_tile(p), |p| {
            work::loft::contact(grid, p, self.work_tile(p))
        })
    }

    pub(super) fn work_tile(&self, p: Vec3<i32>) -> Option<work::Tile> {
        self.works.get(&address(p))?.tile(p)
    }

    pub(super) fn yard_edits(&self, y: common::orun::crew::Yard) -> impl Iterator<Item = Edit> + '_ {
        use common::orun::crew::{HEIGHT, RADIUS};
        let extent = Vec3::new(RADIUS, RADIUS, HEIGHT);
        let (lo, bottom) = address(y.source - extent);
        let (hi, top) = address(y.source + extent);
        (lo.x..=hi.x)
            .flat_map(move |x| (lo.y..=hi.y).map(move |v| Vec2::new(x, v)))
            .flat_map(move |key| (bottom..=top).filter_map(move |band| self.works.get(&(key, band))))
            .flat_map(Patch::edits)
            .filter(move |e| y.contains(e.pos))
    }

    pub(super) fn work_clock(&self, p: Vec3<i32>) -> Option<work::Cycle> {
        self.works.get(&address(p))?.cycle(p)
    }

    pub(super) fn drawing_denial(
        &self, op: work::plan::Request, grid: &TerrainGrid, feet: Vec3<f32>,
    ) -> Option<Outcome> {
        use work::plan::{Request, Site, Sheet};
        let here = |p: Vec3<i32>| self.works.get(&address(p))?.tile(p);
        let eye = feet + Vec3::unit_z();
        let near = |p: Vec3<i32>| {
            let target = p.as_::<f32>() + Vec3::broadcast(0.5);
            self.coverage.includes(p) && eye.distance(target) <= common::orun::REACH
        };
        let (sheet, site) = match op {
            Request::Lift => return None,
            Request::Trace {first, last} => {
                if !near(first) || !near(last) { return Some(Outcome::OutOfReach); }
                let sheet = match Sheet::trace(self.host, first, last, here) {
                    Ok(s) => s,
                    Err(reason) => return Some(reason),
                };
                (sheet, Site {anchor: first, turn: 0})
            },
            Request::Pin(site) | Request::Span { site, .. } | Request::Landing { site, .. } => {
                if !near(site.anchor) {return Some(Outcome::OutOfReach);}
                match Sheet::project(self.state.joinery.drawing, self.host, op) {
                    Ok(sheet) => (sheet, site),
                    Err(reason) => return Some(reason),
                }
            },
        };
        for edit in sheet.edits(site) {
            let p = edit.pos;
            if !self.coverage.includes(p) { return Some(Outcome::OutOfReach); }
            if self.checks.iter().any(|c| c.covers(p))
                || self.state.tank.is_some_and(|t| t.plan.holds(p))
            {
                return Some(Outcome::Protected);
            }
            if !grid.contains_key_real(p.xy().wpos_to_cpos()) {return Some(Outcome::Obstructed);}
            if matches!(op, Request::Trace { .. }) && grid.get(p).ok() != Some(&edit.tile.block()) {
                return Some(Outcome::Stale);
            }
        }
        None
    }

    pub(super) fn production_denial(
        &self, req: work::orders::Request, grid: &TerrainGrid, feet: Vec3<f32>,
    ) -> Option<Outcome> {
        let cycle = self.work_clock(req.pos);
        req.check(grid, feet, cycle, |p| self.works.get(&address(p))?.tile(p),
            |p| self.checks.iter().any(|c| c.covers(p))).err()
    }

    pub(super) fn refit_denial(
        &self, actor: common::uuid::Uuid, op: work::Refit, grid: &TerrainGrid,
        feet: Vec3<f32>, keepers: &[Vec3<f32>],
    ) -> Option<Outcome> {
        if actor != self.host && !self.home.as_ref().and_then(|h| h.workshop(actor))
            .is_some_and(|w| op.permits(w))
        {
            return Some(Outcome::HostOnly);
        }
        if op.reserved(self.state) { return Some(Outcome::Reserved); }
        if let Err(reason) = op.check(
            grid, feet, work::Bill::available(self.state, self.builder.is_some()),
            self.work_clock(op.edit.pos), |p| self.work_tile(p),
            |p| self.checks.iter().any(|c| c.covers(p)),
        ) { return Some(reason); }
        self.occupancy_denial(op.edit, grid, keepers)
    }

    pub(super) fn work_denial(
        &self,
        edit: Edit,
        grid: &TerrainGrid,
        feet: Vec3<f32>,
        keepers: &[Vec3<f32>],
    ) -> Option<Outcome> {
        if self.state.yard.is_some_and(|y| y.held(edit.pos)) {
            return Some(Outcome::Reserved);
        }
        self.placement_denial(edit, grid, feet, keepers, work::Bill::available(self.state, self.builder.is_some()))
    }

    pub(super) fn placement_denial(
        &self,
        edit: Edit,
        grid: &TerrainGrid,
        feet: Vec3<f32>,
        keepers: &[Vec3<f32>],
        stock: work::Bill,
    ) -> Option<Outcome> {
        if self.state.tank.is_some_and(|t| t.plan.holds(edit.pos)) {
            return Some(Outcome::Reserved);
        }
        if let Err(reason) = edit.check(
            grid,
            feet,
            stock,
            self.works.get(&address(edit.pos)).and_then(|patch| patch.cycle(edit.pos)),
            |p| self.works.get(&address(p))?.tile(p),
            |p| self.checks.iter().any(|c| c.covers(p)),
        ) {
            return Some(reason);
        }
        self.occupancy_denial(edit, grid, keepers)
    }

    fn occupancy_denial(&self, edit: Edit, grid: &TerrainGrid, keepers: &[Vec3<f32>]) -> Option<Outcome> {
        // The builder also needs an exit after its final tap. The player
        // list only covers keepers, including when placing by hand.
        for actor in keepers.iter().copied()
            .chain(self.state.yard.map(|y| common::orun::crew::centre(y.feet)))
            .chain(self.dew.filter(|_| !self.fleet.carrier_away()).map(|d| d.pos))
            .chain(self.dew.and_then(|d| d.family?.child).map(|y| y.pos))
        {
            if work::occupied(edit.pos, actor) {
                return Some(Outcome::WorkOccupied);
            }
            if blocks_exit(grid, actor, edit) {
                return Some(Outcome::NoExit);
            }
        }
        None
    }
}

fn blocks_exit(grid: &TerrainGrid, feet: Vec3<f32>, edit: Edit) -> bool {
    work::blocks_exit(grid, feet, edit.pos, |p| {
        (p == edit.pos).then(|| edit.tile.block())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::{
        orun::{self, work::Tile},
        terrain::{Block, MapSizeLg},
    };
    use std::sync::Arc;

    #[test]
    fn place_a_tile_beside_a_pier_but_never_through_a_solid_wall() {
        let mut grid = TerrainGrid::new(
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(0)),
        ).unwrap();
        let p = orun::world(Vec2::new(124, 386)).with_z(orun::SEA + 24);
        let key = p.xy().wpos_to_cpos();
        grid.insert(key, Arc::new(world::orun::generate(key, Default::default()).unwrap()));
        let up = Vec3::unit_z();
        let east = Vec3::unit_x();
        let roof = Edit { pos: p + up * 2, tile: Tile::Roof };
        grid.set(p, Tile::Footing.block()).unwrap();
        grid.set(p + up, Tile::Pier.block()).unwrap();
        let fit = |world: &TerrainGrid, at| {
            roof.check(world, orun::crew::centre(at), work::Bill::new(0,0,0,1), None,
                |q| (q == p + up).then_some(Tile::Pier), |_| false)
        };
        assert_eq!(fit(&grid, p + east), Ok(()));
        for z in 0..=2 {
            grid.set(p + east + up * z, Tile::Post.block()).unwrap();
        }
        assert_eq!(fit(&grid, p + east * 2), Err(Outcome::Obstructed));
    }

    #[test]
    fn protect_the_last_doorway_but_allow_an_alternate_exit() {
        let mut grid = TerrainGrid::new(
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(0)),
        )
        .unwrap();
        let feet = orun::feet(Vec3::new(119, 381, 24));
        let start = feet.map(|v| v.floor() as i32);
        let key = start.xy().wpos_to_cpos();
        let chunk = world::orun::generate(key, Default::default()).unwrap();
        grid.insert(key, Arc::new(chunk));
        let east = Vec3::unit_x();
        let up = Vec3::unit_z();
        for d in [east, -east, Vec3::unit_y(), -Vec3::unit_y()] {
            for z in 0..3 {
                if d != east || z == 2 {
                    grid.set(start + d + up * z, Tile::Footing.block()).unwrap();
                }
            }
        }
        let edit = Edit {
            pos: start + east,
            tile: Tile::Fill,
        };
        assert!(blocks_exit(&grid, feet, edit));
        for z in 0..2 {
            grid.set(start - east + up * z, Block::empty()).unwrap();
        }
        assert!(!blocks_exit(&grid, feet, edit));
        assert_eq!(edit.check(&grid, feet, work::Bill::new(1, 0, 0, 0), None, |_| None, |_| false), Ok(()));
        assert_eq!(
            edit.check(&grid, feet, work::Bill::new(1, 0, 0, 0), None, |_| None, |_| true),
            Err(Outcome::Protected)
        );
        let under = Edit {
            pos: start - up,
            tile: Tile::Cut,
        };
        assert_eq!(
            under.check(&grid, feet, work::Bill::new(0, 0, 0, 0), None, |_| None, |_| false),
            Err(Outcome::WorkOccupied)
        );
        let hidden = Edit {
            pos: start + Vec3::unit_y() * 2 - up,
            tile: Tile::Cut,
        };
        assert_eq!(
            hidden.check(&grid, feet, work::Bill::new(0, 0, 0, 0), None, |_| None, |_| false),
            Err(Outcome::Obstructed)
        );
        let far = Edit {
            pos: start + east * 8,
            tile: Tile::Fill,
        };
        assert_eq!(
            far.check(&grid, feet, work::Bill::new(1, 0, 0, 0), None, |_| None, |_| false),
            Err(Outcome::OutOfReach)
        );
        assert!(work::reserved(Vec3::broadcast(i32::MIN)));
    }
}

// Native movement may bring a previously hidden edit into view without
// changing any world or parcel revision. Re-entering a window always gets
// a complete band. A stationary observer only checks this tick's changes.
impl super::Published {
    pub(super) fn send_work(
        &mut self,
        patches: &super::HashMap<Band, Patch>,
        changed: &super::HashSet<Band>,
        window: (Vec2<i32>, u32),
        mut send: impl FnMut(&Patch) -> bool,
    ) -> bool {
        let (center, range) = window;
        let visible = |&(key, _): &Band| {
            key.x.abs_diff(center.x) <= range && key.y.abs_diff(center.y) <= range
        };
        if self.state.is_none() {
            // OrunChecks just reset the client's verification records.
            self.bands.clear();
            self.window = None;
        }
        let moved = self.window != Some(window);
        if moved {
            self.bands.retain(|key, _| visible(key));
        }
        let mut deliver = |key: &Band| {
            if !visible(key) {
                return true;
            }
            let patch = &patches[key];
            if self.bands.get(key) != Some(&patch.sequence) {
                if !send(patch) {
                    return false;
                }
                self.bands.insert(*key, patch.sequence);
            }
            true
        };
        let ok = if moved {
            patches.keys().all(&mut deliver)
        } else {
            changed.iter().all(&mut deliver)
        };
        self.window = ok.then_some(window);
        ok
    }
}
