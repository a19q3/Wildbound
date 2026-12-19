//! Orun local metres. The landing and crest share XY but not a floor.
use vek::{Vec2, Vec3};

pub const CENTRE: Vec2<i32> = Vec2::new(211, 250);
pub const FLOOR: i32 = 22;
pub const RISE: i32 = 42;
pub const GATE: Vec3<i32> = Vec3::new(211, 285, FLOOR);
pub const HOLLOW: Vec3<i32> = Vec3::new(211, 250, FLOOR);
pub const CREST: Vec3<i32> = Vec3::new(211, 250, FLOOR + RISE);
pub const NURSERY: Vec3<i32> = Vec3::new(211, 217, FLOOR);

/// Leave the low trail, stair treads and the crest open to every resident.
pub fn passage(local: Vec2<i32>) -> bool {
    let d = local - CENTRE;
    let x = d.x.abs();
    trail(local.y).is_some_and(|(u, _)| local.x.abs_diff(u) <= 2)
        || (x <= 4 && (-39..=42).contains(&d.y))
        || ((26..=32).contains(&x) && (-3..=33).contains(&d.y))
        || (x <= 32 && (d.y.abs() <= 3 || (25..=28).contains(&d.y)))
}

/// Centreline of the path from the north foot of the arch to the garden.
/// Snap the bends to whole blocks so both sides of a seam agree.
pub fn trail(y: i32) -> Option<(i32, f32)> {
    let (a, b) = match y {
        286..=334 => (GATE, Vec3::new(175, 334, 28)),
        217..=285 => (NURSERY, GATE),
        139..=216 => (Vec3::new(198, 139, 36), NURSERY),
        _ => return None,
    };
    let t = (y - a.y) as f32 / (b.y - a.y) as f32;
    Some((
        a.x + ((b.x - a.x) as f32 * t).round() as i32,
        a.z as f32 + (b.z - a.z) as f32 * t,
    ))
}
