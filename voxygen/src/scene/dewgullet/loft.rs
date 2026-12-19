//! The terrain block is the load-bearing work surface. Slats and coils
//! occupy the space above it only when there is clearance.
use super::*;
use client::orun::loft::Rack;

#[derive(Default)]
pub(crate) struct Lofts {
    models: Vec<Carrier>,
    visible: usize,
}

impl Lofts {
    pub fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.models.iter().take(self.visible)
    }

    pub fn update(&mut self, r: &mut Renderer, racks: &[Rack], seconds: f32) {
        self.visible = 0;
        for rack in racks.iter().filter(|s| s.air.overhead) {
            if self.models.len() <= self.visible {
                self.models.push(pollen::build(r, "loft", 9));
            }
            let c = rack.cycle;
            let order = c.and_then(|state| state.order);
            let open = rack.air.ready() && c.is_none_or(|state| !state.blocked);
            let mut parts = [pollen::hidden(); 16];
            parts[0] = Mat4::identity();
            parts[5] = Mat4::translation_3d(-Vec3::unit_z());
            let pivot = Vec3::new(0., 0.04, 0.865);
            let swing = (seconds * 5.1 + rack.pos.x as f32).sin();
            let turn = if rack.air.faces[0] && rack.air.faces[1] {
                0.
            } else {
                std::f32::consts::FRAC_PI_2
            };
            parts[1] = Mat4::<f32>::translation_3d(pivot)
                * if open {
                    Mat4::rotation_z(turn + 0.19 * swing)
                } else {
                    Mat4::rotation_y(1.34)
                }
                * Mat4::<f32>::translation_3d(-pivot);
            if let Some(o) = order {
                if o.shuttered {
                    parts[6] = Mat4::identity();
                }
                if o.spray && o.shutters().is_some() {
                    for i in 0..2 {
                        let phase = (seconds * 3.4 + i as f32 * 0.5).fract();
                        parts[7 + i] = Mat4::translation_3d(Vec3::new(0., 0., -0.37 * phase));
                    }
                }
                if o.running {
                    let hinge = Vec3::unit_z() * 0.74;
                    parts[2] = Mat4::<f32>::translation_3d(hinge)
                        * Mat4::rotation_x(if !open || o.exposed() { 0. }
                            else if o.shuttered { 0.023 * swing } else { 0.065 * swing })
                        * Mat4::<f32>::translation_3d(-hinge);
                }
                for i in 0..usize::from(o.ready / 2).min(2) {
                    parts[3 + i] = Mat4::identity();
                }
            }
            self.models[self.visible].upload(
                r,
                rack.pos.as_::<f32>() + Vec3::new(0.5, 0.5, 1.),
                Mat4::identity(),
                parts,
            );
            self.visible += 1;
        }
    }
}
