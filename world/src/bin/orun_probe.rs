//! Native Orun district verifier, using the same blocks as server collision.
#[path = "orun_probe/report.rs"] mod report;
use common::{
    orun::{self, SEA, SITES, TREE_ID},
    terrain::{Block, BlockKind, CoordinateConversions, TerrainChunk},
    vol::{BaseVol, ReadVol, WriteVol},
};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use vek::{Rgb, Vec2, Vec3};
use wildbound_world::orun::{
    self as district, Overlay, arch,
    audit::{self, Failure},
    water,
};

struct Grid(HashMap<Vec2<i32>, TerrainChunk>);
impl BaseVol for Grid {
    type Error = Vec3<i32>;
    type Vox = Block;
}
impl ReadVol for Grid {
    fn get(&self, p: Vec3<i32>) -> Result<&Block, Self::Error> {
        let k = p.xy().wpos_to_cpos();
        self.0
            .get(&k)
            .ok_or(p)?
            .get(p - k.cpos_to_wpos().with_z(0))
            .map_err(|_| p)
    }
}
fn get(grid: &Grid, p: Vec3<i32>) -> Option<Block> { grid.get(p).ok().copied() }
fn set(grid: &mut Grid, p: Vec3<i32>, b: Block) {
    let k = p.xy().wpos_to_cpos();
    grid.0
        .get_mut(&k)
        .unwrap()
        .set(p - k.cpos_to_wpos().with_z(0), b)
        .unwrap();
}
fn digest(chunk: &TerrainChunk) -> [u8; 32] {
    let mut h = Sha256::new();
    for z in SEA - 8..SEA + 90 {
        for y in 0..32 {
            for x in 0..32 {
                let b = chunk.get(Vec3::new(x, y, z)).unwrap();
                h.update(b.to_u32().to_le_bytes());
            }
        }
    }
    h.finalize().into()
}
/// The seam must change the cost of this actual approach for both
/// clearance profiles. Check reversibility against fresh chunk generation.
fn verify_arch(grid: &mut Grid, initial: Overlay) {
    let key = arch::key();
    let bare = digest(&grid.0[&key]);
    let lower = Vec3::new(181, 336, 27);
    let upper = Vec3::new(175, 336, 28);
    for planked in [false, true, false] {
        let overlay = Overlay { planked, ..initial };
        let chunk = grid.0.get_mut(&key).unwrap();
        district::restore(key, chunk, overlay);
        assert_eq!(
            digest(chunk),
            digest(&district::generate(key, overlay).unwrap())
        );
        assert_eq!(digest(chunk) != bare, planked);
        assert!(arch::matches(planked, |p| get(grid, p)));
        let rise = get(grid, orun::plank_cells()[2]).unwrap().solid_height();
        let mm = (rise * 1000.).round() as u32;
        let max_rise = mm.max(1000 - mm);
        assert_eq!(max_rise, if planked { 545 } else { 1000 });
        let distance =
            4000 + (1_000_000 + mm.pow(2)).isqrt() + (1_000_000 + (1000 - mm).pow(2)).isqrt();
        for height in [2, 3] {
            for (from, to) in [(lower, upper), (upper, lower)] {
                assert_eq!(
                    district::route(from, to, overlay, height, |p| get(grid, p)),
                    Some(distance)
                );
            }
        }
        println!("arch fitted={planked} max_rise_mm={max_rise} crossing_mm={distance}");
    }
}

fn verify_faults(grid: &mut Grid, ov: Overlay) {
    let raised = water::channel()[80];
    let night = water::native(water::NIGHT_WATER);
    let tree = water::native(Vec3::new(172, 339, 29));
    let rock = Block::new(BlockKind::Rock, Rgb::new(80, 80, 80));
    let log = Block::new(BlockKind::Wood, Rgb::new(118, 65, 38));
    let mut originals = vec![];
    for (name, cell, b) in [
        ("raised bed", raised, rock),
        ("dry garden", night, Block::empty()),
        ("arch tree", tree, log),
    ] {
        let original = get(grid, cell).unwrap();
        set(grid, cell, b);
        let failure = if cell == raised {
            let error = audit::channel(ov.diverted, |p| get(grid, p)).unwrap_err();
            assert_eq!(error, Failure::Rise(raised));
            error
        } else if cell == night {
            let error = audit::watering(ov, |p| get(grid, p)).unwrap_err();
            assert_eq!(error, Failure::NoWater(night));
            error
        } else {
            let error = audit::views(grid, ov)
                .err()
                .expect("tree must occlude the arch");
            assert_eq!(error, Failure::Hidden("arch", tree));
            error
        };
        println!("rejected {name} {failure:?}");
        set(grid, cell, original);
    }
    for y in 300..=360 {
        for z in SEA..SEA + 50 {
            let p = orun::world(Vec2::new(220, y)).with_z(z);
            originals.push((p, get(grid, p).unwrap()));
            set(grid, p, rock);
        }
    }
    for height in [2, 3] {
        assert!(
            district::route(SITES[1].1, SITES[2].1, ov, height, |p| get(grid, p)).is_none(),
            "wall across C"
        );
    }
    println!("rejected fallback wall B–C at x=220");
    for (p, b) in originals {
        set(grid, p, b);
    }
    audit::channel(ov.diverted, |p| get(grid, p)).unwrap();
    audit::watering(ov, |p| get(grid, p)).unwrap();
    audit::views(grid, ov).unwrap();
    for height in [2, 3] {
        assert!(
            district::route(SITES[1].1, SITES[2].1, ov, height, |p| get(grid, p)).is_some(),
            "restored B–C"
        );
    }
}

