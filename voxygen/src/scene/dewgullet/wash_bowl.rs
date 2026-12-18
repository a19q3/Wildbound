//! One driven wheel, one independent pointer. The tray is a view of the
//! server's instrument, with no water stock or second interaction target.
use super::{Carrier, Mat4, Renderer, Vec3, pollen};
use common_net::msg::orun::pump::{self, BEAT_MS, Pulse, RESPONSE_MS, Stage};
use std::f32::consts::TAU;

#[derive(Default)]
pub(crate) struct Bowl {
    figure: Option<Carrier>,
    visible: bool,
}

pub(crate) fn base() -> Vec3<f32> { pump::trough() - Vec3::unit_z() * 0.15 }

struct Pose {
    wheel: f32,
    beat: usize,
    pointer: f32,
    lever: f32,
    wet: bool,
    water: Option<f32>,
    warm: bool,
    ring: Option<f32>,
}

fn smooth(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Pose {
    fn sample(p: Pulse, motion: bool) -> Self {
        let turning = p.stage == Stage::Running;
        let phase = p.ms.rem_euclid(BEAT_MS) as f32 / BEAT_MS as f32;
        let beat = p.beat().rem_euclid(3) as usize;
        let previous = (beat + 2) % 3;
        let tick = if motion { smooth(phase / 0.17) } else { 1. };
        let angles = [0.91, 0., -0.91];
        let warm = p.warm();
        let age = p.elapsed() - RESPONSE_MS;
        let rise = if !warm {
            0.
        } else if motion {
            smooth(age as f32 / 440.)
        } else {
            1.
        };
        let filled = !matches!(p.stage, Stage::Running | Stage::Still);
        let ring = if motion && warm && age < 760 {
            Some(age as f32 / 760.)
        } else if p.ripple() {
            Some(if motion { phase } else { 0.72 })
        } else {
            None
        };
        // The wheel freezes on the stop beat. Dipping the bowl seats
        // the crank against the mechanical stop.
        let wheel = if motion && turning {
            (p.ms.rem_euclid(2400) as f32 / 2400.) * TAU
        } else if motion && p.stage == Stage::Still {
            (p.since.rem_euclid(2400) as f32 / 2400.) * TAU
        } else {
            0.
        };
        let lever = match p.stage {
            Stage::Open => 0.,
            Stage::Early => 0.91,
            Stage::Late => -0.91,
            _ => 1.34,
        };
        Self {
            wheel,
            beat,
            pointer: angles[previous] + (angles[beat] - angles[previous]) * tick,
            lever,
            wet: warm || p.notes > 0,
            water: filled.then_some(0.168 * rise),
            warm,
            ring,
        }
    }
}

impl Bowl {
    pub(crate) fn visible(&self) -> Option<&Carrier> {
        self.figure.as_ref().filter(|_| self.visible)
    }

    pub(crate) fn update(&mut self, r: &mut Renderer, pulse: Option<Pulse>, motion: bool) {
        self.visible = pulse.is_some();
        let Some(p) = pulse else { return };
        let pose = Pose::sample(p, motion);
        let tr = Mat4::<f32>::translation_3d;
        let pivot = |at: Vec3<f32>, m| tr(at) * m * tr(-at);
        let mut bones = [pollen::hidden(); 16];
        bones[0] = Mat4::identity();
        if pose.wet {
            bones[1] = Mat4::identity();
        }
        if let Some(dz) = pose.water {
            bones[if pose.warm { 3 } else { 2 }] = tr(Vec3::unit_z() * dz);
            if let Some(t) = pose.ring {
                let size = 0.23 + 0.84 * t;
                let swell = Mat4::scaling_3d(Vec3::new(size, size, 1.));
                bones[4] = tr(Vec3::unit_z() * (dz + 0.022)) * pivot(Vec3::unit_x() * 0.10, swell);
            }
        }
        bones[5] = pivot(Vec3::new(0., -0.37, 0.987), Mat4::rotation_x(pose.wheel));
        bones[6] = pivot(Vec3::new(0., 0.37, 0.985), Mat4::rotation_x(pose.pointer));
        bones[7 + pose.beat] = tr(Vec3::unit_x() * 0.048);
        bones[10] = pivot(Vec3::new(0.65, 0., 0.19), Mat4::rotation_y(pose.lever));
        self.figure
            .get_or_insert_with(|| pollen::build(r, "wash_bowl", 11))
            .upload(r, base(), Mat4::identity(), bones);
    }
}

#[test]
fn a_stopped_wheel_keeps_the_second_beat_and_a_confirmed_tide_mark() {
    let stop = Pulse {
        ms: 1350,
        since: 1250,
        stage: Stage::Still,
        ..Default::default()
    };
    let a = Pose::sample(stop, true);
    let b = Pose::sample(Pulse { ms: 2350, ..stop }, true);
    assert_eq!(a.wheel, b.wheel);
    assert_ne!(a.pointer, b.pointer);
    assert!(b.water.is_none() && b.ring.is_none());
    let dipped = Pulse {
        ms: 2350,
        stage: Stage::Dipped,
        ..stop
    };
    assert!(Pose::sample(dipped, true).ring.is_some());
    for stage in [Stage::Early, Stage::Late, Stage::Open] {
        let p = Pose::sample(
            Pulse {
                ms: 5000,
                stage,
                ..dipped
            },
            true,
        );
        assert_eq!(p.water, Some(0.));
        assert!(!p.warm && !p.wet);
    }
    let echo = Pulse {
        stage: Stage::Echo,
        since: 0,
        ms: RESPONSE_MS - 1,
        ..stop
    };
    assert!(!Pose::sample(echo, true).warm);
    let p = Pulse {
        ms: RESPONSE_MS + 500,
        ..echo
    };
    for motion in [true, false] {
        let pose = Pose::sample(p, motion);
        assert!(pose.wet && pose.warm);
        assert_eq!(pose.water, Some(0.168));
        let drained = Pose::sample(
            Pulse {
                notes: 1,
                ..Default::default()
            },
            motion,
        );
        assert!(drained.wet && !drained.warm && drained.water.is_none());
    }
}
