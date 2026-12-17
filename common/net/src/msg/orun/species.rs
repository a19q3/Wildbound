//! Names survive display-name, body-enum and file-path changes. This first
//! adapter supports small quadrupeds that can carry a two-unit load.
use super::dew::Action;
use common::assets::{AssetExt, DotVox};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::OnceLock};

pub type Id = arrayvec::ArrayString<48>;
pub const DEWGULLET: &str = "wildbound:dewgullet";
const SOURCE: &str = include_str!("../../../../../assets/common/orun/carriers.ron");
const JOINTS: [&str; 15] = [
    "chest", "head", "bill", "fan_l", "fan_r", "empty", "half", "full", "tail", "leg_fl", "leg_fr",
    "leg_bl", "leg_br", "lids", "bowl",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u16,
    species: Vec<Definition>,
}

#[derive(Deserialize, PartialEq)]
enum Skeleton {
    QuadrupedSmall,
}
#[derive(Deserialize, PartialEq)]
enum Trait {
    Diurnal,
}
#[derive(Deserialize, PartialEq)]
enum Work {
    Irrigation,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub id: Id,
    pub appearance: u16,
    pub model: String,
    pub grid: u32,
    skeleton: Skeleton,
    joints: Vec<String>,
    traits: Vec<Trait>,
    actions: Vec<Action>,
    work: Vec<Work>,
}

pub struct Registry {
    definitions: BTreeMap<Id, Definition>,
    pub digest: [u8; 32],
}

impl Registry {
    pub fn get(&self, id: &str) -> Result<&Definition, String> {
        self.definitions
            .get(id)
            .ok_or_else(|| format!("unknown carrier {id}"))
    }

    fn compile(source: &str) -> Result<Self, String> {
        use Action::*;
        let input: Manifest = ron::from_str(source).map_err(|e| e.to_string())?;
        if input.version != 1 {
            return Err("unsupported species manifest".into());
        }
        let mut hash = Sha256::new();
        hash.update(source);
        let mut definitions = BTreeMap::new();
        for item in input.species {
            let id = item.id;
            let word = |s: &str| {
                !s.is_empty()
                    && s.bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
            };
            if !id
                .split_once(':')
                .is_some_and(|(ns, name)| word(ns) && word(name))
                || definitions.contains_key(&id)
            {
                return Err(format!("invalid or duplicate species {id}"));
            }
            let required = [Drink, Haul, Sulk, Return, Pour, Offer, Home];
            if item.appearance == 0
                || item.skeleton != Skeleton::QuadrupedSmall
                || item.joints != JOINTS
                || item.traits != [Trait::Diurnal]
                || item.work != [Work::Irrigation]
                || item.actions.len() != required.len()
                || !required.iter().all(|a| item.actions.contains(a))
            {
                return Err(format!("incompatible carrier {id}"));
            }
            let asset = DotVox::load(&item.model).map_err(|e| format!("{id}: {e}"))?;
            let vox = asset.read();
            if vox.0.models.len() != JOINTS.len() || !matches!(item.grid, 32 | 48) {
                return Err(format!("missing carrier parts for {id}"));
            }
            for model in &vox.0.models {
                let size = model.size;
                if model.voxels.is_empty() || [size.x, size.y, size.z] != [item.grid; 3] {
                    return Err(format!("invalid carrier part for {id}"));
                }
                hash.update((model.voxels.len() as u64).to_le_bytes());
                for v in &model.voxels {
                    hash.update([v.x, v.y, v.z, v.i]);
                }
            }
            for c in &vox.0.palette {
                hash.update([c.r, c.g, c.b, c.a]);
            }
            definitions.insert(id, item);
        }
        let out = Self {
            definitions,
            digest: hash.finalize().into(),
        };
        out.get(DEWGULLET)?;
        Ok(out)
    }
}

pub fn registry() -> Result<&'static Registry, String> {
    static CACHE: OnceLock<Result<Registry, String>> = OnceLock::new();
    CACHE
        .get_or_init(|| Registry::compile(SOURCE))
        .as_ref()
        .map_err(Clone::clone)
}

// The 32-cell comparison is a data-only second definition. Never spawn
// this fixture in the production campaign.
#[doc(hidden)]
pub fn comparison() -> Result<Registry, String> {
    let data = SOURCE.replacen(
        "species: [",
        &format!("species: [{}", include_str!("comparison.ron")),
        1,
    );
    Registry::compile(&data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn carrier_definitions() {
        let one = registry().unwrap();
        let two = comparison().unwrap();
        assert_ne!(one.digest, two.digest);
        assert!(one.get("fixture:reed").is_err());
        assert_eq!(two.get("fixture:reed").unwrap().grid, 32);
        assert_eq!(two.get(DEWGULLET).unwrap().grid, 48);
        for (before, after) in [
            ("leg_bl", "leg_fl"),
            ("Offer", "Bite"),
            ("dewgullet48", "absent"),
            ("version: 1", "version: 2"),
        ] {
            assert!(Registry::compile(&SOURCE.replace(before, after)).is_err());
        }
        let duplicate = SOURCE.replace(
            "species: [",
            &format!(
                "species: [{}",
                include_str!("comparison.ron").replace("fixture:reed", DEWGULLET)
            ),
        );
        assert!(Registry::compile(&duplicate).is_err());
    }
}
