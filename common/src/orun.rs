//! Wildbound district coordinates. x grows east, y grows south in the design.
//! Each design metre is one block. A point names the block under the feet.
use vek::{Vec2, Vec3};

pub const SEED: u32 = 130626853;
pub const VERSION: u32 = 3;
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

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const DISTRICT: &str = "orun";
pub const PROTOCOL: u32 = 2;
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub campaign: String,
    pub protocol: u32,
    pub package: [u8; 32],
}

impl Profile {
    pub fn new(campaign: String) -> Self {
        let mut hash = Sha256::new();
        for part in [
            b"ce3c52083a26a566dd252e30536ed70b21930aee".as_slice(),
            b"779fb670d464ba1344c4f715f8c46d6dc2ebd47c",
            include_bytes!("orun.rs"),
            include_bytes!("../../world/src/orun.rs"),
            include_bytes!("../../world/src/orun/water.rs"),
            include_bytes!("../../world/src/orun/arch.rs"),
            include_bytes!("../../assets/voxygen/voxel/sprite/orun/tread.vox"),
            include_bytes!("../../assets/voxygen/voxel/sprite/orun/socket.vox"),
            include_bytes!("../../assets/voxygen/voxel/sprite/orun/track.vox"),
        ] {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part);
        }
        Self {
            campaign,
            protocol: PROTOCOL,
            package: hash.finalize().into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Intent {
    FellOrchardTree,
    SetSluice { diverted: bool },
    SetPlank { fitted: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    pub id: Uuid,
    pub expected: i64,
    pub intent: Intent,
}

impl Command {
    pub fn digest(self) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(PROTOCOL.to_le_bytes());
        hash.update(self.expected.to_le_bytes());
        match self.intent {
            Intent::FellOrchardTree => {
                hash.update(b"fell:");
                hash.update(TREE_ID);
            },
            Intent::SetPlank { fitted } => {
                hash.update(b"plank:");
                hash.update(PLANK_ID);
                hash.update([u8::from(fitted)]);
            },
            Intent::SetSluice { diverted } => {
                hash.update(b"sluice:");
                hash.update(SLUICE_ID);
                hash.update([u8::from(diverted)]);
            },
        }
        hash.finalize().into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub epoch: i64,
    pub revision: i64,
    pub felled: bool,
    pub logs: i64,
    pub planked: bool,
    pub diverted: bool,
    pub crop_flow: i32,
    pub route_mm: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Felled,
    Opened,
    Closed,
    HostOnly,
    Stale,
    IdConflict,
    OutOfReach,
    Obstructed,
    Exhausted,
    Unavailable,
    Busy,
    Fitted,
    Salvaged,
    NeedTimber,
    Occupied,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Receipt {
    pub id: Uuid,
    pub outcome: Outcome,
    pub revision: i64,
    pub replay: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Update {
    pub state: Snapshot,
    pub is_host: bool,
    pub receipt: Option<Receipt>,
}
