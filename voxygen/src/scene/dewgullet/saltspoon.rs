//! The jaw follows the shared sluice. Local animation cannot consume a cake.
use super::*;
use common_net::msg::orun::voyage::{self, Jaw, SaltUse};
use std::f32::consts::PI;

#[derive(Default)]
pub struct Saltspoon {
    skimmer: Option<Carrier>,
    inlet: Option<Carrier>,
    active: bool,
    fitted: bool,
}

impl Saltspoon {
    pub fn perch() -> Vec3<f32> { voyage::delta(7, 21) + Vec3::unit_y() * 0.18 }

    pub fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.skimmer
            .iter()
            .filter(|_| self.active)
            .chain(self.inlet.iter().filter(|_| self.fitted))
    }

    pub fn update(&mut self, r: &mut Renderer, jaw: Option<Jaw>, inlet: Option<bool>, time: f32) {
        self.active = jaw.is_some();
        self.fitted = inlet.is_some();
        if let Some(caked) = inlet {
            let screen = self
                .inlet
                .get_or_insert_with(|| pollen::build(r, "reed_inlet", 2));
            let mut bones = [pollen::hidden(); 16];
            bones[0] = Mat4::identity();
            if caked {
                bones[1] = bones[0];
            }
            let p = common_net::msg::orun::dew::tap() - Vec3::unit_z() * 0.30;
            screen.upload(r, p, Mat4::identity(), bones);
        }
        let Some(phase) = jaw else { return };
        let animal = self
            .skimmer
            .get_or_insert_with(|| pollen::build(r, "saltspoon", 8));
        let strain = phase == Jaw::Filtering;
        let wave = time * if strain { 6.8 } else { 2.9 };
        let tr = Mat4::<f32>::translation_3d;
        let pivot = |at: Vec3<f32>, m: Mat4<f32>| tr(at) * m * tr(-at);
        let yaw = PI
            + match phase {
                Jaw::Caked => 0.24 * (1.34 * time).sin(),
                Jaw::Filtering => 0.06 * wave.sin(),
                Jaw::Clean(SaltUse::Rinse) => 0.89,
                Jaw::Clean(SaltUse::Study) => -0.42,
            };
        let body = Mat4::rotation_z(yaw)
            * Mat4::scaling_3d(Vec3::new(0.88, 0.88, 0.88 + 0.019 * wave.sin()));
        let mut bones = [pollen::hidden(); 16];
        bones[0] = body;
        let tip = match phase {
            Jaw::Caked => 0.15,
            Jaw::Filtering => -0.14 + 0.19 * wave.cos(),
            Jaw::Clean(_) => 0.32 + 0.05 * wave.sin(),
        };
        bones[1] = body * pivot(Vec3::new(0., 0.32, 0.34), Mat4::rotation_x(tip));
        if !matches!(phase, Jaw::Clean(_)) {
            bones[2] = bones[1];
        }
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let fold = if strain { 0.32 } else { 0.05 };
            bones[3 + i] = body
                * pivot(
                    Vec3::new(0.17 * side, 0.16, 0.89),
                    Mat4::rotation_y(side * (fold + 0.15 * (wave - 0.36).sin())),
                );
            bones[5 + i] = body
                * pivot(
                    Vec3::new(0.315 * side, -0.07, 0.41),
                    Mat4::rotation_y(side * (0.14 + 0.29 * wave.cos())),
                );
        }
        bones[7] = body
            * pivot(
                Vec3::new(0., -0.65, 0.32),
                Mat4::rotation_z(0.31 * wave.sin()),
            );
        animal.upload(r, Self::perch(), Mat4::rotation_z(yaw), bones);
    }
}
