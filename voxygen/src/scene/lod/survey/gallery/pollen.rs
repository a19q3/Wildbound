//! The room can supply poses. With no room, use the same plot transitions.
use super::*;
use common_net::msg::orun::pollen::{Bloom::*, FLIGHT, Plot, Seed, Task};

fn example() -> Vec<Plot> {
    let mut p = Plot::default();
    let mut views = vec![p];
    for bed in [Sun, Bell] {
        p.apply(Task::Lead(bed), 2).unwrap();
        for _ in 0..FLIGHT {
            p.tick();
            if p.flight == Some((Bell, FLIGHT / 2)) {
                views.push(p);
            }
        }
        views.push(p);
    }
    p.apply(Task::Save(Bell, Seed::Honey), 2).unwrap();
    views.push(p);
    p.apply(Task::Sow(Seed::Honey), 1).unwrap();
    views.push(p);
    p.picked();
    views.push(p);
    views
}

#[test]
#[ignore = "requires Vulkan and ORUN_POLLEN_DIR"]
fn photograph_pollen() {
    let output = std::env::var_os("ORUN_POLLEN_DIR").unwrap();
    let dir = Path::new(&output);
    let trace = dir.join("flight.ron");
    let (plots, source) = if trace.exists() {
        let saved: Vec<Plot> = ron::from_str(&fs::read_to_string(trace).unwrap()).unwrap();
        (saved, "Hosted room observations")
    } else {
        (example(), "Local plot simulation")
    };
    let focus = Sun.root();
    let centre = Vec3::new(3., 0.52, 0.6);
    let violet = Wild.root() - focus + Vec3::unit_z() * 0.42;
    let rise = Vec3::new(3., 0.58, 2.06);
    let sun = Vec3::new(0., 0., 1.);
    let bell = Bell.root() - focus + sun;
    // The approach is a local animation. Both angles use the same room state.
    let mut plots = plots.into_iter().map(|p| (p, 0.)).collect::<Vec<_>>();
    let initial = plots[0].0;
    plots.splice(1..1, [(initial, 0.), (initial, 1.)]);
    let perch = violet + Vec3::unit_z() * 0.74;
    let view = Vec3::new(0.6, -2.22, 0.64);
    let shots = [
        ("01-garden", centre, Vec3::new(2.45, -6.95, 6.3)),
        ("01-folded", perch, view),
        ("01-open", perch, view),
        ("02-cup", sun, Vec3::new(1.85, -2.5, 1.02)),
        ("03-carry", rise, Vec3::new(2.1, -2., 0.63)),
        ("04-donor", bell, Vec3::new(1.28, -2.18, 0.93)),
        ("05-seed", bell, Vec3::new(1.28, -2.18, 0.93)),
        ("06-sow", violet, Vec3::new(0.4, -1.96, 1.17)),
        ("07-pick", violet, Vec3::new(0.4, -1.96, 1.17)),
    ];
    let views = shots.map(|(name, look, offset)| (name, 0, false, look + offset, look, None));
    assert_eq!(plots.len(), views.len());
    study(
        dir,
        focus.xy().as_::<i32>().wpos_to_cpos(),
        focus,
        &views,
        Subjects {
            plots: &plots,
            ..Default::default()
        },
    );
    fs::write(
        dir.join("index.html"),
        include_str!("../../../../../../wildbound/foundry/pollen.html").replace("@source@", source),
    )
    .unwrap();
}

// Local pose studies use the same work and water rules without starting a room.
fn sample_terrace() -> Vec<Plot> {
    use common::orun::jug::Jug;
    use common_net::msg::orun::terrace::{STRIDE, Tend::*};
    let mut p = Plot::default();
    let mut pods = 4;
    let mut water = Jug::default();
    let mut images = vec![p];
    for i in 0..3 {
        p.work(Stamp(i), &mut pods, &mut water, &mut None).unwrap();
    }
    images.push(p);
    for i in 0..2 {
        p.last = Some(Sun);
        p.seed = Some(Seed::Marsh);
        p.work(Plant(i, Seed::Marsh), &mut pods, &mut water, &mut None)
            .unwrap();
    }
    images.push(p);
    p.work(Spread(true), &mut pods, &mut water, &mut None).unwrap();
    images.push(p);
    p.work(Spread(false), &mut pods, &mut water, &mut None).unwrap();
    p.terrace.dry(2);
    images.push(p);
    for _ in 0..2 {
        for _ in 0..STRIDE {
            p.terrace.tick();
        }
        images.push(p);
    }
    p.work(Decant, &mut pods, &mut water, &mut None).unwrap();
    images.push(p);
    images
}

#[test]
#[ignore = "requires Vulkan and ORUN_TERRACE_DIR"]
fn photograph_terrace() {
    use common_net::msg::orun::terrace::Spot;
    let output = std::env::var_os("ORUN_TERRACE_DIR").unwrap();
    let dir = Path::new(&output);
    let path = dir.join("garden.ron");
    let (sequence, source) = if path.exists() {
        (
            ron::from_str::<Vec<Plot>>(&fs::read_to_string(path).unwrap()).unwrap(),
            "Hosted garden observations",
        )
    } else {
        (sample_terrace(), "Local garden study")
    };
    let focus = Spot::Track(1).feet();
    let track = Vec3::new(-0.42, 0., 0.49);
    let bell = Bell.root() - focus + Vec3::new(1., 0., 0.83);
    let pond = Spot::Basin.feet() - focus + Vec3::new(-0.67, 0., 0.48);
    let lane = Vec3::new(0.85, -3.18, 2.08);
    let hood = Vec3::new(1.13, -3.37, 1.81);
    let rim = Vec3::new(0.83, -2.57, 1.27);
    let shots = [
        ("01-first", 0, track, lane),
        ("02-track", 1, track, lane),
        ("03-plant", 2, track, lane),
        ("04-fold", 2, bell, hood),
        ("05-shade", 3, bell, hood),
        ("06-mist", 4, pond, rim),
        ("07-one", 5, pond, rim),
        ("08-two", 6, pond, rim),
        ("09-spent", 7, pond, rim),
    ];
    let plots = shots.map(|(_, i, _, _)| (sequence[i], 0.));
    let views = shots.map(|(name, _, look, offset)| (name, 0, false, look + offset, look, None));
    study(
        dir,
        focus.xy().as_::<i32>().wpos_to_cpos(),
        focus,
        &views,
        Subjects {
            plots: &plots,
            ..Default::default()
        },
    );
    fs::write(
        dir.join("index.html"),
        include_str!("../../../../../../wildbound/foundry/pairs.html")
            .replace("@title@", "The seed terrace")
            .replace("@place@", "Rainstep Terraces")
            .replace("@ids@", "004 &nbsp; 013 &nbsp; 026")
            .replace("@pages@", include_str!("../../../../../../wildbound/foundry/seed_terrace.js"))
            .replace("@source@", source),
    )
    .unwrap();
}
