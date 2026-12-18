//! The west fin of Spring Cut has a dry stair across its crown. Its lower
//! face is a different walking surface, with a wash pocket behind the stone.
use super::{K, paint, water::native};
use common::{
    orun::{
        SEA,
        gallery::{self, CELLS},
    },
    terrain::{Block, CoordinateConversions, TerrainChunk},
    vol::WriteVol,
};
use vek::{Vec2, Vec3};

pub fn block(i: u8, open: bool) -> Block {
    if open {
        Block::empty()
    } else {
        // Ochre strata stand out from the cool, load-bearing jambs.
        let shade = (i * 7) % 23;
        paint(K::Rock, [174 + shade, 111 + shade, 62 + shade])
    }
}

pub fn updates(mask: u64) -> impl Iterator<Item = (Vec3<i32>, Block)> {
    (0..CELLS).map(move |i| {
        (
            gallery::cell(i).unwrap(),
            block(i, gallery::is_open(mask, i)),
        )
    })
}

pub fn ridge(raised: bool) -> (Vec3<i32>, Block) {
    let mud = if raised { paint(K::Earth, [158, 91, 52]) } else { Block::empty() };
    (common::orun::sill::ridge(), mud)
}

pub fn restore_ridge(key: Vec2<i32>, chunk: &mut TerrainChunk, raised: bool) {
    if key == gallery::key() {
        let (p, b) = ridge(raised);
        chunk.set(p - key.cpos_to_wpos().with_z(0), b).expect("east landing");
    }
}

pub fn restore(key: Vec2<i32>, chunk: &mut TerrainChunk, mask: u64) {
    if key != gallery::key() {
        return;
    }
    let origin = key.cpos_to_wpos().with_z(0);
    for (pos, b) in updates(mask) {
        chunk.set(pos - origin, b).expect("gallery cell");
    }
}

pub(super) fn stamp(key: Vec2<i32>, chunk: &mut TerrainChunk, mask: u64) {
    if key != gallery::key() {
        return;
    }
    let origin = key.cpos_to_wpos().with_z(0);
    let basalt = paint(K::Rock, [75, 88, 96]);
    let cap = paint(K::Misc, [168, 155, 120]);
    let brace = paint(K::Wood, [115, 69, 38]);
    for x in 340..=347 {
        for y in 236..=255 {
            let fin = (342..=345).contains(&x);
            if !fin && !(244..=248).contains(&y) {
                continue;
            }
            let pocket = (343..=344).contains(&x) && (243..=244).contains(&y);
            // The south buttress is the landmark seen from the reed pool.
            // Keep its crest beside the two-block stair on the west edge.
            let level = if x >= 344 && fin && (250..=252).contains(&y) {
                51 + (x - 344) + (252 - y)
            } else if fin {
                42 + 4.min(y - 236).min(255 - y)
            } else {
                42
            };
            let p = native(Vec3::new(x, y, 0)) - origin;
            for z in 32..=59 {
                let material = if z >= level || (pocket && (41..=44).contains(&z)) {
                    Block::empty()
                } else if z == level - 1 {
                    cap
                } else if (x == 342 || x == 345) && (y == 244 || y == 248) && (42..=44).contains(&z)
                {
                    brace
                } else {
                    basalt
                };
                chunk
                    .set(p.with_z(SEA + z), material)
                    .expect("gallery roof");
            }
        }
    }
    restore(key, chunk, mask);
}
