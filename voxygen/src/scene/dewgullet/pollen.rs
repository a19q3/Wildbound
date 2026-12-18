//! A landing changes the pollen. Wing phase is local and never advances a
//! visit.
use super::*;
use common_net::msg::orun::pollen::{Bloom, FLIGHT, Plot, STATIONS};
use std::f32::consts::PI;

#[derive(Default)]
pub struct Pollinator {
    models: Option<[Carrier; 4]>,
    visible: bool,
    garden: terrace::Garden,
}

pub(super) fn build(r: &mut Renderer, name: &str, count: usize) -> Carrier {
    let asset = DotVox::load_expect(&format!("voxygen.voxel.orun.{name}"));
    let vox = asset.read();
    assert_eq!(vox.0.models.len(), count);
    let parts = (0..count)
        .map(|i| Segment::from_vox_model_index(&vox.0, i, None))
        .collect();
    Carrier::from_segments(r, parts, 48, format!("wildbound:{name}").parse().unwrap())
}

fn path(plot: Plot) -> (Vec3<f32>, f32) {
    let from = plot.last.unwrap_or(Bloom::Wild).root() + Vec3::unit_z() * 0.737;
    let Some((to, ticks)) = plot.flight else {
        return (from, PI - 0.20);
    };
    let delta = to.root() + Vec3::unit_z() * 0.737 - from;
    let t = 1. - f32::from(ticks) / f32::from(FLIGHT);
    let travel = t * t * (3. - 2. * t);
    let arc = (PI * t).sin();
    let side = Vec3::new(-delta.y, delta.x, 0.) * (0.096 * arc);
    (
        from + delta * travel + Vec3::unit_z() * (0.92 * arc) + side,
        if delta.xy().magnitude_squared() < 0.01 {
            PI
        } else {
            (-delta.x).atan2(delta.y)
        },
    )
}

pub(super) fn hidden() -> Mat4<f32> { Mat4::scaling_3d(Vec3::broadcast(0.00001)) }

fn wings(
    r: &mut Renderer,
    animal: &mut Carrier,
    plot: Plot,
    time: f32,
    pos: Vec3<f32>,
    yaw: f32,
    opening: f32,
) {
    let root = Mat4::<f32>::rotation_z(yaw);
    let tr = Mat4::<f32>::translation_3d;
    let mut bones = [hidden(); 16];
    let flying = plot.flight.is_some();
    let breath = (time * 3.1).sin();
    let lift = if flying {
        0.041 * (time * 15.).sin()
    } else {
        0.008 * breath
    };
    let body = root * tr(Vec3::unit_z() * lift);
    bones[0] = body;
    let neck = Vec3::new(0., 0.19, 0.45);
    bones[1] = body
        * tr(neck)
        * Mat4::rotation_x(if flying { 0.14 } else { -0.16 + 0.11 * breath })
        * Mat4::rotation_z(0.16 * (time * 1.65).sin())
        * tr(-neck);
    let fold = if flying {
        0.24 + 0.65 * (time * 19.).sin()
    } else if plot.rest > 0 || plot.last.is_none() {
        1.31 + 0.055 * breath
    } else {
        0.56 + 0.17 * breath
    };
    let ease = opening * opening * (3. - 2. * opening);
    let fold = fold + (0.17 + 0.065 * breath - fold) * ease;
    for (side, sign) in [-1., 1.].into_iter().enumerate() {
        let pivot = Vec3::new(0.14 * sign, -0.015, 0.51);
        let blade = body * tr(pivot) * Mat4::rotation_y(-sign * fold) * tr(-pivot);
        bones[2 + side] = blade;
        bones[4 + side] = body * tr(pivot) * Mat4::rotation_y(-sign * fold * 0.74) * tr(-pivot);
        if let Some(dye) = plot.last {
            bones[6 + 2 * dye as usize + side] = blade;
        }
    }
    animal.upload(r, pos, root, bones);
}

impl Pollinator {
    fn figures(&mut self, r: &mut Renderer) -> &mut [Carrier; 4] {
        self.models.get_or_insert_with(|| {
            let plant = build(r, "pleatbloom", 11);
            [
                build(r, "pleatwing", 12),
                plant.instance(r),
                plant.instance(r),
                plant,
            ]
        })
    }

    pub fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.models
            .iter()
            .flatten()
            .chain(self.garden.visible())
            .filter(|_| self.visible)
    }

    pub fn shadows(plot: Plot) -> impl Iterator<Item = (Vec3<f32>, f32)> {
        std::iter::once((path(plot).0, 0.78))
            .chain(STATIONS.map(|b| (b.root(), 0.56)))
            .chain(terrace::shadows(plot.terrace))
    }

    pub fn update(&mut self, r: &mut Renderer, observation: Option<Plot>, time: f32, opening: f32) {
        self.visible = observation.is_some();
        let Some(plot) = observation else { return };
        self.garden.update(r, plot, time);
        let figures = self.figures(r);
        let (pos, yaw) = path(plot);
        wings(r, &mut figures[0], plot, time, pos, yaw, opening);
        for (model, station) in figures[1..].iter_mut().zip(STATIONS) {
            let mut bones = [hidden(); 16];
            let plant = Mat4::rotation_y(0.039 * (time * 1.92 + station as usize as f32).sin());
            bones[0] = plant;
            bones[1 + station as usize] = plant;
            if plot.last == Some(station)
                && let Some(dye) = plot.donor
            {
                bones[4 + dye as usize] = plant;
            }
            bones[7] = Mat4::translation_3d(station.downwind() - station.root());
            if station == Bloom::Wild {
                if plot.seed.is_some() {
                    bones[8] = Mat4::identity();
                }
                if let Some((_, picks)) = plot.crop {
                    bones[9..9 + usize::from(picks.min(2))].fill(plant);
                }
            }
            model.upload(r, station.root(), Mat4::identity(), bones);
        }
    }

    #[cfg(test)]
    pub(crate) fn pose_for_guide(
        &mut self,
        r: &mut Renderer,
        pos: Vec3<f32>,
        yaw: f32,
        work: bool,
    ) -> &Carrier {
        let model = &mut self.figures(r)[0];
        let plot = Plot {
            last: work.then_some(Bloom::Sun),
            flight: work.then_some((Bloom::Bell, FLIGHT / 2)),
            ..Plot::default()
        };
        wings(
            r,
            model,
            plot,
            0.17,
            pos + Vec3::unit_z() * if work { 0.26 } else { 0. },
            yaw,
            0.,
        );
        model
    }
}
