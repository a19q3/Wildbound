//! Matched-scale anatomy studies. These profiles cannot be selected by a room.
//! Hold the noise fields constant so that landform differences have a cause.
pub mod coasts;
pub mod lineage;
use super::{GenOpts, Plan, Shape};
use noise::{NoiseFn, SuperSimplex};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use vek::Vec2;

pub const SIDE: i32 = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Specimen {
    Orun,
    Iria,
    Coast(coasts::Coast),
    Juvenile,
    Born(lineage::Child),
    Control(u64),
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Spine {
    length: f64,
    bend: f64,
    uplift: f64,
    inlet: bool,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Shell {
    width: f64,
    ribs: f64,
    strength: f64,
    fracture: f64,
    heat: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    spine: Spine,
    shell: Shell,
}

// Calibration of generation revision 1. Old offspring must not rescale
// their permeability or crest height when a founder template changes.
const UPLIFT_SCALE: f64 = 0.23;
const FRACTURE_SCALE: f64 = 0.10;

const ORUN: Body = Body {
    spine: Spine {
        length: 0.88,
        bend: 0.07,
        uplift: UPLIFT_SCALE,
        inlet: true,
    },
    shell: Shell {
        width: 0.67,
        ribs: 17.,
        strength: 1.,
        fracture: FRACTURE_SCALE,
        heat: 0.09,
    },
};

/// The live district keeps its original v6 terrain and authored coordinates.
/// Neither a room overlay nor a future child is allowed to replace this pin.
pub(crate) struct Campaign {
    pub version: u32,
    pub relief: [u8; 32],
    pub seeds: lineage::Seeds,
    pub sites: &'static [(&'static str, vek::Vec3<i32>)],
    anatomy: Body,
}

pub(crate) const CAMPAIGN: Campaign = Campaign {
    version: common::orun::VERSION,
    relief: common::orun::RELIEF,
    seeds: lineage::Seeds {
        terrain: common::orun::TERRAIN_SEED,
        climate: common::orun::CLIMATE_SEED,
        ecology: common::orun::SEED,
        settlement: common::orun::SETTLEMENT_SEED,
    },
    sites: &common::orun::SITES,
    anatomy: ORUN,
};

impl Campaign {
    pub(super) fn validate(&self) -> std::io::Result<()> {
        let mut sites = std::collections::HashSet::new();
        if !self.anatomy.valid()
            || self.sites.len() != 7
            || !self.sites.iter().all(|(name, p)| {
                !name.is_empty() && common::orun::inside(p.xy()) && sites.insert(p.xy())
            })
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "invalid Orun definition",
            ));
        }
        Ok(())
    }
}

const IRIA: Body = Body {
    spine: Spine {
        length: 0.68,
        bend: -0.115,
        uplift: 0.048,
        inlet: false,
    },
    shell: Shell {
        width: 0.81,
        ribs: 7.,
        strength: 0.32,
        fracture: 0.018,
        heat: 1.,
    },
};

// Use one deformation field across the three controlled studies. Flexing
// changes the joint spacing and shoreline together. It is independent of
// vegetation and absent from the already published campaign coordinates.
fn folded(key: Vec2<i32>, terrain: u32) -> Vec2<f64> {
    static FOLDS: LazyLock<SuperSimplex> = LazyLock::new(|| SuperSimplex::new(Plan::ORUN.terrain));
    let p = (key.map(f64::from) + 0.5) * (2. / f64::from(SIDE)) - 1.;
    let delta = terrain ^ Plan::ORUN.terrain;
    let phase = Vec2::new(f64::from(delta & 65535), f64::from(delta >> 16)) / 512.;
    let warp = |offset| {
        let f = |k| FOLDS.get([p.x * k + offset + phase.x, p.y * k + phase.y]);
        0.093 * f(3.6) + 0.034 * f(9.5) + 0.014 * f(23.) + 0.006 * f(55.)
    };
    p + Vec2::new(warp(0.), warp(17.))
}

impl Body {
    fn valid(self) -> bool {
        let Self { spine, shell } = self;
        [spine.length, shell.width]
            .into_iter()
            .all(|x| x > 0. && x <= 1.)
            && (-1.0..=1.0).contains(&spine.bend)
            && [spine.uplift, shell.strength, shell.fracture, shell.heat]
                .into_iter()
                .all(|x| (0.0..=1.0).contains(&x))
            && (1.0..=64.0).contains(&shell.ribs)
            && shell.ribs.fract() == 0.
    }

    fn plate(self, p: Vec2<f64>) -> (f64, f64, f64) {
        let along = p.y / self.spine.length;
        let x = p.x - self.spine.bend * (along * 3.).sin();
        let flank = x / self.shell.width;
        let phase = (along - 0.15 * flank * flank + 0.11 * x) * self.shell.ribs * 0.5 + 0.5;
        (along, flank, phase)
    }

    fn section(self, p: Vec2<f64>) -> (f64, f64, f64) {
        let (along, flank, phase) = self.plate(p);
        (along, flank, phase.rem_euclid(1.))
    }
}

