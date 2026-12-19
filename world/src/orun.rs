//! The Orun reservation is aligned to native chunk edges. Each builder is a
//! pure function of the profile, its district cell and the committed overlay.
//! No duplicate collision map is exported to the client.
pub mod arch;
pub mod audit;
pub mod gallery;
pub(crate) mod shoulder;
pub mod terrace;
mod sunvault;
pub mod water;
use common::{
    comp::Content,
    map::{Marker, MarkerKind},
    orun::{self, SEA, SITES, TREE},
    terrain::{
        BiomeKind, Block, BlockKind as K, CoordinateConversions, TerrainChunk, TerrainChunkMeta,
        TerrainChunkSize,
    },
    vol::{RectVolSize, WriteVol},
};
use common_net::msg::WorldMapMsg;
use vek::*;

pub const FORK: Vec3<i32> = Vec3::new(112, 372, 24);
pub const PATH: [Vec3<i32>; 9] = [
    SITES[0].1, FORK, SITES[1].1, SITES[2].1, SITES[3].1, SITES[4].1, SITES[5].1, SITES[6].1,
    SITES[1].1,
];
pub const SHORTCUTS: [(Vec3<i32>, Vec3<i32>); 2] = [(SITES[6].1, FORK), (SITES[3].1, SITES[1].1)];

#[derive(Default, Clone, Copy, Debug)]
pub struct Overlay {
    pub felled: bool,
    pub planked: bool,
    pub gallery: u64,
    pub jug: orun::jug::Jug,
    pub stairs: bool,
    pub diverted: bool,
}

fn paint(kind: K, rgb: [u8; 3]) -> Block { Block::new(kind, Rgb::from(rgb)) }

fn noise(x: i32, y: i32) -> u32 {
    let n = (x as u32).wrapping_mul(747796405) ^ (y as u32).wrapping_mul(2891336453) ^ orun::SEED;
    let v = ((n >> ((n >> 28) + 4)) ^ n).wrapping_mul(277803737);
    v ^ (v >> 22)
}

// The catchment feeds continental drainage before any local earthworks.
fn contour(p: Vec2<i32>, overlay: Overlay) -> (f32, bool) {
    let mut best = f32::MAX;
    let mut height = 0.;
    let mut consider = |a: Vec3<i32>, b: Vec3<i32>| {
        let offset = (p - a.xy()).as_::<f32>();
        let edge = (b.xy() - a.xy()).as_::<f32>();
        let t = (offset.dot(edge) / edge.magnitude_squared()).clamp(0., 1.);
        let d = (offset - edge * t).magnitude_squared();
        if d < best {
            best = d;
            height = a.z as f32 + (b.z - a.z) as f32 * t;
        }
    };
    for w in PATH.windows(2) {
        consider(w[0], w[1]);
    }
    for (i, (a, b)) in SHORTCUTS.iter().enumerate() {
        if i == 1 || overlay.stairs {
            consider(*a, *b);
        }
    }
    let r = best.sqrt();
    let (x, y) = (p.x as f32, p.y as f32);
    let shore = (x - 248.).hypot((y - 259.) * 1.07) - 197.
        + 7. * (x * 0.082).sin()
        + 4. * (y * 0.131).cos();
    let lowland =
        (16. + (x * 0.047).sin() * 5. + (y * 0.066).sin() * 3. - shore.max(0.) * 1.25).max(-6.);
    let pad = if (340..=347).contains(&p.x) && (244..=248).contains(&p.y) {
        42.
    } else if p.x.abs_diff(112) < 15 && p.y.abs_diff(394) < 20 {
        24.
    } else if p.x.abs_diff(258) < 12 && p.y.abs_diff(326) < 12 {
        // Blend out the pool bank so the northeast corner has no two-block lip.
        let edge = p.x.abs_diff(258).max(p.y.abs_diff(326)) as f32;
        21. + (height - 21.) * ((edge - 8.) / 4.).clamp(0., 1.)
    } else {
        let t = ((r - 6.) / 28.).clamp(0., 1.);
        height + (lowland - height) * t * t * (3. - 2. * t)
    };
    let pad = if p.x.abs_diff(198) <= 3 && p.y.abs_diff(134) <= 4 {
        36.
    } else {
        water::cut_floor(p, pad)
    };
    (pad, r < 2.4)
}

