//! Reproducible survey of three separate, unoccupied bodies.
use rayon::ThreadPool;
use rtsim::rule::orun::{
    FOUNDERS,
    habitat::{Conditions, Migration, Observation, capacity},
};
use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use world::sim::ancient::{
    drainage::habitat::{self, Cell, Habitat},
    family::{SIDE, Specimen},
};

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn checkpoint(path: &Path, fresh: bool, m: Option<Migration>) -> io::Result<Option<Migration>> {
    let file = path.join("passage.json");
    if fresh {
        fs::write(&file, serde_json::to_vec(&m)?)?;
    }
    let saved = serde_json::from_slice(&fs::read(file)?)?;
    if m != saved {
        return Err(invalid("different passage at the closed crossing"));
    }
    Ok(saved)
}

/// Compare a continuously observed colony, an interval simulation, and
/// a restart with a due transfer blocked on the far bank.
fn passage(
    h: &Habitat,
    reopened: &Habitat,
    path: &Path,
    fresh: bool,
) -> io::Result<Vec<Observation>> {
    let Some(mut m) = Migration::choose(h)? else {
        checkpoint(path, fresh, None)?;
        return Ok(vec![]);
    };
    let mut witness = m;
    let link = m.link();
    let [a, b] = link.0.map(|key| &h.patches()[&key]);
    let detour = h.corridors()[&link]
        .path
        .iter()
        .filter_map(|&i| h.path(link, Some(i)).map(|p| (p.len(), i)))
        .max()
        .map(|(_, i)| i);
    let mut reports = vec![m.observe(h)?];
    let mut start = 0;
    for (end, joint, cut) in [
        (9, a.seam, None),
        (12, a.seam, Some(b.bank)),
        (15, a.seam, detour),
        (39, a.seam, None),
        (56, b.seam, None),
        (57, b.seam, None),
        (60, b.seam, None),
        (102, b.seam, None),
    ] {
        let change = Conditions {
            sealed: Some(joint),
            cut,
        };
        for beat in start..end {
            witness.advance(h, beat, beat + 1, change)?;
        }
        let current = if start < 12 { h } else { reopened };
        let obs = m.advance(current, start, end, change)?;
        if witness != m
            || obs != witness.observe(h)?
            || obs.rain != obs.drawn + obs.sea
            || obs
                .path
                .as_ref()
                .is_some_and(|p| cut.is_some_and(|k| p.contains(&k)))
        {
            return Err(invalid("stepwise migration differs from resumed passage"));
        }
        if end == 12 {
            let held = reports[1].colony.flight;
            if held.is_none() || obs.colony.flight != held || obs.path.is_some() {
                return Err(invalid("lost the original group during closure"));
            }
            m = checkpoint(path, fresh, Some(m))?.unwrap();
            if m.advance(reopened, start, end, change).is_ok() || m != witness {
                return Err(invalid("replayed a completed interval"));
            }
        }
        reports.push(obs);
        start = end;
    }
    if reports[3].colony.residents[1].count_ones() != 2
        || reports[4].colony.residents != [0, FOUNDERS]
        || reports[5].colony.residents != [0, FOUNDERS]
        || reports[6].colony.flight.is_none()
        || reports[7].colony.residents[0].count_ones() != 2
        || reports[8].colony.residents != [FOUNDERS, 0]
    {
        return Err(invalid("unexpected shortage or recovery timing"));
    }
    Ok(reports)
}

