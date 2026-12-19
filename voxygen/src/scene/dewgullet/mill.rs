//! One spillway bench per deployed tank plus any paid cuts finishing
//! after relocation. The server clock controls the blade and water feed.
use super::*;
use client::orun::loft::Mill;

#[derive(Default)]
pub(crate) struct Mills {
    models: Vec<Carrier>,
    visible: usize,
}

impl Mills {
    pub fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.models.iter().take(self.visible)
    }

    pub fn update(&mut self, r: &mut Renderer, mills: &[Mill], seconds: f32) {
        self.visible = mills.len();
        for (i, saw) in mills.iter().enumerate() {
            if self.models.len() <= i {
                self.models.push(pollen::build_at_grid(r, "mill", 7, 96));
            }
            let powered = saw.charged && saw.dry;
            let phase = saw.river.map_or(if powered { seconds * 5.2 } else { 0. }, |r| r.phase);
            // A hand saw moves the blade without turning the detached
            // wheel or restoring the trough and spray.
            let stroke = if saw.river.is_some() && saw.running && !saw.charged {
                seconds * if saw.dry { 4.65 } else { 3.1 }
            } else if powered || saw.river.is_some() {
                phase
            } else if saw.running {
                seconds * 3.1
            } else {
                0.
            };
            let axle = Vec3::new(-0.04, 0., 0.4375);
            let mut parts = [pollen::hidden(); 16];
            parts[0] = Mat4::identity();
            parts[6] = Mat4::translation_3d(-Vec3::unit_z());
            parts[1] = Mat4::<f32>::translation_3d(axle)
                * Mat4::rotation_y(-phase)
                * Mat4::<f32>::translation_3d(-axle);
            parts[2] = Mat4::translation_3d(Vec3::new(0., 0., 0.103 * stroke.cos()));
            if saw.running || saw.river.is_some_and(|r| r.billet) {
                parts[3] = Mat4::translation_3d(Vec3::new(0.05 * stroke.sin(), 0., 0.));
            }
            let depth = saw.river.map_or(1., |r| {
                f32::from(r.flow) / f32::from(common::orun::sill::FEED)
            });
            if saw.charged {
                // Keep the water on the trough floor as the head drops.
                parts[4] = Mat4::<f32>::translation_3d(Vec3::new(0., 0., 0.83 * (1. - depth)))
                    * Mat4::scaling_3d(Vec3::new(1., 1., depth));
            }
            if powered {
                let width = depth.sqrt();
                let splash = 0.015 * width * (phase * 8.).sin();
                parts[5] = Mat4::<f32>::translation_3d(Vec3::new(0., -0.33 * (1. - width), splash))
                    * Mat4::scaling_3d(Vec3::new(1., width, 1.));
            }
            let yaw = (f32::from(saw.turn) - 1.) * std::f32::consts::FRAC_PI_2;
            self.models[i].upload(
                r,
                saw.pos.as_::<f32>() + Vec3::new(0.5, 0.5, 1.),
                Mat4::rotation_z(yaw),
                parts,
            );
        }
    }
}
