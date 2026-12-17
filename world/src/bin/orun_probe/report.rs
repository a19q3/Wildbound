//! Offline inspection of measured paths, channel heads and first blockers.
//! The HTML contains the data for this run. It never connects to a server.
use super::{Grid, get};
use common::orun::{self, SEA, SITES};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fmt::Write, fs, io, path::Path};
use vek::{Vec2, Vec3};
use wildbound_world::orun::{self as district, Overlay, audit, water};

fn local(p: Vec3<i32>) -> [i32; 3] {
    let xy = orun::local(p.xy());
    [xy.x, xy.y, p.z - SEA]
}

fn heights(grid: &Grid) -> String {
    let mut data = String::with_capacity(256 * 256 * 2);
    for y in (0..orun::WIDTH).step_by(2) {
        for x in (0..orun::WIDTH).step_by(2) {
            let p = orun::world(Vec2::new(x, y));
            let top = (0..90)
                .rev()
                .find(|&z| get(grid, p.with_z(SEA + z)).unwrap().is_solid());
            write!(data, "{:02x}", top.map_or(0, |z| z + 1)).unwrap();
        }
    }
    data
}

pub(super) fn capture(grid: &Grid, ov: Overlay, views: &[audit::View], wet: usize) -> Value {
    let walk = |from, to, height| {
        let mut path = Vec::new();
        let mm = district::trace_route(from, to, ov, height, |p| get(grid, p), Some(&mut path));
        if let Some(mm) = mm {
            assert_eq!(path.first(), Some(&[from.x, from.y, from.z]));
            assert_eq!(path.last(), Some(&[to.x, to.y, to.z]));
            let measured: u32 = path
                .windows(2)
                .map(|pair| {
                    let axes = (0..3)
                        .map(|i| pair[0][i].abs_diff(pair[1][i]).pow(2))
                        .sum::<u32>();
                    match axes {
                        1 => 1000,
                        2 => 1414,
                        3 => 1732,
                        _ => panic!("non-adjacent walk {pair:?}"),
                    }
                })
                .sum();
            assert_eq!(mm, measured);
        }
        json!({"mm":mm,"path":path})
    };
    let walks = [2, 3].map(|height| {
        let mut routes = district::PATH
            .windows(2)
            .map(|w| walk(w[0], w[1], height))
            .collect::<Vec<_>>();
        if ov.stairs {
            routes.push(walk(SITES[6].1, district::FORK, height));
        }
        if ov.diverted {
            routes.push(walk(SITES[3].1, SITES[1].1, height));
        }
        routes
    });
    let rays=views.iter().map(|v|json!({"id":v.name,"eye":local(v.eye),"target":local(v.target),"hit":local(v.first),"visible":v.reveal})).collect::<Vec<_>>();
    let flooded = water::keys()
        .iter()
        .flat_map(|&k| water::updates(k, ov.diverted))
        .filter_map(|(p, expected)| {
            let actual = get(grid, p).unwrap();
            assert_eq!(actual, expected);
            actual.kind().is_liquid().then_some(local(p))
        })
        .collect::<Vec<_>>();
    let channel = water::channel()
        .iter()
        .map(|&p| {
            let [x, y, z] = local(p);
            assert!(get(grid, p - Vec3::unit_z()).unwrap().is_solid());
            [x, y, z + 1]
        })
        .collect::<Vec<_>>();
    let flow = water::spring(ov.diverted);
    json!({"inflow":water::INFLOW,"wash":flow.wash,"crops":flow.crops,"spill":flow.spill,
        "stairs":ov.stairs,"open":ov.diverted,"wet":wet,"heights":heights(grid),
        "rays":rays,"routes":walks,"flooded":flooded,"channel":channel})
}

