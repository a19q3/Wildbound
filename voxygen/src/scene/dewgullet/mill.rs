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
            let phase = saw.river_phase.unwrap_or(if powered { seconds * 5.2 } else { 0. });
            let stroke = if powered { phase } else if saw.running { seconds * 3.1 } else { 0. };
            let axle = Vec3::new(-0.04, 0., 0.4375);
            let mut parts = [pollen::hidden(); 16];
            parts[0] = Mat4::identity();
            parts[6] = Mat4::translation_3d(-Vec3::unit_z());
            parts[1] = Mat4::<f32>::translation_3d(axle)
                * Mat4::rotation_y(-phase)
                * Mat4::<f32>::translation_3d(-axle);
            parts[2] = Mat4::translation_3d(Vec3::new(0., 0., 0.103 * stroke.cos()));
            if saw.running {
                parts[3] = Mat4::translation_3d(Vec3::new(0.05 * stroke.sin(), 0., 0.));
            }
            if saw.charged {
                parts[4] = Mat4::identity();
            }
            if powered {
                parts[5] = Mat4::translation_3d(Vec3::new(0., 0., 0.015 * (phase * 8.).sin()));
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