fn elevation(p: Vec2<i32>, pad: f32) -> i32 {
    shoulder::join(p, pad).round() as i32 - i32::from(water::in_cut(p))
}

// Use the finished trail for voxels, local navigation and the district map.
fn surface(p: Vec2<i32>, overlay: Overlay) -> (i32, bool) {
    let (pad, path) = contour(p, overlay);
    let (pad, trail) = sunvault::grade(p, pad);
    (SEA + elevation(p, pad), path || trail)
}

/// The whole crown is part of the same operation as the trunk. The tree
/// straddles the y=1152 chunk seam. Both chunks must change together.
pub fn tree_voxels(mut put: impl FnMut(Vec3<i32>, Block)) {
    for y in -4i32..=4 {
        for x in -4i32..=4 {
            for z in 0i32..=10 {
                let leaf = x * x + y * y + (z - 7).pow(2) <= 12 + (noise(x, y) % 4) as i32;
                let trunk = x.abs() <= 1 && (-1..=0).contains(&y) && z < 7;
                if leaf || trunk {
                    let c = if trunk {
                        paint(K::Wood, [118, 65, 38])
                    } else {
                        paint(K::Leaves, [
                            62 + (noise(x, y) % 46) as u8,
                            122 + z as u8 * 4,
                            51,
                        ])
                    };
                    put(orun::world(TREE + Vec2::new(x, y)).with_z(SEA + 24 + z), c);
                }
            }
        }
    }
}

fn stamp(p: Vec2<i32>, floor: i32, mut put: impl FnMut(i32, Block)) {
    let (x, y) = (p.x, p.y);
    let stone = paint(K::Rock, [84, 97, 107]);
    let wood = paint(K::Wood, [108, 64, 43]);
    let copper = paint(K::Misc, [204, 121, 65]);
    // A dry intake and a clear, three-block door facing the crossing.
    let (u, v) = (x - 103, y - 395);
    if u.abs() <= 5 && v.abs() <= 5 {
        if (u.abs() == 4 && v.abs() <= 4 || v.abs() == 4 && u.abs() <= 4)
            && !(u == 4 && v.abs() <= 1)
        {
            for z in 0..5 {
                if z == 2 && (u.abs() == 2 || v.abs() == 2) {
                    continue;
                }
                put(
                    floor + z,
                    if z == 0 {
                        stone
                    } else if z == 4 || u.abs() == 4 && v.abs() == 4 {
                        wood
                    } else {
                        paint(K::Misc, [238, 194, 133])
                    },
                );
            }
        }
        for z in [5 + ((5 - u.abs()) / 2), 6 + ((5 - u.abs()) / 2)] {
            put(
                floor + z,
                paint(K::Misc, [184, 59 + (noise(x, y) % 24) as u8, 35]),
            );
        }
    }
    if x == 108 && (394..=396).contains(&y) {
        put(floor + 3, wood);
    }
    if (x == 108 || x == 110) && (387..=393).contains(&y) {
        put(floor, copper);
    }
    if (y == 384 || y == 383) && (2..=6).contains(&(x - 112).abs()) {
        for z in 0..4 {
            put(floor + z, stone);
        }
    }
    // Sightline markers. A pair of ochre fins beyond B and a tall
    // violet flower at F stand in for the two encounters during greybox play.
    if y == 331 && (173..=175).contains(&x) {
        put(floor, wood);
        if x != 173 {
            put(floor + 1, copper);
        }
    }
    if x == 197 && y == 130 {
        for z in 0..8 {
            put(floor + z, wood);
        }
        put(floor + 8, paint(K::Misc, [194, 105, 196]));
    }
    if x == 298 && (141..=166).contains(&y) && !(148..=152).contains(&y) {
        for z in 0..9 {
            put(floor + z, stone);
        }
    }
    // Arch with a missing keystone. The chipped ridge leaves a gap at D.
    let (u, v) = ((x - 172).abs(), (y - 338).abs());
    if v <= 1 && u <= 5 && u != 0 {
        for z in 0..10 {
            if u >= 4 || z >= 9 - u / 2 {
                put(floor + z, stone)
            }
        }
    }
    if (x - 350).abs() >= 5 && (x - 350).abs() <= 8 && (y - 246).abs() < 7 {
        for z in 0..(10 + (noise(x, y) % 7) as i32) {
            put(floor + z, stone);
        }
    }
    if (y - 222).abs() <= 1 && (x - 110).abs() <= 8 {
        for z in 0i32..16 {
            let r = (x - 110).pow(2) + (z - 7).pow(2);
            if (30..=60).contains(&r) && !(x > 113 && z > 11) && !(z < 4 && (x - 110).abs() < 4) {
                put(floor + z, if z > 12 { copper } else { stone });
            }
        }
    }
}

