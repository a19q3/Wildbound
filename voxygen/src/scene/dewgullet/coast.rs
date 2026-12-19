//! A distant silhouette beyond the navigable inlet. The room's three
//! observations drive its posture. Local replays only cue another nod.
use super::{Carrier, Mat4, Renderer, Vec3, pollen};
use common::orun;
use common_net::msg::orun::pump::{Pulse, survey};

pub(super) fn model(r: &mut Renderer) -> Carrier { pollen::build_at_grid(r, "answer", 9, 64) }

fn course(ms: i64) -> Vec3<f32> {
    anchor() + Vec3::unit_x() * (survey::marks(ms) - 3000) as f32 * survey::METRES_PER_TOOTH / 1000.
}

// Old rooms with an undated response have already raised the head.
fn age(p: Pulse) -> f32 {
    if !p.answered() {
        return 0.;
    }
    p.survey
        .answer_ms
        .map_or(10., |at| ((p.ms - at).max(0) as f32 / 1000.).min(10.))
}

#[derive(Default)]
pub(crate) struct Coast {
    figure: Option<Carrier>,
    visible: bool,
    listen: Option<f32>,
}

pub(crate) fn anchor() -> Vec3<f32> { Vec3::new(-480., -516., orun::SEA as f32) }

fn smooth(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Lower the neck during the first three taps, hold still through the
// silence, then rise with the answer. A paused page holds the same pose.
pub(crate) fn shadow_pose(p: Pulse) -> (Vec3<f32>, f32) {
    // Replaying a journal cue is local. The cast shadow always follows the
    // district's crossing and head lift, including on reduced-motion clients.
    (course(p.ms), posture(age(p), None))
}

fn posture(seconds: f32, listen: Option<f32>) -> f32 {
    let nod = listen.map_or(1., |t| {
        1. - smooth((t - 1.6) / 2.6) + smooth((t - 5.9) / 2.8)
    });
    smooth(seconds / 2.8) * nod
}

#[test]
fn the_answer_rises_from_rest_without_resetting_the_neck() {
    assert_eq!(posture(0., None), 0.);
    assert_eq!(posture(6., None), 1.);
    for t in [4.4, 5.8, 5.9] {
        assert_eq!(posture(6., Some(t)), 0.);
    }
    assert!(posture(6., Some(6.)) > 0.);
    assert_eq!(posture(10., Some(9.)), 1.);
}

impl Coast {
    pub(crate) fn visible(&self) -> Option<&Carrier> {
        self.figure.as_ref().filter(|_| self.visible)
    }

    pub(crate) fn listen(&mut self, elapsed: Option<f32>) { self.listen = elapsed; }

    pub(crate) fn update(&mut self, renderer: &mut Renderer, pulse: Option<Pulse>, motion: bool) {
        self.visible = pulse.is_some();
        let Some(p) = pulse else {
            return;
        };
        let seconds = age(p);
        let lift = if motion {
            posture(seconds, self.listen)
        } else {
            f32::from(p.answered())
        };
        let breath = if motion {
            (p.ms.rem_euclid(14000) as f32 * std::f32::consts::TAU / 14000.).sin()
        } else {
            0.
        };
        let blink = motion && seconds > 4. && p.ms.rem_euclid(12_000) < 230;
        let model = self.figure.get_or_insert_with(|| model(renderer));
        let tr = Mat4::<f32>::translation_3d;
        let scale = |s| Mat4::<f32>::scaling_3d(Vec3::broadcast(s));
        // The figure vertex pass takes its orientation from the bones.
        let bearing = Mat4::rotation_z(-0.88);
        let m = bearing * scale(450.) * tr(Vec3::new(0., 0., -0.125));
        let neck = Vec3::new(-0.15, 0., 0.33);
        let turn = -0.32 + 0.77 * lift + 0.022 * breath;
        let head = m * tr(neck) * Mat4::rotation_y(turn) * tr(-neck);
        let mut bones = [pollen::hidden(); 16];
        bones[0] = m;
        bones[1] = head;
        bones[2] = head;
        bones[3] = if lift > 0.61 && !blink {
            pollen::hidden()
        } else {
            head
        };
        bones[4] = m * tr(Vec3::unit_z() * 0.015 * breath);
        bones[5] = m * tr(Vec3::unit_z() * 0.009 * breath);
        // Water leaves the lower jaw vertically, even as the head turns.
        // Once the last sheet breaks, the foam continues across the inlet.
        let t = self
            .listen
            .filter(|&t| t >= 5.9)
            .map_or(seconds, |t| t - 5.9);
        if motion && p.answered() && (0.2..4.8).contains(&t) {
            let (sin, cos) = turn.sin_cos();
            for (i, (dx, dz)) in [(-0.68, -0.074), (-0.46, -0.126)].into_iter().enumerate() {
                let lip = neck.x + cos * dx + sin * dz;
                let height = neck.z - sin * dx + cos * dz - 0.125;
                let width = 1. - smooth((t - 2.1 - i as f32 * 0.33) / 1.2);
                if height > 0.01 && width > 0.005 {
                    bones[6 + i] = m
                        * tr(Vec3::new(lip, 0., 0.125))
                        * Mat4::scaling_3d(Vec3::new(width, 1., height));
                }
            }
            let wave = smooth((t - 0.4) / 4.4);
            if wave > 0. && wave < 0.995 {
                bones[8] = m
                    * tr(Vec3::new(-0.68, 0., 0.126))
                    * Mat4::scaling_3d(Vec3::new(
                        0.13 + wave * 0.61,
                        0.36 + wave * 0.51,
                        1. - wave,
                    ));
            }
        }
        model.upload(renderer, course(p.ms), bearing, bones);
    }
}

#[test]
fn a_rejoining_observer_sees_the_current_crossing_without_a_second_rise() {
    let mut p = Pulse {
        ms: 12_000,
        sight: Some(3),
        notes: 1,
        irrigated: true,
        ..Pulse::default()
    };
    assert_eq!(posture(age(p), None), 1.);
    assert_eq!(shadow_pose(p), (course(p.ms), 1.));
    p.survey.answer_ms = Some(p.ms);
    assert_eq!(age(p), 0.);
    p.ms += 1400;
    assert_eq!(posture(age(p), None), 0.5);
    assert_eq!(shadow_pose(p), (course(p.ms), 0.5));
    p.ms += survey::WATCH;
    assert_eq!(posture(age(p), None), 1.);
    assert_eq!(shadow_pose(p), (course(p.ms), 1.));
    assert_eq!(
        course(survey::WATCH) - course(3 * survey::WATCH),
        Vec3::unit_x() * 96.
    );
    p.notes = 0;
    assert_eq!(age(p), 0.);
}
