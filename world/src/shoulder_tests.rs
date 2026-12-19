//! Exercise the actual native dispatcher, including the blocks on both sides
//! of every district edge. No editor export or independent heightmap.
mod frontier;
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
    if reverse {
        sweep(world, index, pool);
    }
    let map = world.get_map_data(index.as_index_ref(), pool);
    assert_eq!(map.sites.len(), orun::SITES.len() + 1);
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

// Full streaming sweep, independent of the distance of the camera from the
// pump. Release each chunk after sampling so this does not keep a region live.
fn sweep(world: &World, index: &IndexOwned, pool: &rayon::ThreadPool) {
    use common::terrain::{TerrainChunkSize, exploration};
    use rayon::prelude::*;
    let start = exploration::MIN.wpos_to_cpos();
    let end = (exploration::MIN + exploration::SIDE).wpos_to_cpos();
    assert_eq!(end - start, Vec2::broadcast(64));
    let cells = pool.install(|| {
        (start.y..end.y)
            .into_par_iter()
            .flat_map_iter(|y| {
                (start.x..end.x).map(move |x| {
                    let k = Vec2::new(x, y);
                    let c = world.sim().get(k).unwrap();
                    let (chunk, _) = world
                        .generate_chunk(index.as_index_ref(), k, None, || false, None)
                        .unwrap();
                    let centre = TerrainChunkSize::center_wpos(k);
                    let local = centre - k.cpos_to_wpos();
                    let inside = orun::inside(orun::local(centre));
                    assert!(chunk.get(local.with_z(chunk.get_min_z())).is_ok());
                    assert!(chunk.get_max_z() > chunk.get_min_z(), "empty {k:?}");
                    (inside, c.river.is_ocean(), c.alt > SEA as f32 + 80.)
                })
            })
            .collect::<Vec<_>>()
    });
    assert_eq!(cells.len(), 4096);
    let core = cells.iter().filter(|v| v.0).count();
    let sea = cells.iter().filter(|v| v.1).count();
    let high = cells.iter().filter(|v| v.2).count();
    assert_eq!(core, 256);
    // Both placements include the ridge. Keep every high point while
    // exchanging open ocean for the lower slopes on the inland side.
    let original = (8..72).flat_map(|y| (8..72).map(move |x| Vec2::new(x, y)));
    let mut offshore = 0;
    for k in original {
        let c = world.sim().get(k).unwrap();
        offshore += usize::from(c.river.is_ocean());
        if c.alt > SEA as f32 + 80. {
            assert!(k.x >= start.x && k.y >= start.y && k.x < end.x && k.y < end.y);
        }
    }
    assert_eq!(offshore, 2956);
    assert!(sea > 0 && sea < offshore, "ocean cells {sea}");
    assert!(high >= 37, "ridge cells {high}");
    chart(world, start, end, sea);
    println!(
        "exploration chunks={} district={core} ocean={sea} upland={high}",
        cells.len()
    );
}

/// Draw the actual 32 m samples from the campaign. The larger survey is a
/// different, unstamped version of Orun and cannot show these travel limits.
fn chart(world: &World, start: Vec2<i32>, end: Vec2<i32>, sea: usize) {
    use std::fmt::Write;
    let Some(dir) = std::env::var_os("ORUN_INLET_DIR") else {
        return;
    };
    let dir = Path::new(&dir);
    fs::create_dir_all(dir).unwrap();
    let mut svg = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1160" height="900" viewBox="0 0 1160 900">
<rect width="1160" height="900" fill="#111f29"/>
<g transform="translate(32 30)" font-family="system-ui,sans-serif" fill="#f3eedc">"##,
    );
    for y in 8..end.y {
        for x in 8..end.x {
            let c = world.sim().get(Vec2::new(x, y)).unwrap();
            let colour = if c.river.is_ocean() {
                "#235370"
            } else if c.river.near_water() {
                "#56b4c9"
            } else if c.alt > SEA as f32 + 80. {
                "#ebd09a"
            } else if c.alt > SEA as f32 + 40. {
                "#a9b673"
            } else {
                "#578c71"
            };
            let px = (x - 8) * 10;
            let py = (end.y - y - 1) * 10;
            write!(svg,r#"<rect x="{px}" y="{py}" width="10" height="10" fill="{colour}"><title>({x}, {y}) · {:.0} m</title></rect>"#,c.alt-SEA as f32).unwrap();
        }
    }
    for (x, y, n, stroke, dash) in [
        (8, 8, 64, "#a7c5d8", "5 6"),
        (start.x, start.y, end.x - start.x, "#f7cc72", "none"),
        (32, 32, 16, "#ffffff", "none"),
        (30, 30, 11, "#e6876e", "3 2"),
    ] {
        let left = (x - 8) * 10;
        let top = (end.y - y - n) * 10;
        let w = n * 10;
        write!(svg,r#"<rect x="{left}" y="{top}" width="{w}" height="{w}" stroke="{stroke}" stroke-width="2" stroke-dasharray="{dash}" fill="none"/>"#).unwrap();
    }
    let mut labels = String::new();
    for (id, (name, p)) in ('A'..='G').zip(orun::SITES) {
        let w = orun::world(p.xy()).as_::<f32>() / 32.;
        let x = (w.x - 8.) * 10.;
        let y = (end.y as f32 - w.y) * 10.;
        let row = 367 + (id as i32 - 'A' as i32) * 31;
        write!(svg,r##"<circle cx="{x}" cy="{y}" r="9" fill="#111f29"/><text x="{x}" y="{y}" text-anchor="middle" dy="4" font-size="11">{id}</text>"##).unwrap();
        write!(labels, r#"<text y="{row}">{id}   {name}</text>"#).unwrap();
    }
    write!(
        svg,
        r##"<g transform="translate(862 0)" font-size="17">
<text y="24" fill="#edba71" font-size="13" letter-spacing="2">WILDBOUND / 05</text>
<text y="81" font-family="Georgia,serif" font-size="50">Orun</text>
<text y="122">NE uplands · 4.19 km²</text>
<text y="181" fill="#f7cc72">Gold   Explorable area</text>
<text y="214" fill="#a7c5d8">Dashes   Prior bounds</text>
<text y="247" fill="#ffffff">White   Seven sites</text>
<text y="280" fill="#e6876e">Red   Pump view (5)</text>
{labels}
<text y="637">4,096 chunks</text>
<text y="670">Sea cells 2,956 → {sea}</text>
<text y="728" fill="#a7c5d8">North up · 32 m cells</text>
<path d="M0 785v8h100v-8" stroke="#f3eedc" stroke-width="2" fill="none"/>
<text y="820">320 m</text></g></g></svg>"##
    )
    .unwrap();
    fs::write(dir.join("inlet.svg"), svg).unwrap();
}
