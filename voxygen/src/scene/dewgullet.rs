//! Native rigid-part figure for the room's first water carrier.
use super::figure::{FigureAtlas, FigureModelEntry, ModelEntry};
use crate::{
    mesh::segment::generate_mesh_base_vol_figure,
    render::{
        FigureBoneData, FigureDrawer, FigureLocals, FigureModel, Mesh, Renderer, TerrainVertex,
        pipelines::figure::BoundLocals,
    },
};
use anim::{
    Animation,
    quadruped_small::{QuadrupedSmallSkeleton, RunAnimation, SkeletonAttr},
};
use common::{
    assets::{AssetExt, DotVox},
    figure::Segment,
};
use common_net::msg::orun::{
    dew::{Action::*, Dew},
    species,
};
use vek::*;

pub struct Carrier {
    model: FigureModelEntry<1>,
    locals: BoundLocals,
    pitch: f32,
    yaw: f32,
    pub species: species::Id,
    grid: u32,
    last: Option<(Vec3<f32>, f32)>,
    stride: f32,
}

impl Carrier {
    pub fn new(renderer: &mut Renderer, definition: &species::Definition) -> Self {
        let grid = definition.grid;
        let asset = DotVox::load_expect(&definition.model);
        let vox = asset.read();
        assert_eq!(vox.0.models.len(), 15);
        let parts = (0..15)
            .map(|i| Segment::from_vox_model_index(&vox.0, i, None))
            .collect::<Vec<_>>();
        let mut greedy = FigureModel::make_greedy();
        let mut mesh = Mesh::<TerrainVertex>::new();
        let size = grid as f32;
        let offset = Vec3::new(-size * 0.5, -size * 0.5, 0.);
        for (bone, segment) in parts.iter().enumerate() {
            let _ = generate_mesh_base_vol_figure(
                segment,
                (&mut greedy, &mut mesh, offset, Vec3::one(), bone as u8),
            );
        }
        let (texture, extent) = greedy.finalize();
        let n = mesh.vertices().len() as u32;
        let bounds = Aabb {
            min: offset,
            max: offset + Vec3::broadcast(size),
        };
        let model =
            FigureAtlas::new(renderer)
                .create_figure(renderer, texture, extent, (mesh, bounds), [0..n]);
        let locals = renderer.create_figure_bound_locals(
            &[FigureLocals::default()],
            &[FigureBoneData::default(); 16],
        );
        tracing::info!(grid, faces = n / 4, "Dewgullet figure");
        Self {
            species: definition.id,
            model,
            locals,
            pitch: 0.,
            yaw: 0.,
            grid,
            last: None,
            stride: 0.,
        }
    }

