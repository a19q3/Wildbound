//! Only the published Orun overlay can change the protected channel.
//! Validate unloaded reaches from the pinned package once at room startup.
//! Before committing a gate movement, also check every loaded reach against
//! the actual collision volume, including the bed and both supporting banks.
use common::{
    orun,
    terrain::{Block, CoordinateConversions, TerrainChunk, TerrainGrid},
    vol::ReadVol,
};
use std::collections::HashMap;
use vek::{Vec2, Vec3};
use world::orun::{self as district, Overlay, audit, water};

type ChunkSamples = Vec<(Vec2<i32>, Vec<(Vec3<i32>, Block)>)>;

pub struct Channel([ChunkSamples; 2]);

impl Channel {
    pub fn new() -> Result<Self, String> {
        let mut samples = Self(Default::default());
        for diverted in [false, true] {
            let overlay = Overlay {
                diverted,
                ..Default::default()
            };
            let mut chunks = HashMap::<Vec2<i32>, TerrainChunk>::new();
            let mut observed = HashMap::new();
            audit::channel(diverted, |pos| {
                let key = pos.xy().wpos_to_cpos();
                let chunk = chunks.entry(key).or_insert_with(|| {
                    district::generate(key, overlay).expect("channel in district")
                });
                let block = chunk
                    .get(pos - key.cpos_to_wpos().with_z(0))
                    .ok()
                    .copied()?;
                observed.insert(pos, block);
                Some(block)
            })
            .map_err(|e| format!("Invalid spring reach {e:?}"))?;
            for &key in water::keys() {
                observed.extend(water::updates(key, diverted));
            }
            let mut by_key = HashMap::<_, Vec<_>>::new();
            for (p, block) in observed {
                by_key
                    .entry(p.xy().wpos_to_cpos())
                    .or_default()
                    .push((p, block));
            }
            samples.0[usize::from(diverted)] = by_key.into_iter().collect();
        }
        Ok(samples)
    }

    pub fn matches(&self, terrain: &TerrainGrid, open: bool) -> bool {
        self.0[usize::from(open)].iter().all(|(key, cells)| {
            let Some(chunk) = terrain.get_key_real(*key) else {
                return true;
            };
            let origin = key.cpos_to_wpos().with_z(0);
            cells
                .iter()
                .all(|(p, b)| chunk.get(*p - origin).ok() == Some(b))
        })
    }

    pub fn reachable(&self, terrain: &TerrainGrid, eye: Vec3<f32>, open: bool) -> bool {
        let board = water::native(water::BOARD);
        let mut first = None;
        let (_, hit) = terrain
            .ray(eye, orun::board())
            .for_each(|b, p| {
                if b.is_solid() {
                    first = Some(p)
                }
            })
            .until(Block::is_solid)
            .cast();
        first == Some(board)
            && matches!(hit,Ok(Some(b)) if *b==water::handle(open))
            && self.matches(terrain, open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::{
        terrain::{BlockKind, MapSizeLg},
        vol::WriteVol,
    };
    use std::sync::Arc;
    use vek::Rgb;

    #[test]
    fn gate_uses_live_collision_and_safe_unloaded_reaches() {
        let channel = Channel::new().unwrap();
        let key = water::native(water::BOARD).xy().wpos_to_cpos();
        let fallback = Arc::new(district::generate(key, Overlay::default()).unwrap());
        let mut grid =
            TerrainGrid::new(MapSizeLg::new(Vec2::new(7, 7)).unwrap(), fallback).unwrap();
        let eye = orun::feet(orun::SITES[3].1) + Vec3::unit_z();
        assert!(!channel.reachable(&grid, eye, false));
        for x in [key.x - 1, key.x] {
            let k = Vec2::new(x, key.y);
            grid.insert(
                k,
                Arc::new(district::generate(k, Overlay::default()).unwrap()),
            );
        }
        assert!(channel.reachable(&grid, eye, false));
        let wall = Block::new(BlockKind::Rock, Rgb::new(91, 77, 60));
        let obstacle = water::native(water::BOARD) - Vec3::unit_x();
        let old = grid.set(obstacle, wall).unwrap();
        assert!(!channel.reachable(&grid, eye, false));
        grid.set(obstacle, old).unwrap();
        let outlet = *water::channel().last().unwrap();
        let distant = outlet.xy().wpos_to_cpos();
        grid.insert(
            distant,
            Arc::new(district::generate(distant, Overlay::default()).unwrap()),
        );
        assert!(channel.reachable(&grid, eye, false));
        let old = grid.set(outlet, wall).unwrap();
        assert!(!channel.reachable(&grid, eye, false));
        grid.set(outlet, old).unwrap();
        for &k in water::keys() {
            if grid.contains_key_real(k) {
                for (pos, b) in water::updates(k, true) {
                    grid.set(pos, b).unwrap();
                }
            }
        }
        assert!(channel.matches(&grid, true));
        assert!(!channel.matches(&grid, false));
        assert!(channel.reachable(&grid, eye, true));
    }
}
