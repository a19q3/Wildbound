//! The Freeport table is a local scene. A confirmed keeper can trigger the
//! witness animation, but it cannot issue anything or change a pollination.
use super::{Carrier, FigureDrawer, Mat4, Renderer, Vec3, pollen};
use common::uuid::Uuid;
use std::f32::consts::FRAC_PI_2;

pub(crate) struct Quay {
    office: Carrier,
    desk: Carrier,
    witness: Carrier,
    island: Carrier,
    signed: Option<(Uuid, f64)>,
}

fn steps(t: f32) -> (f32, f32, [bool; 2]) {
    let progress = ((t - 0.32) / 1.44).clamp(0., 1.);
    let hop = (progress * 3. * std::f32::consts::PI).sin().abs();
    (progress, hop, [progress >= 1. / 3., progress >= 2. / 3.])
}

impl Quay {
    pub(crate) fn new(r: &mut Renderer) -> Self {
        Self {
            office: pollen::build(r, "harbour", 7),
            desk: pollen::build(r, "inkpad", 4),
            witness: pollen::build(r, "pleatwing", 12),
            island: pollen::build(r, "answer", 6),
            signed: None,
        }
    }

    pub(crate) fn pose(
        &mut self,
        r: &mut Renderer,
        origin: Vec3<f32>,
        seconds: f64,
        yaw: f32,
        receipt: Option<Uuid>,
    ) {
        let t = seconds as f32;
        if self.signed.map(|s| s.0) != receipt {
            self.signed = receipt.map(|id| (id, seconds));
        }
        let age = self
            .signed
            .map_or(0., |(_, start)| (seconds - start) as f32);
        let (across, hop, prints) = steps(age);
        let tr = Mat4::<f32>::translation_3d;
        let scale = |s| Mat4::<f32>::scaling_3d(Vec3::broadcast(s));
        // Desk coordinates increase to the right as seen from the front.
        let turn = Mat4::rotation_z(FRAC_PI_2);
        let mut parts = [pollen::hidden(); 16];
        parts[0] = turn * scale(3.);
        if yaw.cos() >= -0.47 {
            parts[4] = parts[0];
        }
        if yaw.cos() <= 0.47 {
            parts[5] = parts[0];
        }
        if yaw.sin() > 0. {
            parts[6] = parts[0];
        }
        // Cut away the window wall while the keeper turns the camera around.
        if yaw.sin() < 0. {
            parts[1] = parts[0];
            for (i, bone) in parts[2..4].iter_mut().enumerate() {
                let phase = (t * 1.46 + i as f32 * 0.52).fract();
                *bone = turn * tr(Vec3::new(phase * 0.12, 0., -0.81 * phase)) * scale(3.);
            }
        }
        self.office
            .upload(r, origin - Vec3::unit_z() * 0.25, turn, parts);

        let table = origin + Vec3::new(0., 1.29, 0.);
        let top = turn * scale(0.72);
        parts = [pollen::hidden(); 16];
        parts[0] = top;
        let pivot = Vec3::new(-0.52, 0.435, 1.60);
        parts[1] = top * tr(pivot) * Mat4::rotation_z(0.42 * yaw.cos()) * tr(-pivot);
        for (i, visible) in prints.into_iter().enumerate() {
            if visible {
                parts[2 + i] = top;
            }
        }
        self.desk.upload(r, table, turn, parts);
        let feet = table + Vec3::new(0.04, -0.435 + across * 0.69, 0.901 + 0.045 * hop);
        let opening = 0.76 * hop;
        pollen::pose(
            r,
            &mut self.witness,
            Default::default(),
            t,
            feet,
            -1.0 + 0.46 * across,
            opening,
            0.53,
        );

        // The sleeping head passes the window. It wakes only in the world.
        let bearing = Mat4::rotation_z(if yaw.sin() < 0. { 1.33 } else { -1.81 });
        let drift = (t * 0.051).sin();
        parts = [pollen::hidden(); 16];
        parts[..6].fill(bearing * scale(5.5));
        self.island.upload(
            r,
            origin
                + Vec3::new(
                    if yaw.sin() < 0. { -15. } else { 15. },
                    6.7 * drift,
                    -2.4 + 0.11 * (t * 0.86).sin(),
                ),
            bearing,
            parts,
        );
    }

    pub(crate) fn closeup(&self, now: f64) -> f32 {
        let Some((_, at)) = self.signed else {
            return 0.;
        };
        let age = (now - at) as f32;
        let t = (age / 0.4).min((3.3 - age) / 0.95).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }

    pub(crate) fn draw<'a>(&'a self, drawer: &mut FigureDrawer<'_, 'a>) {
        for actor in [&self.office, &self.desk, &self.witness, &self.island] {
            actor.draw(drawer);
        }
    }
}

#[test]
fn the_two_tracks_remain_after_the_crossing() {
    assert_eq!(steps(0.).2, [false, false]);
    assert_eq!(steps(0.9).2, [true, false]);
    assert_eq!(steps(1.5).2, [true, true]);
    assert_eq!(steps(60.).0, 1.);
}
