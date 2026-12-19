//! The Sunvault, a cross section through Orun's exposed ribs.
//! Work entirely in district coordinates, including at chunk seams.
use super::{Block, K, SEA, noise, paint};
use common::orun::vault::{self, CENTRE, FLOOR, RISE};
use vek::Vec2;

pub(super) fn grade(p: Vec2<i32>, original: f32) -> (f32, bool) {
    let d = (p - CENTRE).map(i32::abs);
    let mix = |a: f32, b: f32, t: f32| {
        let t = t.clamp(0., 1.);
        a + (b - a) * t * t * (3. - 2. * t)
    };
    let edge = ((d.x - 34) as f32 / 9.).max((d.y - 37) as f32 / 15.);
    let pad = mix(FLOOR as f32, original, edge);
    let Some((axis, level)) = vault::trail(p.y) else {
        return (pad, false);
    };
    let dist = p.x.abs_diff(axis);
    let blend = mix(level, pad, (dist as f32 - 2.) / 8.);
    (blend, dist <= 1)
}

fn brow(x: i32) -> i32 { RISE - ((x.abs() - 5).clamp(0, 23) * 16 + 11) / 23 }

pub(super) fn stamp(p: Vec2<i32>, floor: i32, mut put: impl FnMut(i32, Block)) {
    let d = p - CENTRE;
    let (x, y) = (d.x, d.y);
    let u = x.abs();
    let n = noise(p.x, p.y);
    let bark = paint(K::Wood, [92, 60, 48]);
    let gold = paint(K::Misc, [219, 140, 53]);
    let lamp = paint(K::GlowingRock, [255, 191, 66]);
    let silk = paint(K::Misc, [196, 53, 28]);
    if let Some((axis, _)) = vault::trail(p.y)
        && p.x == axis + 3
        && matches!(p.y, 153 | 177 | 203 | 302 | 322)
    {
        for h in 0..=2 {
            put(floor + h, [bark, silk, lamp][h as usize]);
        }
    }
    if u > 34 || y.abs() > 37 {
        return;
    }
    let base = SEA + FLOOR;
    let mut set = |z, b| put(base + z, b);
    let leaf = |t: u8| paint(K::Leaves, [42 + t, 102 + t, 70 + t / 3]);
    let jade = paint(K::GlowingRock, [58, 221, 191]);
    let rock = |z: i32| {
        let t = (noise(p.x + z / 3, p.y) % 21) as u8;
        if z <= 2 || (z + u / 3).rem_euclid(9) == 0 {
            paint(K::Rock, [65 + t, 80 + t, 83 + t])
        } else {
            paint(K::Rock, [127 + t, 111 + t, 90 + t])
        }
    };
    // Follow the height of the carved approaches. Keep the grazable margins
    // as grass, including where they meet the foot of a rib.
    let patch = noise(p.x.div_euclid(4), p.y.div_euclid(4));
    if u <= 1 {
        let t = (n % 23) as u8;
        let worn = if u == 0 || n % 4 != 0 {
            paint(K::Earth, [168 + t, 118 + t, 76 + t])
        } else {
            paint(K::Grass, [122 + t, 135 + t, 56 + t])
        };
        set(floor - base - 1, worn);
    } else if !vault::passage(p) {
        use common::terrain::SpriteKind;
        let t = (patch % 16 + n % 12) as u8;
        let shade = if y.abs() < 6 || u > 21 {
            [47 + t, 101 + t, 68 + t]
        } else {
            [75 + t, 133 + t, 50 + t]
        };
        set(floor - base - 1, paint(K::Grass, shade));
        if patch % 3 != 0 && n % 4 != 0 {
            let sprout = match n % 13 {
                1 => SpriteKind::Fern,
                2 => SpriteKind::LongGrass,
                3 if u < 14 => SpriteKind::BlueFlower,
                _ => SpriteKind::ShortGrass,
            };
            set(floor - base, Block::air(sprout));
        }
        if patch % 7 == 0 && u > 6 && n % 5 != 0 {
            set(floor - base, leaf(t));
        }
    }
    if (26..=27).contains(&y) && u <= 30 {
        set(-1, paint(K::Earth, [180, 139, 84]));
    }

    // Two open flights climb the shoulder and turn onto the broadest rib.
    // Each run has the same elevation on all three treads. Leave a passage
    // under the high end for animals crossing between the two meadows.
    if (27..=31).contains(&u) && (1..=25).contains(&y) {
        let height = brow(29) - y;
        let foot = if y % 7 < 2 || y >= 17 { 0 } else { height - 3 };
        for z in foot..height {
            set(
                z,
                if z == height - 1 {
                    if u == 27 || u == 31 {
                        gold
                    } else {
                        paint(K::Rock, [198, 174, 131])
                    }
                } else {
                    rock(z)
                },
            );
        }
        if u == 31 && y % 6 == 0 {
            set(height, bark);
            set(height + 1, lamp);
        }
    }
    // The outer pairs lean toward the central vault. Their undersides
    // carry bands of translucent mineral, weathered teeth and hanging moss.
    for (offset, span, rise, depth) in [
        (31i32, 11, 14, 2),
        (17, 20, 27, 3),
        (0, 29, RISE, 3),
        (-17, 22, 30, 3),
        (-31, 13, 17, 2),
    ] {
        let main = offset == 0;
        let curve = if main { 0 } else { offset.signum() * u / 6 };
        let v = (y - offset - curve).abs();
        if v > depth + 2 || u > span + 4 {
            continue;
        }
        if main && y > 0 && u >= 27 {
            continue;
        }
        let top = if main {
            brow(u.min(29))
        } else {
            rise - (u * u * (rise - 6)) / (span * span)
        };
        let rim = span - u;
        let thick = (if main { 5 } else { 3 }) + v / 2 + u * 3 / span;
        let inside = (top - thick - (5 - rim).max(0).pow(2)).max(0);
        let bevel = (v - depth + 1).max(0) + (-rim - 1).max(0);
        let cap = (top - bevel).max(0);
        if (26..=27).contains(&y) || v > depth && !(-2..=3).contains(&rim) {
            continue;
        }
        if cap <= inside {
            continue;
        }
        for z in inside..cap {
            let tone = (noise(p.x / 2 + z / 5, p.y + z) % 18) as u8;
            let face = if z == cap - 1 && (v > 1 || !main) {
                paint(K::Grass, [102 + tone, 149 + tone, 58 + tone])
            } else if z == inside && z >= 6 && (u + offset).rem_euclid(7) < 2 {
                jade
            } else if z < inside + 2 || z < 4 || v > depth {
                rock(z)
            } else if (cap - z == 3 && rim > 0) || (z + 2 * u + v).rem_euclid(17) == 0 {
                paint(K::Rock, [166 + tone, 128 + tone, 86 + tone])
            } else {
                paint(K::Rock, [208 + tone, 186 + tone, 141 + tone])
            };
            set(z, face);
        }
        if v == depth && u > 3 && n % 4 == 0 {
            for k in 0..(n / 9 % 8) as i32 {
                if inside - k > 5 {
                    set(inside - k - 1, leaf(27));
                }
            }
        }
        if v == depth && n % 5 == 1 && u < span - 3 {
            set(cap, leaf(45));
        }
    }

    // A suspended survey ring. The sight line down the nave passes
    // straight through its empty centre. Two broken ribbons trail below.
    if y.abs() <= 1 && u <= 10 {
        for z in 5i32..=36 {
            let r = x * x + (z - 22).pow(2);
            if (57..=90).contains(&r) {
                set(
                    z,
                    if r <= 69 && y == 0 {
                        lamp
                    } else if r >= 78 {
                        bark
                    } else {
                        gold
                    },
                );
            } else if y == 0 && ((u == 6 && z >= 29) || (u == 8 && (23..=33).contains(&z))) {
                set(z, bark);
            } else if y == 0 && (u == 4 || u == 5) && z <= 15 && z >= 9 + x / 2 {
                set(z, if z == 12 + x / 2 { gold } else { silk });
            }
        }
    }

    // Nell's brass trail marks the three landings. A growing sequence of
    // paired, three-toed prints emerges from the split geodes in the north.
    if (y == 35 && u == 4)
        || (y == 25 && (u == 4 || u == 25))
        || (y == -33 && u == 4)
        || (u == 4 && y == -2)
    {
        let z = if y == -2 { RISE } else { 0 };
        for h in 0..6 {
            set(z + h, [rock(h), gold, silk, silk, bark, lamp][h as usize]);
        }
    }
    if x == 5 && y == 4 {
        for h in 0..5 {
            set(h, if h == 2 { gold } else { bark });
        }
    }
    if (3..=7).contains(&x) && (3..=5).contains(&y) {
        set(5, if x == 5 { lamp } else { gold });
        set(4, if x == 5 { gold } else { rock(4) });
    }
    if (-35..=-7).contains(&y) && u <= 3 {
        let side = if (y / 5) % 2 == 0 { -1 } else { 1 };
        if (x == side && y % 5 == 0) || ((x - side).abs() <= 1 && y % 5 == -1) {
            set(-1, if y < -28 { lamp } else { rock(0) });
        }
    }
    for (cx, cy, r) in [
        (-7, -26, 3),
        (8, -24, 4),
        (-10, 7, 3),
        (14, -9, 5),
        (-19, -10, 4),
    ] {
        let dist = (x - cx).pow(2) + (y - cy).pow(2);
        if dist <= r * r {
            let height = (r * r - dist) / r + (n % 3) as i32;
            for z in 0..height {
                set(
                    z,
                    if z == height - 1 && n % 4 == 0 {
                        jade
                    } else {
                        rock(z)
                    },
                );
            }
        }
    }
    // An egg split open towards the tracks. Only the fracture glows.
    for side in [-1, 1] {
        let a = x - 8 * side;
        let b = y + 30 - 2 * side;
        for z in 0i32..=6 {
            let r = a * a + b * b + (z - 2).pow(2);
            if (9..=16).contains(&r) && a * side + 2 > z / 2 && z <= 4 + (n % 3) as i32 {
                set(
                    z,
                    if a * side + 1 == z / 2 {
                        lamp
                    } else {
                        paint(K::Rock, [220, 188, 131])
                    },
                );
            }
        }
    }
    // Amber crowns break up the pale stone in silhouette.
    for (cx, cy, foot, height) in [
        (-16, 10, 0, 10),
        (19, 9, 0, 7),
        (-18, -27, 0, 11),
        (7, -9, 0, 6),
        (-11, -2, brow(11), 10),
    ] {
        let (a, b) = (x - cx, y - cy);
        if a == 0 && b == 0 {
            for h in 0..height {
                set(foot + h, bark);
            }
        }
        for (dx, dy, dz, r) in [(-2, 0, 0, 4), (2, 1, 1, 4), (0, -1, 3, 3)] {
            let w = (a - dx).pow(2) + (b - dy).pow(2);
            if w > r * r {
                continue;
            }
            let h = foot + height + dz;
            for k in -2i32..=2 {
                if w + 3 * k * k <= r * r + (n % 3) as i32 {
                    let t = (n % 26) as u8;
                    set(
                        h + k,
                        if k < 0 {
                            leaf(t)
                        } else {
                            paint(K::Leaves, [212 + t, 104 + t + 18 * k as u8, 32 + t])
                        },
                    );
                }
            }
        }
    }
}

#[cfg(test)] mod tests;
