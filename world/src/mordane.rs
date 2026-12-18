//! Kilnfield's cooling pond cuts through the southern rim of the caldera.
//! The haul road forks under Whisperstone. Both galleries stay passable
//! when the mine face changes, including while a keeper is standing there.
use common::{
    orun::SEA,
    terrain::{
        BiomeKind, Block, BlockKind as K, CoordinateConversions, TerrainChunk, TerrainChunkMeta,
        TerrainChunkSize,
    },
    vol::{RectVolSize, WriteVol},
};
use common_net::msg::orun::voyage::furnace::{CALDERA, Choice, Face};
use vek::{Rgb, Vec2, Vec3};

pub fn contains(key: Vec2<i32>) -> bool {
    let d = key - CALDERA.wpos_to_cpos();
    d.x.abs().max(d.y.abs()) <= 7
}

fn basalt(c: [u8; 3]) -> Block { Block::new(K::Rock, Rgb::from(c)) }
fn glow(c: [u8; 3]) -> Block { Block::new(K::GlowingRock, Rgb::from(c)) }
fn tile(c: [u8; 3]) -> Block { Block::new(K::Misc, Rgb::from(c)) }
fn copper() -> Block { tile([183, 84, 43]) }
fn brass() -> Block { tile([248, 166, 58]) }
fn water() -> Block { Block::new(K::Water, Rgb::zero()) }
fn cell(x: i32, y: i32, z: i32) -> Vec3<i32> { (CALDERA + Vec2::new(x, y)).with_z(SEA + z) }

fn grain(x: i32, y: i32) -> u32 {
    let v = (x.wrapping_mul(73856093) ^ y.wrapping_mul(19349663)) as u32;
    let v = (v ^ (v >> 13)).wrapping_mul(0x7feb352d);
    v ^ (v >> 16)
}

fn column(x: i32, y: i32, mut put: impl FnMut(i32, Block)) {
    let a = x.abs();
    let n = grain(x, y);
    let v = (n % 23) as u8;
    let stone = basalt([54 + v, 46 + v, 63 + v]);
    let ash = basalt([127 + v, 101 + v, 96 + v]);
    let timber = Block::new(K::Wood, Rgb::new(118 + v, 72 + v, 49));
    let clinker = glow([248, 72 + v, 19]);
    // Stagger the columnar rock in groups, then cut a ragged rim.
    let cy = y.div_euclid(4);
    let cx = (x + 2 * (cy & 1)).div_euclid(4);
    let group = grain(cx, cy);
    let r = (((x * x + (y - 12).pow(2)) as f32).sqrt()) as i32;
    let height = if y < -6 && a < 12 + (-y / 4) {
        -2
    } else if r > 62 {
        (6 - (r - 62) / 2).max(-2)
    } else if r > 27 {
        (18 - (r - 39).abs()).max(1) + (group % 12) as i32
    } else if y >= 12 && a <= 23 {
        11 + (group % 6) as i32
    } else if y < 5 && a <= 8 {
        -2
    } else if a <= 5 && y >= 5 {
        1
    } else if r < 23 && y < 12 {
        if a < 19 { 0 } else { 2 }
    } else {
        2 + (group % 6) as i32
    };
    let cave = (a <= 19 && (13..=19).contains(&y)) || (a <= 3 && (12..=16).contains(&y));
    let roof = if a <= 3 { 9 } else { 7 + (n % 2) as i32 };
    for z in -3..=height {
        if cave && (2..roof).contains(&z) {
            continue;
        }
        let layer = (z + (x + y).div_euclid(6)).rem_euclid(8);
        let b = if z == height && height > 3 {
            ash
        } else if z >= 1 && layer == 3 && group % 4 == 1 {
            basalt([168 + v, 74 + v, 48])
        } else if z > 1 && layer == 2 && n % 5 == 0 {
            clinker
        } else if z == 0 && height == 0 && (a + y.div_euclid(2)).rem_euclid(6) <= 1 {
            clinker
        } else {
            stone
        };
        put(z, b);
    }
    for z in height + 1..=0 {
        put(z, water());
    }

    if y >= -3 && y <= 4 && a <= 3 {
        put(1, timber);
    }
    // Two narrow copper rails inlaid across the dry road.
    if (a <= 3 && (5..=16).contains(&y)) || (a <= 19 && (13..=19).contains(&y)) {
        put(
            1,
            if a == 2 && y < 14 || a >= 2 && (y == 14 || y == 18) {
                copper()
            } else if y % 3 == 0 && a < 2 || a % 3 == 0 && (15..=17).contains(&y) {
                timber
            } else {
                ash
            },
        );
    }
    if a == 3 && [-3, 3, 8].contains(&y) {
        for z in 0..=3 {
            put(z, timber);
        }
        put(4, glow([255, 172, 62]));
    }
    // Three whistle pipes frame the cave mouth, with progressively higher bells.
    if (5..=9).contains(&a) && a % 2 == 1 && (9..=10).contains(&y) {
        let h = 6 + a;
        for z in 1..=h {
            put(
                z,
                if z == h || z == h - 2 || z % 5 == 1 {
                    brass()
                } else {
                    copper()
                },
            );
        }
        put(
            h + 1,
            if x < 0 {
                glow([68, 219, 218])
            } else {
                glow([255, 121, 23])
            },
        );
    }
    if y == 11 && a <= 4 {
        for z in 1..=9 {
            if a == 4 || z >= 8 || a == 3 && z == 7 {
                put(z, if z == 3 || z == 9 { copper() } else { timber });
            }
        }
        if a <= 2 && a % 2 == 0 {
            put(7, glow([255, 188, 79]));
        }
    }
    if y == 19 && a >= 3 && a <= 18 {
        let band = if x < 0 {
            [57, 187, 189]
        } else {
            [255, 132, 36]
        };
        for z in 2..=5 {
            put(
                z,
                if z == 3 || z == 5 {
                    copper()
                } else if z == 4 && a % 3 == 0 {
                    glow(band)
                } else {
                    stone
                },
            );
        }
    }
    if y == 13 && [6, 12, 18].contains(&a) {
        for z in 2..=7 {
            put(z, if z == 6 { brass() } else { timber });
        }
    }
    if y == 19 && a <= 2 {
        for z in 2..=7 {
            put(z, if a == 2 || z == 6 { brass() } else { stone });
        }
    }
}

