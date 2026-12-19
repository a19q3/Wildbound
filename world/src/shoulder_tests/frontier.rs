//! Read the production relief twice. Sample full block columns across
//! the old border in opposite orders, including empty cells and sprites.
use super::*;
use common::terrain::exploration::{CHUNK, Coverage, MIN, NATIVE_SIDE};
use rayon::prelude::*;

fn seam(
    world: &World,
    index: &IndexOwned,
    pool: &rayon::ThreadPool,
    reverse: bool,
) -> ([u8; 32], usize) {
    let start = MIN.wpos_to_cpos();
    let end = (MIN + Coverage::Inlet.side()).wpos_to_cpos();
    let mut keys = Vec::new();
    for n in start.x..end.x {
        for axis in 0..2 {
            let mut k = Vec2::broadcast(n);
            k[axis] = end[axis];
            keys.push((k, axis));
        }
    }
    if reverse {
        keys.reverse();
    }
    let mut traces = pool.install(|| {
        keys.par_iter()
            .map(|&(k, axis)| {
                let step = if axis == 0 {
                    Vec2::unit_x()
                } else {
                    Vec2::unit_y()
                };
                let chunks = [k - step, k].map(|key| {
                    world
                        .generate_chunk(index.as_index_ref(), key, None, || false, None)
                        .unwrap()
                        .0
                });
                let mut hash = Sha256::new();
                let mut passes = 0;
                for lane in 0..CHUNK {
                    let mut floors = [None; 2];
                    for (i, chunk) in chunks.iter().enumerate() {
                        let mut cell = Vec2::broadcast(lane);
                        cell[axis] = if i == 0 { CHUNK - 1 } else { 0 };
                        let lo = chunk.get_min_z();
                        let hi = chunk.get_max_z();
                        hash.update(lo.to_le_bytes());
                        hash.update(hi.to_le_bytes());
                        for z in lo..hi {
                            let b = *chunk.get(cell.with_z(z)).unwrap();
                            hash.update(b.to_u32().to_le_bytes());
                            if b.kind() == BlockKind::Water {
                                floors[i] = None;
                            } else if b.is_solid() {
                                floors[i] = Some(z);
                            }
                        }
                    }
                    if matches!(floors,[Some(a),Some(b)] if a.abs_diff(b)<=1) {
                        passes += 1;
                    }
                }
                ((k.x, k.y, axis), hash.finalize(), passes)
            })
            .collect::<Vec<_>>()
    });
    traces.sort_by_key(|t| t.0);
    let mut hash = Sha256::new();
    let mut passes = 0;
    for (_, bytes, count) in traces {
        hash.update(bytes);
        passes += count;
    }
    (hash.finalize().into(), passes)
}

#[test]
fn east_ribs_uses_the_unmodified_v6_surface() {
    assert_eq!(
        orun::Profile::new("reader".into()).package,
        orun::Profile::new("another".into()).package
    );
    let dir =
        std::env::temp_dir().join(format!("wildbound-frontier-{:016x}", rand::random::<u64>()));
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(12)
        .build()
        .unwrap();
    let build = |reverse| {
        let (world, index) = World::generate_orun(&dir, None, &pool, &|_| {}).unwrap();
        let world = world.with_coverage(Coverage::EastRibs);
        assert_eq!(
            world.sim().get_size(),
            Vec2::broadcast((NATIVE_SIDE / CHUNK) as u32)
        );
        let start = MIN.wpos_to_cpos();
        let count = Coverage::EastRibs.side() / CHUNK;
        let mut ocean = 0;
        let mut roads = 0;
        let mut sites = 0;
        let mut hash = Sha256::new();
        for y in 0..count {
            for x in 0..count {
                let k = start + Vec2::new(x, y);
                let c = world.sim().get(k).unwrap();
                assert!(c.alt.is_finite() && c.water_alt.is_finite());
                ocean += usize::from(c.river.is_ocean());
                sites += usize::from(!c.sites.is_empty());
                roads += usize::from(c.path.0.is_way());
                for f in [c.alt, c.water_alt, c.basement, c.flux, c.humidity, c.temp] {
                    hash.update(f.to_le_bytes());
                }
            }
        }
        assert_eq!(count, 256);
        let (edge, passes) = seam(&world, &index, &pool, reverse);
        println!(
            "East Ribs: {} simulated chunks, {ocean} ocean, {roads} with paths, {sites} with site \
             references, {passes} dry neighbouring columns within one block",
            count * count
        );
        assert!(passes > 0);
        (hash.finalize(), edge, passes, ocean, roads, sites)
    };
    let first = build(false);
    assert_eq!(first, build(true));
    fs::remove_dir_all(dir).unwrap();
}
