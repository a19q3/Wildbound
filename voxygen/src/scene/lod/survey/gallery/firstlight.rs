use super::*;
use common_net::msg::orun::firstlight::Fatigue;

#[test]
#[ignore = "requires Vulkan and the first light hosted nursery run"]
fn photograph_relay() {
    let output = std::env::var_os("ORUN_LIGHT_DIR").unwrap();
    let dir = Path::new(&output);
    let series: Vec<(common::orun::Snapshot, Dew)> =
        ron::from_str(&fs::read_to_string(dir.join("relay.ron")).unwrap()).unwrap();
    assert_eq!(series.len(), 7);
    let child = |i: usize| series[i].1.family.unwrap().child.unwrap();
    assert!(child(2).relay.carried() && child(3).relay.carried());
    assert_eq!(series[4].0.jug.watered, 1);
    assert!(!child(4).taught && child(5).taught && child(5).pouch == 2);
    assert_eq!(child(6).relay.fatigue, Fatigue::NightHaul);
    let mut views = Vec::new();
    let mut frames = Vec::new();
    let rest = Vec3::new(-2.36, 0.63, 1.21);
    let forward = Vec3::new(-child(5).yaw.sin(), child(5).yaw.cos(), 0.);
    for (i, (name, offset, eye)) in [
        ("01-rest", Vec3::new(0.28, 0.44, 0.), rest),
        (
            "02-lift",
            Vec3::new(0.47, 0., 0.),
            Vec3::new(0.49, 1.96, 1.07),
        ),
        ("03-haul", Vec3::zero(), Vec3::new(-0.57, -1.86, 1.17)),
        (
            "04-tip",
            -Vec3::unit_y() * 0.34,
            Vec3::new(1.85, 0.52, 1.18),
        ),
        (
            "05-row",
            Vec3::new(2.4, 1.6, 0.),
            Vec3::new(-1.87, -3.05, 4.17),
        ),
        (
            "06-night",
            Vec3::zero(),
            forward * 1.45 + forward.cross(Vec3::unit_z()) * 1.18 + Vec3::unit_z() * 0.86,
        ),
        ("07-tired", Vec3::new(0.28, 0.44, 0.), rest),
    ]
    .into_iter()
    .enumerate()
    {
        let (s, d) = series[i];
        assert_eq!(child(i).birth, child(0).birth);
        assert!(d.family.unwrap().valid_for(&d));
        let look = child(i).pos + Vec3::unit_z() * 0.45 + offset;
        let focus = look.floor();
        let center = look - focus;
        views.push((name, 0, false, center + eye, center, None));
        frames.push(StudyFrame {
            edits: vec![],
            animal: d,
            focus,
            ground: Overlay {
                jug: s.jug,
                felled: s.felled,
                planked: s.planked,
                ..Default::default()
            },
            hour: if d.sleeping { 5.9 } else { 8.75 } * 3600.,
        });
    }
    study(
        dir,
        world::orun_nursery::bench_key(),
        child(0).pos,
        &views,
        Subjects {
            animals: &frames,
            ..Default::default()
        },
    );
    fs::write(
        dir.join("index.html"),
        include_str!("../../../../../../wildbound/foundry/pairs.html")
            .replace("@title@", "First light")
            .replace("@place@", "Pump House nursery")
            .replace("@ids@", "001 &nbsp; 026")
            .replace(
                "@pages@",
                include_str!("../../../../../../wildbound/foundry/firstlight.js"),
            )
            .replace("@source@", "Hosted nursery observations"),
    )
    .unwrap();
}
