//! The tank is recessed into the pump-house floor. The only moving
//! blocks are air and shallow water, so draining never traps a keeper.
use common::{
    orun::{self, SEA},
    terrain::{Block, BlockKind, CoordinateConversions, TerrainChunk},
    vol::WriteVol,
};
use common_net::msg::orun::pump::Plate;
use vek::{Rgb, Vec2, Vec3};

pub fn key() -> Vec2<i32> { orun::world(Vec2::new(103, 395)).wpos_to_cpos() }

pub fn updates(plate: Plate) -> impl Iterator<Item = (Vec3<i32>, Block)> {
    let wet = Block::new(BlockKind::Water, Rgb::broadcast(0));
    let cells = plate.cells().map(move |(p, full)| (p, if full { wet } else { Block::empty() }));
    let support = |x| orun::world(Vec2::new(x, 395)).with_z(SEA + 23);
    let copper = |colour| Block::new(BlockKind::Misc, Rgb::from(colour));
    let loaded = if plate.tilted() { [196, 77, 32] } else { [49, 144, 139] };
    let spare = if plate.braced { loaded } else { [98, 85, 77] };
    cells.chain([(support(103), copper(loaded)), (support(100), copper(spare))])
}

pub fn restore(chunk: &mut TerrainChunk, plate: Plate) {
    let origin = key().cpos_to_wpos().with_z(0);
    let copper = Block::new(BlockKind::Misc, Rgb::new(177, 109, 58));
    for x in 100..=103 {
        for y in 393..=396 {
            if x == 100 || x == 103 || y == 393 || y == 396 {
                let p = orun::world(Vec2::new(x, y)).with_z(SEA + 23);
                chunk.set(p - origin, copper).expect("tank rim");
            }
        }
    }
    for (p, block) in updates(plate) {
        chunk.set(p - origin, block).expect("pump-house plate");
    }
}