    pub fn update(&mut self, renderer: &mut Renderer, d: Dew, time: f32, ear_cue: bool) {
        let walking =
            matches!(d.action, Haul | Return) && !d.sleeping && (d.owner.is_none() || d.working);
        if let Some((pos, then)) = self.last
            && time >= then
            && time - then < 0.5
        {
            let delta = d.pos - pos;
            let blend = (12. * (time - then)).min(1.);
            let angle = d.yaw - self.yaw;
            self.yaw += angle.sin().atan2(angle.cos()) * blend;
            self.pitch += (delta
                .z
                .atan2(delta.xy().magnitude().max(0.01))
                .clamp(-0.32, 0.32)
                - self.pitch)
                * blend;
            if walking {
                self.stride += delta.xy().magnitude() * 5.8;
            }
        } else {
            self.yaw = d.yaw;
            self.pitch = 0.;
        }
        self.last = Some((d.pos, time));
        let sleepy = d.sleeping;
        let angry = d.action == Sulk && !sleepy;
        let swing = if walking { self.stride.sin() } else { 0. };
        let breathing = (time * if angry { 11. } else { 3.1 }).sin();
        let rise = if sleepy { -0.25 } else { 0.045 * swing.abs() } + 0.013 * breathing;
        let root = Mat4::<f32>::rotation_z(self.yaw);
        let tr = Mat4::<f32>::translation_3d;
        let pivot = |at: Vec3<f32>, m: Mat4<f32>| tr(at) * m * tr(-at);
        let torso = root
            * tr(Vec3::new(0., 0., rise))
            * pivot(
                Vec3::new(0., 0., 0.54),
                Mat4::rotation_x(self.pitch) * Mat4::rotation_y(0.055 * swing),
            );
        let nod = if sleepy {
            -0.36
        } else if matches!(d.action, Drink | Pour) {
            -0.64 + 0.09 * (time * 7.).cos()
        } else if angry {
            0.05
        } else {
            0.024 * breathing
        };
        let head = torso
            * pivot(
                Vec3::new(0., 0.21, 0.74),
                Mat4::rotation_z(if angry { 0.26 * (time * 15.).sin() } else { 0. })
                    * Mat4::rotation_x(nod),
            );
        let mut bones = [Mat4::scaling_3d(Vec3::broadcast(0.00001)); 16];
        bones[0] = torso;
        bones[1] = head;
        let gape = if !sleepy && matches!(d.action, Drink | Pour | Sulk) {
            -0.13 - 0.11 * (time * 8.).sin()
        } else {
            0.
        };
        bones[2] = head * pivot(Vec3::new(0., 0.57, 0.8), Mat4::rotation_x(gape));
        for i in 0..2 {
            let side = if i == 0 { -1. } else { 1. };
            let fold = if sleepy {
                1.24
            } else if angry {
                0.9
            } else if ear_cue {
                0.67
            } else {
                0.09 * breathing + 0.12 * swing * side
            };
            bones[3 + i] = head
                * pivot(
                    Vec3::new(0.28 * side, 0.35, 0.98),
                    Mat4::rotation_y(side * fold) * Mat4::rotation_z(-side * fold * 0.36),
                );
        }
        // One opaque meniscus is visible at a time. The jaw hinge stays
        // independent, so drinking or blinking never changes the load.
        bones[5 + d.pouch.min(2) as usize] = head
            * pivot(
                Vec3::new(0., 0.54, 0.75),
                Mat4::rotation_x(-nod * 0.82 + 0.06 * swing),
            );
        bones[8] = torso
            * pivot(
                Vec3::new(0., -0.55, 0.58),
                Mat4::rotation_z(0.38 * swing + 0.10 * breathing),
            );
        // Borrow the native fore/hind phase offsets. World distance already
        // advances the cycle, so no additional elapsed-time floor here.
        let forward = anim::vek::Vec3::unit_y();
        let speed = if !walking {
            0.
        } else if d.action == Return {
            5.2
        } else {
            3.55
        };
        let gait = RunAnimation::update_skeleton(
            &QuadrupedSmallSkeleton::default(),
            (speed, forward, forward, time, forward, self.stride / 0.42),
            0.,
            &mut 1.,
            &SkeletonAttr::carrier(),
        );
        for (i, leg) in [gait.leg_fl, gait.leg_fr, gait.leg_bl, gait.leg_br]
            .iter()
            .enumerate()
        {
            let lift = if sleepy {
                -0.05
            } else {
                leg.position.z.max(0.) * 0.092
            };
            bones[9 + i] = root * tr(Vec3::new(0., leg.position.y * 0.064, lift));
        }
        if sleepy || time.rem_euclid(4.76) < 0.14 {
            bones[13] = head;
        }
        if d.action == Offer {
            bones[14] = head;
        }
        let scale = Mat4::scaling_3d(Vec3::broadcast(2. / self.grid as f32));
        let data = bones.map(|m| FigureBoneData::new(m * scale, m.map_cols(Vec4::normalized)));
        renderer.update_consts(&mut self.locals.0, &[FigureLocals::new(
            root,
            Rgb::one(),
            d.pos,
            Vec2::zero(),
            false,
            1.,
            (Vec3::zero(), 0.),
        )]);
        renderer.update_consts(&mut self.locals.1, &data);
    }

    pub fn shadow<'a>(&'a self, drawer: &mut crate::render::FigureShadowDrawer<'_, 'a>) {
        if let Some(mesh) = self.model.lod_model(0) {
            drawer.draw(mesh, &self.locals);
        }
    }

    pub fn draw<'a>(&'a self, drawer: &mut FigureDrawer<'_, 'a>) {
        if let Some(mesh) = self.model.lod_model(0) {
            drawer.draw(mesh, &self.locals, self.model.atlas_textures());
        }
    }
}
