//! Seeded native WorldSim relief for Orun and its offline sibling fixtures.
use super::{FileOpts, GenCtx, GenOpts, ModernMap, WorldFile, WorldOpts, WorldSim};
use noise::Seedable;
use rayon::ThreadPool;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};
use vek::Vec2;

const LOG_SIZE: u32 = 6;
const SIDE: usize = 1 << LOG_SIZE;
const SCALE: f64 = 0.5;
const REVISION: u32 = 1;

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    Long,
    Broad,
    Orun,
}

#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub shape: Shape,
    pub terrain: u32,
    pub climate: u32,
    pub ecology: u32,
}

impl Plan {
    pub const ORUN: Self = Self {
        shape: Shape::Orun,
        terrain: common::orun::TERRAIN_SEED,
        climate: common::orun::CLIMATE_SEED,
        ecology: common::orun::SEED,
    };

    pub(super) fn is_orun(&self) -> bool { matches!(self.shape, Shape::Orun) }

    // Broad relief in WorldSim mountain units. Ribs curve away from the
    // centreline. Permeable joints run between them. Native local variation
    // feeds the same ocean, uplift, erosion and drainage passes as before.
    pub(super) fn relief(&self, key: Vec2<i32>, natural: f64) -> f64 {
        let side = if self.is_orun() { 1024 } else { SIDE };
        let p = (key.map(f64::from) + 0.5) * (2.0 / side as f64) - 1.0;
        let (width, length, ribs, bend) = match self.shape {
            Shape::Long => (0.51, 0.82, 8., 0.08),
            Shape::Orun => (0.67, 0.88, 17., 0.07),
            Shape::Broad => (0.75, 0.71, 5., -0.05),
        };
        let along = p.y / length;
        let x = p.x - bend * (along * 3.).sin();
        let flank = (x / width).abs();
        let shell = 1.0 - along * along - flank * flank;
        // Local detail tapers over the outer shelf. The coastline is a
        // zero crossing of the body field, independent of the map edges.
        let shelf = ((shell + 0.28) / 0.32).clamp(0., 1.);
        let spine = (-12.0 * flank * flank).exp();
        let joint = ((along - 0.15 * flank * flank + 0.11 * x) * ribs * 0.5 + 0.5).rem_euclid(1.);
        let rib = (std::f64::consts::PI * joint).sin().powi(4);
        let seam = (-150.0 * joint.min(1.0 - joint).powi(2)).exp();
        let core = 0.29 * shell.clamp(-1., 1.)
            + shell.clamp(0., 1.) * (0.23 * spine + 0.12 * rib - 0.10 * seam)
            + shelf * 0.27 * natural;
        if !self.is_orun() {
            return core;
        }

        // The first rib reaches the inlet at chunk (40, 40). Its watershed
        // widens inland and joins the spine, with noise before erosion.
        let along = (key.x + key.y - 80) as f64;
        let cross = (key.x - key.y) as f64;
        let width = 18. + along.max(0.) * 0.24;
        let bank = 1. - (cross / width).powi(2);
        let height = (along * 0.0016).clamp(-0.12, 0.26);
        let rib =
            height - (1. - bank) * (0.06 + height.max(0.)) + 0.12 * bank.clamp(0., 1.) * natural;
        core.max(rib - ((along - 825.).max(0.) / 260.).powi(2))
    }

    pub(super) fn seed_habitat(&self, context: &mut GenCtx) {
        // Replace noise seeds after native RNG consumption to keep the
        // terrain stream independent of habitat changes.
        context.temp_nz = context.temp_nz.clone().set_seed(self.climate);
        context.humid_nz = context
            .humid_nz
            .clone()
            .set_seed(self.climate.rotate_left(13));
        context.tree_nz = context.tree_nz.clone().set_seed(self.ecology);
    }

    fn options(&self) -> GenOpts {
        if self.is_orun() {
            return GenOpts {
                erosion_quality: 0.05,
                ..GenOpts::default()
            };
        }
        GenOpts {
            x_lg: LOG_SIZE,
            y_lg: LOG_SIZE,
            scale: SCALE,
            erosion_quality: 0.15,
            ..GenOpts::default()
        }
    }

