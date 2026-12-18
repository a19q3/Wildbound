//! Kinematics of the apron wheel, both footholds and the short water arc.
use super::*;
use client::orun::nell::rinse::{self, Jet};
use common_net::msg::orun::spray::{self, ARRIVE, CLEAR, FIRE, Impact, Run, Wheel};

fn tuck(age: u16, impact: Option<Impact>) -> f32 {
    if !matches!(impact, Some(Impact::Boots | Impact::Miss)) {
        return 0.;
    }
    let up = age.saturating_sub(FIRE + 10) as f32 / 11.;
    let down = CLEAR.saturating_sub(age) as f32 / 7.;
    let t = up.min(down).min(1.);
    t * t * (3. - 2. * t)
}

pub(super) fn trace(renderer: &mut Renderer) -> Carrier {
    let mut marks = pollen::build(renderer, "splash_line", 1);
    let mut bones = [pollen::hidden(); 16];
    bones[0] = Mat4::scaling_3d(Vec3::new(1.48, 1., 0.29));
    marks.upload(
        renderer,
        spray::mark() + Vec3::new(-0.27, 0., 0.008),
        Mat4::identity(),
        bones,
    );
    marks
}

pub(super) fn wet_line(wheel: Wheel) -> bool {
    if let Some(run) = wheel.run {
        run.age >= CLEAR && matches!(run.impact, Some(Impact::Boots | Impact::Miss))
    } else {
        matches!(wheel.last, Some(Impact::Boots | Impact::Miss))
    }
}

pub(super) fn runner(run: Run, size: f32) -> Pose {
    let (pos, yaw) = run.pose();
    let moving = !(ARRIVE..=CLEAR).contains(&run.age);
    let action = match run.age {
        t if t < ARRIVE => Haul,
        t if t < FIRE => Sulk,
        t if t <= CLEAR => Pour,
        _ => Return,
    };
    Pose {
        pos,
        yaw,
        action,
        size,
        moving,
        sleeping: false,
        peek: false,
        tuck: tuck(run.age, run.impact),
        pouch: if run.age < FIRE || run.impact == Some(Impact::Reserved) {
            2
        } else {
            0
        },
    }
}

fn bench_base() -> Vec3<f32> { rinse::socket() + Vec3::unit_y() * 0.75 }

pub(super) fn bench(
    model: &mut Option<Carrier>,
    renderer: &mut Renderer,
    jet: Option<Jet>,
    wheel: Wheel,
    rattle: Option<u16>,
) {
    let mut bones = [pollen::hidden(); 16];
    let tr = Mat4::<f32>::translation_3d;
    bones[0] = Mat4::identity();
    let age = jet.map_or(0, |j| j.age);
    let press = (age.min(12) as f32 / 12.).min((FIRE + 12).saturating_sub(age) as f32 / 12.);
    bones[1] = tr(-Vec3::unit_z() * 0.15 * press);
    if press > 0. {
        let level = (age as f32 / FIRE as f32).min(1.) * press;
        let bottom = Vec3::unit_z() * 0.68;
        bones[2] = tr(bottom) * Mat4::scaling_3d(Vec3::new(1., 1., level)) * tr(-bottom);
    }
    let hit = jet
        .map(|j| (j.age, j.impact))
        .or_else(|| wheel.run.map(|r| (r.age, r.impact)));
    if let Some((age, Some(Impact::Reverse))) = hit
        && age >= FIRE + 10
    {
        let t = f32::from(age - FIRE - 10);
        bones[3] =
            tr(Vec3::unit_z() * (0.045 + 0.07 * (t * 0.22).sin().abs() * (1. - t / 48.).max(0.)));
    }
    let t = f32::from(rattle.unwrap_or(0));
    for i in 0..5 {
        let peg = Vec3::new(-0.42 + i as f32 * 0.17, 0.337, 1.87);
        let theta = (t * (0.66 + 0.015 * i as f32)).sin() * (-t * 0.095).exp() * 0.34;
        bones[4 + i] = tr(peg) * Mat4::rotation_y(theta) * tr(-Vec3::unit_z() * 0.50);
    }
    model
        .get_or_insert_with(|| pollen::build(renderer, "rinse", 9))
        .upload(renderer, bench_base(), Mat4::identity(), bones);
}

