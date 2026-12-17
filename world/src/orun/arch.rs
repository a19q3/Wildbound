//! At the east lip of the arch the trail falls from 28 to 27 m. A split
//! log rests on copper shoes. Its collision is the actual six-voxel deck.
use common::{
    orun::{self, PLANK},
    terrain::{Block, CoordinateConversions, SpriteKind, TerrainChunk},
    vol::WriteVol,
};
use vek::{Vec2, Vec3};

pub fn key() -> Vec2<i32> { orun::world(PLANK.xy()).wpos_to_cpos() }

pub fn surface(fitted: bool) -> Block {
    Block::air(if fitted {
        SpriteKind::OrunTread
    } else {
        SpriteKind::OrunSocket
    })
}

pub fn updates(fitted: bool) -> impl Iterator<Item = (Vec3<i32>, Block)> {
    orun::plank_cells()
        .into_iter()
        .map(move |p| (p, surface(fitted)))
}

pub(super) fn restore(k: Vec2<i32>, chunk: &mut TerrainChunk, fitted: bool) {
    if key() != k {
        return;
    }
    let origin = k.cpos_to_wpos().with_z(0);
    for (pos, block) in updates(fitted) {
        chunk.set(pos - origin, block).expect("arch tread");
    }
    // Offset pairs of water prints approach from C. The bright copper
    // sockets and the height of the lip remain readable in dry weather.
    for (dx, dy) in [(1, -1), (2, 0), (3, -1), (4, 0), (6, -1)] {
        let p = super::water::native(PLANK + Vec3::new(dx, dy, 0));
        chunk
            .set(p - origin, Block::air(SpriteKind::OrunTrack))
            .expect("arch prints");
    }
}

/// Check all three seats and both landings. Reject hidden gaps and low
/// ceilings even when the centre of the plank alone would fit.
pub fn matches(fitted: bool, get: impl Fn(Vec3<i32>) -> Option<Block>) -> bool {
    for p in orun::plank_cells() {
        if get(p) != Some(surface(fitted)) {
            return false;
        }
        for floor in [p, p + Vec3::unit_x(), p - Vec3::unit_x() + Vec3::unit_z()] {
            if get(floor - Vec3::unit_z()).is_none_or(|b| !b.kind().is_filled()) {
                return false;
            }
            let tread = floor == p;
            let start = i32::from(tread);
            let end = 3 + i32::from(tread && fitted);
            for dz in start..end {
                if get(floor + Vec3::unit_z() * dz)
                    .is_none_or(|b| b.is_solid() || b.kind().is_liquid())
                {
                    return false;
                }
            }
        }
    }
    true
}
