//! Wildbound district coordinates. x grows east, y grows south in the design.
//! Each design metre is one block. A point names the block under the feet.
use vek::{Vec2, Vec3};

pub const SEED: u32 = 130626853;
pub const VERSION: u32 = 6;
pub const TERRAIN_SEED: u32 = 3582734543;
pub const CLIMATE_SEED: u32 = 20471;
pub const SETTLEMENT_SEED: u32 = 8701;
/// SHA-256 of the body parameters and the approved native surface/basement file.
/// Part of the authenticated campaign package, independent of the cache location.
pub const RELIEF: [u8; 32] = [
    74, 239, 120, 17, 25, 82, 124, 7, 186, 68, 132, 147, 186, 161, 86, 111,
    9, 22, 199, 68, 239, 154, 205, 111, 200, 177, 146, 40, 247, 163, 35, 34,
];
pub const WIDTH: i32 = 512;
pub const SEA: i32 = 140;
pub const NORTH_WEST: Vec2<i32> = Vec2::new(1024, 1535);
pub const TREE_ID: &str = "orun.a.orchard.01";
pub const TREE: Vec2<i32> = Vec2::new(112, 384);
pub const SITES: [(&str, Vec3<i32>); 7] = [
    ("Pump house", Vec3::new(112, 398, 24)),
    ("Broken arch", Vec3::new(172, 338, 28)),
    ("Reed pool", Vec3::new(258, 326, 21)),
    ("Spring cut", Vec3::new(350, 246, 42)),
    ("Mist saddle", Vec3::new(306, 152, 54)),
    ("Night garden", Vec3::new(198, 130, 36)),
    ("Ring overlook", Vec3::new(110, 222, 68)),
];
pub fn world(p: Vec2<i32>) -> Vec2<i32> { NORTH_WEST + Vec2::new(p.x, -p.y) }
pub fn local(p: Vec2<i32>) -> Vec2<i32> {
    let d = p - NORTH_WEST;
    Vec2::new(d.x, -d.y)
}
pub fn inside(p: Vec2<i32>) -> bool { (0..WIDTH).contains(&p.x) && (0..WIDTH).contains(&p.y) }
pub fn feet(site: Vec3<i32>) -> Vec3<f32> {
    let xy = world(Vec2::new(site.x, site.y));
    Vec3::new(xy.x as f32 + 0.5, xy.y as f32 + 0.5, (SEA + site.z) as f32)
}

pub const DISTRICT: &str = "orun";
pub const PROTOCOL: u32 = 93;
pub const PLANK_ID: &str = "orun.b.arch.tread.01";
pub const PLANK: Vec3<i32> = Vec3::new(179, 337, 27);

pub fn plank_cells() -> [Vec3<i32>; 3] {
    let center = world(PLANK.xy()).with_z(SEA + PLANK.z);
    [center - Vec3::unit_y(), center, center + Vec3::unit_y()]
}

pub fn plank_rim() -> Vec3<f32> { feet(PLANK) + Vec3::unit_z() * 1.05 }

pub const SLUICE_ID: &str = "orun.d.spring.01";
pub const BOARD: Vec3<i32> = Vec3::new(352, 246, 42);
pub fn board() -> Vec3<f32> { feet(BOARD) + Vec3::unit_z() * 0.5 }
pub const TRUNK_HEIGHT: i32 = SEA + 24;
pub const REACH: f32 = 4.5;
pub fn trunk() -> Vec3<f32> {
    let p = world(TREE).as_::<f32>();
    Vec3::new(p.x + 0.5, p.y + 1., TRUNK_HEIGHT as f32 + 1.)
}
