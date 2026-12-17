//! The three shallow cells beside the permanent reed-pool intake feed one
//! emergency watering round. Each unit poured revives a whole raised row.
use super::{K, paint, water::native};
use common::{
    orun::{
        PLANK,
        jug::{BED, Jug, POOL, RESERVE, ROWS},
    },
    terrain::{Block, CoordinateConversions, SpriteKind, TerrainChunk},
    vol::WriteVol,
};
use vek::{Vec2, Vec3};

pub fn pool_key() -> Vec2<i32> { native(POOL).xy().wpos_to_cpos() }
pub fn bed_key() -> Vec2<i32> { native(BED).xy().wpos_to_cpos() }

pub fn keys() -> [Vec2<i32>; 3] { [pool_key(), bed_key(), super::arch::key()] }

pub fn lip(watered: i16) -> Block {
    paint(K::Misc, match watered {
        0 => [197, 95, 44],
        1 => [213, 159, 79],
        _ => [62, 165, 161],
    })
}

pub fn updates(key: Vec2<i32>, jug: Jug) -> Vec<(Vec3<i32>, Block)> {
    let mut cells = Vec::new();
    if key == pool_key() {
        for n in 1..=RESERVE {
            let pos = native(POOL + Vec3::new(i32::from(n), 0, -1));
            let cell = if n <= jug.remaining() {
                paint(K::Water, [0; 3])
            } else {
                Block::empty()
            };
            cells.push((pos, cell));
        }
    }
    if key == bed_key() {
        cells.push((native(BED), lip(jug.watered)));
        for row in 0..ROWS {
            let watered = row < jug.watered;
            let soil = if watered {
                [96, 64, 51]
            } else {
                [187, 127, 70]
            };
            let plant = if watered {
                SpriteKind::OrunHerb
            } else {
                SpriteKind::OrunWilt
            };
            for dx in -1..=1 {
                let p = native(BED + Vec3::new(dx, i32::from(row) * 2 - 1, 0));
                cells.push((p, paint(K::Earth, soil)));
                cells.push((p + Vec3::unit_z(), Block::air(plant)));
            }
        }
    }
    if key == super::arch::key() && jug.spilled > 0 {
        cells.push((
            native(PLANK + Vec3::new(-1, -1, 1)),
            Block::air(SpriteKind::OrunTrack),
        ));
    }
    cells
}

pub(super) fn restore(key: Vec2<i32>, chunk: &mut TerrainChunk, jug: Jug) {
    let origin = key.cpos_to_wpos().with_z(0);
    for (p, b) in updates(key, jug) {
        chunk.set(p - origin, b).expect("terrace footprint");
    }
}

pub fn matches(key: Vec2<i32>, jug: Jug, get: impl Fn(Vec3<i32>) -> Option<Block>) -> bool {
    updates(key, jug)
        .into_iter()
        .all(|(p, b)| get(p) == Some(b))
}

/// Keep the main intake and both approaches usable through the last draw.
pub fn accessible(draw: bool, jug: Jug, get: impl Fn(Vec3<i32>) -> Option<Block>) -> bool {
    let (key, approach) = if draw {
        if get(native(POOL) - Vec3::unit_z()).is_none_or(|b| b.kind() != K::Water) {
            return false;
        }
        (pool_key(), native(POOL) + Vec3::unit_y())
    } else {
        (bed_key(), native(BED) - Vec3::unit_x())
    };
    matches(key, jug, &get)
        && get(approach - Vec3::unit_z()).is_some_and(|b| b.kind().is_filled())
        && (0..3).all(|h| {
            get(approach + Vec3::unit_z() * h)
                .is_some_and(|b| !b.is_solid() && !b.kind().is_liquid())
        })
}
