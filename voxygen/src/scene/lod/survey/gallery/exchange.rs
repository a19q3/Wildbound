//! Replay the two hosted gardens, using only the nursery and carrier samples
//! produced by the native registry run. No wallet or simulation in the viewer.
use super::*;

#[test]
#[ignore = "requires the spore-registry trace and a Vulkan display"]
fn night_delivery() {
    let root = std::path::PathBuf::from(std::env::var_os("ORUN_PAIR_FILM").unwrap());
    let growth = std::env::var_os("ORUN_GROWTH_FRAMES");
    let trace = growth
        .as_ref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("frames"));
    let read = |phase: &str| -> Vec<Dew> {
        ron::from_str(&fs::read_to_string(trace.join(format!("{phase}.ron"))).unwrap()).unwrap()
    };
    let hatch = read("hatch");
    let seller = read("seller");
    let buyer = read("purchase");
    let paid = growth.is_some();
    let child = |d: &Dew| d.family.unwrap().child.unwrap();
    let born = child(&hatch[1]);
    assert!(!born.taught && born.birth.nocturnal());
    if paid {
        assert_eq!(hatch.len(), 2);
    } else {
        assert!(child(&hatch[2]).taught);
    }
    assert!(seller[0].family.unwrap().child.is_none());
    let received = child(&buyer[0]);
    assert_ne!(received.keeper, born.keeper);
    assert_eq!(received.birth, born.birth);
    assert!(buyer.iter().all(|d| {
        let y = child(d);
        y.keeper == received.keeper && y.birth == born.birth && y.taught
    }));
    assert_eq!(
        child(buyer.last().unwrap()).deliveries,
        received.deliveries + 1
    );
    let mut frames = vec![];
    let mut shots = vec![];
    let mut cuts = String::new();
    let mut add = |label: &str, animal: Dew, at: Vec3<f32>, offset: Vec3<f32>, watered: bool| {
        let focus = at.map(f32::floor);
        let center = at - focus;
        let mut ground = Overlay {
            felled: true,
            planked: true,
            ..Default::default()
        };
        if watered {
            ground.jug.watered = 2;
        }
        cuts.push_str(&format!("{label}\n"));
        frames.push(StudyFrame {
            animal,
            ground,
            edits: vec![],
            focus,
            hour: 5.95 * 3600.,
        });
        shots.push((center + offset, center + Vec3::unit_z() * 0.50));
    };

    let home = born.pos;
    let mut orbit = |name, d, pos: Vec3<f32>, n, dist: f32| {
        for j in 0..n {
            let t = j as f32 / n as f32;
            let a = 0.27 + (t - 0.5) * 0.64;
            add(
                name,
                d,
                pos,
                Vec3::new(-a.cos(), -a.sin(), 0.50 - t * 0.08) * dist,
                false,
            );
        }
    };
    if paid {
        // The two nursery samples precede the off-chain agreement. Hold
        // the original child in view while the captions show the receipts.
        orbit("parents", hatch[0], hatch[0].pos, 72, 3.0);
        orbit("hatch", hatch[1], home, 76, 1.95);
        for j in 0..400 {
            let t = j as f32 / 400.;
            let a = 0.59 + 1.12 * t;
            let label = ["mint", "race", "listing", "channel", "dispute"][j / 80];
            add(
                label,
                hatch[1],
                home,
                Vec3::new(-a.cos(), -a.sin(), 0.42 + t * 0.18) * (1.95 + t * 0.66),
                false,
            );
        }
        for j in 0..84 {
            let t = j as f32 / 84.;
            add(
                "sale",
                seller[0],
                seller[0].pos,
                Vec3::new(-3.45, -1.9 + t * 1.7, 1.85),
                false,
            );
        }
        for j in 0..72 {
            let t = j as f32 / 72.;
            add(
                "arrival",
                buyer[0],
                received.pos,
                Vec3::new(-2.9 + t * 0.94, -1.15 + t * 0.7, 1.2 - t * 0.32),
                false,
            );
        }
    } else {
        let retire = read("retire");
        orbit("parents", hatch[0], hatch[0].pos, 60, 3.0);
        orbit("hatch", hatch[1], home, 60, 2.25);
        orbit("teach", hatch[2], home, 48, 1.92);
        orbit("mint", hatch[3], home, 60, 2.6);
        orbit("channel", retire[0], home, 60, 1.9);
        orbit("sale", seller[0], seller[0].pos, 72, 3.8);
        orbit("arrival", buyer[0], received.pos, 60, 2.4);
    }
    for d in buyer.iter().skip(2) {
        let y = child(d);
        if y.deliveries > received.deliveries {
            break;
        }
        let phase = match y.action {
            common_net::msg::orun::dew::Action::Drink => "spring",
            common_net::msg::orun::dew::Action::Haul => "haul",
            common_net::msg::orun::dew::Action::Pour => "pour",
            _ => "trail",
        };
        let eye = match phase {
            "spring" => Vec3::new(-2.0, 0.92, 1.42),
            "pour" => Vec3::new(-2.75, -1.4, 1.9),
            "haul" if paid => Vec3::new(-1.95, -2.55, 2.65),
            "haul" => Vec3::new(-2.3, -3.4, 2.25),
            _ => Vec3::new(2.7, -3.5, 2.55),
        };
        add(phase, *d, y.pos, eye, false);
    }
    for j in 0..72 {
        let a = j as f32 / 72. * 0.57;
        add(
            "done",
            *buyer.last().unwrap(),
            received.pos,
            Vec3::new(-2.65 * a.cos(), -2.65 * a.sin(), 1.54),
            true,
        );
    }

    if paid {
        let last = *buyer.last().unwrap();
        for j in 0..84 {
            let t = j as f32 / 84.;
            add(
                "rest",
                last,
                child(&last).pos,
                Vec3::new(-1.68, -1.14 + t * 1.55, 0.96),
                true,
            );
        }
    }
    if paid {
        clear_haul_views(&mut shots, &frames, &cuts);
    }
    let dir = root.join("shots");
    let names = (0..frames.len())
        .map(|i| format!("frame-{i:04}"))
        .collect::<Vec<_>>();
    let views: Vec<View> = names
        .iter()
        .zip(shots)
        .map(|(name, (eye, look))| (name.as_str(), 0, false, eye, look, None))
        .collect();
    let start = std::env::var("ORUN_CAPTURE_FROM")
        .map(|v| v.parse::<usize>().unwrap())
        .unwrap_or(0);
    assert!(start < frames.len());
    for name in names.iter().take(start) {
        assert!(dir.join(format!("{name}.png")).is_file());
    }
    study(
        &dir,
        world::orun_nursery::bench_key(),
        home,
        &views[start..],
        &frames[start..],
        &[],
        &[],
        None,
        &[],
    );
    fs::write(dir.join("cuts.txt"), cuts).unwrap();
    fs::write(dir.join("individual.txt"), born.birth.id.to_string()).unwrap();
}

