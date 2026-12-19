//! A verification record covers four vertical layers of one native chunk.
//! At most 4096 cells, including excavated air. It never installs terrain.
use common::{
    orun::work::{Cycle, Edit, Tile, reserved},
    terrain::{CoordinateConversions, TerrainChunk},
    vol::ReadVol,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vek::{Vec2, Vec3};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Patch {
    pub key: Vec2<i32>,
    pub band: i32,
    pub revision: i64,
    /// Monotone in this native chunk band between full check manifests.
    pub sequence: u64,
    cells: Vec<Edit>,
    cycles: std::collections::BTreeMap<[i32; 3], Cycle>,
    digest: [u8; 32],
}

impl Patch {
    pub fn new(edit: Edit, revision: i64) -> Self {
        let mut patch = Self {
            key: edit.pos.xy().wpos_to_cpos(),
            band: edit.pos.z.div_euclid(4),
            revision,
            sequence: 1,
            cells: vec![edit],
            cycles: Default::default(),
            digest: [0; 32],
        };
        patch.digest = patch.expected();
        patch
    }

    pub fn edits(&self) -> impl Iterator<Item = Edit> + '_ { self.cells.iter().copied() }

    fn search(&self, pos: Vec3<i32>) -> Result<usize, usize> {
        self.cells
            .binary_search_by_key(&pos.into_array(), |e| e.pos.into_array())
    }

    pub fn tile(&self, pos: Vec3<i32>) -> Option<Tile> {
        self.search(pos).ok().map(|i| self.cells[i].tile)
    }

    pub fn cycle(&self, pos: Vec3<i32>) -> Option<Cycle> {
        self.cycles.get(&pos.into_array()).copied()
    }

    pub fn update_cycle(&mut self, pos: Vec3<i32>, cycle: Cycle, revision: i64) {
        self.cycles.insert(pos.into_array(), cycle);
        self.sequence += 1;
        self.revision = self.revision.max(revision);
        self.digest = self.expected();
    }

    pub fn set(&mut self, edit: Edit, revision: i64) {
        self.cycles.remove(&edit.pos.into_array());
        assert_eq!(edit.pos.xy().wpos_to_cpos(), self.key);
        assert_eq!(edit.pos.z.div_euclid(4), self.band);
        match self.search(edit.pos) {
            Ok(i) => self.cells[i] = edit,
            Err(i) => self.cells.insert(i, edit),
        }
        self.sequence += 1;
        self.revision = self.revision.max(revision);
        self.digest = self.expected();
    }

    fn hash(&self, mut value: impl FnMut(Edit) -> Option<u32>) -> Option<[u8; 32]> {
        let mut h = Sha256::new();
        h.update(self.revision.to_le_bytes());
        h.update(self.sequence.to_le_bytes());
        for edit in self.edits() {
            for v in edit.pos.into_array() {
                h.update(v.to_le_bytes());
            }
            h.update(value(edit)?.to_le_bytes());
        }
        for (pos, cycle) in &self.cycles {
            for v in pos {
                h.update(v.to_le_bytes());
            }
            h.update(cycle.at.to_le_bytes());
            h.update(cycle.units.to_le_bytes());
            h.update([
                cycle.sheltered as u8,
                cycle.fire.map_or(0, |f| f as u8),
                cycle.blocked as u8,
                cycle.mill.unwrap_or(u8::MAX),
            ]);
            if let Some(order) = cycle.order {
                h.update([
                    1,
                    order.product as u8,
                    order.mode as u8,
                    order.ready,
                    order.running as u8,
                    order.rush as u8,
                    order.shuttered as u8,
                    order.spray as u8,
                ]);
                h.update(order.turn.to_le_bytes());
                if let Some((actor, plot)) = order.requested_by {
                    h.update([1, plot.timber as u8]);
                    h.update(actor.as_bytes());
                    h.update(plot.east.to_le_bytes());
                    h.update(plot.south.to_le_bytes());
                    h.update(plot.level.to_le_bytes());
                } else {
                    h.update([0]);
                }
            } else {
                h.update([0]);
            }
        }
        Some(h.finalize().into())
    }

    fn expected(&self) -> [u8; 32] { self.hash(|edit| Some(edit.tile.block().to_u32())).unwrap() }

    pub fn valid(&self) -> bool {
        self.revision > 0 && self.sequence > 0
            && (1..=4096).contains(&self.cells.len())
            && self
                .cells
                .windows(2)
                .all(|w| w[0].pos.into_array() < w[1].pos.into_array())
            && self.edits().all(|e| {
                !reserved(e.pos)
                    && e.pos.xy().wpos_to_cpos() == self.key
                    && e.pos.z.div_euclid(4) == self.band
            })
            && self
                .cycles
                .iter()
                .all(|(pos, c)| self.tile((*pos).into()).is_some_and(|t| c.valid(t)))
            && self.expected() == self.digest
    }

    pub fn matches(&self, chunk: &TerrainChunk) -> bool { self.under(chunk, None) }

    // A fitted tank can occupy excavated air. Check its own overlay
    // separately and retain the excavation digest for dismantling.
    pub fn under(&self, chunk: &TerrainChunk, tank: Option<common::orun::tank::Tank>) -> bool {
        let origin = self.key.cpos_to_wpos().with_z(0);
        self.hash(|e| {
            if e.tile == Tile::Cut && tank.is_some_and(|t| t.plan.contains(e.pos)) {
                Some(Tile::Cut.block().to_u32())
            } else {
                Some(chunk.get(e.pos - origin).ok()?.to_u32())
            }
        }) == Some(self.digest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::orun;

    #[test]
    fn an_order_and_its_rack_are_verified_even_when_the_block_never_changes() {
        use orun::work::{
            Bill,
            orders::{Action, Mode, Product, Request},
        };
        let order = Request {
            pos: orun::world(Vec2::new(124, 383)).with_z(24),
            product: Product::Copper,
            action: Action::KeepFour,
        };
        let mut patch = Patch::new(order.site(), 3);
        let (_, waiting) = order.apply(None, 0, false, Bill::default()).unwrap();
        let c = waiting.cycle.unwrap();
        patch.update_cycle(order.pos, c, 4);
        assert!(patch.valid());
        for action in 0..7 {
            let mut changed = patch.clone();
            let cycle = changed.cycles.get_mut(&order.pos.into_array()).unwrap();
            let state = cycle.order.as_mut().unwrap();
            match action {
                0 => state.mode = Mode::Two,
                1 => state.ready = 2,
                2 => state.product = Product::Charcoal,
                3 => state.rush = true,
                4 => state.turn += 1,
                5 => state.requested_by = Some((common::uuid::Uuid::from_u128(7),
                    orun::work::Workshop {east:124,south:383,level:24,timber:true})),
                _ => cycle.order = None,
            }
            assert!(cycle.valid(Tile::Kiln));
            assert!(!changed.valid());
        }
    }

    #[test]
    fn a_metered_wheel_cannot_be_added_or_turned_on_a_received_clock() {
        let edit = Edit { pos: orun::world(Vec2::new(124, 386)).with_z(orun::SEA + 24), tile: Tile::Bench };
        let mut patch = Patch::new(edit, 1);
        let mut cut = Cycle::start(Tile::Bench, 1, true);
        cut.mill = Some(2);
        patch.update_cycle(edit.pos, cut, 2);
        assert!(patch.valid());
        for turn in [None, Some(0), Some(3)] {
            let mut altered = patch.clone();
            altered.cycles.get_mut(&edit.pos.into_array()).unwrap().mill = turn;
            assert!(!altered.valid());
        }
    }

    #[test]
    fn rack_spray_and_slats_are_verified_without_a_terrain_edit() {
        use orun::work::{Bill, orders::{Request, Action, Product}};
        let req = Request {
            pos: orun::world(Vec2::new(124, 385)).with_z(25),
            product: Product::Cord,
            action: Action::MakeTwo,
        };
        let mut patch = Patch::new(req.site(), 1);
        let c = req.apply(None, 1, true, Bill::default()).unwrap().1.cycle.unwrap();
        patch.update_cycle(req.pos, c, 2);
        assert!(patch.valid());
        for closed in [false, true] {
            let mut tampered = patch.clone();
            let cycle = tampered.cycles.get_mut(&req.pos.into_array()).unwrap();
            let o = cycle.order.as_mut().unwrap();
            o.shuttered = closed;
            o.spray = !closed;
            assert!(cycle.valid(Tile::DryingRack));
            assert!(!tampered.valid());
        }
    }

    #[test]
    fn digest_covers_position_material_and_revision_in_any_load_order() {
        let a = Edit {
            pos: orun::world(Vec2::new(124, 383)).with_z(-1),
            tile: Tile::Fill,
        };
        let b = Edit {
            pos: a.pos - Vec3::unit_x(),
            tile: Tile::Footing,
        };
        let mut patch = Patch::new(a, 5);
        patch.set(b, 3);
        assert_eq!(patch.band, -1);
        assert!(patch.valid());
        let mut other = Patch::new(b, 3);
        other.set(a, 5);
        assert_eq!(patch.digest, other.digest);
        for field in 0..6 {
            let mut changed = patch.clone();
            match field {
                0 => changed.revision += 1,
                1 => changed.cells[0].pos.x -= 1,
                2 => changed.cells[0].tile = Tile::Cut,
                3 => changed.band = 0,
                4 => changed.sequence += 1,
                _ => changed.cells.swap(0, 1),
            }
            assert!(!changed.valid());
        }
        patch.set(
            Edit {
                tile: Tile::Cut,
                ..a
            },
            6,
        );
        assert_eq!(patch.tile(a.pos), Some(Tile::Cut));
        assert_eq!(patch.edits().count(), 2);
        assert!(patch.valid());
    }
}
