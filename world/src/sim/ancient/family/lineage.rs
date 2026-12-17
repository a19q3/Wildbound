//! An ordered cross chooses which survey contributes the dominant spine
//! and which contributes the shell. No save, site or overlay is a parent.
use super::{Body, IRIA, ORUN, Shell, Specimen, Spine};
use serde::Serialize;
use sha2::{Digest, Sha256};

pub const REVISION: u32 = 1;
type Id = [u8; 16];

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Seeds {
    pub terrain: u32,
    pub climate: u32,
    pub ecology: u32,
    pub settlement: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Child {
    pub(super) body: Body,
    pub(super) moisture: f32,
    id: Id,
    parents: [Id; 2],
    birth: u64,
}

fn draw(domain: &[u8], input: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(b"wildbound/ancient/")
        .chain_update(REVISION.to_le_bytes())
        .chain_update(domain)
        .chain_update(input)
        .finalize()
        .into()
}

fn word(bytes: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap())
}

impl Specimen {
    pub fn id(self) -> Id {
        let hash = match self {
            Self::Orun => draw(b"founder", b"orun"),
            Self::Iria => draw(b"founder", b"iria"),
            Self::Juvenile => draw(b"study", b"fixed"),
            Self::Control(seed) => draw(b"control", &seed.to_le_bytes()),
            Self::Born(child) => return child.id,
        };
        hash[..16].try_into().unwrap()
    }

    pub fn seeds(self) -> Seeds {
        match self {
            Self::Orun | Self::Iria | Self::Juvenile => Seeds {
                terrain: common::orun::TERRAIN_SEED,
                climate: common::orun::CLIMATE_SEED,
                ecology: common::orun::SEED,
                settlement: common::orun::SETTLEMENT_SEED,
            },
            Self::Control(_) | Self::Born(_) => {
                let fields = draw(b"fields", &self.id());
                Seeds {
                    terrain: word(&fields, 0),
                    climate: word(&fields, 1),
                    ecology: word(&fields, 2),
                    settlement: word(&fields, 3),
                }
            },
        }
    }

    pub fn parents(self) -> Option<[Id; 2]> {
        if let Self::Born(child) = self {
            Some(child.parents)
        } else {
            None
        }
    }

    /// A birth number is local to the same ordered pair. Repeating an event
    /// reproduces the identity, linked traits and all four field seeds.
    pub fn cross(self, shell_parent: Self, birth: u64) -> Option<Self> {
        let parents = [self.id(), shell_parent.id()];
        if parents[0] == parents[1] {
            return None;
        }
        let mut key = [0u8; 40];
        key[..32].copy_from_slice(parents.as_flattened());
        key[32..].copy_from_slice(&birth.to_le_bytes());
        let id: Id = draw(b"child", &key)[..16].try_into().unwrap();
        let genes = draw(b"traits", &id);
        let weight = |i| f64::from(word(&genes, i)) / f64::from(u32::MAX);
        // Link the spine parameters and keep plate stiffness, number and
        // fracture response together. Pilot weights are tuning values.
        let blend = |a: f64, b: f64, t: f64| a + (b - a) * t;
        let s = 0.04 + 0.18 * weight(0);
        let p = 0.04 + 0.18 * weight(1);
        let a = self.body();
        let b = shell_parent.body();
        let spine = Spine {
            length: blend(a.spine.length, b.spine.length, s),
            bend: blend(a.spine.bend, b.spine.bend, s),
            uplift: blend(a.spine.uplift, b.spine.uplift, s),
            inlet: a.spine.inlet,
        };
        let shell = Shell {
            width: blend(b.shell.width, a.shell.width, p),
            ribs: blend(b.shell.ribs, a.shell.ribs, p).round(),
            strength: blend(b.shell.strength, a.shell.strength, p),
            fracture: blend(b.shell.fracture, a.shell.fracture, p),
            heat: blend(b.shell.heat, a.shell.heat, 0.04 + 0.26 * weight(2)),
        };
        let moisture = blend(
            self.moisture().into(),
            shell_parent.moisture().into(),
            0.25 + 0.5 * weight(3),
        ) as f32;
        Some(Self::Born(Child {
            body: Body { spine, shell },
            moisture,
            id,
            parents,
            birth,
        }))
    }

    pub(super) fn moisture(self) -> f32 {
        match self {
            Self::Orun => 0.14,
            Self::Iria => -0.26,
            Self::Juvenile => -0.06,
            Self::Control(_) => 0.,
            Self::Born(child) => child.moisture,
        }
    }

