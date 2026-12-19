//! One reusable copper fitting. Volumes count whole herb rows.
//! Coordinates are world cells. The outlet is the chalk origin.
mod line;
mod rain;
pub use rain::{Catchment, Rain};
use super::{Outcome, SEA, crew, jug, work, world};
use crate::{
    terrain::{Block, BlockKind, CoordinateConversions, TerrainGrid},
    uuid::Uuid,
    vol::ReadVol,
};
pub use line::{Line, Route};
use serde::{Deserialize, Serialize};
use vek::{Rgb, Vec2, Vec3};

pub type Cell = Vec3<i32>;
pub const RECIPE: u8 = 1;
pub const CAPACITY: u8 = 4;
pub use super::BEARING_LIMIT as BEARING;
pub const SOIL: i64 = 2;
pub const TIMBER: i64 = 1;

/// A flush copper socket leads to the two fixed inlets at the raised beds.
pub fn header() -> Cell { world(Vec2::new(121, 388)).with_z(SEA + jug::BED.z - 1) }
pub fn cap() -> Block { Block::new(BlockKind::Misc, Rgb::new(197, 113, 50)) }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub outlet: Cell,
    pub turn: u8,
    pub recipe: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    Place(Plan),
    Fetch(Uuid),
    Fill(Uuid),
    Water(Uuid),
    Drain(Uuid),
    Pack(Uuid),
}

impl Op {
    pub fn unit(self) -> Option<Uuid> {
        match self {
            Self::Place(_) => None,
            Self::Fetch(id)
            | Self::Fill(id)
            | Self::Water(id)
            | Self::Drain(id)
            | Self::Pack(id) => Some(id),
        }
    }

    pub fn digest(self, hash: &mut sha2::Sha256) {
        use sha2::Digest;
        let tag = match self {
            Self::Place(p) => {
                hash.update([0, p.recipe, p.turn]);
                for n in p.outlet.into_array() {
                    hash.update(n.to_le_bytes());
                }
                return;
            },
            Self::Fetch(_) => 1,
            Self::Fill(_) => 2,
            Self::Water(_) => 3,
            Self::Drain(_) => 4,
            Self::Pack(_) => 5,
        };
        hash.update([tag]);
        hash.update(self.unit().unwrap().as_bytes());
    }
}

impl Plan {
    pub fn new(outlet: Cell, turn: u8) -> Self {
        Self {
            outlet,
            turn,
            recipe: RECIPE,
        }
    }

    pub fn face(self) -> Cell {
        match self.turn {
            0 => -Cell::unit_y(),
            1 => Cell::unit_x(),
            2 => Cell::unit_y(),
            _ => -Cell::unit_x(),
        }
    }

    fn right(self) -> Cell {
        let f = self.face();
        Cell::new(-f.y, f.x, 0)
    }

    pub fn inlet(self) -> Cell { self.outlet + self.right() }

    /// The wheel sits one level below the outer corner beside the
    /// inlet. Its turning bay shares the clear approach, leaving the
    /// header outlet free for irrigation, even with a covered saw.
    pub fn saw(self) -> Cell { self.inlet() + self.right() + self.face() - Cell::unit_z() }

    pub fn approach(self) -> Cell { self.inlet() + self.face() }

    pub fn tap(self) -> Vec3<f32> {
        crew::centre(self.inlet()) + self.face().as_::<f32>() * 0.51 + Vec3::unit_z() * 0.72
    }

    pub fn cells(self) -> impl Iterator<Item = (Cell, i32, i32)> {
        (0..4).flat_map(move |d| {
            (-1..=2).map(move |x| (self.outlet + self.right() * x - self.face() * d, x, d))
        })
    }

    fn basin(x: i32, d: i32) -> bool { (0..2).contains(&x) && (1..3).contains(&d) }

    pub fn rim(self) -> impl Iterator<Item = Cell> {
        self.cells().filter_map(|(p, x, d)| (!Self::basin(x, d)).then_some(p))
    }

    pub fn valid(self) -> bool {
        self.recipe == RECIPE
            && self.turn < 4
            && work::in_bounds(self.outlet)
            && self.cells().all(|(p, _, _)| !work::reserved(p))
    }

    pub fn contains(self, p: Cell) -> bool {
        if !work::in_bounds(p) {
            return false;
        }
        let delta = p - self.outlet;
        delta.z == 0
            && (-1..=2).contains(&delta.dot(self.right()))
            && (0..4).contains(&delta.dot(-self.face()))
    }

    pub fn holds(self, p: Cell) -> bool {
        if !work::in_bounds(p) {
            return false;
        }
        let dz = p.z - self.outlet.z;
        (self.contains(p.with_z(self.outlet.z)) && (-1..=1).contains(&dz))
            || (p.xy() == self.approach().xy() && (-2..=1).contains(&dz))
    }

    pub fn keys(self) -> Vec<Vec2<i32>> {
        let mut v: Vec<_> = self
            .cells()
            .map(|(p, _, _)| p.xy().wpos_to_cpos())
            .collect();
        v.sort_by_key(|k| (k.x, k.y));
        v.dedup();
        v
    }