// Look ahead on the recorded return trip, lifting the tracking camera
// before it crosses a wall. Keep its distance and the original samples.
fn clear_haul_views(shots: &mut [(Vec3<f32>, Vec3<f32>)], frames: &[StudyFrame], cuts: &str) {
    use common::vol::ReadVol;
    let mut chunks = std::collections::HashMap::new();
    let mut clear = |i: usize, offset: Vec3<f32>| {
        let frame = &frames[i];
        let center = frame.focus + shots[i].1;
        [-0.18, 0.0, 0.24].into_iter().all(|z| {
            let anchor = center + Vec3::unit_z() * z;
            // Ignore the first part of the ray inside the carrier.
            (7..=50).all(|n| {
                let pos = (anchor + (center + offset - anchor) * (n as f32 / 50.))
                    .map(|x| x.floor() as i32);
                let key = pos.xy().wpos_to_cpos();
                let chunk = chunks.entry(key).or_insert_with(|| {
                    let mut chunk = district::generate(key, frame.ground).unwrap();
                    if let Some(f) = frame.animal.family {
                        world::orun_nursery::restore(key, &mut chunk, f.shaded);
                    }
                    chunk
                });
                chunk
                    .get(pos - key.cpos_to_wpos().with_z(0))
                    .is_ok_and(|b| !b.is_solid())
            })
        })
    };
    let indices: Vec<_> = cuts
        .lines()
        .enumerate()
        .filter_map(|(i, key)| (key == "haul").then_some(i))
        .collect();
    let offset = |i: usize, level: usize| {
        let delta = shots[i].0 - shots[i].1;
        let xy = delta.xy() * (1. - 0.055 * level as f32);
        xy.with_z((delta.magnitude_squared() - xy.magnitude_squared()).sqrt())
    };
    let mut lift: Vec<usize> = indices
        .iter()
        .map(|&i| (0..=17).find(|&l| clear(i, offset(i, l))).unwrap_or(17))
        .collect();
    for i in 1..lift.len() {
        lift[i] = lift[i].max(lift[i - 1].saturating_sub(1));
    }
    for i in (1..lift.len()).rev() {
        lift[i - 1] = lift[i - 1].max(lift[i].saturating_sub(1));
    }
    let adjusted: Vec<_> = indices
        .iter()
        .zip(lift)
        .map(|(&i, l)| {
            let level = (l..=17)
                .find(|&n| clear(i, offset(i, n)))
                .unwrap_or_else(|| {
                    println!("Tight return view at frame {i}");
                    17
                });
            (i, level, offset(i, level))
        })
        .collect();
    println!(
        "Checked {} return views, lifted {}",
        adjusted.len(),
        adjusted.iter().filter(|a| a.1 > 0).count()
    );
    for (i, _, delta) in adjusted {
        shots[i].0 = shots[i].1 + delta;
    }
}