impl Specimen {
    pub const ALL: [Self; 3] = [Self::Orun, Self::Iria, Self::Juvenile];

    pub fn name(self) -> &'static str {
        match self {
            Self::Orun => "orun",
            Self::Iria => "iria",
            Self::Coast(c) => c.profile().name,
            Self::Juvenile => "juvenile",
            Self::Born(_) => "offspring",
            Self::Control(_) => "control",
        }
    }

    fn body(self) -> Body {
        match self {
            Self::Born(child) => child.body,
            Self::Control(_) => Self::control(),
            Self::Orun => ORUN,
            Self::Iria => IRIA,
            Self::Coast(c) => c.profile().body,
            Self::Juvenile => Body {
                spine: ORUN.spine,
                shell: IRIA.shell,
            },
        }
    }

    pub fn plan(self) -> Plan {
        let seeds = self.seeds();
        Plan {
            shape: Shape::Study(self),
            terrain: seeds.terrain,
            climate: seeds.climate,
            ecology: seeds.ecology,
        }
    }

    pub(super) fn options() -> GenOpts {
        GenOpts {
            x_lg: SIDE.ilog2(),
            y_lg: SIDE.ilog2(),
            scale: 1.,
            erosion_quality: 0.15,
            ..GenOpts::default()
        }
    }

    // The native pass ranks elevations inside each land mask. Apply shell
    // compliance after ranking or even a soft carapace produces tall peaks.
    pub(in crate::sim) fn uplift(self, key: Vec2<i32>, terrain: u32) -> f64 {
        let Body { spine, shell } = self.body();
        let (_, flank, _) = self.body().section(folded(key, terrain));
        let backbone = (-12. * flank * flank).exp();
        shell.strength + (1. - shell.strength) * backbone * (spine.uplift / UPLIFT_SCALE)
    }

    /// Index of the nearest joint, counted from the ancestral midline.
    /// The same unwrapped phase also feeds the continuous relief field.
    pub(super) fn joint(self, key: Vec2<i32>) -> i16 {
        self.body().plate(folded(key, self.seeds().terrain)).2.round() as i16
    }

    /// Fracture response on the same warped plate boundaries used by relief.
    /// This is a siting clue, never a source of free water.
    pub fn permeability(self, key: Vec2<i32>) -> f32 {
        let body = self.body();
        let (_, _, joint) = body.section(folded(key, self.seeds().terrain));
        let seam = (-150. * joint.min(1. - joint).powi(2)).exp();
        (seam * body.shell.fracture / FRACTURE_SCALE) as f32
    }

    // Geothermal potential along shell joints. The hotspots influence
    // temperature, evaporative loss and forest cover before biome selection.
    pub fn geothermal(self, key: Vec2<i32>) -> f32 { self.heat(key, self.seeds().terrain) }

    fn heat(self, key: Vec2<i32>, terrain: u32) -> f32 {
        let shell = self.body().shell;
        let (along, flank, joint) = self.body().section(folded(key, terrain));
        let vents = 0.6 + 0.4 * (flank * 18. + along * 5.).cos();
        (shell.heat * (-44. * joint.min(1. - joint).powi(2)).exp() * vents) as f32
    }

    pub(in crate::sim) fn climate(
        self,
        key: Vec2<i32>,
        temp: f32,
        humidity: f32,
        terrain: u32,
    ) -> (f32, f32) {
        let heat = self.heat(key, terrain);
        let moisture = self.moisture();
        (
            (temp + 0.72 * heat).clamp(-1., 1.),
            (humidity + moisture - 0.28 * heat).clamp(0., 1.),
        )
    }
}

