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
    let cells = plate
        .cells()
        .map(move |(p, full)| (p, if full { wet } else { Block::empty() }));
    let support = |x| orun::world(Vec2::new(x, 395)).with_z(SEA + 23);
    let copper = |colour| Block::new(BlockKind::Misc, Rgb::from(colour));
    let loaded = if plate.tilted() {
        [196, 77, 32]
    } else {
        [49, 144, 139]
    };
    let spare = if plate.braced { loaded } else { [98, 85, 77] };
    cells.chain([
        (support(103), copper(loaded)),
        (support(100), copper(spare)),
    ])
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

/// The colony measures the supply ports before the spill. While the tread
/// is wet one parcel is downstream, never in both locations at once.
pub fn surface(
    pulse: common_net::msg::orun::pump::Pulse,
) -> impl Iterator<Item = (Vec3<i32>, Block)> {
    use common::terrain::SpriteKind;
    let source = if pulse.plate.tilted() {
        orun::world(Vec2::new(109, 393)).with_z(SEA + 24)
    } else {
        orun::world(Vec2::new(105, 392)).with_z(SEA + 23)
    };
    let wet = pulse.door_flow().wet();
    let south = pulse.colony.notes & 2 != 0 || pulse.colony.southbound;
    let home =
        pulse.colony.notes & 1 != 0 || (pulse.colony.moving != 0 && !pulse.colony.southbound);
    let print = pulse.joint.step.last.is_some_and(|w| w.crossed);
    let tracks = [
        (106, 395, home || print),
        (107, 395, home || print),
        (108, 394, south),
        (109, 394, south),
    ]
    .into_iter()
    .map(move |(x, y, seen)| {
        let p = orun::world(Vec2::new(x, y)).with_z(SEA + 24);
        let block = if x == 107 && wet {
            Block::water(SpriteKind::OrunRunoff)
        } else if seen {
            Block::air(SpriteKind::OrunTrack)
        } else {
            Block::empty()
        };
        (p, block)
    });
    updates(pulse.plate)
        .map(move |(p, b)| {
            (
                p,
                if wet && p == source {
                    Block::empty()
                } else {
                    b
                },
            )
        })
        .chain(tracks)
}
