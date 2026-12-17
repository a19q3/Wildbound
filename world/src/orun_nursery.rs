//! Two fixed stations outside the base terrain package. The nursery sits
//! east of the first herb bed. Two posts in the garden carry a reed blind.
use common::{
    terrain::{Block, BlockKind as K, CoordinateConversions, TerrainChunk},
    vol::WriteVol,
};
use common_net::msg::orun::nursery::{bench, garden};
use vek::{Rgb, Vec2, Vec3};

pub fn garden_key() -> Vec2<i32> { garden().xy().as_::<i32>().wpos_to_cpos() }
pub fn bench_key() -> Vec2<i32> { bench().xy().as_::<i32>().wpos_to_cpos() }

pub fn blind() -> impl Iterator<Item = (Vec3<i32>, Block)> {
    let start = garden().as_::<i32>();
    (-1..=1).flat_map(move |x| {
        (-1..=1).map(move |y| {
            let color = if x == 0 {
                Rgb::new(106, 157, 111)
            } else {
                Rgb::new(68, 112, 97)
            };
            (start + Vec3::new(x, y, 4), Block::new(K::Leaves, color))
        })
    })
}

pub fn restore(key: Vec2<i32>, chunk: &mut TerrainChunk, shaded: bool) {
    let base = key.cpos_to_wpos().with_z(0);
    let mut put = |p: Vec3<i32>, b| {
        chunk.set(p - base, b).expect("fixed station");
    };
    if key == bench_key() {
        let p = bench().as_::<i32>();
        for (y, colour) in [
            (-1, [135, 94, 167]),
            (0, [208, 148, 83]),
            (1, [47, 138, 135]),
        ] {
            put(
                p + Vec3::unit_y() * y,
                Block::new(K::Misc, Rgb::from(colour)),
            );
        }
    }
    if key == garden_key() {
        let p = garden().as_::<i32>();
        for y in [-1, 1] {
            for z in 0..4 {
                put(
                    p + Vec3::new(1, y, z),
                    Block::new(K::Wood, Rgb::new(116, 76, 54)),
                );
            }
        }
        if shaded {
            for (p, b) in blind() {
                put(p, b);
            }
        }
    }
}