pub fn generate(key: Vec2<i32>, overlay: Overlay) -> Option<TerrainChunk> {
    let origin = key.cpos_to_wpos();
    if !orun::inside(orun::local(origin)) {
        return None;
    }
    let mid = orun::local(TerrainChunkSize::center_wpos(key));
    let altitude = surface(mid, overlay).0;
    let name = SITES
        .iter()
        .find(|(_, p)| orun::world(p.xy()).wpos_to_cpos() == key)
        .map(|s| s.0)
        .or_else(|| (orun::world(orun::vault::CENTRE).wpos_to_cpos() == key).then_some("Sunvault"));
    let meta = TerrainChunkMeta::new(
        name.map(str::to_owned),
        if mid.y < 190 {
            BiomeKind::Forest
        } else if altitude <= SEA {
            BiomeKind::Ocean
        } else {
            BiomeKind::Grassland
        },
        altitude as f32,
        0.,
        false,
        altitude <= SEA + 2,
        Vec3::zero(),
        0.4,
        0.6,
        None,
        Some(Vec3::unit_z()),
        0.,
        0.,
    );
    let rock = paint(K::Rock, [93, 104, 106]);
    let size = TerrainChunkSize::RECT_SIZE.as_::<i32>();
    let heights: Vec<_> = (0..size.y)
        .flat_map(|y| {
            (0..size.x).map(move |x| {
                let xy = Vec2::new(x, y);
                let p = orun::local(origin + xy);
                (xy, p, surface(p, overlay))
            })
        })
        .collect();
    let base = heights.iter().map(|(_, _, (h, _))| *h).min().unwrap() - 2;
    let mut chunk = TerrainChunk::new(base, rock, Block::empty(), meta);
    for (xy, p, (floor, path)) in heights {
        let mut put = |z, b| {
            chunk.set(xy.with_z(z), b).expect("bounded column");
        };
        let n = (noise(p.x, p.y) % 21) as u8;
        let (x, y) = (p.x, p.y);
        let pool = (x - 258).abs() <= 7 && (330..=334).contains(&y);
        let night = x.abs_diff(198) <= 1 && (134..=136).contains(&y);
        let bed = if pool || night { floor - 1 } else { floor };
        let intake = x == 109 && (387..=393).contains(&y);
        for z in base..bed - 1 {
            put(z, rock);
        }
        put(
            bed - 1,
            if intake {
                paint(K::Misc, [156, 76, 51])
            } else if path {
                paint(K::Earth, [175 + n, 127 + n, 80 + n])
            } else if bed <= SEA + 1 {
                paint(K::Sand, [210 + n, 189 + n, 134 + n])
            } else {
                paint(K::Grass, [81 + n, 139 + n, 61 + n])
            },
        );
        for z in bed..floor.max(SEA) {
            put(z, paint(K::Water, [0; 3]));
        }
        stamp(p, floor, &mut put);
        sunvault::stamp(p, floor, &mut put);
    }
    gallery::stamp(key, &mut chunk, overlay.gallery);
    water::stamp(key, &mut chunk, overlay);
    arch::restore(key, &mut chunk, overlay.planked);
    terrace::restore(key, &mut chunk, overlay.jug);
    if !overlay.felled && at_tree(key) {
        tree_voxels(|pos, block| {
            if pos.xy().wpos_to_cpos() == key {
                chunk
                    .set(pos - origin.with_z(0), block)
                    .expect("bounded tree");
            }
        });
    }
    chunk.defragment();
    Some(chunk)
}

