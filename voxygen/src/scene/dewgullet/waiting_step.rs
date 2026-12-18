//! The copper strip lies outside the flooded cell. The three bright
//! holes and the stain are readable without animation.
use super::{Carrier, Mat4, Renderer, Vec3, pollen};
use common::orun::step::Flow;
use common_net::msg::orun::pump::{self, BEAT_MS, Pulse, Stage};

#[derive(Default)]
pub(crate) struct Outlet {
    figure: Option<Carrier>,
    visible: bool,
    sip: super::ride::Sip,
}

impl Outlet {
    pub(crate) fn respond(
        &mut self,
        shoal: super::wild::Shoal,
        rides: &mut super::Rides,
        pulse: Option<Pulse>,
        occupied: impl FnOnce() -> bool,
    ) {
        self.sip.apply(shoal, rides, pulse, occupied);
    }

    #[cfg(test)]
    pub(crate) fn study(&mut self, r: &mut Renderer, p: Pulse) -> (Carrier, Vec3<f32>) {
        let shoal = super::wash_bowl::companion();
        let mut rides = super::Rides::default();
        self.respond(shoal, &mut rides, Some(p), || false);
        let definition = super::species::registry()
            .unwrap()
            .get(super::species::DEWGULLET)
            .unwrap();
        let mut model = Carrier::new(r, definition);
        let pose = rides.runner(0, shoal.roost[0].unwrap());
        let pos = pose.pos;
        model.animate(r, pose, p.ms as f32 / 1000., false, rides.lean(0));
        (model, pos)
    }

    pub(crate) fn visible(&self) -> Option<&Carrier> {
        self.figure.as_ref().filter(|_| self.visible)
    }

    pub(crate) fn update(&mut self, r: &mut Renderer, pulse: Option<Pulse>, motion: bool) {
        self.visible = pulse.is_some();
        let Some(p) = pulse else { return };
        let flow = p.door_flow();
        let mut bones = [pollen::hidden(); 16];
        let up = |z| Mat4::<f32>::translation_3d(Vec3::unit_z() * z);
        let t = if motion {
            (p.ms % BEAT_MS) as f32 / BEAT_MS as f32
        } else {
            0.42
        };
        bones[0] = Mat4::identity();
        if p.joint.step.last.is_some() || flow.wet() {
            bones[1] = up(0.055);
        }
        if p.stage == Stage::Running {
            for mark in 0..=(p.beat() % 3) {
                bones[2 + mark as usize] = Mat4::translation_3d(-Vec3::unit_y() * 0.046);
            }
        }
        if flow == Flow::Waiting || (p.stage == Stage::Running && p.beat() % 3 == 1) {
            let shake = if flow == Flow::Waiting && motion {
                (t * 32.).sin() * 0.022
            } else {
                0.
            };
            bones[5] = up(shake);
        }
        if flow.wet() {
            bones[6] = Mat4::identity();
            bones[11] = Mat4::identity();
            for i in 0..2 {
                let phase = (t * 1.5 + i as f32 * 0.5).fract();
                bones[12 + i] = Mat4::translation_3d(-Vec3::unit_y() * (phase * 0.68));
            }
            for i in 0..4 {
                let age = (t + 0.24 * i as f32).fract();
                let height = if flow == Flow::Release { 0.45 } else { 0.2 };
                let side = if i % 2 == 0 { 1. } else { -1. };
                bones[7 + i] = Mat4::translation_3d(Vec3::new(
                    side * age * 0.27,
                    -age * if i < 2 { 0.5 } else { 0.17 },
                    height * 4. * age * (1. - age),
                ));
            }
        }
        self.figure
            .get_or_insert_with(|| pollen::build(r, "waiting_step", 14))
            .upload(r, pump::doorway(), Mat4::identity(), bones);
    }
}
