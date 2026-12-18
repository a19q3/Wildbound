//! Replay the two hosted gardens, using only the nursery and carrier samples
//! produced by the native registry run. No wallet or simulation in the viewer.
use super::*;

#[test]
#[ignore = "requires the spore-registry trace and a Vulkan display"]
fn night_delivery() {
    let root = std::path::PathBuf::from(std::env::var_os("ORUN_PAIR_FILM").unwrap());
    let read = |phase: &str| -> Vec<Dew> {
        ron::from_str(&fs::read_to_string(root.join(format!("frames/{phase}.ron"))).unwrap())
            .unwrap()
    };
    let hatch = read("hatch");
    let seller = read("seller");
    let buyer = read("purchase");
    let retire = read("retire");
    let child = |d: &Dew| d.family.unwrap().child.unwrap();
    let born = child(&hatch[1]);
    assert!(!born.taught && born.birth.nocturnal() && child(&hatch[2]).taught);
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
    orbit("parents", hatch[0], hatch[0].pos, 60, 3.0);
    orbit("hatch", hatch[1], home, 60, 2.25);
    orbit("teach", hatch[2], home, 48, 1.92);
    orbit("mint", hatch[3], home, 60, 2.6);
    orbit("channel", retire[0], home, 60, 1.9);
    orbit("sale", seller[0], seller[0].pos, 72, 3.8);
    orbit("arrival", buyer[0], received.pos, 60, 2.4);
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
