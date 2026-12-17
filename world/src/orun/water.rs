//! The high spring has two outlets. A stop board diverts part of its
//! discharge down a lined channel, draining the shallow service cut.
//! All coordinates stored in the plan are native world voxels.
use super::{K, Overlay, paint};
use common::{
    orun::{self, SEA},
    terrain::{Block, CoordinateConversions, TerrainChunk},
    vol::WriteVol,
};
use std::{collections::HashMap, sync::LazyLock};
use vek::{Vec2, Vec3};

type Point = Vec3<i32>;
type Key = Vec2<i32>;

pub use common::orun::BOARD;
pub const NIGHT_WATER: Point = Vec3::new(198, 134, 35);
const INTAKE: Point = Vec3::new(352, 247, 41);
const OUTLET: Point = Vec3::new(122, 401, 23);
const SIDES: [Key; 4] = [
    Vec2::new(0, 1),
    Vec2::new(0, -1),
    Vec2::new(1, 0),
    Vec2::new(-1, 0),
];

pub fn native(p: Point) -> Point { orun::world(p.xy()).with_z(p.z + SEA) }

/// Integer flow per irrigation round. Water stays in the natural wash
/// unless the branch is connected and the stop board has been opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    pub wash: u32,
    pub crops: u32,
    pub spill: u32,
}

// Rates per round shared by the ledger and the offline district report.
pub const INFLOW: u32 = 9;
pub const LOW_BED_DEMAND: u32 = 2;
pub fn spring(diverted: bool) -> Flow { split(INFLOW, diverted, LOW_BED_DEMAND) }

pub fn split(inflow: u32, diverted: bool, demand: u32) -> Flow {
    let branch = if diverted { inflow / 3 } else { 0 };
    let crops = branch.min(demand);
    Flow {
        wash: inflow - branch,
        crops,
        spill: branch - crops,
    }
}

#[derive(Clone, Copy)]
struct Cell {
    pos: Point,
    closed: Block,
    open: Block,
}

struct Plan {
    path: Vec<Point>,
    fixed: HashMap<Key, Vec<(Point, Block)>>,
    changes: HashMap<Key, Vec<Cell>>,
    keys: Vec<Key>,
}

static PLAN: LazyLock<Plan> = LazyLock::new(build);
fn water() -> Block { paint(K::Water, [0; 3]) }
fn clay() -> Block { paint(K::Misc, [165, 79, 52]) }
pub fn handle(open: bool) -> Block {
    paint(K::Misc, if open { [69, 179, 165] } else { [223, 119, 47] })
}

// Carve the same bed in either state. Keep the access ramp above the
// flooded cut and out of the C–D fallback.
pub fn cut_floor(p: Key, height: f32) -> f32 {
    let d = (p.x.abs_diff(260).saturating_sub(3)).max(p.y.abs_diff(293).saturating_sub(15));
    let t = (d as f32 / 6.).min(1.);
    35. + (height - 35.) * t
}
pub fn in_cut(p: Key) -> bool { (258..=262).contains(&p.x) && (279..=307).contains(&p.y) }