fn sample(body: Specimen, path: &Path, pool: &ThreadPool, fresh: bool) -> io::Result<Value> {
    let file = path.join("body.json");
    let graph = path.join("habitat.bin");
    if fresh {
        let (h, hash) = Habitat::birth(body, pool, path)?;
        fs::write(&file, body.archive(hash)?)?;
        fs::write(&graph, h.archive()?)?;
    }
    let (frozen, hash) = body.reopen(&fs::read(file)?)?;
    let h = Habitat::reopen(frozen, hash, &fs::read(&graph)?)?;
    h.verify(frozen, pool, path, hash)?;
    let resumed = Habitat::reopen(frozen, hash, &fs::read(&graph)?)?;
    let frames = passage(&h, &resumed, path, fresh)?;
    let mut available = vec![];
    for f in &frames {
        let supply = h.pulse(f.conditions.sealed, None)?;
        available.push(
            h.patches()
                .keys()
                .copied()
                .filter(|&k| capacity(&supply, k).is_some_and(|n| n > 0))
                .collect::<Vec<_>>(),
        );
    }
    let pair = Migration::choose(&h)?.map(|m| m.link());
    let rain = h.pulse(None, None)?;
    let banks = h
        .patches()
        .iter()
        .map(|(&k, p)| {
            json!({
                "site": p, "capacity":capacity(&rain,k),
            })
        })
        .collect::<Vec<_>>();
    let all = Cell::MIN..=Cell::MAX;
    let heights = all
        .clone()
        .map(|i| h.height_cm(i).div_euclid(100))
        .collect::<Vec<_>>();
    let mouths = all
        .clone()
        .map(|i| h.basin(i).map_or(-1, |b| i32::from(b.0)))
        .collect::<Vec<_>>();
    let water = all
        .clone()
        .filter(|&i| h.fresh_water(i))
        .collect::<Vec<_>>();
    let canopy = all.map(|i| h.cover(i)).collect::<Vec<_>>();
    let routes = h.corridors().values().map(|c| &c.path).collect::<Vec<_>>();
    println!(
        "{} · {} springs · {} corridors · {:?} · {} observations",
        path.file_name().unwrap().to_string_lossy(),
        banks.len(),
        routes.len(),
        pair,
        frames.len()
    );
    Ok(
        json!({"body":frozen.record(), "banks": banks, "routes":routes,
        "heights":heights, "water":water, "canopy":canopy, "mouths":mouths,
        "pair":pair,"frames": frames,"available":available}),
    )
}

fn generate(seed: u32, root: &Path, fresh: bool) -> io::Result<()> {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(8)
        .build()
        .map_err(io::Error::other)?;
    let first = u64::from(seed) * 2;
    let mut samples = vec![];
    for (name, body) in [
        ("A", Specimen::Orun.cross(Specimen::Iria, first).unwrap()),
        (
            "B",
            Specimen::Orun.cross(Specimen::Iria, first + 1).unwrap(),
        ),
        ("C", Specimen::Control(seed.into())),
    ] {
        samples.push(sample(body, &root.join(name), &pool, fresh)?);
    }
    let data = json!({"samples":samples, "seed":seed, "width":SIDE, "stride":habitat::STRIDE_M});
    let page = include_str!("../../wildbound/habitat.html")
        .replace("/*SURVEY*/", &data.to_string().replace('<', "\\u003c"));
    let tmp = root.join(format!(".page-{:016x}", rand::random::<u64>()));
    fs::write(&tmp, page)?;
    fs::rename(tmp, root.join("index.html"))
}

fn main() -> io::Result<()> {
    let seed = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "0".into())
        .parse()
        .map_err(|_| invalid("expected a u32 seed"))?;
    let base = std::env::var_os("ORUN_HABITAT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| "target/orun-evidence/habitat".into());
    let root = base.join(format!("v{}-{seed}", habitat::REVISION));
    if root.try_exists()? {
        generate(seed, &root, false)?;
    } else {
        fs::create_dir_all(&base)?;
        let pending = base.join(format!(".pending-{:016x}", rand::random::<u64>()));
        fs::create_dir(&pending)?;
        let result = generate(seed, &pending, true).and_then(|_| fs::rename(&pending, &root));
        if result.is_err() {
            let _ = fs::remove_dir_all(&pending);
        }
        result?;
    }
    println!("{}", root.join("index.html").display());
    Ok(())
}