    /// The entire basin, bearing and access lane must belong to one timber grant.
    pub fn permitted(self, site: work::Workshop) -> bool {
        let inside = |pos| site.permits(work::Edit { pos, tile: work::Tile::Footing });
        site.timber && self.valid()
            && self.cells().all(|(p, _, _)| (-1..=1).all(|z| inside(p + Cell::unit_z() * z)))
            && (-2..=1).all(|z| site.covers(self.approach() + Cell::unit_z() * z))
    }

    pub fn connected(self) -> bool {
        let dock = self.outlet + self.face();
        dock.xy() == header().xy() && (0..=1).contains(&(dock.z - header().z - 1))
    }

    pub fn head(self) -> i32 { self.outlet.z + 1 - (SEA + jug::BED.z) }

    pub fn rows(self) -> i16 {
        if self.connected() {
            self.head().clamp(0, 2) as i16
        } else {
            0
        }
    }

    pub fn blocks_exit(self, grid: &TerrainGrid, feet: Vec3<f32>, placing: bool) -> bool {
        work::blocks_exit(grid, feet, self.outlet, |p| {
            self.contains(p).then(|| {
                if !placing {
                    Block::empty()
                } else if (1..=2).contains(&(self.outlet - p).dot(self.face()))
                    && (0..2).contains(&(p - self.outlet).dot(self.right()))
                {
                    Block::new(BlockKind::Water, Rgb::broadcast(0))
                } else {
                    cap()
                }
            })
        })
    }

    pub fn check(
        self,
        grid: &TerrainGrid,
        feet: Vec3<f32>,
        placing: bool,
        protected: impl Fn(Cell) -> bool,
        occupied: impl Fn(Cell) -> bool,
    ) -> Result<(), Outcome> {
        use Outcome::*;
        if !self.valid() {
            return Err(Protected);
        }
        let eye = feet + Vec3::unit_z();
        let target = if placing {
            crew::centre(self.outlet) + Vec3::unit_z() * 0.5
        } else {
            self.tap()
        };
        let range = eye.distance(target);
        if !range.is_finite() || range > super::REACH {
            return Err(OutOfReach);
        }
        let mut loaded = true;
        let (_, hit) = grid
            .ray(eye, target)
            .for_each(|_, p| loaded &= grid.contains_key_real(p.xy().wpos_to_cpos()))
            .until(Block::is_solid)
            .cast();
        if !loaded || !matches!(hit, Ok(None)) {
            return Err(Obstructed);
        }
        let read = |p: Cell| {
            grid.contains_key_real(p.xy().wpos_to_cpos())
                .then(|| grid.get(p).ok().copied())
                .flatten()
        };
        let up = Cell::unit_z();
        let free = |p| read(p).is_some_and(|b| !b.is_solid() && !b.kind().is_liquid());
        let solid = |p| read(p).is_some_and(|b| b.kind().is_filled());
        let a = self.approach();
        if placing && (-2..=1).any(|z| protected(a + up * z)) {
            return Err(Reserved);
        }
        if !(0..=1).any(|z| {
            let f = a - up * z;
            solid(f - up) && free(f) && free(f + up)
        }) {
            return Err(NoApproach);
        }
        for (p, _, _) in self.cells() {
            if protected(p) || protected(p - up) || protected(p + up) {
                return Err(Protected);
            }
            if work::occupied(p, feet) || occupied(p) {
                return Err(WorkOccupied);
            }
            if !solid(p - up) || read(p - up).is_some_and(|b| b.kind() == BlockKind::Wood) {
                return Err(Bearing);
            }
            if !free(p + up) {
                return Err(Bearing);
            }
            if placing && read(p) != Some(Block::empty()) {
                return Err(Obstructed);
            }
        }
        Ok(())
    }
}

/// The service can belongs to the kit. Water in transit is never a new
/// draw from the three emergency shallows or a portable inventory item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tank {
    pub id: Uuid,
    pub plan: Plan,
    pub braced: bool,
    pub water: u8,
    pub can: u8,
    pub lifted: u64,
    pub pumped: u64,
    pub rain: Rain,
    pub used: u64,
    pub drained: u64,
    pub spill: u64,
    pub fired: u64,
    pub milled: u64,
    pub line: Line,
}

impl Tank {
    pub fn new(id: Uuid, plan: Plan, braced: bool) -> Self {
        Self {
            id,
            plan,
            braced,
            water: 0,
            can: 0,
            lifted: 0,
            pumped: 0,
            rain: Rain::default(),
            used: 0,
            drained: 0,
            spill: 0,
            fired: 0,
            milled: 0,
            line: Line::Detached,
        }
    }

