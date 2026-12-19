//! The inlet faces south-west. The high side of the catchment continues
//! north-east into a rib. The same datum feeds native drainage and voxels.
use super::{Overlay, surface};
use common::{orun, terrain::TerrainChunkSize};
use vek::Vec2;

// Signed distance from the last district column, positive outside.
pub(crate) fn edge(p: Vec2<i32>) -> i32 { (-p.x).max(-p.y).max(p.x.max(p.y) - (orun::WIDTH - 1)) }

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Heights relative to the water surface, in metres.
pub(crate) fn rib(p: Vec2<i32>) -> f32 {
    let up = (p.x - p.y) as f32;
    let across = (p.x + p.y - orun::WIDTH) as f32;
    let fold = (across * 0.018 + up * 0.003).sin() * 6. + (across * 0.041 - up * 0.007).cos() * 2.;
    let height = 9. + up * 0.098 - across.abs() * 0.028 + fold;
    height.max(-7. - 0.017 * edge(p).max(0) as f32)
}

pub(super) fn join(p: Vec2<i32>, district: f32) -> f32 {
    let d = edge(p);
    if d <= -80 {
        return district;
    }
    let t = smooth((d + 80) as f32 / 76.);
    district + (rib(p) - district) * t
}

// Stamp the protected catchment before computing sinks and flow. Outside it,
// blend into the native eroded surface, leaving the sediment depth intact.
pub(crate) fn grade(key: Vec2<i32>, natural: f64) -> f64 {
    let p = orun::local(TerrainChunkSize::center_wpos(key));
    let d = edge(p);
    if d <= 0 {
        let (pad, _) = super::contour(p, Overlay::default());
        return f64::from(super::elevation(p, pad));
    }
    if d >= 640 {
        return natural;
    }
    let t = smooth((d - 128) as f32 / 512.) as f64;
    f64::from(rib(p)) * (1. - t) + natural * t
}

/// Keep incidental native sites and their approaches outside the works.
pub(crate) fn reserved(key: Vec2<i32>, margin: i32) -> bool {
    edge(orun::local(TerrainChunkSize::center_wpos(key))) <= margin
}

/// Resolve the detailed height at the cut between the settlement and native
/// layers. BlockGen includes the integer part of alt in the solid column.
/// The district uses the first open cell as floor, hence the half-cell bias.
pub(crate) fn align(wpos: Vec2<i32>, col: &mut crate::column::ColumnSample<'_>) {
    let p = orun::local(wpos);
    let d = edge(p);
    if d >= 96 {
        return;
    }
    let height = if d <= 0 {
        surface(p, Overlay::default()).0 as f32
    } else {
        orun::SEA as f32 + rib(p).round()
    };
    let t = smooth((d - 8) as f32 / 88.);
    let z = height - 0.5;
    let sediment = (col.alt - col.basement).max(2.);
    col.alt = z + (col.alt - z) * t;
    col.riverless_alt = z + (col.riverless_alt - z) * t;
    col.basement = col.alt - sediment;
    let sea = orun::SEA as f32;
    col.water_level = sea + (col.water_level - sea) * t;
    col.ice_depth *= t;
    col.warp_factor *= t;
    col.cliff_height *= t;
    col.cliff_offset *= t;
    col.tree_density *= t;
    col.rock_density *= t;
    col.spawn_rate *= t;
}