pub fn map(map: &mut WorldMapMsg) {
    map.possible_starting_sites.clear();
    map.pois.clear();
    map.sites = SITES
        .into_iter()
        .enumerate()
        .map(|(i, (name, pos))| {
            Marker::at(orun::feet(pos).xy())
                .with_label(Content::Plain(name.into()))
                .with_id(("orun", i))
                .with_kind(match i {
                    0 => MarkerKind::Town,
                    1 => MarkerKind::Bridge,
                    _ => MarkerKind::Unknown,
                })
        })
        .collect();
    map.sites.push(
        Marker::at(orun::feet(orun::vault::GATE).xy())
            .with_label(Content::localized("orun-vault-title"))
            .with_id(("orun-vault", 0))
            .with_kind(MarkerKind::Cave),
    );
    let start = orun::world(Vec2::new(0, orun::WIDTH - 1)).wpos_to_cpos();
    for y in 0..16 {
        for x in 0..16 {
            let key = start + Vec2::new(x, y);
            let p = orun::local(TerrainChunkSize::center_wpos(key));
            let h = (surface(p, Overlay::default()).0 - SEA).max(0);
            map.alt
                .set(key, ((h as f32 / map.max_height * 8191.) as u32) << 3);
            map.rgba.set(
                key,
                u32::from_le_bytes(if h == 0 {
                    [48, 101, 159, 0]
                } else {
                    [99, 151, 73, 0]
                }),
            );
        }
    }
}

pub fn at_tree(key: Vec2<i32>) -> bool {
    let tree = orun::world(TREE);
    [tree, tree + Vec2::unit_y()]
        .iter()
        .any(|p| p.wpos_to_cpos() == key)
}

/// Called after native terrain persistence, including for generation jobs
/// already in flight when a harvest commits.
pub fn restore(key: Vec2<i32>, chunk: &mut TerrainChunk, overlay: Overlay) {
    gallery::restore(key, chunk, overlay.gallery);
    water::restore(key, chunk, overlay.diverted);
    arch::restore(key, chunk, overlay.planked);
    terrace::restore(key, chunk, overlay.jug);
    if overlay.felled && at_tree(key) {
        tree_voxels(|p, _| {
            if p.xy().wpos_to_cpos() == key {
                chunk
                    .set(p - key.cpos_to_wpos().with_z(0), Block::empty())
                    .expect("tree footprint");
            }
        });
    }
}

/// Check the actual support and clearance in a native volume. Missing
/// neighbouring chunks, water and a solid at head height all block traversal.
/// Restrict a probe to the named approach so a different trail cannot mask a
/// broken link. Distances are in millimetres, with no diagonal corner cutting.
pub fn route(
    start: Vec3<i32>,
    end: Vec3<i32>,
    overlay: Overlay,
    height: i32,
    get: impl Fn(Vec3<i32>) -> Option<Block>,
) -> Option<u32> {
    trace_route(start, end, overlay, height, get, None)
}

