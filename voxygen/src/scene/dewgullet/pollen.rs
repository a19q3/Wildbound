//! A landing changes the pollen. Wing phase is local and never advances a
//! visit.
use super::*;
use common_net::msg::orun::{
    pollen::{Bloom, FLIGHT, Plot, STATIONS},
    wing::{self, Grove, Phase, TRUST, UNFOLD},
};
use std::f32::consts::PI;

#[derive(Default)]
pub struct Pollinator {
    models: Option<[Carrier; 4]>,
    visible: bool,
    south: Option<[Carrier; 4]>,
    grove: Option<Grove>,
    garden: terrace::Garden,
    screen: Option<Carrier>,
}

pub(super) fn build(r: &mut Renderer, name: &str, count: usize) -> Carrier {
    build_at_grid(r, name, count, 48)
}

pub(super) fn build_at_grid(r: &mut Renderer, name: &str, count: usize, grid: u32) -> Carrier {
    let asset = DotVox::load_expect(&format!("voxygen.voxel.orun.{name}"));
    let vox = asset.read();
    assert_eq!(vox.0.models.len(), count);
    let parts = (0..count)
        .map(|i| Segment::from_vox_model_index(&vox.0, i, None))
        .collect();
    Carrier::from_segments(r, parts, grid, format!("wildbound:{name}").parse().unwrap())
}

fn path(plot: Plot, root: fn(Bloom) -> Vec3<f32>) -> (Vec3<f32>, f32) {
    let from = root(plot.last.unwrap_or(Bloom::Wild)) + Vec3::unit_z() * 0.737;
    let Some((to, ticks)) = plot.leg() else {
        return (from, PI - 0.20);
    };
    let delta = root(to) + Vec3::unit_z() * 0.737 - from;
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
    pose(r, animal, plot, time, pos, yaw, opening, 1.);
}

pub(super) fn pose(
    r: &mut Renderer,
    animal: &mut Carrier,
    plot: Plot,
    time: f32,
    pos: Vec3<f32>,
    yaw: f32,
    opening: f32,
    scale: f32,
) {
    let root = Mat4::<f32>::rotation_z(yaw) * Mat4::scaling_3d(Vec3::broadcast(scale));
    let tr = Mat4::<f32>::translation_3d;
    let mut bones = [hidden(); 16];
    let flying = plot.leg().is_some();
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
            .chain(self.screen.iter())
            .filter(|_| self.visible)
            .chain(
                self.south
                    .iter()
                    .flatten()
                    .enumerate()
                    .filter_map(|(i, c)| (self.grove?.visible() || i != 0).then_some(c)),
            )
    }

    pub fn shadows(plot: Plot) -> impl Iterator<Item = (Vec3<f32>, f32)> {
        std::iter::once((path(plot, Bloom::root).0, 0.78))
            .chain(STATIONS.map(|b| (b.root(), 0.56)))
            .chain(terrace::shadows(plot.terrace))
            .chain([(blind(), 0.84)])
    }

    pub fn grove_shadows(g: Grove) -> impl Iterator<Item = (Vec3<f32>, f32)> {
        let plot = south_pose(g).0;
        STATIONS
            .into_iter()
            .map(|b| (wing::root(b), 0.56))
            .chain(g.visible().then(|| (path(plot, wing::root).0, 0.78)))
    }

    pub fn south(&mut self, r: &mut Renderer, grove: Option<Grove>, time: f32) {
        self.grove = grove;
        let Some(g) = grove else { return };
        if self.south.is_none() {
            let base = self.figures(r);
            self.south = Some(std::array::from_fn(|i| base[i].instance(r)));
        }
        let figures = self.south.as_mut().unwrap();
        let (plot, opening) = south_pose(g);
        if g.visible() {
            let (p, yaw) = path(plot, wing::root);
            wings(r, &mut figures[0], plot, time, p, yaw, opening);
        }
        for (model, station) in figures[1..].iter_mut().zip(STATIONS) {
            flower(r, model, station, wing::root(station), plot, time);
        }
    }

    pub fn update(&mut self, r: &mut Renderer, observation: Option<Plot>, time: f32, opening: f32) {
        self.visible = observation.is_some();
        let Some(plot) = observation else { return };
        self.garden.update(r, plot, time);
        let screen = self.screen.get_or_insert_with(|| build(r, "windbreak", 11));
        let mut bones = [hidden(); 16];
        bones[0] = Mat4::identity();
        for (i, bone) in bones[1..6].iter_mut().enumerate() {
            let angle = if plot.screen.closed { 0. } else { 1.32 + 0.09 * (time * 2. + i as f32).sin() };
            *bone = Mat4::<f32>::translation_3d(Vec3::<f32>::unit_x() * (i as f32 - 2.) * 0.28)
                * Mat4::rotation_z(angle);
        }
        for (i, mark) in [plot.screen.sun, plot.screen.bell].into_iter().enumerate() {
            if let Some(seed) = mark {
                bones[6 + 2 * i + seed as usize] = Mat4::identity();
            }
        }
        if plot.screen.paired() {
            bones[10] = Mat4::translation_3d(Vec3::unit_y() * -0.18);
        }
        screen.upload(r, blind(), Mat4::identity(), bones);
        let figures = self.figures(r);
        let (pos, yaw) = path(plot, Bloom::root);
        wings(r, &mut figures[0], plot, time, pos, yaw, opening);
        for (model, station) in figures[1..].iter_mut().zip(STATIONS) {
            flower(r, model, station, station.root(), plot, time);
        }
    }
}

fn blind() -> Vec3<f32> {
    common_net::msg::orun::terrace::Spot::Screen.feet() + Vec3::unit_y() * 0.65
}

fn south_pose(g: Grove) -> (Plot, f32) {
    let mut p = Plot::default();
    let mut opening = 0.;
    match g.phase {
        Phase::Perched => {
            p.last = Some(Bloom::Bell);
            p.rest = u8::from(g.courier.is_none());
            p.donor = g.courier.and_then(|c| c.pollen).map(wing::donor);
        },
        Phase::Out(k, t) => {
            p.last = Some(Bloom::Bell);
            p.flight = Some((wing::donor(k), t));
        },
        Phase::Visit(k, t) => {
            p.last = Some(wing::donor(k));
            p.rest = 1;
            opening = 1. - f32::from(t.saturating_sub(TRUST)) / f32::from(UNFOLD);
        },
        Phase::Return(k, t) => {
            p.last = Some(wing::donor(k));
            p.flight = Some((Bloom::Bell, t));
        },
    }
    (p, opening)
}

fn flower(
    r: &mut Renderer,
    model: &mut Carrier,
    station: Bloom,
    pos: Vec3<f32>,
    plot: Plot,
    time: f32,
) {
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
    model.upload(r, pos, Mat4::identity(), bones);
}

#[cfg(test)]
impl Pollinator {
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