// Overlay cells never change between solid and air inside the playable aisle.
pub fn face_cells(face: Face) -> impl Iterator<Item = (Vec3<i32>, Block)> {
    let fractured = face != Face::Crust;
    let mined = face == Face::Cut(Choice::Mine);
    let vent = face == Face::Cut(Choice::Vent);
    let ember = glow([255, 103, 12]);
    let cool = glow([72, 222, 209]);
    let dark = basalt([46, 38, 57]);
    (-1i32..=1).flat_map(move |d| {
        (2..=5).flat_map(move |z| {
            let seam = if d == 0 || z == 3 {
                if vent { cool } else { ember }
            } else {
                dark
            };
            [
                (
                    cell(d, 19, z),
                    if fractured {
                        seam
                    } else {
                        basalt([166, 122, 94])
                    },
                ),
                (
                    cell(16 + d, 19, z),
                    if mined {
                        dark
                    } else if d == 0 || z == 3 || z == 4 {
                        glow([255, 162, 41])
                    } else {
                        copper()
                    },
                ),
                (
                    cell(-16 + d, 19, z),
                    if vent {
                        if z < 5 { water() } else { cool }
                    } else if d == 0 || z == 4 {
                        if mined { ember } else { cool }
                    } else {
                        copper()
                    },
                ),
            ]
        })
    })
}

pub fn restore(key: Vec2<i32>, chunk: &mut TerrainChunk, face: Face) {
    for (p, b) in face_cells(face) {
        if p.xy().wpos_to_cpos() == key {
            chunk
                .set(p - key.cpos_to_wpos().with_z(0), b)
                .expect("mine face");
        }
    }
}

pub fn generate(key: Vec2<i32>) -> TerrainChunk {
    let meta = TerrainChunkMeta::new(
        Some("Mordane · Kilnfield Caldera".into()),
        BiomeKind::Mountain,
        SEA as f32,
        0.,
        false,
        true,
        Vec3::zero(),
        0.9,
        0.15,
        None,
        Some(Vec3::unit_z()),
        0.,
        0.,
    );
    let mut chunk = TerrainChunk::new(SEA - 4, basalt([43, 39, 54]), Block::empty(), meta);
    let size = TerrainChunkSize::RECT_SIZE.as_::<i32>();
    for x in 0..size.x {
        for y in 0..size.y {
            let p = key.cpos_to_wpos() + Vec2::new(x, y) - CALDERA;
            column(p.x, p.y, |z, b| {
                chunk
                    .set(Vec3::new(x, y, SEA + z), b)
                    .expect("caldera cell");
            });
        }
    }
    restore(key, &mut chunk, Face::Crust);
    chunk
}

#[cfg(test)] mod tests;