/// When recording a walk, return the actual winning path in local metres.
/// Runtime checks without an output buffer do not build a predecessor map.
pub fn trace_route(
    start: Vec3<i32>,
    end: Vec3<i32>,
    overlay: Overlay,
    height: i32,
    get: impl Fn(Vec3<i32>) -> Option<Block>,
    mut steps: Option<&mut Vec<[i32; 3]>>,
) -> Option<u32> {
    use std::{
        cmp::Reverse,
        collections::{BinaryHeap, HashMap},
    };
    let edge = (end.xy() - start.xy()).as_::<f32>();
    let mut floors = HashMap::new();
    let mut step = |p: Vec2<i32>| {
        *floors.entry(p).or_insert_with(|| {
            let d = (p - start.xy()).as_::<f32>();
            let t = (d.dot(edge) / edge.magnitude_squared().max(1.)).clamp(0., 1.);
            if (d - edge * t).magnitude_squared() > 100. || !orun::inside(p) {
                return None;
            }
            let floor = surface(p, overlay).0;
            let w = orun::world(p);
            if !get(w.with_z(floor - 1))?.is_solid() {
                return None;
            }
            // Keep support heights in millimetres so the timber tread
            // changes actual traversal cost instead of blocking the path.
            let base = get(w.with_z(floor))?;
            let tread = base.get_sprite() == Some(common::terrain::SpriteKind::OrunTread);
            let offset = i32::from(tread);
            for z in floor + offset..floor + height + offset {
                let b = get(w.with_z(z))?;
                if b.is_solid() || b.kind().is_liquid() {
                    return None;
                }
            }
            Some(
                1000 * floor
                    + if tread {
                        (base.solid_height() * 1000.).round() as i32
                    } else {
                        0
                    },
            )
        })
    };
    let mut previous = HashMap::new();
    if let Some(path) = steps.as_mut() {
        path.clear();
    }
    let mut best = HashMap::new();
    let mut queue = BinaryHeap::new();
    if step(start.xy())? != (SEA + start.z) * 1000 || step(end.xy())? != (SEA + end.z) * 1000 {
        return None;
    }
    best.insert(start.xy(), 0);
    queue.push(Reverse((0u32, start.x, start.y)));
    while let Some(Reverse((dist, x, y))) = queue.pop() {
        let p = Vec2::new(x, y);
        if dist != best[&p] {
            continue;
        }
        if p == end.xy() {
            if let Some(path) = steps {
                let mut cursor = p;
                loop {
                    path.push([cursor.x, cursor.y, step(cursor)? / 1000 - SEA]);
                    if cursor == start.xy() {
                        break;
                    }
                    cursor = previous[&cursor];
                }
                path.reverse();
            }
            return Some(dist);
        }
        let z = step(p)?;
        for dx in -1..=1 {
            for dy in -1..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let diag = dx != 0 && dy != 0;
                let next = p + Vec2::new(dx, dy);
                let Some(h) = step(next) else { continue };
                if z.abs_diff(h) > 1000 {
                    continue;
                }
                // Measure the three-dimensional step. Projecting onto the map
                // hides the descent to the pool and the climb back to the cut.
                let horizontal_sq = if diag { 2_000_000 } else { 1_000_000 };
                let cost = dist + (horizontal_sq + z.abs_diff(h).pow(2)).isqrt();
                if best.get(&next).is_some_and(|&v| v <= cost) {
                    continue;
                }
                if diag
                    && [Vec2::new(x + dx, y), Vec2::new(x, y + dy)]
                        .iter()
                        .any(|&side| {
                            step(side).is_none_or(|v| v.abs_diff(z) > 1000 || v.abs_diff(h) > 1000)
                        })
                {
                    continue;
                }
                if steps.is_some() {
                    previous.insert(next, p);
                }
                best.insert(next, cost);
                queue.push(Reverse((cost, next.x, next.y)));
            }
        }
    }
    None
}

pub fn crossing(felled: bool, get: impl Fn(Vec3<i32>) -> Option<Block>) -> Option<u32> {
    route(
        SITES[0].1,
        FORK,
        Overlay {
            felled,
            ..Overlay::default()
        },
        3,
        get,
    )
}
