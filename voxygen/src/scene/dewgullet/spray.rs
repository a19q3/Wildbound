//! Kinematics of the apron wheel, both footholds and the short water arc.
use super::*;
use common_net::msg::orun::spray::{self, ARRIVE, CLEAR, FIRE, Impact, Run, Wheel};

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
        pouch: if run.age < FIRE || run.impact == Some(Impact::Reserved) {
            2
        } else {
            0
        },
    }
}

pub(super) fn draw(model: &mut Option<Carrier>, renderer: &mut Renderer, wheel: Wheel) {
    let mut bones = [pollen::hidden(); 16];
    let tr = Mat4::<f32>::translation_3d;
    let wheel_pos = spray::wheel() - spray::mark();
    let hub = Vec3::unit_z() * 0.75;
    let run = wheel.run;
    let fired = run.and_then(|r| r.impact.map(|hit| (hit, f32::from(r.age - FIRE))));
    let spin = match fired {
        Some((Impact::Reverse | Impact::Bed, tick)) => {
            let t = (tick / 66.).min(1.);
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
        let mouth = Vec3::new(-1.66, 0., 0.38);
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