fn main() -> std::io::Result<()> {
    let traces = std::env::var_os("ORUN_WALK_DIR")
        .map(|dir| report::walks(std::path::Path::new(&dir)))
        .transpose()?;
    let output = std::env::var_os("ORUN_REPORT_PATH").map(std::path::PathBuf::from);
    let package = orun::Profile::new("probe".into())
        .package
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect::<String>();
    let mut reports = Vec::new();
    let min = orun::world(Vec2::new(0, orun::WIDTH - 1)).wpos_to_cpos();
    let keys: Vec<_> = (0..16)
        .flat_map(|y| (0..16).map(move |x| min + Vec2::new(x, y)))
        .collect();
    let initial = Overlay::default();
    let build = |overlay| {
        Grid(
            keys.iter()
                .map(|&k| (k, district::generate(k, overlay).unwrap()))
                .collect(),
        )
    };
    let mut grid = build(initial);
    let mut hash = Sha256::new();
    hash.update(orun::SEED.to_le_bytes());
    hash.update(orun::VERSION.to_le_bytes());
    hash.update(TREE_ID);
    for &key in keys.iter().rev() {
        let d = digest(&grid.0[&key]);
        assert_eq!(
            d,
            digest(&district::generate(key, initial).unwrap()),
            "request order {key}"
        );
        hash.update(d);
    }
    let hash = hash
        .finalize()
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect::<String>();
    println!(
        "seed={} chunks={} order=forward+reverse sha256={hash} package={package}",
        orun::SEED,
        keys.len()
    );
    verify_arch(&mut grid, initial);
    let blocked = district::crossing(false, |p| get(&grid, p)).expect("orchard detour");
    let mut changed = 0;
    let cleared = Overlay {
        felled: true,
        ..initial
    };
    for (&key, c) in &mut grid.0 {
        if district::at_tree(key) {
            let before = digest(c);
            district::restore(key, c, cleared);
            assert_ne!(before, digest(c));
            assert_eq!(
                digest(c),
                digest(&district::generate(key, cleared).unwrap())
            );
            changed += 1;
        }
    }
    assert_eq!(changed, 2);
    let open = district::crossing(true, |p| get(&grid, p)).unwrap();
    assert!(blocked > open && open == 26000);
    println!("tree={TREE_ID} chunks={changed} detour_mm={blocked} open_mm={open}");
    for stairs in [false, true] {
        for diverted in [false, true] {
            let ov = Overlay {
                stairs,
                diverted,
                ..initial
            };
            let mut grid = build(ov);
            // Compare a live valve change, its reverse, and a fresh reload.
            let opposite = Overlay {
                diverted: !ov.diverted,
                ..ov
            };
            for &key in water::keys() {
                let chunk = grid.0.get_mut(&key).unwrap();
                let before = digest(chunk);
                district::restore(key, chunk, opposite);
                assert_ne!(before, digest(chunk), "empty delta {key}");
                assert_eq!(
                    digest(chunk),
                    digest(&district::generate(key, opposite).unwrap()),
                    "unload {key}"
                );
                district::restore(key, chunk, ov);
                assert_eq!(digest(chunk), before, "reverse {key}");
            }
            let wet = audit::channel(diverted, |p| get(&grid, p)).unwrap();
            audit::watering(ov, |p| get(&grid, p)).unwrap();
            let views = audit::views(&grid, ov).unwrap();
            println!(
                "sluice={diverted} wet={wet} views={} changed_chunks={}",
                views.len(),
                water::keys().len()
            );
            if output.is_some() {
                reports.push(report::capture(&grid, ov, &views, wet));
            }
            for view in views {
                println!(
                    "view={} eye={} target={} visible={} first={}",
                    view.name, view.eye, view.target, view.reveal, view.first
                );
            }
            for supply in 0..=64 {
                for demand in 0..=24 {
                    let f = water::split(supply, diverted, demand);
                    assert_eq!(f.wash + f.crops + f.spill, supply);
                    assert_eq!(f.crops, if diverted { demand.min(supply / 3) } else { 0 });
                }
            }
            for height in [2, 3] {
                let walk = |a, b| district::route(a, b, ov, height, |p| get(&grid, p));
                // The original northeast bank caught a walking character at
                // this corner even though the route finder could go around it.
                let bank = Vec3::new(269, 315, 23);
                let exit = Vec3::new(270, 314, 24);
                assert_eq!(walk(bank, exit), Some(1732), "pool exit {ov:?} h={height}");
                assert_eq!(walk(exit, bank), Some(1732), "pool entry {ov:?} h={height}");
                let mut distances = Vec::new();
                for w in district::PATH.windows(2) {
                    let len = walk(w[0], w[1])
                        .unwrap_or_else(|| panic!("unreachable {w:?} {ov:?} h={height}"));
                    assert_eq!(walk(w[1], w[0]), Some(len));
                    distances.push(len);
                }
                if stairs {
                    assert!(
                        walk(SITES[6].1, district::FORK).unwrap() < distances[7] + distances[1]
                    );
                }
                if !diverted {
                    assert!(
                        walk(SITES[3].1, SITES[1].1).is_none(),
                        "service cut must be flooded"
                    );
                }
                if diverted {
                    let direct = walk(SITES[3].1, SITES[1].1).unwrap();
                    let via_pool = distances[3] + distances[2];
                    assert!(
                        direct < via_pool,
                        "service cut {direct} mm vs pool {via_pool} mm"
                    );
                }
                println!(
                    "stairs={stairs} diverted={diverted} height={height} \
                     first_circuit_mm={distances:?}"
                );
            }
            verify_faults(&mut grid, ov);
        }
    }
    if let Some(path) = output {
        report::save(&path, reports, hash, package, traces)?;
    }
    Ok(())
}