    // Only inputs to the relief pass belong in the cache key. Climate and
    // vegetation are re-evaluated on every load.
    fn fingerprint(&self, data: &[u8]) -> [u8; 32] {
        let shape = match self.shape {
            Shape::Long => 1,
            Shape::Broad => 2,
            Shape::Orun => 3,
        };
        Sha256::new()
            .chain_update(b"wildbound/relief")
            .chain_update(REVISION.to_le_bytes())
            .chain_update([shape])
            .chain_update(self.terrain.to_le_bytes())
            .chain_update(self.options().x_lg.to_le_bytes())
            .chain_update(self.options().scale.to_le_bytes())
            .chain_update(self.options().erosion_quality.to_le_bytes())
            .chain_update(data)
            .finalize()
            .into()
    }

    fn run(
        &self,
        pool: &ThreadPool,
        file: FileOpts,
        cache: Option<ModernMap>,
        stage: &(dyn Fn(super::WorldSimStage) + Send + Sync),
    ) -> WorldSim {
        let opts = WorldOpts {
            world_file: file,
            ..WorldOpts::default()
        };
        pool.install(|| {
            WorldSim::generate_inner(self.terrain, opts, pool, stage, Some((self, cache)))
        })
    }

    /// The native writer creates a new study file in an unused directory.
    pub fn fresh(&self, pool: &ThreadPool, dir: &Path) -> io::Result<(WorldSim, [u8; 32])> {
        fs::create_dir(dir)?;
        let path = dir.join("relief.bin");
        let sim = self.run(
            pool,
            FileOpts::Save(path.clone(), self.options()),
            None,
            &|_| {},
        );
        let hash = self.fingerprint(&fs::read(path)?);
        Ok((sim, hash))
    }

    /// Load only the exact previously recorded relief. An absent or invalid
    /// cache never falls through to default-map generation.
    pub fn restore(
        &self,
        pool: &ThreadPool,
        dir: &Path,
        expected: [u8; 32],
    ) -> io::Result<WorldSim> {
        let map = self.read_cache(dir, expected)?;
        Ok(self.run(pool, FileOpts::Generate(self.options()), Some(map), &|_| {}))
    }

