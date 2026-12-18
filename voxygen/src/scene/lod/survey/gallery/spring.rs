//! Compare the working poses against the night garden's actual water cells.
use super::*;
use common_net::msg::orun::spring::{self as vale, Find::*, SWIM, Survey};

fn example() -> Vec<(Survey, bool)> {
    let mut s = Survey::default();
    let mut pods = 4;
    let mut frames = vec![(s, false)];
    for i in 0..vale::FINISH {
        s.apply(Listen(i), false, &mut pods).unwrap();
        frames.push((s, false));
    }
    s.apply(Wake, true, &mut pods).unwrap();
    for i in 1..=SWIM {
        s.tick(true);
        if i == SWIM / 2 || i == SWIM {
            frames.push((s, true));
        }
    }
    for task in [Polish, Align, Chart] {
        s.apply(task, false, &mut pods).unwrap();
        frames.push((s, false));
    }
    frames
}

#[test]
#[ignore = "requires Vulkan and ORUN_SPRING_DIR"]
fn photograph_spring() {
    let output = std::env::var_os("ORUN_SPRING_DIR").unwrap();
    let dir = Path::new(&output);
    let path = dir.join("survey.ron");
    let (frames, source) = if path.exists() {
        (
            ron::from_str::<Vec<(Survey, bool)>>(&fs::read_to_string(path).unwrap()).unwrap(),
            "Hosted survey observations",
        )
    } else {
        (example(), "Local survey study")
    };
    assert_eq!(frames, example());
    let origin = vale::bank();
    let shot = |p: Vec3<f32>, dz: f32| p - origin + Vec3::unit_z() * dz;
    let east = shot(vale::track(0), 0.78);
    let trail = shot(vale::track(9), 0.5);
    let pool = shot(vale::shore(), 0.44);
    let swim = shot(vale::source(), 0.39) + Vec3::new(0.6, -1.1, 0.);
    let lens = shot(vale::lens(), 0.84) + Vec3::new(0.06, 0.3, 0.);
    let align = shot(vale::lens(), 1.);
    let ridge = shot(vale::sight(), 1.57) + Vec3::new(2.2, -2.48, 2.69) - align;
    let spring = shot(vale::bank(), 0.63);
    let hood = Vec3::new(2.02, -1.28, 0.9);
    let bank = Vec3::new(0.62, -2.63, 1.6);
    let shots = [
        ("01-east", 0, east, Vec3::new(-1.73, -1.56, 0.59)),
        ("02-trail", 3, trail, Vec3::new(4.6, 6.04, 4.1)),
        ("03-asleep", 0, pool, Vec3::new(-1.63, -1.13, 0.65)),
        ("04-swim", 5, swim, Vec3::new(-1.36, 1.37, 0.77)),
        ("05-fog", 0, lens, hood),
        ("06-polish", 7, lens, hood),
        ("07-unset", 7, align, ridge),
        ("08-line", 8, align, ridge),
        ("09-bank", 4, spring, bank),
        ("10-ties", 9, spring, bank),
    ];
    let surveys = shots.map(|(_, i, _, _)| frames[i]);
    let views = shots.map(|(name, _, look, offset)| (name, 0, false, look + offset, look, None));
    study(
        dir,
        origin.xy().as_::<i32>().wpos_to_cpos(),
        origin,
        &views,
        Subjects {
            surveys: &surveys,
            ..Default::default()
        },
    );
    fs::write(
        dir.join("index.html"),
        include_str!("../../../../../../wildbound/foundry/pairs.html")
            .replace("@title@", "Finding the spring")
            .replace("@place@", "Veilmist Vale")
            .replace("@ids@", "022 &nbsp; 033 &nbsp; 034")
            .replace(
                "@pages@",
                include_str!("../../../../../../wildbound/foundry/veilmist.js"),
            )
            .replace("@source@", source),
    )
    .unwrap();
}
