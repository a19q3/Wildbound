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
use std::collections::{HashSet, VecDeque};
use vek::{Vec2, Vec3};

fn address(pos: Vec3<i32>) -> (Vec2<i32>, i32) { (pos.xy().wpos_to_cpos(), pos.z.div_euclid(4)) }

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

    pub(super) fn footing_denial(&self, edit: Edit, grid: &TerrainGrid, feet: Vec3<f32>,
        keepers: &[Vec3<f32>], fill: i64) -> Option<Outcome> {
        if let Err(reason) = edit.check(
            grid,
            feet,
            fill,
            self.state.logs - i64::from(self.builder.is_some()),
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

// Compare walkable escapes before and after a change. Limit the search to
// the work site. Missing chunks, liquids and head-high ledges are not exits.
fn blocks_exit(grid: &TerrainGrid, feet: Vec3<f32>, edit: Edit) -> bool {
    const RADIUS: i32 = 12;
    if !feet.distance(edit.target()).is_finite() || feet.distance(edit.target()) >= RADIUS as f32 {
        return false;
    }
    let start = (feet + Vec3::unit_z() * 0.05).map(|v| v.floor() as i32);
    let pass = |changed: bool| {
        let read = |p: Vec3<i32>| {
            if changed && edit.pos == p {
                return Some(edit.tile.block());
            }
            if !grid.contains_key_real(p.xy().wpos_to_cpos()) {
                return None;
            }
            grid.get(p).ok().copied()
        };
        let up = Vec3::unit_z();
        let free = |p| read(p).is_some_and(|b| !b.is_solid() && !b.kind().is_liquid());
        let stands = |p| free(p) && free(p + up) && read(p - up).is_some_and(|b| b.is_solid());
        if !stands(start) {
            return false;
        }
        let mut queue = VecDeque::from([start]);
        let mut seen = HashSet::from([start]);
        while let Some(p) = queue.pop_front() {
            let delta = (p - edit.pos).map(i32::abs);
            if delta.x.max(delta.y).max(delta.z) >= RADIUS {
                return true;
            }
            for d in [
                Vec3::unit_x(),
                -Vec3::unit_x(),
                Vec3::unit_y(),
                -Vec3::unit_y(),
            ] {
                for rise in [0, 1, -1] {
                    let q = p + d + up * rise;
                    if !seen.contains(&q)
                        && stands(q)
                        && (rise == 0 || free(if rise > 0 { p } else { q } + up * 2))
                    {
                        seen.insert(q);
                        queue.push_back(q);
                    }
                }
            }
        }
        false
    };
    !pass(true) && pass(false)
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
        assert_eq!(edit.check(&grid, feet, 1, 0, |_| None, |_| false), Ok(()));
        assert_eq!(
            edit.check(&grid, feet, 1, 0, |_| None, |_| true),
            Err(Outcome::Protected)
        );
        let under = Edit {
            pos: start - up,
            tile: Tile::Cut,
        };
        assert_eq!(
            under.check(&grid, feet, 0, 0, |_| None, |_| false),
            Err(Outcome::WorkOccupied)
        );
        let hidden = Edit {
            pos: start + Vec3::unit_y() * 2 - up,
            tile: Tile::Cut,
        };
        assert_eq!(
            hidden.check(&grid, feet, 0, 0, |_| None, |_| false),
            Err(Outcome::Obstructed)
        );
        let far = Edit {
            pos: start + east * 8,
            tile: Tile::Fill,
        };
        assert_eq!(
            far.check(&grid, feet, 1, 0, |_| None, |_| false),
            Err(Outcome::OutOfReach)
        );
        assert!(work::reserved(Vec3::broadcast(i32::MIN)));
    }
}
