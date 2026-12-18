//! Reedmaze Delta. Salt pools sit below a timber walkway with two dry
//! branches. Keep the ferry clear even when the nursery is closed.
use common::{
    orun::SEA,
    terrain::{
        BiomeKind, Block, BlockKind as K, CoordinateConversions, TerrainChunk, TerrainChunkMeta,
        TerrainChunkSize,
    },
    vol::{ReadVol, RectVolSize, WriteVol},
};
use common_net::msg::orun::voyage::{CENTRE, Port, TreadPlan, Walk};

#[cfg(test)] mod tests;
use vek::{Rgb, Vec2, Vec3};

pub fn contains(key: Vec2<i32>) -> bool {
    let d = key - CENTRE.wpos_to_cpos();
    d.x.abs().max(d.y.abs()) <= 7
}

fn paint(k: K, rgb: [u8; 3]) -> Block { Block::new(k, Rgb::from(rgb)) }

// Tidal banks carry scattered stands with splayed roots. Evaluate whole
// crowns in local coordinates so overhangs match across chunk boundaries.
fn mangroves(x: i32, y: i32, grain: u32, mut put: impl FnMut(i32, Block)) {
    for (u, v, h, spread) in [
        (-15, 22, 7, 5),
        (-22, 16, 10, 6),
        (-29, 27, 13, 7),
        (-16, 35, 9, 6),
        (-36, 38, 8, 6),
        (19, 35, 9, 5),
        (30, 34, 12, 6),
        (39, 28, 8, 5),
        (35, -2, 9, 6),
        (43, -14, 12, 7),
        (-19, -21, 9, 5),
        (-26, -32, 11, 7),
    ] {
        let (a, b) = (x - u, y - v);
        if a.abs().max(b.abs()) > spread + 3 {
            continue;
        }
        let bark = paint(K::Wood, [78, 65, 59]);
        if (a == 0 || b == 0) && a.abs() + b.abs() <= 2 {
            let d = a.abs() + b.abs();
            for z in 0..if d == 0 { h } else { 5 - d } {
                put(z, bark);
            }
        }
        let fleck = (grain % 17) as u8;
        for (dx, dy, level, r) in [
            (-2, 0, h - 1, spread - 1),
            (2, 2, h, spread),
            (0, -2, h + 2, spread - 1),
        ] {
            let d = (a - dx).pow(2) + (b - dy).pow(2);
            if d <= 3 && d > 0 {
                put(level - 2, bark);
            }
            for z in -2i32..=2 {
                if d + 5 * z * z + ((grain % 6) as i32) < r * r {
                    put(
                        level + z,
                        paint(K::Leaves, match z {
                            -2 | -1 => [35, 81 + fleck, 72],
                            0 => [45, 107 + fleck, 74],
                            _ => [76 + fleck, 136 + fleck, 68],
                        }),
                    );
                }
            }
        }
    }
}