    pub fn valid(self) -> bool {
        !self.id.is_nil()
            && self.plan.valid()
            && self.line.valid(self.plan)
            && self.can <= 2
            && self.water <= self.limit()
            && self.water + self.can <= CAPACITY
            && self.rain.valid(self.plan)
            && u128::from(self.lifted) + u128::from(self.pumped) + u128::from(self.rain.caught)
                == u128::from(self.used)
                    + u128::from(self.fired)
                    + u128::from(self.milled)
                    + u128::from(self.spill)
                    + u128::from(self.drained)
                    + u128::from(self.water)
                    + u128::from(self.can)
    }

    pub fn limit(self) -> u8 { if self.braced { CAPACITY } else { BEARING - 2 } }

    pub fn load(self) -> u8 { (self.water + 2).div_ceil(if self.braced { 2 } else { 1 }) }

    pub fn rows(self) -> i16 {
        match self.line {
            Line::Joined { rows, .. } => i16::from(rows),
            _ => self.plan.rows(),
        }
    }

    pub fn pump_link(self) -> bool {
        self.plan.connected() || matches!(self.line, Line::Joined { open: 0, .. })
    }

    pub fn pump_space(self) -> u8 {
        if self.pump_link() {
            self.limit().saturating_sub(self.water + self.can)
        } else {
            0
        }
    }

    pub fn needs_pump(self) -> bool { self.pump_space() > 0 }

    pub fn store(&mut self, units: u8) {
        let total = self.water + units;
        self.water = total.min(self.limit());
        self.spill += u64::from(total - self.water);
    }

    pub fn release(&mut self, jug: &mut jug::Jug) -> u8 {
        let target = self.rows().min(jug::ROWS - jug.carried);
        let n = self.water.min((target - jug.watered).max(0) as u8);
        self.water -= n;
        self.used += u64::from(n);
        jug.watered += i16::from(n);
        n
    }

    pub fn blocks(self) -> impl Iterator<Item = (Cell, Block)> {
        self.plan.cells().map(move |(p, x, d)| {
            let paint = |k, color: [u8; 3]| Block::new(k, Rgb::from(color));
            let b = if Plan::basin(x, d) {
                if (d - 1) * 2 + x < i32::from(self.water) {
                    paint(BlockKind::Water, [0; 3])
                } else {
                    Block::empty()
                }
            } else if d == 0 && x == 0 {
                paint(
                    BlockKind::Misc,
                    if self.rows() > 0 {
                        [41, 152, 147]
                    } else {
                        [191, 104, 56]
                    },
                )
            } else if d == 0 && x == 1 {
                paint(
                    BlockKind::Misc,
                    if self.load() >= BEARING {
                        [230, 70, 35]
                    } else {
                        [230, 154, 66]
                    },
                )
            } else if (d == 0 || d == 3) && (x == -1 || x == 2) {
                paint(BlockKind::Misc, [136, 81, 52])
            } else {
                paint(
                    BlockKind::Wood,
                    if (x + d) % 2 == 0 {
                        [137, 88, 53]
                    } else {
                        [163, 109, 63]
                    },
                )
            };
            (p, b)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotated_footprints_keep_the_port_and_service_lane_separate() {
        let outlet = world(Vec2::new(127, 384)).with_z(SEA + 24);
        for turn in 0..4 {
            let plan = Plan::new(outlet, turn);
            assert!(plan.valid());
            let cells: std::collections::HashSet<_> = plan.cells().map(|(p, _, _)| p).collect();
            assert_eq!(cells.len(), 16);
            assert!(cells.contains(&plan.inlet()));
            assert!(!cells.contains(&plan.approach()));
            assert!(plan.holds(plan.approach()));
            assert!(
                cells
                    .iter()
                    .all(|&p| plan.contains(p) && plan.holds(p - Cell::unit_z()))
            );
            assert!(!plan.connected());
        }
        assert!(!Plan::new(outlet, 4).valid());
        assert!(!Plan::new(Cell::broadcast(i32::MAX), 0).valid());
    }

    #[test]
    fn the_shared_header_keeps_its_protected_service_lane() {
        let plan = Plan::new(header() + Cell::unit_y() + Cell::unit_z(), 0);
        let site = work::Workshop { east: 124, south: 385, level: 24, timber: true };
        assert!(plan.connected() && plan.permitted(site));
        assert!(work::reserved(plan.approach()));
        assert!(!site.permits(work::Edit { pos: plan.approach(), tile: work::Tile::Fill }));
        assert!(!plan.permitted(work::Workshop { timber: false, ..site }));
        assert!(!plan.permitted(work::Workshop { south: 382, ..site }));
    }

    #[test]
    fn each_accepted_unit_has_exactly_one_destination() {
        let low = Plan::new(header() + Cell::unit_y() + Cell::unit_z(), 0);
        for braced in [false, true] {
            let mut tank = Tank::new(Uuid::new_v4(), low, braced);
            tank.lifted = 4;
            tank.store(4);
            let mut beds = jug::Jug::default();
            assert_eq!(tank.release(&mut beds), 1);
            assert_eq!(tank.release(&mut beds), 0);
            assert_eq!(tank.spill, u64::from(!braced));
            assert!(tank.valid());
            tank.used += 1;
            assert!(!tank.valid());
        }
    }
}
