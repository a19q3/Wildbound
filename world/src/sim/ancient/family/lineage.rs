//! An ordered cross chooses which survey contributes the dominant spine
//! and which contributes the shell. No save, site or overlay is a parent.
use super::{Body, IRIA, ORUN, Shell, Specimen, Spine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const REVISION: u32 = 1;
type Id = [u8; 16];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
            Self::Orun | Self::Iria | Self::Coast(_) => draw(b"founder", self.name().as_bytes()),
            Self::Juvenile => draw(b"study", b"fixed"),
            Self::Control(seed) => draw(b"control", &seed.to_le_bytes()),
            Self::Born(child) => return child.id,
        };
        hash[..16].try_into().unwrap()
    }

    pub fn seeds(self) -> Seeds {
        match self {
            Self::Orun | Self::Iria | Self::Coast(_) | Self::Juvenile => super::CAMPAIGN.seeds,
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
        self.inherit(shell_parent, birth, self.body(), shell_parent.body())
    }

    fn inherit(self, shell_parent: Self, birth: u64, a: Body, b: Body) -> Option<Self> {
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
            Self::Coast(c) => c.profile().moisture,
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

// Only immutable generation inputs travel with a birth. The saved body is
// authoritative for its own traits. The caller supplies the expected family
// and birth number so replacing a record with a sibling still fails.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    revision: u32,
    id: Id,
    parents: Option<[Id; 2]>,
    birth: Option<u64>,
    body: Body,
    moisture: f32,
    seeds: Seeds,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    identity: Identity,
    relief: [u8; 32],
    binding: Option<Binding>,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Binding {
    generator: u32,
    drainage: u32,
    checksum: [u8; 32],
}

impl Binding {
    fn new(identity: &serde_json::Value, relief: [u8; 32]) -> std::io::Result<Self> {
        let generator = super::super::REVISION;
        let drainage = super::super::drainage::VERSION;
        let data = serde_json::to_vec(&(generator, drainage, identity, relief))?;
        Ok(Self {
            generator,
            drainage,
            checksum: draw(b"body-record", &data),
        })
    }
}

impl Specimen {
    /// Keep the original human-readable body.json layout. Bind its exact
    /// numeric inputs and source relief to both deterministic passes.
    pub fn archive(self, relief: [u8; 32]) -> std::io::Result<Vec<u8>> {
        let identity = self.record();
        let binding = Binding::new(&identity, relief)?;
        Ok(serde_json::to_vec_pretty(&serde_json::json!({
            "identity":identity, "relief":relief, "binding":binding
        }))?)
    }

    pub fn reopen(self, data: &[u8]) -> std::io::Result<(Self, [u8; 32])> {
        let invalid =
            || std::io::Error::new(std::io::ErrorKind::InvalidData, "incompatible body record");
        let Archive {
            identity,
            relief,
            binding,
        } = serde_json::from_slice(data)?;
        if identity.revision != REVISION
            || identity.id != self.id()
            || identity.parents != self.parents()
            || identity.seeds != self.seeds()
            || !identity.body.valid()
            || !(-1.0..=1.0).contains(&identity.moisture)
        {
            return Err(invalid());
        }
        let restored = match self {
            Self::Born(child) if identity.birth == Some(child.birth) => Self::Born(Child {
                body: identity.body,
                moisture: identity.moisture,
                ..child
            }),
            Self::Born(_) => return Err(invalid()),
            _ if identity.birth.is_none() => self,
            _ => return Err(invalid()),
        };
        if let Some(binding) = binding {
            if identity.body != restored.body()
                || identity.moisture != restored.moisture()
                || binding != Binding::new(&restored.record(), relief)?
            {
                return Err(invalid());
            }
        } else {
            // Unbound v1 studies require their exact original provenance.
            // Never silently re-sign or overwrite an older study.
            let old = serde_json::json!({"identity":self.record(),"relief":relief});
            if data != serde_json::to_vec_pretty(&old)? {
                return Err(invalid());
            }
        }
        Ok((restored, relief))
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
    fn saved_child_outlives_a_parent_template_change() {
        use crate::sim::ancient::drainage::{DISTRICT, Drainage};
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(8)
            .build()
            .unwrap();
        let (a, b) = (Specimen::Orun, Specimen::Iria);
        let child = a.cross(b, 42).unwrap();
        let root =
            std::env::temp_dir().join(format!("wildbound-family-{:016x}", rand::random::<u64>()));
        fs::create_dir(&root).unwrap();
        let dir = root.join("child");
        let (original, pin) = child.plan().fresh(&pool, &dir).unwrap();
        let json = child.archive(pin).unwrap();
        fs::write(dir.join("body.json"), &json).unwrap();

        // A new parental template changes one plate parameter. District
        // (6,8) crosses the western ribs just off the equatorial spine.
        let mut template = b.body();
        template.shell.ribs += 4.;
        let revised = a.inherit(b, 42, a.body(), template).unwrap();
        assert_eq!(child.seeds(), revised.seeds());
        assert_eq!(child.id(), revised.id());
        let mut control = revised.body();
        assert_ne!(control.shell.ribs, child.body().shell.ribs);
        control.shell.ribs = child.body().shell.ribs;
        assert_eq!(control, child.body());
        let (changed, changed_hash) = revised.plan().fresh(&pool, &root.join("variant")).unwrap();
        let bytes = fs::read(dir.join("body.json")).unwrap();
        let (frozen, relief) = revised.reopen(&bytes).unwrap();
        assert_eq!((frozen, relief), (child, pin));
        // Regenerate independently, then verify the original native cache.
        let (again, hash) = frozen.plan().fresh(&pool, &root.join("rebuilt")).unwrap();
        assert_eq!(pin, hash);
        let cached = frozen.plan().restore(&pool, &dir, hash).unwrap();
        let outlets = |sim| Drainage::build(sim).unwrap().outlets().collect::<Vec<_>>();
        let baseline = outlets(&original);
        assert_eq!(outlets(&again), baseline);
        assert_eq!(outlets(&cached), baseline);
        let district = |sim| {
            outlets(sim)
                .into_iter()
                .filter(|o| o.from.map(|n| n / DISTRICT) == [6, 8])
                .collect::<Vec<_>>()
        };
        let (old, new) = (district(&original), district(&changed));
        assert_ne!(old, new);
        let profile = |sim: &crate::sim::WorldSim, key| {
            let c = sim.get(key).unwrap();
            (
                c.alt,
                c.downhill,
                c.get_biome(),
                c.tree_density,
                c.is_underwater(),
                c.near_cliffs(),
            )
        };
        let (mut habitat, mut passage) = (0, 0);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let k = vek::Vec2::new(x, y);
                let initial = profile(&original, k);
                assert_eq!(initial, profile(&again, k));
                assert_eq!(initial, profile(&cached, k));
                if (x / DISTRICT as i32, y / DISTRICT as i32) == (6, 8) {
                    let v = profile(&changed, k);
                    habitat += usize::from(initial.2 != v.2);
                    passage += usize::from((initial.4, initial.5) != (v.4, v.5));
                }
            }
        }
        println!(
            "Orun x Iria 42 ribs {} -> {} district (6,8) outlets {} -> {} biome_changes={habitat} \
             water_or_cliff_changes={passage}",
            child.body().shell.ribs,
            revised.body().shell.ribs,
            old.len(),
            new.len()
        );
        assert!(habitat > 0 && passage > 0);

        use crate::sim::ancient::drainage::habitat::{Habitat, xy};
        let birth = Habitat::build(child, pin, &original).unwrap();
        let data = birth.archive().unwrap();
        let saved = Habitat::reopen(frozen, relief, &data).unwrap();
        let variant = Habitat::build(revised, changed_hash, &changed).unwrap();
        // Same lineage and seed. Reject a new anatomy bound to the old survey.
        assert!(Habitat::reopen(revised, pin, &data).is_err());
        assert_eq!(birth.patches(), saved.patches());
        assert_eq!(birth.corridors(), saved.corridors());
        for sim in [&again, &cached] {
            assert_eq!(birth.digest(), Habitat::build(frozen, pin, sim).unwrap().digest());
        }
        let here = |i| xy(i).map(|n| n / DISTRICT) == [6, 8];
        let region = |h: &Habitat| h.pulse(None, None).unwrap().stock.into_iter()
            .filter(|(key, _)| here(key.0)).collect::<Vec<_>>();
        assert_ne!(region(&birth), region(&variant));
        assert_eq!(region(&birth), region(&saved));
        let broken = |from: &Habitat, to: &Habitat| from.corridors().values().filter(|edge| {
            edge.path.windows(2).any(|w| (here(w[0]) || here(w[1])) && !to.step(w[0], w[1]))
        }).count();
        let (lost, gained) = (broken(&birth, &variant), broken(&variant, &birth));
        // Compare all opposite-edge pairs whose ends stay dry in both
        // worlds. A relocated spring alone cannot change this measurement.
        let cell = |x, y| ((8 * DISTRICT + y) * SIDE as usize + 6 * DISTRICT + x) as u16;
        let (mut pairs, mut closed, mut opened, mut shifted) = (0, 0, 0, 0);
        for i in 0..DISTRICT {
            for j in 0..DISTRICT {
                for (a, b) in [(cell(0, i), cell(DISTRICT - 1, j)), (cell(i, 0), cell(j, DISTRICT - 1))] {
                    if [a, b].iter().any(|&p| !birth.dry(p) || !variant.dry(p)) {
                        continue;
                    }
                    pairs += 1;
                    let path = birth.crossing(a, b, None);
                    let changed = variant.crossing(a, b, None);
                    assert_eq!(path, saved.crossing(a, b, None));
                    match (path, changed) {
                        (Some(_), None) => closed += 1,
                        (None, Some(_)) => opened += 1,
                        (Some(p), Some(q)) if p != q => shifted += 1,
                        _ => {},
                    }
                }
            }
        }
        println!("District (6,8) corridors lost={lost} gained={gained}, springs {} -> {}, \
            fixed pairs={pairs} closed={closed} opened={opened} rerouted={shifted}",
            region(&birth).len(), region(&variant).len());
        assert!(pairs > 0 && closed + opened > 0);

        assert!(a.cross(b, 43).unwrap().reopen(&bytes).is_err());
        for field in ["identity", "binding", "relief"] {
            let mut v: serde_json::Value = serde_json::from_slice(&json).unwrap();
            match field {
                "identity" => v["identity"]["body"]["shell"]["ribs"] = 7.into(),
                "binding" => v["binding"]["drainage"] = 100.into(),
                _ => v["relief"][0] = (pin[0] ^ 1).into(),
            }
            assert!(
                child
                    .reopen(&serde_json::to_vec_pretty(&v).unwrap())
                    .is_err()
            );
        }
        assert_eq!(fs::read(dir.join("body.json")).unwrap(), bytes);
        fs::remove_dir_all(root).unwrap();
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