fn build() -> Plan {
    // Rasterise east/south control points with face-adjacent steps. Corner
    // contact alone cannot conduct water. Drop 18 metres in single steps.
    let mut trace = vec![INTAKE.xy()];
    for end in [
        (352, 268),
        (274, 345),
        (198, 353),
        (157, 374),
        (136, 394),
        (122, 394),
        (122, 401),
    ] {
        let start = *trace.last().unwrap();
        let end = Vec2::new(end.0, end.1);
        let delta = end - start;
        let n = delta.x.abs() + delta.y.abs();
        for i in 1..=n {
            let dx = (i * delta.x.abs() + n / 2) / n;
            trace.push(start + Vec2::new(dx * delta.x.signum(), (i - dx) * delta.y.signum()));
        }
    }
    let len = trace.len() as i32 - 1;
    let path: Vec<_> = trace
        .into_iter()
        .enumerate()
        .map(|(i, p)| native(p.with_z(INTAKE.z - i as i32 * (INTAKE.z - OUTLET.z) / len)))
        .collect();
    assert_eq!(path.last(), Some(&native(OUTLET)));
    let mut fixed = HashMap::new();
    let mut changes = HashMap::new();
    let mut bank = HashMap::new();
    let mut head = path[0].z;
    for (i, &p) in path.iter().enumerate() {
        fixed.insert(p - Vec3::unit_z(), clay());
        // Water also occupies the vertical face at every drop.
        for z in p.z..=head {
            if i == 0 {
                fixed.insert(p.with_z(z), water());
            } else {
                changes.insert(p.with_z(z), (Block::empty(), water()));
            }
        }
        for z in head + 1..=head + 3 {
            fixed.insert(p.with_z(z), Block::empty());
        }
        if i % 8 == 0 {
            for z in SEA - 1..p.z - 1 {
                fixed.insert(p.with_z(z), paint(K::Rock, [99, 97, 88]));
            }
        }
        for side in SIDES {
            let h = bank.entry(p.xy() + side).or_insert(head);
            *h = (*h).max(head);
        }
        head = p.z;
    }
    for p in &path {
        bank.remove(&p.xy());
    }
    for (xy, h) in bank {
        for z in h - 2..=h {
            fixed.insert(
                xy.with_z(z),
                if z == h {
                    paint(K::Misc, [224, 167, 106])
                } else {
                    clay()
                },
            );
        }
    }
    for y in 279..=307 {
        for x in 258..=262 {
            changes.insert(native(Vec3::new(x, y, 34)), (water(), Block::empty()));
        }
    }
    // A pocket off the service cut shares the stop board. The water sits
    // below the dry gallery sill and offers no separate irrigation credit.
    for x in 343..=344 {
        for y in 243..=244 {
            changes.insert(native(Vec3::new(x, y, 41)), (water(), Block::empty()));
        }
    }
    // Soil along the lower beds darkens when irrigated. Upper rows remain dry.
    for x in [119, 120, 124, 125] {
        for y in 395..=400 {
            changes.insert(
                native(Vec3::new(x, y, 23)),
                (
                    paint(K::Earth, [172, 120, 74]),
                    paint(K::Earth, [84, 61, 54]),
                ),
            );
        }
    }
    changes.insert(native(BOARD), (handle(false), handle(true)));
    let mut plan = Plan {
        path,
        fixed: HashMap::new(),
        changes: HashMap::new(),
        keys: vec![],
    };
    for (pos, b) in fixed {
        plan.fixed
            .entry(pos.xy().wpos_to_cpos())
            .or_default()
            .push((pos, b));
    }
    for (pos, (closed, open)) in changes {
        plan.changes
            .entry(pos.xy().wpos_to_cpos())
            .or_default()
            .push(Cell { pos, closed, open });
    }
    for cells in plan.changes.values_mut() {
        cells.sort_by_key(|c| (c.pos.x, c.pos.y, c.pos.z));
    }
    plan.keys.extend(plan.changes.keys().copied());
    plan.keys.sort_by_key(|k| (k.x, k.y));
    plan
}

pub fn keys() -> &'static [Key] { &PLAN.keys }
pub fn channel() -> &'static [Point] { &PLAN.path }
pub fn updates(key: Key, open: bool) -> impl Iterator<Item = (Point, Block)> {
    PLAN.changes
        .get(&key)
        .into_iter()
        .flatten()
        .map(move |c| (c.pos, if open { c.open } else { c.closed }))
}
pub fn restore(key: Key, chunk: &mut TerrainChunk, open: bool) {
    let origin = key.cpos_to_wpos().with_z(0);
    for (pos, block) in updates(key, open) {
        chunk.set(pos - origin, block).expect("sluice overlay");
    }
}
pub(super) fn stamp(key: Key, chunk: &mut TerrainChunk, overlay: Overlay) {
    let origin = key.cpos_to_wpos().with_z(0);
    if let Some(columns) = PLAN.fixed.get(&key) {
        for &(pos, block) in columns {
            chunk.set(pos - origin, block).expect("lined channel");
        }
    }
    restore(key, chunk, overlay.diverted);
}
