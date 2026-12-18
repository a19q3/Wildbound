//! Use the same individual before and after two keepers reach for it.
use super::*;
use common_net::msg::orun::{
    pump,
    wild::{Signal, perch},
};

#[test]
#[ignore = "requires Vulkan and the hosted ledge replay"]
fn photograph_ledge() {
    let output = std::env::var_os("ORUN_WILD_DIR").unwrap();
    let dir = Path::new(&output);
    let replay = fs::read_to_string(dir.join("ledge.ron"))
        .expect("Run wildbound/play wild with a disposable ORUN_TEST_DATABASE first");
    let steps: Vec<(Pulse, Dew, common::orun::jug::Jug)> = ron::from_str(&replay).unwrap();
    assert_eq!(steps.len(), 8);
    let shoal = |i: usize| steps[i].1.family.unwrap().shoal;
    assert_eq!(shoal(0).signals[5], Signal::Quiet);
    assert!(shoal(2).signals[5].open(false));
    let id = shoal(3).roost[0].unwrap().id;
    let mut pulses = Vec::new();
    let mut animals = Vec::new();
    let mut views = Vec::new();
    let p = pump::bank(5, false);
    let mut close = p;
    close += Vec3::new(0.04, 0.16, 0.30);
    let names = [
        "01-wild",
        "02-listen",
        "03-offer",
        "04-cross",
        "05-roost",
        "06-carry",
        "07-pour",
        "08-return",
    ];
    for (i, (mut pulse, animal, jug)) in steps.into_iter().enumerate() {
        let f = animal.family.unwrap();
        if i >= 3 {
            assert_eq!(f.shoal.roost[0].unwrap().id, id);
        }
        pulse.colony.live = pulse.colony.banks[0] | pulse.colony.banks[1] | pulse.colony.moving;
        assert_eq!(
            pulse.colony.live.count_ones() + f.shoal.roost.iter().flatten().count() as u32,
            6
        );
        pulses.push(pulse);
        let pose = || f.shoal.roost[0].unwrap().pose(0).0 + Vec3::unit_z() * 0.29;
        let (focus, eye) = match i {
            0..=2 => (close, Vec3::new(0.91, -0.55, 0.24)),
            3 => (pose(), Vec3::new(1.53, -0.58, 0.47)),
            4 => (
                perch(0) + Vec3::unit_z() * 0.33,
                Vec3::new(1.05, -0.55, 0.35),
            ),
            5 => (pose(), Vec3::new(0.82, -1.16, 0.46)),
            6 => (pose(), Vec3::new(0.32, 1.01, 0.34)),
            _ => (pose(), Vec3::new(-1.22, -0.07, 0.28)),
        };
        let look = focus.map(f32::fract);
        views.push((names[i], 0, false, look + eye, look, Some(pulse)));
        animals.push(StudyFrame {
            edits: vec![],
            animal,
            focus,
            ground: Overlay {
                jug,
                felled: true,
                planked: true,
                ..Default::default()
            },
            hour: if f.night { 21.0 } else { 11. } * 3600.,
        });
    }
    use common_net::msg::orun::spray::{self, Impact};
    let jet = fs::read_to_string(dir.join("boot.ron")).expect("Run wildbound/play wild to record the wheel");
    let jet: Vec<(Pulse, Dew, common::orun::jug::Jug)> = ron::from_str(&jet).unwrap();
    let names = ["09-fold", "10-boots", "11-jet", "12-arrow", "13-screen", "14-lesson"];
    assert_eq!(jet.len(), names.len());
    for (i, (mut pulse, animal, jug)) in jet.into_iter().enumerate() {
        let f = animal.family.unwrap();
        pulse.colony.live = pulse.colony.banks[0] | pulse.colony.banks[1] | pulse.colony.moving;
        let expected = [None, Some(Impact::Boots), Some(Impact::Reverse), Some(Impact::Reverse),
            Some(Impact::Bed), Some(Impact::Bed)];
        assert_eq!(f.shoal.wheel.last, expected[i]);
        if i >= 4 {
            assert_eq!(jug.watered, 1);
            assert!(!f.shoal.roost[0].unwrap().full);
        }
        if i==1 {
            // Pose two later frames of the same obstructed shot. Nothing
            // is written to the recorded simulation.
            for (name,age,offset,eye) in [
                ("15-paw",spray::FIRE+25,Vec3::new(-1.92,0.,0.28),Vec3::new(1.37,-1.04,0.46)),
                ("16-line",spray::CLEAR+12,Vec3::zero(),Vec3::new(-0.92,-1.96,3.93)),
            ] {
                let mut pose=animal;
                let wheel=&mut pose.family.as_mut().unwrap().shoal.wheel;
                let run=wheel.run.as_mut().unwrap();
                assert_eq!(run.impact,Some(Impact::Boots));
                run.age=age;
                let focus=spray::mark()+offset;
                let look=focus.map(f32::fract);
                views.push((name,0,false,look+eye,look,Some(pulse)));
                pulses.push(pulse);
                animals.push(StudyFrame{
                    edits:vec![],animal:pose,focus,
                    ground:Overlay{jug,..Default::default()},
                    hour:if f.night {21.}else{11.}*3600.,
                });
            }
        }
        let (focus, eye) = match i {
            0 => (spray::nozzle() + Vec3::new(0.03,0.,0.31), Vec3::new(1.05,-1.31,0.47)),
            1 => (spray::mark() + Vec3::new(-0.96,0.,0.36), Vec3::new(0.36,-2.96,1.08)),
            3 => (spray::wheel() + Vec3::new(-0.52,-0.46,0.36), Vec3::new(-1.72,-2.52,2.37)),
            _ => (spray::mark() + Vec3::new(if i==4 {0.75} else {0.},0.,0.39),
                Vec3::new(-1.16,-5.62,2.52)),
        };
        let look = focus.map(f32::fract);
        views.push((names[i],0,false,look+eye,look,Some(pulse)));
        pulses.push(pulse);
        animals.push(StudyFrame {
            edits: vec![], animal, focus,
            ground: Overlay { jug, ..Default::default() },
            hour: if f.night { 21.0 } else { 11. } * 3600.,
        });
    }
    study(dir, world::orun_plate::key(), p, &views, Subjects {
        animals: &animals,
        colonies: &pulses,
        ..Default::default()
    });
    fs::write(
        dir.join("index.html"),
        include_str!("../../../../../../wildbound/foundry/pairs.html")
            .replace("@title@", "The ledge runners")
            .replace("@place@", "Orun · Pump House")
            .replace("@ids@", "001 · Dewgullet")
            .replace(
                "@pages@",
                include_str!("../../../../../../wildbound/foundry/ledge.js"),
            )
            .replace("@source@", "Hosted encounter replay"),
    )
    .unwrap();
}
