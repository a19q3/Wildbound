//! A distant silhouette beyond the navigable inlet. The room's three
//! observations drive its posture. Local replays only cue another nod.
use super::{Carrier, Mat4, Renderer, Vec3, pollen};
use common::orun;
use common_net::msg::orun::pump::Pulse;

#[derive(Default)]
pub(crate) struct Coast {
    figure: Option<Carrier>,
    visible: bool,
    started: Option<i64>,
    listen: Option<f32>,
}

pub(crate) fn anchor() -> Vec3<f32> { Vec3::new(-480., -516., orun::SEA as f32) }

fn smooth(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Lower the neck during the first three taps, hold still through the
// silence, then rise with the answer. A paused page holds the same pose.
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
        let answer = p.answered();
        if !answer {
            self.started = None;
        } else if self.started.is_none_or(|t| p.ms < t) {
            self.started = Some(p.ms);
        }
        let seconds = self.started.map_or(0., |at| (p.ms - at) as f32 / 1000.);
        let lift = if motion {
            posture(seconds, self.listen)
        } else {
            f32::from(answer)
        };
        let breath = if motion {
            (p.ms.rem_euclid(14000) as f32 * std::f32::consts::TAU / 14000.).sin()
        } else {
            0.
        };
        let blink = motion && seconds > 4. && seconds.rem_euclid(12.) < 0.23;
        let model = self
            .figure
            .get_or_insert_with(|| pollen::build(renderer, "answer", 6));
        let tr = Mat4::<f32>::translation_3d;
        let scale = |s| Mat4::<f32>::scaling_3d(Vec3::broadcast(s));
        // The figure vertex pass takes its orientation from the bones.
        let bearing = Mat4::rotation_z(-0.88);
        let m = bearing * scale(450.) * tr(Vec3::new(0., 0., -0.125));
        let neck = Vec3::new(-0.15, 0., 0.33);
        let head =
            m * tr(neck) * Mat4::rotation_y(-0.32 + 0.77 * lift + 0.022 * breath) * tr(-neck);
        let mut bones = [Mat4::identity(); 16];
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
        model.upload(renderer, anchor(), bearing, bones);
    }
}