fn column(x: i32, y: i32, mut put: impl FnMut(i32, Block)) {
    let seed = (x.wrapping_mul(38120191) ^ y.wrapping_mul(132714581)) as u32;
    let n = (seed ^ (seed >> 16)).wrapping_mul(0x7feb352d);
    let n = n ^ (n >> 15);
    let fleck = (n % 24) as u8;
    let pool = |u: i32, v: i32| (x - u).pow(2) + (y - v).pow(2);
    let shore = (n % 43) as i32 - 21;
    let edge = (pool(-28, 30) - 23 * 23)
        .min(pool(31, 38) - 18 * 18)
        .min(pool(40, -8) - 17 * 17)
        .min(pool(-25, -30) - 16 * 16)
        + shore;
    let bank = edge < 0 && !(x >= -4 && x <= 29 && y <= 26 && y >= 15);
    let mud = pool(24, 18) < 12 * 12 || bank || pool(0, 0) < 10 * 10;
    let height = if bank {
        1 + i32::from(edge < -115)
    } else if mud {
        -1
    } else {
        -4
    };
    for z in -5..height {
        put(
            z,
            if z == height - 1 && bank {
                paint(K::Grass, [70 + fleck, 124 + fleck, 81])
            } else if z >= -2 {
                paint(K::Sand, [147 + fleck, 131 + fleck, 94])
            } else {
                paint(K::Rock, [56, 103, 113 + fleck])
            },
        );
    }
    for z in height..0 {
        put(z, paint(K::Water, [0; 3]));
    }
    let long = x.abs() <= 2 && (-3..=21).contains(&y);
    let cross = (y - 18).abs() <= 2 && (-4..=27).contains(&x);
    let deck = long || cross || pool(24, 18) <= 20 || pool(0, 0) <= 20;
    let wood = paint(K::Wood, [108 + fleck, 74 + fleck, 46]);
    let channel = (0..=27).contains(&x) && (21..=24).contains(&y);
    let boat = (-9..=-5).contains(&x) && y.abs() <= 6 - x.abs_diff(-7) as i32;
    if deck {
        put(
            1,
            if (if long { y } else { x }) % 4 == 0 {
                paint(K::Wood, [80, 49, 37])
            } else {
                wood
            },
        );
        if (x.abs() == 2 && y % 5 == 0 && y > 4 && y < 16)
            || ((y - 18).abs() == 2 && x % 5 == 0 && x > 2 && x < 21)
        {
            for z in -4..=2 {
                put(z, wood);
            }
            put(3, paint(K::Misc, [47, 118, 116]));
        }
    } else if !boat && !channel && mud {
        if bank {
            mangroves(x, y, n, &mut put);
        }
        if n % 7 == 0 && !(bank && edge < -80) {
            let high = if bank { 1 } else { 1 + (n % 3) as i32 };
            for z in height..high {
                put(z, paint(K::Leaves, [84 + fleck, 132 + fleck, 61]));
            }
            if n % 3 == 1 {
                put(high, paint(K::Misc, [169 + fleck, 103, 56]));
            }
        }
    }
    // A moored twin-hull packet boat, with a coral lateen sail.
    if boat {
        put(0, wood);
        if x != -7 || y != 0 {
            put(1, paint(K::Misc, [28, 123, 130]));
        }
        if x == -7 && y == 0 {
            for z in 1..=11 {
                put(z, wood);
            }
        }
        if x.abs_diff(-7) == 2 && y.abs() >= 3 {
            put(2, paint(K::Wood, [85, 48, 39]));
        }
        if x == -7 && y < 0 && y > -5 {
            for z in 3..=10 + 2 * y {
                put(
                    z,
                    paint(
                        K::Misc,
                        if z == 3 {
                            [35, 105, 117]
                        } else {
                            [228, 183, 116]
                        },
                    ),
                );
            }
        }
        if x == -7 && y > 0 {
            for z in 4..=11 - 2 * y {
                put(
                    z,
                    paint(
                        K::Misc,
                        if z % 4 == 0 {
                            [255, 221, 148]
                        } else {
                            [207, 83, 65]
                        },
                    ),
                );
            }
        }
    }
    for (u, v, color) in [
        (0, -2, [29, 172, 174]),
        (-2, 18, [228, 117, 52]),
        (26, 18, [247, 202, 79]),
    ] {
        if (x, y) == (u, v) {
            for z in 2..5 {
                put(z, wood);
            }
            put(5, paint(K::Misc, color));
        }
    }
}

pub fn generate(key: Vec2<i32>) -> TerrainChunk {
    let meta = TerrainChunkMeta::new(
        Some("Pelagos · Reedmaze Delta".into()),
        BiomeKind::Ocean,
        SEA as f32,
        0.,
        false,
        true,
        Vec3::zero(),
        0.7,
        0.8,
        None,
        Some(Vec3::unit_z()),
        0.,
        0.,
    );
    let mut chunk = TerrainChunk::new(SEA - 6, paint(K::Rock, [36, 68, 84]), Block::empty(), meta);
    let size = TerrainChunkSize::RECT_SIZE.as_::<i32>();
    for x in 0..size.x {
        for y in 0..size.y {
            let p = key.cpos_to_wpos() + Vec2::new(x, y) - CENTRE;
            column(p.x, p.y, |z, b| {
                chunk.set(Vec3::new(x, y, SEA + z), b).expect("delta cell");
            });
        }
    }
    restore(key, &mut chunk, false, false);
    chunk
}

/// A gated reed channel runs beside, never across, the walk. Its two
/// signal lamps remain readable from the opposite ends.
pub fn channel(flow: bool, rescued: bool) -> impl Iterator<Item = (Vec3<i32>, Block)> {
    let cell = |x, y, z| (CENTRE + Vec2::new(x, y)).with_z(SEA + z);
    let lamp = |on, off| paint(K::Misc, if on { [87, 225, 167] } else { off });
    let lamps = [
        (cell(-2, 18, 5), lamp(flow, [228, 117, 52])),
        (cell(26, 18, 5), lamp(rescued, [247, 202, 79])),
    ];
    let water = if flow {
        paint(K::Water, [0; 3])
    } else {
        Block::empty()
    };
    let timber = paint(K::Wood, [72, 49, 41]);
    lamps.into_iter().chain((0..=27).flat_map(move |x| {
        let inlet = if x == 0 || x == 27 { timber } else { water };
        let rim = if rescued && x >= 18 && x % 2 == 0 {
            paint(K::Leaves, [106, 179, 83])
        } else {
            paint(K::Wood, [112, 75, 49])
        };
        [
            (cell(x, 21, 1), timber),
            (cell(x, 22, 0), timber),
            (cell(x, 23, 0), timber),
            (cell(x, 22, 1), inlet),
            (cell(x, 23, 1), inlet),
            (cell(x, 24, 1), rim),
        ]
    }))
}

