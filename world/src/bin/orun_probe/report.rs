//! Offline inspection of measured paths, channel heads and first blockers.
//! The HTML contains the data for this run. It never connects to a server.
use super::{Grid, get};
use common::orun::{self, SEA, SITES};
use serde_json::{Value, json};
use std::{fmt::Write, fs, path::Path};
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

fn walks(dir: &Path) -> [Value; 2] {
    let profile = orun::Profile::new("probe".into());
    ["orchard.json", "shortcuts.json"].map(|file| {
        let trace: Value = serde_json::from_slice(&fs::read(dir.join(file)).unwrap()).unwrap();
        assert_eq!(trace["seed"], orun::SEED);
        assert_eq!(trace["package"], json!(profile.package), "stale {file}");
        let samples = trace["samples"].as_array().unwrap();
        let legs = trace["legs"].as_array().unwrap();
        assert!(trace["tps"].as_u64().unwrap() > 0 && !legs.is_empty());
        let mut last = 0;
        for leg in legs {
            let start = leg["begin"].as_u64().unwrap();
            let end = leg["end"].as_u64().unwrap();
            assert!(last <= start && start < end && end <= samples.len() as u64);
            last = end;
        }
        trace
    })
}

pub(super) fn save(path: &Path, states: Vec<Value>, hash: String, package: String) {
    let traces = std::env::var_os("ORUN_WALK_DIR").map(|dir| walks(Path::new(&dir)));
    let sites = SITES.map(|(name, p)| json!([name, p.x, p.y, p.z]));
    let data = json!({"states":states,"sites":sites,"seed":orun::SEED,"hash":hash,"package":package,
        "chunks":water::keys().len(),"version":orun::VERSION,"traces":traces});
    let page = include_str!("../../../../wildbound/terrain.html")
        .replace("/*DATA*/null", &data.to_string().replace('<', "\\u003c"));
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(path, page).unwrap();
    println!("report={}", path.display());
}