pub(super) fn draw(
    model: &mut Option<Carrier>,
    renderer: &mut Renderer,
    wheel: Wheel,
    jet: Option<Jet>,
) {
    let mut bones = [pollen::hidden(); 16];
    let tr = Mat4::<f32>::translation_3d;
    let wheel_pos = spray::wheel() - spray::mark();
    let hub = Vec3::unit_z() * 0.75;
    let run = wheel.run;
    let fired = run
        .map(|r| (r.age, r.impact))
        .or_else(|| jet.map(|j| (j.age, j.impact)))
        .and_then(|(age, impact)| impact.map(|hit| (hit, f32::from(age.saturating_sub(FIRE)))));
    let spin = match fired {
        Some((Impact::Reverse | Impact::Bed, tick)) => {
            let t = (tick / f32::from(rinse::STOP - FIRE)).min(1.);
            -std::f32::consts::TAU * 2. * (1. - (1. - t).powi(3))
        },
        _ => 0.,
    };
    bones[0] = Mat4::identity();
    bones[1] = tr(Vec3::unit_y() * 1.5);
    bones[2] = tr(-Vec3::unit_y() * 1.5) * Mat4::rotation_z(std::f32::consts::PI);
    bones[3] = tr(wheel_pos);
    bones[4] = tr(wheel_pos + hub) * Mat4::rotation_y(spin) * tr(-hub);
    if wheel.learned {
        bones[5] = tr(wheel_pos + Vec3::new(-0.94, -0.94, 0.01)) * Mat4::rotation_z(0.82);
        if run.is_some_and(|r| r.owned() && r.impact != Some(Impact::Reverse)) {
            bones[6] = tr(wheel_pos - Vec3::unit_x() * 0.71) * Mat4::rotation_z(0.58);
        }
    }
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        bones[13 + i] = tr(Vec3::new(-2.34, side * 0.37, 0.));
    }
    if let Some((hit, tick)) = fired
        && tick < 36.
        && hit != Impact::Reserved
    {
        let mouth = if jet.is_some() {
            bench_base() - spray::mark() + Vec3::new(0.93, 0., 0.75)
        } else {
            Vec3::new(-1.66, 0., 0.38)
        };
        let end = match hit {
            Impact::Boots => Vec3::new(0., 0., 0.20),
            Impact::Bed => Vec3::new(1.30, 0., 0.62),
            Impact::Miss => Vec3::new(0.72, 0., 0.02),
            _ => wheel_pos + Vec3::new(-0.54, 0., 0.76),
        };
        let point = |q: f32| {
            mouth
                + (end - mouth) * q
                + Vec3::unit_z() * q * (1. - q) * (1.12 + (tick * 0.42).sin() * 0.14)
        };
        let ray = |a: Vec3<f32>, b: Vec3<f32>| {
            let d = b - a;
            tr((a + b) * 0.5)
                * Mat4::rotation_z(d.y.atan2(d.x))
                * Mat4::rotation_y(-d.z.atan2(d.xy().magnitude()))
                * Mat4::scaling_3d(Vec3::new(d.magnitude(), 1., 1.))
                * tr(-Vec3::unit_z() * 0.30)
        };
        let segments = if hit == Impact::Bed { 4 } else { 5 };
        for i in 0..segments {
            let a = ((tick - 22.) / 9.).max(i as f32 / segments as f32);
            let b = (tick / 9.).min((i + 1) as f32 / segments as f32);
            if b > a {
                bones[7 + i] = ray(point(a), point(b));
            }
        }
        if tick >= 8. {
            bones[12] = tr(end) * Mat4::rotation_z(tick * 0.23);
            if hit == Impact::Bed && tick < 30. {
                let crest = Vec3::new(1.91, 0.90, 1.57);
                bones[11] = ray(end, crest);
                bones[15] = ray(crest, Vec3::new(3.03, 1.96, 1.06));
            }
        }
    }
    model
        .get_or_insert_with(|| pollen::build(renderer, "spray", 16))
        .upload(renderer, spray::mark(), Mat4::identity(), bones);
}

#[test]
fn only_a_missed_jet_leaves_a_trace_between_calls() {
    for hit in [
        Impact::Boots,
        Impact::Miss,
        Impact::Reverse,
        Impact::Bed,
        Impact::Reserved,
    ] {
        let wet = matches!(hit, Impact::Boots | Impact::Miss);
        let last = Some(hit);
        assert_eq!(tuck(FIRE, last), 0.);
        assert_eq!(tuck(FIRE + 23, last), f32::from(wet));
        assert_eq!(tuck(CLEAR, last), 0.);
        let mut wheel = Wheel {
            last,
            ..Wheel::default()
        };
        assert_eq!(wet_line(wheel), wet);
        wheel.run = Some(Run {
            caller: common::uuid::Uuid::from_u128(1),
            call: wild::Call {
                slot: 0,
                south: false,
                gesture: wild::Gesture::Lure,
            },
            impact: None,
            age: 0,
        });
        assert!(!wet_line(wheel));
    }
}
