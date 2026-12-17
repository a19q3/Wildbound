//! The spare planting bay south of A is one metre deep in either mode.
//! Packing the fittings cannot raise a solid floor through another player.
use common::{
    orun::{self, SEA},
    terrain::{Block, BlockKind, CoordinateConversions, SpriteKind, TerrainChunk},
    vol::WriteVol,
};
use vek::{Rgb, Vec2, Vec3};

pub fn key() -> Vec2<i32> { orun::world(Vec2::new(117, 402)).wpos_to_cpos() }

pub fn cells(reserve: Option<u8>) -> impl Iterator<Item = (Vec3<i32>, Block)> {
    (0..4).flat_map(move |y| {
        (0..4).map(move |x| {
            let p = orun::world(Vec2::new(116 + x, 402 + y)).with_z(SEA + 23);
            let rim = x == 0 || x == 3 || y == 0 || y == 3;
            let block = if rim {
                if (x == 1 && y == 0) || (x % 3 == 0 && y % 3 == 0) {
                    Block::new(BlockKind::Misc, Rgb::new(188, 104, 53))
                } else if reserve.is_some() {
                    Block::new(BlockKind::Wood, Rgb::new(123, 78, 46))
                } else {
                    Block::new(BlockKind::Earth, Rgb::new(143, 101, 67))
                }
            } else {
                match reserve {
                    Some(n) if (y - 1) * 2 + x - 1 < i32::from(n) => {
                        Block::new(BlockKind::Water, Rgb::broadcast(0))
                    },
                    Some(_) => Block::empty(),
                    None => Block::air(SpriteKind::OrunHerb),
                }
            };
            (p, block)
        })
    })
}

pub fn restore(chunk: &mut TerrainChunk, reserve: Option<u8>) {
    let origin = key().cpos_to_wpos().with_z(0);
    for (p, b) in cells(reserve) {
        chunk.set(p - origin, b).expect("garden cistern footprint");
    }
}