#[derive(Deserialize, Serialize)]
struct Leg {
    from: char,
    to: char,
    begin: usize,
    end: usize,
    mm: u32,
    open: bool,
    stairs: bool,
    felled: bool,
    planked: bool,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Trace {
    seed: u32,
    package: [u8; 32],
    tps: u32,
    multiplier: f32,
    samples: Vec<[i32; 5]>,
    legs: Vec<Leg>,
}

// Check the recorded files before generating the district. A replay indexes
// one continuous span per run. Gaps between runs are setup ticks.
pub(super) fn walks(dir: &Path) -> io::Result<[Trace; 3]> {
    let profile = orun::Profile::new("probe".into());
    let load = |file: &str, itinerary: &[u8]| -> io::Result<Trace> {
        let invalid =
            |why: &str| io::Error::new(io::ErrorKind::InvalidData, format!("{file} {why}"));
        let bytes = fs::read(dir.join(file))
            .map_err(|err| io::Error::new(err.kind(), format!("{file} {err}")))?;
        let trace: Trace =
            serde_json::from_slice(&bytes).map_err(|err| invalid(&err.to_string()))?;
        if trace.seed != orun::SEED || trace.package != profile.package {
            return Err(invalid(
                "does not match this district. Run ./wildbound/play walk again",
            ));
        }
        if trace.tps == 0 || !(0.0..=1.0).contains(&trace.multiplier) || trace.multiplier == 0.0 {
            return Err(invalid("has invalid timing or input scale"));
        }
        // The second orchard circuit starts after the tree removal. The
        // shortcut run opens the board at D and closes it on returning to D.
        let shortcuts = file == "shortcuts.json";
        let orchard = file == "orchard.json";
        let arch = file == "arch.json";
        if trace.legs.len() + 1 != itinerary.len() {
            return Err(invalid("has an incomplete itinerary"));
        }
        let mut end = 0;
        for (index, leg) in trace.legs.iter().enumerate() {
            if leg.from != char::from(itinerary[index])
                || leg.to != char::from(itinerary[index + 1])
                || leg.stairs != shortcuts
                || leg.felled != (orchard && index >= 10)
                || leg.planked != (arch && (2..4).contains(&index))
                || leg.open != (shortcuts && (6..8).contains(&index))
            {
                return Err(invalid("has an unexpected route or overlay"));
            }
            let setup = index == 0 || (orchard && index == 10);
            if leg.begin < end
                || (!setup && leg.begin != end)
                || leg.mm == 0
                || leg.begin >= leg.end
                || leg.end > trace.samples.len()
            {
                return Err(invalid("has a discontinuous or invalid route"));
            }
            if arch {
                let mut crossing = trace.samples[leg.begin..leg.end]
                    .iter()
                    .filter(|p| {
                        p[0].abs_diff(orun::PLANK.x * 1000) < 480
                            && p[1].abs_diff(orun::PLANK.y * 1000) < 1500
                    })
                    .peekable();
                if crossing.peek().is_none()
                    || crossing.any(|p| p[2].abs_diff(27_545) < 5) != leg.planked
                {
                    return Err(invalid("does not match the arch collision"));
                }
            }
            end = leg.end;
        }
        if end != trace.samples.len() {
            return Err(invalid("has trailing samples"));
        }
        Ok(trace)
    };
    Ok([
        load("orchard.json", b"AYBCDEFGBYAYBGFEDCBYA")?,
        load("shortcuts.json", b"AYGYBCDBDCB")?,
        load("arch.json", b"CBCBCBC")?,
    ])
}

pub(super) fn save(
    path: &Path,
    states: Vec<Value>,
    hash: String,
    package: String,
    traces: Option<[Trace; 3]>,
) -> io::Result<()> {
    let sites = SITES.map(|(name, p)| json!([name, p.x, p.y, p.z]));
    let data = json!({"states":states,"sites":sites,"seed":orun::SEED,"hash":hash,"package":package,
        "chunks":water::keys().len(),"version":orun::VERSION,"traces":traces});
    let page = include_str!("../../../../wildbound/terrain.html")
        .replace("/*DATA*/null", &data.to_string().replace('<', "\\u003c"));
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, page)?;
    println!("report={}", path.display());
    Ok(())
}
