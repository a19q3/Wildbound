//! A room sends the coordinates and reference digests of its mutable cells
//! once per join. Only native terrain messages can install blocks. A later
//! snapshot selects the expected digest independently for each layer.
pub mod dew;
pub mod firstlight;
pub mod nursery;
pub mod pollen;
pub mod pump;
pub mod species;
pub mod spring;
pub mod mist;
pub mod terrace;
pub mod wild;
pub mod spray;
pub mod temper;
pub mod wing;
pub mod work;
pub mod mill;
pub mod parcel;
pub mod voyage;

/// Private field notes about one range animal. The ID is local to the
/// campaign. It cannot authorize a Stable operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RangeSign {
    Shed,
    Intervention,
    Bond,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RangeNote {
    pub individual: common::uuid::Uuid,
    pub beat: u64,
    pub sign: RangeSign,
}

/// Only availability is public. The manifest travels on the crew's own chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Berth {
    Open,
    Recruiting,
    Full,
    Away,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SailingBoard {
    pub pelagos: Berth,
    pub mordane: Berth,
    pub carrier_away: bool,
}
use common::{
    orun::{self, Snapshot, gallery, jug},
    terrain::{Block, CoordinateConversions, TerrainChunk},
    vol::ReadVol,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vek::{Vec2, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layer {
    Orchard,
    Spring,
    Tread,
    Shallows,
    Herbs,
    Splash,
    Gallery(u8),
}

impl Layer {
    pub fn index(self, s: &Snapshot) -> usize {
        match self {
            Self::Orchard => s.felled.into(),
            Self::Spring => s.diverted.into(),
            Self::Tread => s.planked.into(),
            Self::Shallows => s.jug.remaining() as usize,
            Self::Herbs => s.jug.watered as usize,
            Self::Splash => s.jug.spilled as usize,
            Self::Gallery(i) => gallery::is_open(s.gallery, i).into(),
        }
    }

    fn variants(self) -> usize {
        match self {
            Self::Shallows => jug::RESERVE as usize + 1,
            Self::Herbs => jug::ROWS as usize + 1,
            _ => 2,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub key: Vec2<i32>,
    pub layer: Layer,
    cells: Vec<[u8; 3]>,
    hashes: Vec<[u8; 32]>,
}

impl Check {
    /// The builder runs once before a room starts. Verify that variants
    /// cover the same cells even if their generators use different orders.
    pub fn build(
        key: Vec2<i32>,
        layer: Layer,
        states: impl IntoIterator<Item = Vec<(Vec3<i32>, Block)>>,
    ) -> Self {
        let mut cells = Vec::new();
        let mut hashes = Vec::new();
        let origin = key.cpos_to_wpos().with_z(0);
        for mut state in states {
            state.sort_unstable_by_key(|(p, _)| (p.x, p.y, p.z));
            let mut h = Sha256::new();
            let mut positions = Vec::with_capacity(state.len());
            for (p, b) in state {
                assert_eq!(p.xy().wpos_to_cpos(), key);
                let pos = (p - origin)
                    .map(|v| u8::try_from(v).expect("Orun cell coordinate"))
                    .into_array();
                assert_ne!(positions.last(), Some(&pos));
                positions.push(pos);
                h.update(b.to_u32().to_le_bytes());
            }
            if hashes.is_empty() {
                cells = positions;
            } else {
                assert_eq!(cells, positions);
            }
            hashes.push(h.finalize().into());
        }
        let check = Self {
            key,
            layer,
            cells,
            hashes,
        };
        assert!(check.valid());
        check
    }

    /// Fixed overlays own these cells even in the empty variant.
    pub fn covers(&self, pos: Vec3<i32>) -> bool {
        if pos.xy().wpos_to_cpos() != self.key || !(0..=255).contains(&pos.z) {
            return false;
        }
        let local = pos - self.key.cpos_to_wpos().with_z(0);
        self.cells.binary_search(&local.as_::<u8>().into_array()).is_ok()
    }

    pub fn valid(&self) -> bool {
        let base = orun::world(Vec2::new(0, orun::WIDTH - 1)).wpos_to_cpos();
        let end = orun::world(Vec2::new(orun::WIDTH - 1, 0)).wpos_to_cpos();
        (base.x..=end.x).contains(&self.key.x)
            && (base.y..=end.y).contains(&self.key.y)
            && self.hashes.len() == self.layer.variants()
            && (1..=4096).contains(&self.cells.len())
            && self.cells.iter().all(|&[x, y, _]| x < 32 && y < 32)
            && self.cells.windows(2).all(|w| w[0] < w[1])
    }

    pub fn matches(&self, chunk: &TerrainChunk, index: usize) -> bool {
        let Some(expected) = self.hashes.get(index) else {
            return false;
        };
        let mut h = Sha256::new();
        for &[x, y, z] in &self.cells {
            let Ok(b) = chunk.get(Vec3::new(x, y, z).as_::<i32>()) else {
                return false;
            };
            h.update(b.to_u32().to_le_bytes());
        }
        let actual: [u8; 32] = h.finalize().into();
        &actual == expected
    }
}

/// Independent checks for the gallery voxels avoid enumerating every
/// possible combination of openings.
pub fn valid_plan(checks: &[Check]) -> bool {
    let tree = orun::world(orun::TREE);
    let arch = orun::world(orun::PLANK.xy());
    let required = [
        (Layer::Orchard, tree),
        (Layer::Orchard, tree + Vec2::unit_y()),
        (Layer::Spring, orun::world(orun::BOARD.xy())),
        (Layer::Spring, gallery::cell(0).unwrap().xy()),
        (Layer::Tread, arch),
        (Layer::Shallows, orun::world(jug::POOL.xy())),
        (Layer::Herbs, orun::world(jug::BED.xy())),
        (Layer::Splash, arch),
    ];
    checks.len() == 23 + usize::from(gallery::CELLS)
        && (0..gallery::CELLS).all(|i| {
            checks.iter().any(|c| {
                c.layer == Layer::Gallery(i) && c.key == gallery::key()
                    && c.cells.len() == 1 && {
                        let p = gallery::cell(i).unwrap() - c.key.cpos_to_wpos().with_z(0);
                        c.cells[0] == p.as_::<u8>().into_array()
                    }
            })
        })
        && checks.iter().filter(|c| c.layer == Layer::Spring).count() == 17
        && checks.iter().enumerate().all(|(i, c)| {
            c.valid()
                && !checks[..i]
                    .iter()
                    .any(|p| p.layer == c.layer && p.key == c.key)
        })
        && required.iter().all(|&(layer, pos)| {
            checks
                .iter()
                .any(|c| c.layer == layer && c.key == pos.wpos_to_cpos())
        })
}

/// A stable, private save slot for each permanent player. Exclude account
/// names, device keys and terrain versions so a change cannot silently
/// create a second save or skip the normal package compatibility check.
const SOLO_PREFIX: &str = "orun-solo-";

pub fn solo_campaign(player: common::uuid::Uuid) -> String {
    let digest = Sha256::digest(player.as_bytes());
    use std::fmt::Write;
    let mut name = SOLO_PREFIX.to_owned();
    for byte in &digest[..24] {
        write!(name, "{byte:02x}").unwrap();
    }
    name
}

pub fn is_solo(campaign: &str) -> bool {
    campaign.strip_prefix(SOLO_PREFIX).is_some_and(|suffix| {
        suffix.len() == 48
            && suffix
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    })
}

// Keep the transport adapter independent of the pinned voyage package.
// A passenger uses the committed landing even when a wider chart opens.
impl voyage::Port {
    pub fn constrain_on(
        self,
        coverage: common::terrain::exploration::Coverage,
        seat: usize,
        pos: &mut common::comp::Pos,
        velocity: &mut common::comp::Vel,
    ) -> bool {
        use common::terrain::exploration::MIN;
        if self == Self::Orun
            && pos.0.x >= MIN.x as f32 - 8.0
            && pos.0.y >= MIN.y as f32 - 8.0
        {
            coverage.constrain(pos, velocity)
        } else {
            self.constrain(seat, pos, velocity)
        }
    }
}