pub(super) fn relief(shape: Shape, key: Vec2<i32>, natural: f64, terrain: u32) -> f64 {
    let (side, body) = match shape {
        Shape::Orun => (1024, CAMPAIGN.anatomy),
        Shape::Study(sample) => (SIDE, sample.body()),
        Shape::Long | Shape::Broad => {
            let (width, length, ribs, bend) = if matches!(shape, Shape::Long) {
                (0.51, 0.82, 8., 0.08)
            } else {
                (0.75, 0.71, 5., -0.05)
            };
            (super::SIDE as i32, Body {
                spine: Spine {
                    length,
                    bend,
                    inlet: false,
                    ..ORUN.spine
                },
                shell: Shell {
                    width,
                    ribs,
                    ..ORUN.shell
                },
            })
        },
    };
    let Body { spine, shell } = body;
    let p = match shape {
        Shape::Study(_) => folded(key, terrain),
        _ => (key.map(f64::from) + 0.5) * (2.0 / f64::from(side)) - 1.0,
    };
    let (along, flank, joint) = body.section(p);
    let mask = 1.0 - along * along - flank * flank;
    let shelf = ((mask + 0.28) / 0.32).clamp(0., 1.);
    let crest = (-12.0 * flank * flank).exp();
    let rib = (std::f64::consts::PI * joint).sin().powi(4);
    let seam = (-150.0 * joint.min(1.0 - joint).powi(2)).exp();
    let core = 0.29 * shell.strength * mask.clamp(-1., 1.)
        + mask.clamp(0., 1.)
            * (spine.uplift * crest + 0.12 * shell.strength * rib - shell.fracture * seam)
        + shelf * 0.27 * shell.strength * natural;
    if !spine.inlet {
        return core;
    }

    // Orun’s first rib runs through campaign chunk (40,40). Express the
    // inlet in the same coordinates in the reduced, unstamped study.
    let scale = 1024. / f64::from(side);
    let along = f64::from(key.x + key.y) * scale - 80.;
    let cross = match shape {
        Shape::Study(_) => (p.x - p.y) * 512.,
        _ => f64::from(key.x - key.y) * scale,
    };
    let width = 18. + along.max(0.) * 0.24;
    let bank = 1. - (cross / width).powi(2);
    let height = (along * 0.0016).clamp(-0.12, 0.26);
    let rib = height - (1. - bank) * (0.06 + height.max(0.)) + 0.12 * bank.clamp(0., 1.) * natural;
    core.max(rib - ((along - 825.).max(0.) / 260.).powi(2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn fields(sim: &super::super::WorldSim) -> ([u8; 32], [f32; 5]) {
        let mut sum = [0.; 5];
        let mut n = 0.;
        let mut digest = Sha256::new();
        assert_eq!(sim.get_size(), Vec2::broadcast(SIDE as u32));
        for y in 0..SIDE {
            for x in 0..SIDE {
                let cell = sim.get(Vec2::new(x, y)).unwrap();
                if x == 0 || y == 0 || x == SIDE - 1 || y == SIDE - 1 {
                    assert!(cell.river.is_ocean());
                }
                for value in [
                    cell.alt,
                    cell.basement,
                    cell.water_alt,
                    cell.flux,
                    cell.humidity,
                    cell.temp,
                    cell.tree_density,
                ] {
                    assert!(value.is_finite());
                    digest.update(value.to_le_bytes());
                }
                for value in cell.downhill.unwrap_or(Vec2::broadcast(-1)).into_array() {
                    digest.update(value.to_le_bytes());
                }
                if !cell.river.is_ocean() && !cell.river.is_lake() {
                    n += 1.;
                    sum[0] += cell.alt - crate::CONFIG.sea_level;
                    sum[1] += cell.humidity;
                    sum[2] += cell.temp;
                    sum[3] += cell.tree_density;
                    let h = |dx, dy| sim.get(Vec2::new(x + dx, y + dy)).unwrap().alt;
                    sum[4] += (h(1, 0) - h(-1, 0)).hypot(h(0, 1) - h(0, -1)) / 64.;
                }
            }
        }
        assert!(n > 10000.);
        (digest.finalize().into(), sum.map(|v| v / n))
    }

    #[test]
    fn inherited_landforms_survive_erosion_and_reload() {
        let child = Specimen::Juvenile.body();
        assert_eq!(child.spine, Specimen::Orun.body().spine);
        assert_eq!(child.shell, Specimen::Iria.body().shell);
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(8)
            .build()
            .unwrap();
        // Locate the relief crest on transverse profiles through the torso.
        let trace = |sim: &super::super::WorldSim| {
            (70..185)
                .map(|y| {
                    (76..180)
                        .max_by_key(|&x| {
                            (-6..=6)
                                .map(|dx| sim.get(Vec2::new(x + dx, y)).unwrap().alt as i32)
                                .sum::<i32>()
                        })
                        .unwrap()
                })
                .collect::<Vec<_>>()
        };
        let [(a, orun), (b, iria), (c, child)] = Specimen::ALL.map(|sample| {
            let plan = sample.plan();
            let dir = std::env::temp_dir()
                .join(format!("wildbound-study-{:016x}", rand::random::<u64>()));
            let (sim, hash) = plan.fresh(&pool, &dir).unwrap();
            let first = fields(&sim);
            let restored = plan.restore(&pool, &dir, hash).unwrap();
            assert_eq!(first, fields(&restored));
            let other = if sample == Specimen::Iria {
                Specimen::Orun
            } else {
                Specimen::Iria
            };
            assert!(other.plan().restore(&pool, &dir, hash).is_err());
            std::fs::remove_dir_all(dir).unwrap();
            println!(
                "{sample:?} elevation, humidity, temperature, trees, slope = {:?}",
                first.1
            );
            (first.1, trace(&sim))
        });
        let distance = |parent: &[i32]| {
            child
                .iter()
                .zip(parent)
                .map(|(a, b)| a.abs_diff(*b))
                .sum::<u32>()
        };
        println!(
            "Crest offsets to Orun and Iria: {}, {} cells",
            distance(&orun),
            distance(&iria)
        );
        assert!(distance(&orun) < distance(&iria));
        assert!(a[4] > b[4] && c[4] > b[4]);
        assert!(a[0] > c[0] && c[0] > b[0]);
        assert!(a[1] > c[1] && c[1] > b[1]);
        assert!(b[2] > a[2] && a[3] > b[3]);
    }
}