pub fn restore(key: Vec2<i32>, chunk: &mut TerrainChunk, flow: bool, rescued: bool) {
    for (p, b) in channel(flow, rescued) {
        if p.xy().wpos_to_cpos() == key {
            chunk
                .set(p - key.cpos_to_wpos().with_z(0), b)
                .expect("reed channel");
        }
    }
}

/// Both modern contacts have a longer dry branch. Only the crosswalk
/// between the two bollards changes with the tide. Use the same footprint
/// to undo a projection when a cached chunk outlives a passage.
pub fn walk_cells(walk: Walk) -> impl Iterator<Item = (Vec3<i32>, Block)> {
    use std::sync::OnceLock;
    type Cells = OnceLock<Vec<(Vec3<i32>, Block)>>;
    static OLD: Cells = OnceLock::new();
    static DRY: Cells = OnceLock::new();
    static WET: Cells = OnceLock::new();
    static SPAN: Cells = OnceLock::new();
    let cache = match walk {
        Walk::Original => &OLD,
        Walk::Dry => &DRY,
        Walk::Flooded => &WET,
        Walk::Bridged => &SPAN,
    };
    cache.get_or_init(|| build_walk(walk)).iter().copied()
}

fn build_walk(walk: Walk) -> Vec<(Vec3<i32>, Block)> {
    let mut cells = Vec::new();
    let deck = TreadPlan::cells();
    let pier = TreadPlan::pier();
    let water = paint(K::Water, [0; 3]);
    let beam = paint(K::Wood, [103, 69, 44]);
    let timber = paint(K::Wood, [174, 119, 70]);
    let beacon = paint(K::Misc, [87, 196, 198]);
    for x in 6i32..=23 {
        for y in 6i32..=21 {
            let branch = ((7..=9).contains(&y) && (6..=23).contains(&x))
                || ((6..=8).contains(&x) || (21..=23).contains(&x)) && (10..16).contains(&y);
            let gap = (14..=16).contains(&x) && (16..=20).contains(&y);
            let marker = matches!((x, y), (12, 16) | (18, 16) | (6, 7) | (23, 7));
            let rail = (12..=18).contains(&x) && y == 21;
            if !(branch || gap || marker || rail) {
                continue;
            }
            let mut original = [Block::empty(); 6];
            column(x, y, |z, b| {
                if (-1..=4).contains(&z) {
                    original[(z + 1) as usize] = b;
                }
            });
            for z in -1..=4 {
                if rail && z < 2 {
                    continue;
                } // the sluice owns its rim
                let p = (CENTRE + Vec2::new(x, y)).with_z(SEA + z);
                let base = original[(z + 1) as usize];
                let b = if walk == Walk::Original {
                    base
                } else if marker {
                    match z {
                        4 => beacon,
                        _ => beam,
                    }
                } else if rail {
                    if z <= 3 { beam } else { Block::empty() }
                } else if branch {
                    match z {
                        1 => {
                            if (x + y) % 4 == 0 {
                                beam
                            } else {
                                timber
                            }
                        },
                        -1..=0 if x % 4 == 0 && y % 4 == 0 => beam,
                        2.. => Block::empty(),
                        _ => base,
                    }
                } else if walk == Walk::Dry {
                    base
                } else if walk == Walk::Bridged && deck.contains(&p) {
                    common::orun::work::Tile::Deck.block()
                } else if walk == Walk::Bridged && (p == pier || p == pier - Vec3::unit_z()) {
                    common::orun::work::Tile::Footing.block()
                } else if z <= 0 {
                    water
                } else {
                    Block::empty()
                };
                cells.push((p, b));
            }
        }
    }
    cells
}

pub fn restore_walk(key: Vec2<i32>, chunk: &mut TerrainChunk, walk: Walk) {
    if walk == Walk::Original {
        return;
    }
    let origin = key.cpos_to_wpos().with_z(0);
    for (p, b) in walk_cells(walk) {
        if p.xy().wpos_to_cpos() == key {
            chunk.set(p - origin, b).expect("reed walk");
        }
    }
}

/// Preflight the same native columns that will be streamed to each seat.
pub fn ready(port: Port) -> bool {
    let key = port.berth().xy().map(|v| v.floor() as i32).wpos_to_cpos();
    let chunk = match port {
        Port::Orun => match crate::orun::generate(key, Default::default()) {
            Some(c) => c,
            None => return false,
        },
        Port::Pelagos => generate(key),
    };
    (0..4).all(|i| {
        let p = port.landing(i).map(|v| v.floor() as i32) - key.cpos_to_wpos().with_z(0);
        chunk.get(p - Vec3::unit_z()).is_ok_and(|b| b.is_solid())
            && [p, p + Vec3::unit_z()].into_iter().all(|q| {
                chunk
                    .get(q)
                    .is_ok_and(|b| !b.is_solid() && !b.kind().is_liquid())
            })
    })
}
