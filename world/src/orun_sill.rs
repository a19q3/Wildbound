//! Restore the moving silt from the room joint, independently of base terrain.
use common::{
    orun::{gallery, sill},
    terrain::{Block, BlockKind, CoordinateConversions, TerrainChunk},
    vol::WriteVol,
};
use vek::{Rgb, Vec2, Vec3};

pub fn ridge(raised: bool) -> (Vec3<i32>, Block) {
    let mud = if raised {
        Block::new(BlockKind::Earth, Rgb::new(158, 91, 52))
    } else {
        Block::empty()
    };
    (sill::ridge(), mud)
}

pub fn restore_ridge(key: Vec2<i32>, chunk: &mut TerrainChunk, raised: bool) {
    if key == gallery::key() {
        let (p, b) = ridge(raised);
        chunk
            .set(p - key.cpos_to_wpos().with_z(0), b)
            .expect("east landing");
    }
}
