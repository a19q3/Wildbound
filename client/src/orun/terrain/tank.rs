//! A room snapshot describes the complete 16-cell recipe. Derive the
//! expected per-chunk digests locally without writing to the terrain grid.
use super::{Probe, Snapshot, TerrainChunk, TerrainSync, Watch};
use common::{
    terrain::{Block, CoordinateConversions},
    vol::ReadVol,
};
use sha2::{Digest, Sha256};
use vek::{Vec2, Vec3};

pub(super) struct Band {
    pub key: Vec2<i32>,
    pub revision: i64,
    pub retired: bool,
    cells: Vec<Vec3<i32>>,
    expected: [u8; 32],
}

impl Band {
    fn digest(&self, read: impl Fn(Vec3<i32>) -> Option<Block>) -> Option<[u8; 32]> {
        let mut sha = Sha256::new();
        sha.update(self.revision.to_le_bytes());
        for &p in &self.cells {
            for v in p.into_array() {
                sha.update(v.to_le_bytes());
            }
            sha.update(read(p)?.to_u32().to_le_bytes());
        }
        Some(sha.finalize().into())
    }

    pub(super) fn matches(&self, chunk: &TerrainChunk) -> bool {
        let origin = self.key.cpos_to_wpos().with_z(0);
        self.digest(|p| chunk.get(p - origin).ok().copied()) == Some(self.expected)
    }
}

impl TerrainSync {
    pub(super) fn observe_tank(&mut self, state: &Snapshot) {
        if self.tank == state.tank {
            return;
        }
        self.watches
            .retain(|w| !matches!(&w.check, Probe::Basin(_)));
        for w in &mut self.watches {
            if matches!(w.check, Probe::Work(_)) {
                w.chunk = Default::default();
            }
        }
        let previous = self.tank;
        self.tank = state.tank;
        for (t, retired) in [(previous, true), (self.tank, false)] {
            let Some(t) = t.filter(|t| t.valid()) else {
                continue;
            };
            for key in t.plan.keys() {
                let cells = t
                    .blocks()
                    .filter_map(|(p, _)| {
                        (p.xy().wpos_to_cpos() == key
                            && !(retired && self.tank.is_some_and(|new| new.plan.contains(p))))
                        .then_some(p)
                    })
                    .collect::<Vec<_>>();
                if cells.is_empty() {
                    continue;
                }
                let mut band = Band {
                    key,
                    revision: state.revision,
                    retired,
                    cells,
                    expected: [0; 32],
                };
                band.expected = band
                    .digest(|p| {
                        if retired {
                            Some(self.tile(p).map_or(Block::empty(), |t| t.block()))
                        } else {
                            t.blocks().find(|(q, _)| *q == p).map(|(_, b)| b)
                        }
                    })
                    .unwrap();
                self.watches.push(Watch::watch(Probe::Basin(band)));
            }
        }
    }
}