    fn read_cache(&self, dir: &Path, expected: [u8; 32]) -> io::Result<ModernMap> {
        let path = dir.join("relief.bin");
        let opts = self.options();
        let count = 1 << (opts.x_lg + opts.y_lg);
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "incompatible relief cache");
        // Two arrays of f64s plus the small native header.
        if fs::metadata(&path)?.len() > (count * 16 + 4096) as u64 {
            return Err(invalid());
        }
        let data = fs::read(path)?;
        if self.fingerprint(&data) != expected {
            return Err(invalid());
        }
        let (WorldFile::Wildbound0_7_0(map), used) = bincode::serde::decode_from_slice(
            &data,
            bincode::config::legacy().with_limit::<16781312>(),
        )
        .map_err(|_| invalid())?
        else {
            return Err(invalid());
        };
        if used != data.len()
            || map.map_size_lg != Vec2::new(opts.x_lg, opts.y_lg)
            || map.continent_scale_hack != opts.scale
            || map.alt.len() != count
            || map.basement.len() != count
            || map
                .alt
                .iter()
                .chain(map.basement.iter())
                .any(|h| !h.is_finite())
        {
            return Err(invalid());
        }
        Ok(map)
    }

    /// Only this pinned body can back a live campaign. Never publish a partial
    /// file, trust a checksum stored beside the file, or substitute another
    /// map.
    pub(crate) fn campaign(
        dir: &Path,
        pool: &ThreadPool,
        stage: &(dyn Fn(super::WorldSimStage) + Send + Sync),
    ) -> io::Result<WorldSim> {
        let plan = Self::ORUN;
        let target = dir.join(format!("orun-relief-v{}", common::orun::VERSION));
        if target.try_exists()? {
            let _read = common_base::startup::phase("relief_read");
            let map = plan.read_cache(&target, common::orun::RELIEF)?;
            drop(_read);
            return Ok(plan.run(pool, FileOpts::Generate(plan.options()), Some(map), stage));
        }
        fs::create_dir_all(dir)?;
        let pending = dir.join(format!(".relief-{:016x}", rand::random::<u64>()));
        fs::create_dir(&pending)?;
        let path = pending.join("relief.bin");
        let sim = plan.run(
            pool,
            FileOpts::Save(path.clone(), plan.options()),
            None,
            stage,
        );
        let _publish = common_base::startup::phase("relief_publish");
        let result = (|| {
            let bytes = fs::read(&path)?;
            if plan.fingerprint(&bytes) != common::orun::RELIEF {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "fresh Orun relief differs from the approved package",
                ));
            }
            fs::rename(&pending, &target)?;
            Ok(sim)
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&pending);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Fields {
        terrain: [u8; 32],
        water: [u8; 32],
        climate: [u8; 32],
        trees: [u8; 32],
        land: usize,
    }

    fn fields(sim: &WorldSim, reverse: bool) -> Fields {
        let mut terrain = Sha256::new();
        let mut water = Sha256::new();
        let mut climate = Sha256::new();
        let mut trees = Sha256::new();
        let mut land = 0;
        let mut cells = vec![None; SIDE * SIDE];
        for i in 0..cells.len() {
            let k = if reverse { cells.len() - 1 - i } else { i };
            let pos = Vec2::new((k % SIDE) as i32, (k / SIDE) as i32);
            let cell = sim.get(pos).unwrap();
            if pos
                .into_array()
                .iter()
                .any(|&v| v == 0 || v == SIDE as i32 - 1)
            {
                assert!(
                    cell.alt < crate::CONFIG.sea_level,
                    "clipped land at {pos:?}"
                );
            }
            cells[k] = Some(cell);
        }
        for cell in cells {
            let c = cell.unwrap();
            assert!(c.alt.is_finite() && c.basement.is_finite() && c.water_alt.is_finite());
            land += usize::from(c.alt > c.water_alt);
            terrain.update(c.alt.to_le_bytes());
            terrain.update(c.basement.to_le_bytes());
            water.update(c.water_alt.to_le_bytes());
            water.update(c.flux.to_le_bytes());
            for v in c.downhill.unwrap_or(Vec2::broadcast(-1)).into_array() {
                water.update(v.to_le_bytes());
            }
            climate.update(c.temp.to_le_bytes());
            climate.update(c.humidity.to_le_bytes());
            trees.update(c.tree_density.to_le_bytes());
        }
        assert!((1..SIDE * SIDE).contains(&land));
        Fields {
            terrain: terrain.finalize().into(),
            water: water.finalize().into(),
            climate: climate.finalize().into(),
            trees: trees.finalize().into(),
            land,
        }
    }

    // All panels use one vertical and horizontal scale. No names, family
    // colours or vegetation cues in the watershed-reading exercise.
    fn plate(studies: [&WorldSim; 3], dir: &Path) {
        const PIXELS: u32 = SIDE as u32 * 6;
        let mut out = image::GrayImage::new(3 * PIXELS + 16, PIXELS);
        for (i, sim) in studies.into_iter().enumerate() {
            let elevation = |x: f32, y: f32| {
                let sample = |dx: i32, dy: i32| {
                    let p = Vec2::new(x.floor() as i32 + dx, y.floor() as i32 + dy)
                        .map(|c| c.clamp(0, SIDE as i32 - 1));
                    sim.get(p).unwrap().alt - crate::CONFIG.sea_level
                };
                let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
                let t = x - x.floor();
                lerp(
                    lerp(sample(0, 0), sample(1, 0), t),
                    lerp(sample(0, 1), sample(1, 1), t),
                    y - y.floor(),
                )
            };
            for y in 0..PIXELS {
                for x in 0..PIXELS {
                    let (u, v) = (x as f32 / 6., (PIXELS - y - 1) as f32 / 6.);
                    let h = elevation(u, v);
                    let dx = elevation(u + 0.5, v) - elevation(u - 0.5, v);
                    let dy = elevation(u, v + 0.5) - elevation(u, v - 0.5);
                    let shade = (dx - dy) / (32.0 * 32.0 + dx * dx + dy * dy).sqrt();
                    let value = if h > 0. {
                        (137. + 62. * shade + 75. * (h / 220.).min(1.)).clamp(75., 248.)
                    } else {
                        30. + 33. * (h / 15.).exp()
                    };
                    out.put_pixel(x + i as u32 * (PIXELS + 8), y, image::Luma([value as u8]));
                }
            }
        }
        fs::create_dir_all(dir).unwrap();
        out.save(dir.join("relief.png")).unwrap();
    }

    #[test]
    fn native_erosion_cache_and_independent_habitat_seeds() {
        common_base::startup::launch("ancient_fixture");
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap();
        let root =
            std::env::temp_dir().join(format!("wildbound-relief-{:016x}", rand::random::<u64>()));
        fs::create_dir(&root).unwrap();
        let long = Plan {
            shape: Shape::Long,
            terrain: 3582734543,
            climate: 20471,
            ecology: 130626853,
        };
        let sibling = Plan {
            terrain: long.terrain.wrapping_add(1),
            ..long
        };
        let broad = Plan {
            shape: Shape::Broad,
            ..long
        };
        let path = root.join("one");
        let (sim, hash) = long.fresh(&pool, &path).unwrap();
        let baseline = fields(&sim, false);
        let restored = long.restore(&pool, &path, hash).unwrap();
        assert_eq!(baseline, fields(&restored, true));
        let (again, repeated) = long.fresh(&pool, &root.join("repeat")).unwrap();
        assert_eq!(hash, repeated);
        assert_eq!(baseline, fields(&again, false));
        let ecology = Plan {
            ecology: long.ecology ^ 42,
            ..long
        };
        let habitat = fields(&ecology.restore(&pool, &path, hash).unwrap(), false);
        assert_eq!(baseline.terrain, habitat.terrain);
        assert_eq!(baseline.water, habitat.water);
        assert_eq!(baseline.climate, habitat.climate);
        assert_ne!(baseline.trees, habitat.trees);
        let climate = Plan {
            climate: long.climate ^ 42,
            ..long
        };
        let changed = fields(&climate.restore(&pool, &path, hash).unwrap(), false);
        assert_eq!(baseline.terrain, changed.terrain);
        assert_eq!(baseline.water, changed.water);
        assert_ne!(baseline.climate, changed.climate);

        let mut comparisons = Vec::new();
        for (name, plan) in [("sibling", sibling), ("broad", broad)] {
            assert!(plan.restore(&pool, &path, hash).is_err());
            let dir = root.join(name);
            let (sim, digest) = plan.fresh(&pool, &dir).unwrap();
            let other = fields(&sim, false);
            assert_ne!(baseline.terrain, other.terrain);
            assert_ne!(baseline.water, other.water);
            assert_eq!(
                other,
                fields(&plan.restore(&pool, &dir, digest).unwrap(), true)
            );
            println!(
                "{name} land={} of {} native cells, original={}",
                other.land,
                SIDE * SIDE,
                baseline.land
            );
            comparisons.push(sim);
        }
        // Compare occupied land masks without using the family label as input.
        let difference = |other: &WorldSim| {
            sim.chunks
                .iter()
                .zip(&other.chunks)
                .filter(|(a, b)| (a.alt > a.water_alt) != (b.alt > b.water_alt))
                .count()
        };
        let related = difference(&comparisons[0]);
        let unrelated = difference(&comparisons[1]);
        println!("different land cells: related={related}, unrelated={unrelated}");
        assert!(related > 0 && related < unrelated);
        if let Some(dir) = std::env::var_os("ORUN_RELIEF_DIR") {
            plate([&comparisons[0], &comparisons[1], &sim], Path::new(&dir));
        }
        fs::write(path.join("relief.bin"), b"truncated").unwrap();
        assert!(long.restore(&pool, &path, hash).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
