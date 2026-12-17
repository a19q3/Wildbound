//! Offline, blind catchment study. All three bodies pass through native
//! WorldSim. Reopening the same study verifies the saved first gate pulse.
use common::terrain::CoordinateConversions;
use rayon::ThreadPool;
use serde_json::{Value, json};
use std::{fs, io, path::Path};
use vek::Vec2;
use wildbound_world::{
    CONFIG,
    sim::{
        WorldSim,
        ancient::{
            drainage::{Dam, Drainage, Outlet},
            family::{SIDE, Specimen, lineage},
        },
    },
};

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn specimen_set(seed: u32) -> [Specimen; 3] {
    let first = u64::from(seed) * 2;
    let cross = |birth| Specimen::Orun.cross(Specimen::Iria, birth).unwrap();
    let mut set = [
        cross(first),
        cross(first + 1),
        Specimen::Control(seed.into()),
    ];
    // Presentation order is independent of the measured terrain.
    let order = set[2].id();
    set.swap(0, usize::from(order[0] % 2));
    set.swap(2, usize::from(order[1] % 3));
    set
}

fn select_gate(network: &Drainage) -> io::Result<Outlet> {
    network
        .outlets()
        .filter(|e| e.source_cm > e.receiving_cm && e.receiving_cm > 0 && e.units > 1)
        // Prefer a reach that demonstrates downstream effects in at least
        // two other districts over a large outlet next to the coast.
        .filter(|e| network.dam(e.id, e.units * 3 / 2).is_ok())
        .max_by_key(|e| {
            (network.transfers_from(e.id).take(3).count(), e.units, std::cmp::Reverse(e.id))
        })
        .ok_or_else(|| invalid("no usable inland outlet"))
}

