//! Exercise the actual native dispatcher, including the blocks on both sides
//! of every district edge. No editor export or independent heightmap.
use crate::{IndexOwned, World, WorldProfile, orun::shoulder};
use common::{
    orun::{self, SEA, WIDTH},
    terrain::{BlockKind, CoordinateConversions, TerrainChunk},
    vol::ReadVol,
};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, io, path::Path};
use vek::Vec2;

fn verify(world: &World, index: &IndexOwned, pool: &rayon::ThreadPool, reverse: bool) -> [u8; 32] {
    assert_eq!(world.profile(), WorldProfile::Orun);
    let sim = world.sim();
    assert!(sim.orun);
    assert_eq!(sim.get_size(), Vec2::broadcast(1024));
    let map = world.get_map_data(index.as_index_ref(), pool);
    assert_eq!(map.sites.len(), orun::SITES.len());
    assert_eq!(map.dimensions_lg, Vec2::broadcast(10));
    let mut digest = Sha256::new();
    let mut inland = 0;
    for (i, c) in sim.chunks.iter().enumerate() {
        let key = common::terrain::uniform_idx_as_vec2(sim.map_size_lg(), i);
        if shoulder::reserved(key, 64) {
            assert!(
                c.sites.is_empty() && !c.path.0.is_way() && c.spot.is_none(),
                "incidental feature at {key:?}"
            );
        }
        for v in [
            c.alt,
            c.basement,
            c.water_alt,
            c.flux,
            c.temp,
            c.humidity,
            c.tree_density,
        ] {
            assert!(v.is_finite(), "non-finite field {key:?}");
            digest.update(v.to_le_bytes());
        }
        for v in c.downhill.unwrap_or(Vec2::broadcast(-1)).into_array() {
            digest.update(v.to_le_bytes());
        }
        digest.update(map.alt.get(key).unwrap().to_le_bytes());
        digest.update(map.rgba.get(key).unwrap().to_le_bytes());
        if c.alt > SEA as f32 + 25. {
            inland += 1;
        }
    }
    assert!(inland > 100_000);
    // Trace a continuous land connection from the district to the spine.
    let mut seen = std::collections::HashSet::new();
    let mut queue = std::collections::VecDeque::from([Vec2::new(47, 47)]);
    let spine = Vec2::new(500, 500);
    while let Some(k) = queue.pop_front() {
        if !sim.get(k).is_some_and(|c| c.alt > SEA as f32) || !seen.insert(k) {
            continue;
        }
        if k == spine {
            break;
        }
        for step in [Vec2::unit_x(), Vec2::unit_y()] {
            queue.extend([k + step, k - step]);
        }
    }
    assert!(seen.contains(&spine), "land cells {}", seen.len());
    assert!(index.sites.values().len() > 0);
    for (id, site) in index.sites.iter() {
        digest.update(id.id().to_le_bytes());
        digest.update(site.origin.x.to_le_bytes());
        digest.update(site.origin.y.to_le_bytes());
    }
    let mut edges = vec![];
    for k in 0..WIDTH {
        for (p, step) in [
            (Vec2::new(0, k), -Vec2::unit_x()),
            (Vec2::new(WIDTH - 1, k), Vec2::unit_x()),
            (Vec2::new(k, 0), -Vec2::unit_y()),
            (Vec2::new(k, WIDTH - 1), Vec2::unit_y()),
        ] {
            edges.push([p, p + step]);
        }
    }
    if reverse {
        edges.reverse();
    }
    let mut chunks = HashMap::<_, TerrainChunk>::new();
    let mut wet = 0;
    let mut dry = 0;
    let mut stream = vec![];
    for pair in edges {
        let mut heights = vec![];
        for p in pair {
            let pos = orun::world(p);
            let key = pos.wpos_to_cpos();
            let chunk = chunks.entry(key).or_insert_with(|| {
                world
                    .generate_chunk(index.as_index_ref(), key, None, || false, None)
                    .unwrap()
                    .0
            });
            let floor = SEA + shoulder::rib(p).round() as i32;
            let at = |z| *chunk.get((pos - key.cpos_to_wpos()).with_z(z)).unwrap();
            assert!(at(floor - 1).is_solid(), "hole at {p:?} {floor}");
            assert!(
                !at(floor).is_solid() && !at(floor + 1).is_solid(),
                "blocked at {p:?} {floor} {:?}",
                at(floor)
            );
            assert_eq!(
                at(floor).kind() == BlockKind::Water,
                floor < SEA,
                "water at {p:?}"
            );
            if floor < SEA {
                assert_eq!(at(SEA - 1).kind(), BlockKind::Water);
                assert_ne!(at(SEA).kind(), BlockKind::Water);
                wet += 1;
            } else {
                dry += 1;
            }
            heights.push(floor);
            stream.push((p.into_array(), floor, at(floor - 1).to_u32()));
        }
        assert!(heights[0].abs_diff(heights[1]) <= 1);
    }
    stream.sort_unstable();
    for (_, h, b) in stream {
        digest.update(h.to_le_bytes());
        digest.update(b.to_le_bytes());
    }
    assert!(wet > 0 && dry > 0);
    println!(
        "edges wet={wet} dry={dry} chunks={} sites={} inland={inland}",
        chunks.len(),
        index.sites.values().len()
    );
    digest.finalize().into()
}

#[test]
fn campaign_reproduces_native_map() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(12)
        .build()
        .unwrap();
    let dir =
        std::env::temp_dir().join(format!("wildbound-shoulder-{:016x}", rand::random::<u64>()));
    let build = |dir: &Path, reverse| {
        let (world, index) = World::generate_orun(dir, None, &pool, &|_| {}).unwrap();
        verify(&world, &index, &pool, reverse)
    };
    let fresh = build(&dir, false);
    assert_eq!(fresh, build(&dir, true));
    let path = dir.join(format!("orun-relief-v{}/relief.bin", orun::VERSION));
    let mut bytes = fs::read(&path).unwrap();
    bytes[1300] ^= 1;
    fs::write(&path, &bytes).unwrap();
    let Err(err) = World::generate_orun(&dir, None, &pool, &|_| {}) else {
        panic!("corrupt body accepted")
    };
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert_eq!(fs::read(path).unwrap(), bytes);
    fs::remove_dir_all(dir).unwrap();
}
