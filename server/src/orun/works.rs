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

fn address(pos: Vec3<i32>) -> (Vec2<i32>, i32) { (pos.xy().wpos_to_cpos(), pos.z.div_euclid(4)) }

pub(super) type BenchSurvey = std::collections::HashMap<Vec3<i32>, bool>;

impl Session {
    pub(super) fn put_work(&mut self, edit: Edit, revision: i64, state: Option<&State>) {
        let key = address(edit.pos);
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
    pub(super) fn survey_benches(&self, edit: Edit, grid: &TerrainGrid) -> BenchSurvey {
        use work::Tile;
        let at = |v| self.works.get(&address(v)).and_then(|p| p.tile(v));
        let after = |v: Vec3<i32>| {
            if v == edit.pos { return Some(edit.tile); }
            if let Some(t @ (Tile::Roof | Tile::Panel)) = at(v) { return Some(t); }
            if grid.contains_key_real(v.xy().wpos_to_cpos())
                && grid.get(v).is_ok_and(|b| !b.is_solid() && !b.kind().is_liquid())
            {
                None
            } else {
                Some(Tile::Fill)
            }
        };
        let mut survey = BenchSurvey::new();
        for dz in 0..=2 {
            let base = edit.pos - Vec3::unit_z() * dz;
            for dir in [Vec3::unit_x(), Vec3::unit_y()] {
                for d in -2..=2 {
                    if (d == 0 && dir == Vec3::unit_y()) || (dz == 2 && d != 0) { continue; }
                    let p = base + dir * d;
                    if at(p) == Some(Tile::Bench) {
                        survey.insert(p, work::sheltered(p, after));
                    }
                }
            }
        }
        survey
    }

    pub(super) fn work_clock(&self, p: Vec3<i32>) -> Option<work::Cycle> {
        self.works.get(&address(p))?.cycle(p)
    }

    pub(super) fn production_denial(
        &self, req: work::orders::Request, grid: &TerrainGrid, feet: Vec3<f32>,
    ) -> Option<Outcome> {
        let cycle = self.work_clock(req.pos);
        req.check(grid, feet, cycle, |p| self.works.get(&address(p))?.tile(p),
            |p| self.checks.iter().any(|c| c.covers(p))).err()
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
        self.footing_denial(edit, grid, feet, keepers, self.state.fill)
    }

    pub(super) fn footing_denial(
        &self,
        edit: Edit,
        grid: &TerrainGrid,
        feet: Vec3<f32>,
        keepers: &[Vec3<f32>],
        fill: i64,
    ) -> Option<Outcome> {
        if self.state.tank.is_some_and(|t| t.plan.holds(edit.pos)) {
            return Some(Outcome::Reserved);
        }
        if let Err(reason) = edit.check(
            grid,
            feet,
            work::Bill::available(common::orun::Snapshot { fill, ..self.state }, self.builder.is_some()),
            self.works.get(&address(edit.pos)).and_then(|patch| patch.cycle(edit.pos)),
            |p| self.works.get(&address(p))?.tile(p),
            |p| self.checks.iter().any(|c| c.covers(p)),
        ) {
            return Some(reason);
        }
        // The builder also needs an exit after its final tap. The player
        // list only covers keepers, including when placing by hand.
        for actor in keepers.iter().copied()
            .chain(self.state.yard.map(|y| common::orun::crew::centre(y.feet)))
            .chain(self.dew.map(|d| d.pos))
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