fn surface(sim: &WorldSim, specimen: Specimen, graph: &Drainage) -> (Value, Vec<bool>) {
    let mut heights = Vec::new();
    let mut rivers = Vec::new();
    let mut candidates = Vec::new();
    let mut mask = Vec::new();
    for y in 0..SIDE {
        for x in 0..SIDE {
            let k = Vec2::new(x, y);
            let c = sim.get(k).unwrap();
            let land = !c.river.is_ocean();
            mask.push(land);
            let h = c.alt.max(c.water_alt) - CONFIG.sea_level;
            heights.push(if land {
                (h * 10.).round().max(0.) as i32
            } else {
                -1
            });
            if !land {
                continue;
            }
            if c.river.is_river() || c.river.is_lake() {
                rivers.push(y * SIDE + x);
            }
            if c.river.is_lake() || h < 4. {
                continue;
            }
            let Some(next) = c.downhill.map(|p| p.wpos_to_cpos()) else {
                continue;
            };
            let receiver = sim.get(next).unwrap();
            if receiver.river.is_ocean()
                || receiver.alt.max(receiver.water_alt) >= c.alt.max(c.water_alt)
            {
                continue;
            }
            let flow = graph.runoff(k).unwrap();
            let seam = specimen.permeability(k);
            if flow < 1000 || seam < 0.04 {
                continue;
            }
            // Rank wet joints with positive head. These are survey hypotheses,
            // not intakes. They do not add supply to the drainage network.
            let score =
                seam * c.humidity * (flow as f32).ln_1p() * (1. - 0.5 * specimen.geothermal(k));
            candidates.push((score, k, flow));
        }
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut springs: Vec<([i32; 2], u64)> = Vec::new();
    for (_, k, units) in candidates {
        if springs
            .iter()
            .all(|&(xy, _)| k.distance_squared(Vec2::from(xy)) >= 16 * 16)
        {
            springs.push((k.into_array(), units));
            if springs.len() == 10 {
                break;
            }
        }
    }
    (
        json!({"height":heights,"water":rivers,"springs":springs}),
        mask,
    )
}

fn survey(
    sample: Specimen,
    path: &Path,
    pool: &ThreadPool,
    fresh: bool,
) -> io::Result<(Value, Vec<bool>)> {
    let plan = sample.plan();
    let record = path.join("body.json");
    let dam_file = path.join("dam.json");
    let (sim, hash) = if fresh {
        let (sim, hash) = plan.fresh(pool, path)?;
        fs::write(
            &record,
            serde_json::to_vec_pretty(&json!({"identity":sample.record(),"relief":hash}))?,
        )?;
        (sim, hash)
    } else {
        let saved = fs::read(record)?;
        let value: Value = serde_json::from_slice(&saved)?;
        let hash: [u8; 32] = serde_json::from_value(value["relief"].clone())?;
        // Compare the canonical writer bytes. Parsing floats back through
        // Value can round a linked trait by one ULP.
        if saved != serde_json::to_vec_pretty(&json!({"identity":sample.record(),"relief":hash}))? {
            return Err(invalid("incompatible lineage"));
        }
        (plan.restore(pool, path, hash)?, hash)
    };
    let graph = Drainage::build(&sim)?;
    let gate = select_gate(&graph)?;
    let mut dam = graph.dam(gate.id, gate.units * 3 / 2)?;
    let first = graph.pulse(&mut dam, 0, false)?;
    let outlets = serde_json::to_vec(&graph.outlets().collect::<Vec<_>>())?;
    if fresh {
        fs::write(&dam_file, serde_json::to_vec_pretty(&dam)?)?;
        fs::write(path.join("outlets.json"), outlets)?;
    } else if fs::read(path.join("outlets.json"))? != outlets {
        return Err(invalid(
            "stored district transfers do not match the watershed",
        ));
    }
    drop(sim);
    let sim = plan.restore(pool, path, hash)?;
    let reopened = Drainage::build(&sim)?;
    let mut saved: Dam = serde_json::from_slice(&fs::read(dam_file)?)?;
    if saved != dam || !graph.outlets().eq(reopened.outlets()) {
        return Err(invalid("dam or drainage changed on reload"));
    }
    let mut pulses = vec![first];
    for (revision, open) in [(1, false), (2, true), (3, true)] {
        let actual = reopened.pulse(&mut saved, revision, open)?;
        if graph.pulse(&mut dam, revision, open)? != actual || saved != dam {
            return Err(invalid("interrupted and continuous discharges differ"));
        }
        pulses.push(actual);
    }
    let (mut data, mask) = surface(&sim, sample, &graph);
    if data["springs"].as_array().unwrap().is_empty() {
        return Err(invalid("no spring candidates"));
    }
    data["gate"] = json!(gate);
    data["pulses"] = json!(pulses);
    data["outlets"] = json!(graph.outlets().count());
    let mut k = Vec2::<usize>::from(gate.from).as_::<i32>();
    let mut route = vec![k.into_array()];
    while let Some(p) = sim.get(k).unwrap().downhill {
        k = p.wpos_to_cpos();
        route.push(k.into_array());
    }
    data["route"] = json!(route);
    Ok((data, mask))
}

fn generate(seed: u32, root: &Path, pool: &ThreadPool, fresh: bool) -> io::Result<()> {
    let order = specimen_set(seed);
    let mut charts = Vec::new();
    let mut masks = Vec::new();
    for (i, body) in order.iter().enumerate() {
        let (chart, mask) = survey(*body, &root.join(["A", "B", "C"][i]), pool, fresh)?;
        masks.push(mask);
        charts.push(chart);
    }
    let pairs = [(0, 1), (0, 2), (1, 2)];
    let distances = pairs.map(|(a, b)| {
        masks[a]
            .iter()
            .zip(&masks[b])
            .filter(|(x, y)| x != y)
            .count()
    });
    let pair = pairs
        .iter()
        .position(|&(a, b)| {
            order[a].parents().is_some() && order[a].parents() == order[b].parents()
        })
        .unwrap();
    let data = json!({"revision":lineage::REVISION,"seed":seed,"samples":charts,"pair":pair,"distances":distances});
    let page = include_str!("../../wildbound/watershed.html")
        .replace("__WATERSHED_DATA__", &serde_json::to_string(&data)?);
    if fresh {
        fs::write(root.join("index.html"), page)?;
    } else if fs::read_to_string(root.join("index.html"))? != page {
        return Err(invalid(
            "study output changed, preserve this directory and use a fresh output root",
        ));
    }
    println!(
        "{} | seed {seed} | sibling cells {} | other pairs {:?}",
        if fresh { "fresh" } else { "verified" },
        distances[pair],
        distances
            .iter()
            .enumerate()
            .filter_map(|(i, d)| (i != pair).then_some(d))
            .collect::<Vec<_>>()
    );
    Ok(())
}

fn main() -> io::Result<()> {
    let seed = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "0".into())
        .parse()
        .map_err(|_| invalid("expected a u32 seed"))?;
    let output = std::env::var_os("ORUN_WATERSHED_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "target/orun-evidence/watershed".into());
    let root = output.join(format!("v{}-{seed}", lineage::REVISION));
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(8)
        .build()
        .unwrap();
    if root.try_exists()? {
        generate(seed, &root, &pool, false)?;
        println!("{}", root.join("index.html").display());
        return Ok(());
    }
    fs::create_dir_all(&output)?;
    let pending = output.join(format!(".pending-{:016x}", rand::random::<u64>()));
    fs::create_dir(&pending)?;
    let result = generate(seed, &pending, &pool, true).and_then(|_| fs::rename(&pending, &root));
    if result.is_err() {
        let _ = fs::remove_dir_all(&pending);
    }
    result?;
    println!("{}", root.join("index.html").display());
    Ok(())
}