    // The broad control uses the old independent relief study's geometry
    // on the same grid and with the same erosion budget as the two siblings.
    pub(super) fn control() -> Body {
        Body {
            spine: Spine {
                length: 0.71,
                bend: -0.05,
                inlet: false,
                ..IRIA.spine
            },
            shell: Shell {
                width: 0.75,
                ribs: 5.,
                ..ORUN.shell
            },
        }
    }

    pub fn record(self) -> serde_json::Value {
        serde_json::json!({
            "revision": REVISION, "id":self.id(), "parents":self.parents(),
            "birth":if let Self::Born(child) = self { Some(child.birth) } else { None },
            "body":self.body(), "moisture":self.moisture(), "seeds":self.seeds()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::ancient::family::SIDE;
    use std::{collections::HashSet, fs};
    use vek::Vec2;

    #[test]
    fn ordered_contributions_are_repeatable_and_linked() {
        let (a, b) = (Specimen::Orun, Specimen::Iria);
        let mut ids = HashSet::new();
        for n in 0..256 {
            let c = a.cross(b, n).unwrap();
            assert!(ids.insert(c.id()));
            assert_eq!(c.record(), a.cross(b, n).unwrap().record());
            assert!(c.cross(c, n).is_none());
            assert_ne!(c.id(), b.cross(a, n).unwrap().id());
            assert_eq!(c.parents(), Some([a.id(), b.id()]));
            let body = c.body();
            assert!(body.spine.inlet && !b.cross(a, n).unwrap().body().spine.inlet);
            let f =
                (body.spine.length - ORUN.spine.length) / (IRIA.spine.length - ORUN.spine.length);
            assert!((0.039..=0.221).contains(&f));
            assert!(
                (body.spine.bend - ORUN.spine.bend - f * (IRIA.spine.bend - ORUN.spine.bend)).abs()
                    < 1e-9
            );
            assert!(body.shell.width > 0.77 && body.shell.ribs <= 10.);
            let next = c.cross(Specimen::Control(700), 41).unwrap();
            assert_eq!(next.parents().unwrap()[0], c.id());
            assert_ne!(next.body().spine, body.spine);
        }
    }

    #[test]
    fn coastlines_vary_between_siblings_and_survive_a_change_of_habitat() {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(8)
            .build()
            .unwrap();
        let cross = |n| Specimen::Orun.cross(Specimen::Iria, n).unwrap();
        let [a, b, control] = [cross(0), cross(1), Specimen::Control(0)].map(|c| {
            let dir = std::env::temp_dir()
                .join(format!("wildbound-birth-{:016x}", rand::random::<u64>()));
            let plan = c.plan();
            let (sim, hash) = plan.fresh(&pool, &dir).unwrap();
            assert_eq!(sim.get_size(), Vec2::broadcast(SIDE as u32));
            let mut other = cross(3).plan();
            other.terrain = plan.terrain;
            assert!(other.restore(&pool, &dir, hash).is_err());
            let mut ecology = plan;
            ecology.ecology ^= 0x6f32_b452;
            let new = ecology.restore(&pool, &dir, hash).unwrap();
            let mut changed = 0;
            let mut land = Vec::new();
            for (old, new) in sim.chunks.iter().zip(&new.chunks) {
                assert_eq!(
                    [
                        old.alt,
                        old.basement,
                        old.water_alt,
                        old.flux,
                        old.temp,
                        old.humidity
                    ],
                    [
                        new.alt,
                        new.basement,
                        new.water_alt,
                        new.flux,
                        new.temp,
                        new.humidity
                    ]
                );
                assert_eq!(old.downhill, new.downhill);
                changed += usize::from(old.tree_density != new.tree_density);
                land.push(!old.river.is_ocean());
            }
            assert!(changed > 1000);
            assert_eq!(land.len(), SIDE.pow(2) as usize);
            fs::remove_dir_all(dir).unwrap();
            land
        });
        let distance = |a: &[bool], b: &[bool]| a.iter().zip(b).filter(|(a, b)| a != b).count();
        let within = distance(&a, &b);
        let outside = [distance(&a, &control), distance(&b, &control)];
        println!("Land mask differences: siblings {within}, control {outside:?}");
        assert!(within > 0 && outside.iter().all(|&d| within < d));
    }
}
