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
    nursery::{self, Family, Look},
    species, wild::{self, Signal},
};
use vek::*;

pub(crate) mod coast;
pub(crate) mod wash_bowl;
pub(crate) mod waiting_step;
pub(crate) mod quay;
mod ride;
pub(crate) use ride::Rides;
mod builder;
mod detail;
pub(crate) use detail::View;
pub(crate) mod loft;
pub(crate) mod mill;
mod warning;
mod spray;
pub use warning::Drummer;
pub(crate) use warning::impact as post_impact;
mod channel;
mod pollen;
mod mist;
mod copperfin;
mod shellscript;
mod saltspoon;
mod tempertoe;
pub use tempertoe::{Tapping, Tempertoe};
pub use saltspoon::Saltspoon;
pub use shellscript::Shellscript;
pub use copperfin::{Copperfin, Run as FishRun};
mod terrace;
mod spring;
pub use spring::Guides;
#[cfg(test)]
pub(crate) use terrace::Garden;
pub use builder::Builder;
pub use channel::ChannelFigures;
pub(crate) use channel::spring_call;
pub use pollen::Pollinator;

struct Pose {
    pos: Vec3<f32>,
    yaw: f32,
    action: common_net::msg::orun::dew::Action,
    pouch: u8,
    sleeping: bool,
    size: f32,
    moving: bool,
    peek: bool,
    tuck: f32,
}

pub struct Carrier {
    model: std::sync::Arc<FigureModelEntry<3>>,
    detail: usize,
    framing: Option<(Vec3<f32>, f32)>,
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
        Self::painted(renderer, definition, Look::resolve(0))
    }

    fn painted(renderer: &mut Renderer, definition: &species::Definition, look: Look) -> Self {
        let grid = definition.grid;
        let asset = DotVox::load_expect(&definition.model);
        let vox = asset.read();
        assert_eq!(vox.0.models.len(), 15);
        let mut parts = (0..15)
            .map(|i| {
                let segment = Segment::from_vox_model_index(&vox.0, i, None);
                if look.palette == 0 { segment }
                else { segment.map_rgb(|rgb| coat(look.palette, rgb)) }
            })
            .collect::<Vec<_>>();
        // The night coat can lift one eyelid. Keep the source model and
        // the common rigs unchanged by using the last free bone at load.
        if look == Look::resolve(1) {
            use common::{figure::Cell, vol::ReadVol};
            let half = |left: bool| Segment::from_fn(Vec3::broadcast(grid), (), |p| {
                if (p.x < (grid / 2) as i32) == left { *parts[13].get(p).unwrap() }
                else { Cell::empty() }
            });
            let (left, right) = (half(true), half(false));
            parts[13] = left;
            parts.push(right);
        }
        Self::build_mesh(renderer, parts, grid, definition.id, true)
    }

    fn from_segments(renderer: &mut Renderer, parts: Vec<Segment>, grid: u32, species: species::Id) -> Self {
        Self::build_mesh(renderer, parts, grid, species, false)
    }

    fn build_mesh(renderer: &mut Renderer, parts: Vec<Segment>, grid: u32, species: species::Id, simplify: bool) -> Self {
        let mut greedy = FigureModel::make_greedy();
        let mut mesh = Mesh::<TerrainVertex>::new();
        let size = grid as f32;
        let offset = Vec3::new(-size * 0.5, -size * 0.5, 0.);
        let ranges = detail::ranges(&parts, offset, &mut greedy, &mut mesh, simplify);
        let (texture, extent) = greedy.finalize();
        let n = mesh.vertices().len() as u32;
        let bounds = Aabb {
            min: offset,
            max: offset + Vec3::broadcast(size),
        };
        let model =
            FigureAtlas::new(renderer)
                .create_figure(renderer, texture, extent, (mesh, bounds), ranges);
        let locals = renderer.create_figure_bound_locals(
            &[FigureLocals::default()],
            &[FigureBoneData::default(); 16],
        );
        tracing::info!(grid, faces = n / 4, species = %species, "Orun figure");
        Self {
            species,
            model: std::sync::Arc::new(model),
            locals,
            pitch: 0.,
            yaw: 0.,
            grid,
            last: None,
            stride: 0.,
            detail: 0,
            framing: None,
        }
    }

    fn upload(&mut self, r: &mut Renderer, pos: Vec3<f32>, root: Mat4<f32>, bones: [Mat4<f32>; 16]) {
        let scale = Mat4::scaling_3d(Vec3::broadcast(2. / self.grid as f32));
        let data = bones.map(|m| FigureBoneData::new(m * scale, m.map_cols(Vec4::normalized)));
        r.update_consts(&mut self.locals.0, &[FigureLocals::new(
            root,
            Rgb::one(),
            pos,
            Vec2::zero(),
            false,
            1.,
            (Vec3::zero(), 0.),
        )]);
        r.update_consts(&mut self.locals.1, &data);
    }

    pub fn update(&mut self, renderer: &mut Renderer, d: Dew, time: f32, ear_cue: bool) {
        self.pose(
            renderer,
            Pose {
                pos: d.pos,
                yaw: d.yaw,
                action: d.action,
                pouch: d.pouch,
                sleeping: d.sleeping,
                size: 1.,
                moving: d.owner.is_none() || d.working,
                peek: false, tuck: 0.,
            },
            time,
            ear_cue,
        );
    }

    /// Foundry uses the native meshes, joint offsets and idle/run poses.
    #[cfg(test)]
    pub(crate) fn moltbag_guide(r: &mut Renderer, pos: Vec3<f32>, yaw: f32, work: bool) -> Self {
        use super::figure::load::{molt_husk, moltbag_parts};
        use anim::quadruped_small::IdleAnimation;
        use common::comp::quadruped_small::{Body, BodyType, Species};
        let attr = SkeletonAttr::from(&Body { species: Species::Moltbag, body_type: BodyType::Female });
        let pose = if work {
            RunAnimation::update_skeleton(&Default::default(),
                (6., Vec3::unit_y(), Vec3::unit_y(), 0., Vec3::unit_y() * 6., 2.),
                0.35, &mut 1., &attr)
        } else {
            IdleAnimation::update_skeleton(&Default::default(), 0., 0., &mut 1., &attr)
        };
        let grid = 32;
        let radius = grid as f32 / 2.;
        let root = Mat4::<f32>::rotation_z(yaw);
        let scale = Mat4::scaling_3d(Vec3::broadcast(0.74 / 11.));
        let chest = Mat4::from(pose.chest);
        let shift = Mat4::translation_3d;
        let base = root * shift(Vec3::unit_y() * if work { 0.48 } else { 0. }) * scale * chest;
        let mut transforms = vec![base];
        for joint in [pose.head, pose.tail, pose.leg_fl, pose.leg_fr, pose.leg_bl, pose.leg_br] {
            transforms.push(base * Mat4::from(joint));
        }
        let mut parts = Vec::from(moltbag_parts());
        if work {
            parts.push(molt_husk());
            transforms.push(root * shift(Vec3::unit_y() * -0.82) * Mat4::scaling_3d(Vec3::broadcast(1. / 11.)));
        }
        // Undo the atlas centering and 2/grid transform before applying local pivots.
        let mut bones = [Mat4::identity(); 16];
        for (i, ((_, offset), joint)) in parts.iter().zip(transforms).enumerate() {
            bones[i] = joint * shift(*offset + Vec3::new(radius, radius, 0.))
                * Mat4::scaling_3d(Vec3::broadcast(radius));
        }
        let mut actor = Self::from_segments(r, parts.into_iter().map(|part| part.0).collect(),
            grid, "wildbound:moltbag".parse().unwrap());
        actor.upload(r, pos, root, bones);
        actor
    }

    #[cfg(test)]
    pub(crate) fn pose_for_guide(&mut self, r: &mut Renderer, pos: Vec3<f32>, yaw: f32, work: bool) {
        // Still frames are independent. Live yaw interpolation would keep
        // the previous angle when two captures use the same timestamp.
        self.last = None;
        self.pose(r, Pose {
            pos, yaw, action: if work { Pour } else { Home },
            pouch: if work { 2 } else { 0 }, sleeping: false, size: 1., moving: false, peek: false, tuck: 0.,
        }, 1.85, false);
    }

    fn instance(&self, renderer: &mut Renderer) -> Self {
        Self {
            model: self.model.clone(),
            species: self.species,
            grid: self.grid,
            locals: renderer.create_figure_bound_locals(
                &[FigureLocals::default()],
                &[FigureBoneData::default(); 16],
            ),
            pitch: 0.,
            yaw: 0.,
            last: None,
            stride: 0.,
            detail: 0,
            framing: None,
        }
    }

    fn pose(&mut self, renderer: &mut Renderer, d: Pose, time: f32, ear_cue: bool) {
        self.animate(renderer, d, time, ear_cue, 0.);
    }

    fn animate(&mut self, renderer: &mut Renderer, d: Pose, time: f32, ear_cue: bool, lean: f32) {
        let walking = matches!(d.action, Haul | Return) && !d.sleeping && d.moving;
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
        self.framing = Some((d.pos, d.size * 1.25));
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
            0.024 * breathing - 0.31 * lean
        };
        let head = torso
            * pivot(
                Vec3::new(0., 0.21, 0.74),
                Mat4::rotation_z(if angry { 0.26 * (time * 15.).sin() } else { 0.36 * d.tuck })
                    * Mat4::rotation_x(nod),
            );
        let mut bones = [Mat4::scaling_3d(Vec3::broadcast(0.00001)); 16];
        bones[0] = torso;
        bones[1] = head;
        let gape = if d.peek && lean < -0.85 {
            lean + 0.85
        } else if !sleepy && matches!(d.action, Drink | Pour | Sulk) {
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
                0.09 * breathing + 0.12 * swing * side + 0.62 * lean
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
                Mat4::rotation_z(0.38 * swing + 0.10 * breathing + if angry && ear_cue { 0.84 } else { 0. }),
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
        if d.tuck > 0. {
            // Pivot at the shoulders. Draw one forefoot in and lay the
            // other over it before taking the first step home.
            for (i,side) in [-1.,1.].into_iter().enumerate() {
                let joint=Vec3::new(side*0.258,0.17,0.47);
                let cross=Mat4::rotation_y(side*0.52*d.tuck);
                let lift=if i==0 { -0.17 } else { 0.33 };
                bones[9+i]=root*pivot(joint,cross*Mat4::rotation_x(lift*d.tuck));
            }
        }
        if sleepy || time.rem_euclid(4.76) < 0.14 {
            bones[13] = head;
            if !d.peek || time.rem_euclid(4.76) < 0.14 {
                bones[15] = head;
            }
        }
        if d.action == Offer {
            bones[14] = head;
        }
        // Hinges and stride offsets are authored in adult metres. Resize the
        // complete pose so a folded fan stays anchored on a juvenile's cheek.
        let body: Mat4<f32> = Mat4::scaling_3d(Vec3::broadcast(d.size));
        let grid: Mat4<f32> = Mat4::scaling_3d(Vec3::broadcast(2. / self.grid as f32));
        let data = bones.map(|m| FigureBoneData::new(body * m * grid, m.map_cols(Vec4::normalized)));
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
        if let Some(mesh) = self.model.lod_model(self.detail) {
            drawer.draw(mesh, &self.locals);
        }
    }

    pub fn draw<'a>(&'a self, drawer: &mut FigureDrawer<'_, 'a>) {
        if let Some(mesh) = self.model.lod_model(self.detail) {
            drawer.draw(mesh, &self.locals, self.model.atlas_textures());
        }
    }
}

/// Six local poses share the first carrier's atlas and geometry. A slot can
/// only be drawn once, whether it is at a bank or moving through the doorway.
#[derive(Default)]
pub struct Colony {
    members: [Option<Carrier>; 6],
    mask: u8,
}

impl Colony {
    pub fn respond(
        &mut self, renderer: &mut Renderer, base: &Carrier,
        pulse: common_net::msg::orun::pump::Pulse, time: f32, shoal: wild::Shoal, motion: bool,
    ) {
        self.mask = 0;
        for (index, member) in self.members.iter_mut().enumerate() {
            let Some((pos, yaw, moving)) = pulse.wild(index as u8) else {
                continue;
            };
            self.mask |= 1 << index;
            if let Some(run) = shoal.wheel.run.filter(|run| !run.owned() && usize::from(run.call.slot) == index) {
                let animal = member.get_or_insert_with(|| base.instance(renderer));
                animal.pose(renderer, spray::runner(run, wild::SIZE[index]), time, true);
                continue;
            }
            let trip = pulse.outing(index as u8);
            let listening = trip.is_some_and(|(_, _, stopped)| stopped);
            let shake = if listening && motion {
                (pulse.ms as f32 * 0.023).sin()
            } else { 0. };
            let signal = if moving {Signal::Quiet} else {shoal.signals[index]};
            let south = pulse.colony.banks[1] & (1 << index) != 0;
            let open = signal.open(south);
            let mut retreat = Vec3::zero();
            if let Signal::Hidden(left) = signal {
                let t = f32::from(wild::STARTLE - left);
                let recoil = (t / 6.).min(1.) * (f32::from(left) / 20.).min(1.);
                retreat.y = -0.38 * recoil;
            }
            // Individual idle poses stay inside the verified footprint.
            // Blend into the exact route at departure and arrival.
            let phase = pulse.ms as f32 / 1000.;
            let sway = (phase * 0.64 + index as f32 * 2.13).sin();
            let gaze = [-1.05, 0.28, 1.46, 2.42, -2.86, -1.82][index];
            let offset = Vec3::new(
                [-0.09, -0.14, 0.09, -0.06, 0.12, 0.04][index],
                [0.06, -0.15, 0.13, -0.14, -0.02, 0.16][index],
                0.,
            );
            let settle = if trip.is_some() { 0. } else if moving {
                let remaining = (pulse.colony.due * 1000 - pulse.ms) as f32 / 3000.;
                (2. * remaining.clamp(0., 1.) - 1.).abs().powi(4)
            } else {
                1.
            };
            let pose = Pose {
                pos: pos + offset * settle + retreat,
                yaw: if moving { yaw } else { gaze + 0.34 * sway },
                action: match signal {
                    Signal::Hidden(_) => Sulk,
                    Signal::Listening{..} if !open => Drink,
                    Signal::Listening{..} => Home,
                    Signal::Quiet if listening => Home,
                    Signal::Quiet if moving => Haul,
                    _ => Home,
                },
                pouch: if open { 2 } else { 0 },
                sleeping: false,
                size: wild::SIZE[index],
                moving: moving && !listening,
                peek: listening, tuck: 0.65 * shake,
            };
            let animal = member.get_or_insert_with(|| base.instance(renderer));
            animal.pose(
                renderer,
                pose,
                time + index as f32 * 0.7,
                (listening && shake > -0.2) || open || (!moving && signal == Signal::Quiet && sway > 0.86),
            );
        }
    }

    pub fn hide(&mut self) { self.mask = 0; }

    pub fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.members
            .iter()
            .enumerate()
            .filter(|(i, _)| self.mask & (1 << *i) != 0)
            .filter_map(|(_, m)| m.as_ref())
    }
}

/// Use the same assembled carrier as the world with the empty pouch,
/// open eyes and no offering bowl. The registry uses one-based looks.
pub(crate) fn portrait(look: u8) -> image::RgbaImage {
    let definition = species::registry()
        .and_then(|r| r.get(species::DEWGULLET))
        .expect("registered carrier");
    let asset = DotVox::load_expect(&definition.model);
    let vox = asset.read();
    let parts: Vec<_> = (0..=5).chain(8..=12).map(|i| {
        let part = Segment::from_vox_model_index(&vox.0, i, None);
        if look == 1 { part } else { part.map_rgb(|rgb| coat(look - 1, rgb)) }
    }).collect();
    paint_portrait(&parts, 0.92, 3., 2.12)
}

/// Select the resting parts from the same rigs used in the district. Leave
/// out loose sacks, worksite props, extra pollen colours and closed eyelids.
pub(crate) fn field_portrait(page: client::orun::field::Page) -> image::RgbaImage {
    use client::orun::field::Page::*;
    let (name, count, zoom, lift) = match page {
        Dewgullet => return portrait(1),
        Moltbag => return paint_portrait(&[super::figure::load::moltbag_pose()], 0.99, 0., 2.35),
        Wedgeknuckle => ("wedgeknuckle", 8, 0.90, 3.),
        Pleatwing => ("pleatwing", 8, 0.94, 10.),
        Thimbleroot => ("thimbleroot", 4, 0.98, 6.),
        Spoutail => ("spoutail", 7, 0.95, 6.),
        Rillcomb => ("rillcomb", 7, 0.95, 6.),
        Claypalm => ("claypalm", 7, 0.95, 6.),
        Dapplelid => ("dapplelid", 5, 1.01, 5.),
        Sighstep => ("sighstep", 6, 0.89, 1.),
        Beadwalker => ("beadwalker", 10, 0.98, 6.),
        Moonseam => ("moonseam", 6, 0.98, 9.),
        Palesleeve => ("palesleeve", 4, 0.98, 5.),
    };
    let asset = DotVox::load_expect(&format!("voxygen.voxel.orun.{name}"));
    let vox = asset.read();
    let parts: Vec<_> = (0..count)
        .filter(|index| !matches!((page,*index), (Wedgeknuckle,6) | (Dapplelid,3)))
        .map(|i| Segment::from_vox_model_index(&vox.0, i, None))
        .collect();
    paint_portrait(&parts, zoom, lift, 2.54)
}

fn paint_portrait(parts: &[Segment], zoom:f32, lift:f32, angle:f32) -> image::RgbaImage {
    use crate::ui::graphic::{SampleStrat, Transform, renderer::draw_voxes};
    let segments: Vec<_> = parts.iter().map(|part| (Mat4::identity(), part)).collect();
    draw_voxes(&segments, Vec2::broadcast(160), Transform {
        ori: Quaternion::rotation_x(-1.31) * Quaternion::rotation_z(angle),
        zoom,
        offset: Vec3::new(0., lift, 0.),
        stretch: false,
        ..Default::default()
    }, SampleStrat::SuperSampling(4), Vec3::one())
}

// Only dye the mantle and dorsal plates. Keep the eyes, bowl, water line
// and underside legible in the same light as the day carrier.
fn coat(palette: u8, rgb: Rgb<u8>) -> Rgb<u8> {
    const DYES: [[[u8; 3]; 8]; 3] = [
        [[43,38,80],[68,52,110],[113,89,161],[195,161,217],
         [35,98,122],[52,155,161],[112,209,183],[207,248,206]],
        [[53,45,88],[72,63,122],[125,109,172],[190,180,218],
         [173,75,46],[215,107,54],[237,145,66],[255,189,88]],
        [[33,70,89],[39,105,108],[64,148,137],[144,214,186],
         [93,50,120],[140,75,156],[198,130,199],[249,186,222]],
    ];
    let i = match rgb.into_array() {
        [33,70,89] => 0, [39,105,108] => 1, [64,148,137] => 2, [144,214,186] => 3,
        [173,75,46] => 4, [215,107,54] => 5, [237,145,66] => 6, [255,189,88] => 7,
        _ => return rgb,
    };
    DYES[usize::from(palette - 1)][i].into()
}

// The server keeps the reserved bead on the books until the row is wet.
// During the carry it appears in exactly one place, inside the pouch.
pub(super) fn visible_plot(f: Family) -> common_net::msg::orun::pollen::Plot {
    let mut plot = f.plot;
    if f.child.is_some_and(|y| y.relay.carried()) {
        plot.terrace.beads = plot.terrace.beads.saturating_sub(1);
    }
    plot
}

// Cool reflected light from nocturnal ear fans makes the two animals
// readable under the blind and on the night route.
pub fn family_lights(f: Family, rides: Rides) -> impl Iterator<Item = crate::render::Light> {
    let adult = mist::pose(f, 0.);
    let mist = (
        adult.pos,
        adult.yaw,
        1.0,
        if f.lane.covered { 3.9 } else { 1.35 },
    );
    let lamp = (!f.lane.covered && f.night).then(|| {
        crate::render::Light::new(
            mist::lamp() + Vec3::new(0., 0.5, 0.32),
            Rgb::new(1., 0.68, 0.32),
            3.8,
        )
    });
    let fruit = (f.lane.ripe && f.night).then(|| {
        crate::render::Light::new(
            mist::plant() + Vec3::new(-0.51, 0.18, 1.01),
            Rgb::new(1., 0.61, 0.26),
            1.75,
        )
    });
    let bead = f.child.filter(|y| y.relay.carried()).map(|y| {
        let centre = y.pos + Vec3::new(-y.yaw.sin()*0.63, y.yaw.cos()*0.63, 0.54);
        crate::render::Light::new(centre, Rgb::new(0.30, 0.93, 1.), 1.1)
    });
    let young = f.child.map(|y| (y.pos, y.yaw, 0.76, 1.35));
    let dew = f
        .shoal
        .roost
        .into_iter()
        .enumerate()
        .filter_map(move |(i, seat)| {
            let r = seat?;
            if !f.night || (!r.full && r.trip == 0) {
                return None;
            }
            let (p, yaw) = f.shoal.wheel.run.filter(|run| run.owned() && usize::from(run.call.slot) == i)
                .map_or_else(|| rides.pose(i, r), |run| run.pose());
            let point = p + Vec3::new(-yaw.sin() * 0.40, yaw.cos() * 0.40, 0.79);
            Some(crate::render::Light::new(
                point,
                Rgb::new(0.43, 0.87, 0.99),
                if r.full { 4.5 } else { 1.4 },
            ))
        });
    std::iter::once(mist)
        .chain(young)
        .filter(move |_| f.night)
        .map(|(p, yaw, size, strength)| {
            let centre = p + Vec3::new(-yaw.sin(), yaw.cos(), 1.65) * size;
            crate::render::Light::new(centre, Rgb::new(0.50, 0.86, 1.), strength * size)
        })
        .chain(dew)
        .chain(lamp)
        .chain(fruit)
        .chain(bead)
        .chain(f.night.then(|| {
            use common_net::msg::orun::spray;
            let lamp = |x, color, power| crate::render::Light::new(
                spray::mark() + Vec3::new(x, -0.91, 1.74), color, power);
            [
                lamp(1.71, Rgb::new(1., 0.70, 0.39), 5.2),
                lamp(-1.73, Rgb::new(0.43, 0.83, 1.), 3.9),
            ]
        }).into_iter().flatten())
}

pub fn family_shadows(f: Family, rides: Rides) -> impl Iterator<Item = (Vec3<f32>, f32)> {
    std::iter::once((f.lane.pose().0, 1.38))
        .chain(f.child.map(|y| (y.pos, 1.05)))
        .chain(
            f.shoal
                .roost
                .into_iter()
                .enumerate()
                .filter_map(move |(i, r)| {
                    let r = r?;
                    (!f.shoal.at_wheel(i as u8,true)).then(|| (rides.pose(i,r).0,0.7))
                }),
        )
        .chain(f.shoal.wheel.run.map(|run| (run.pose().0, 0.7)))
}

#[derive(Default)]
pub struct FamilyFigures {
    apron: Option<Carrier>,
    bench: Option<Carrier>,
    trace: Option<Carrier>,
    wet: bool,
    wheel_visible: bool,
    signs: mist::Markers,
    slots: [Option<(Look, Carrier)>; 2 + wild::COUNT],
    mask: u8,
}

impl FamilyFigures {
    #[cfg(test)]
    pub(crate) fn reset_motion(&mut self) {
        for (_, model) in self.slots.iter_mut().flatten() {
            model.last = None;
        }
    }

    pub fn update(&mut self, renderer: &mut Renderer, family: Option<Family>, time: f32, rides: Rides,
        observer: Option<(Vec3<f32>, Vec3<f32>)>, rinse: client::orun::nell::rinse::Bench,
        visible: impl Fn(Vec3<f32>) -> bool) {
        self.mask = 0;
        self.wheel_visible = family.is_some() && visible(common_net::msg::orun::spray::mark());
        let Some(f) = family else { self.signs.clear(); return };
        if self.wheel_visible {
            let jet = rinse.jet.filter(|_| f.shoal.wheel.run.is_none());
            spray::draw(&mut self.apron, renderer, f.shoal.wheel, jet);
            spray::bench(&mut self.bench, renderer, jet, f.shoal.wheel, rinse.rattle);
            self.wet = spray::wet_line(f.shoal.wheel);
            if self.wet {
                self.trace.get_or_insert_with(|| spray::trace(renderer));
            }
        }
        self.signs.update(renderer, f, time, &visible);
        let mut adult = mist::pose(f, time);
        if let Some((at, facing)) = observer {
            let delta = adult.pos - at;
            adult.peek = f.night && adult.sleeping && delta.magnitude_squared() < 36.
                && delta.xy().dot(facing.xy()) < -0.25;
        }
        let young = f.child.map(|y| {
            let (action, pouch) = if y.relay.active() {
                (y.relay.pose().2, u8::from(y.relay.carried()))
            } else {
                (y.action, y.pouch)
            };
            let ready = y.relay.fatigue == common_net::msg::orun::firstlight::Fatigue::Fresh
                && !y.assigned && y.action == Home;
            (y.birth.look, Pose {
                pos: y.pos, yaw: y.yaw, action, pouch,
                sleeping: !f.night && !ready && !y.relay.active(), size: 0.76,
                moving: y.assigned || y.relay.active(), peek: false, tuck: 0.,
            })
        });
        let runners = f.shoal.roost.into_iter().enumerate().map(|(i,seat)| {
            let r = seat?;
            if let Some(run) = f.shoal.wheel.run.filter(|run| run.owned() && usize::from(run.call.slot) == i) {
                return Some((Look::resolve(0), spray::runner(run, wild::SIZE[r.origin as usize])));
            }
            Some((Look::resolve(0), rides.runner(i, r)))
        });
        for (i, entry) in [Some((Look::resolve(1), adult)), young].into_iter().chain(runners).enumerate() {
            let Some((look, pose)) = entry else { continue };
            if !visible(pose.pos) { continue; }
            if self.slots[i].as_ref().is_none_or(|(id, _)| *id != look) {
                let definition = species::registry().and_then(|r| r.get(species::DEWGULLET))
                    .expect("validated family");
                let paint = if look.supported() { look } else {
                    tracing::warn!(?look, "Unknown coat, using the base rig");
                    Look::resolve(0)
                };
                // The same coat and rig can share all three meshes. Bone
                // buffers, motion and the detail band belong to the individual.
                let body = match self.slots.iter().flatten().find(|(id, _)| *id == look) {
                    Some((_, prior)) => prior.instance(renderer),
                    None => Carrier::painted(renderer, definition, paint),
                };
                self.slots[i] = Some((look, body));
            }
            let lean = i.checked_sub(2).map_or(0., |slot| rides.lean(slot));
            self.slots[i].as_mut().unwrap().1.animate(renderer, pose, time + 1.27, false, lean);
            self.mask |= 1 << i;
        }
    }

    pub fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.slots.iter().enumerate().filter_map(|(i, slot)| {
            if self.mask & (1 << i) != 0 { slot.as_ref().map(|(_, c)| c) } else { None }
        }).chain(self.signs.visible()).chain(self.apron.iter().filter(|_| self.wheel_visible))
            .chain(self.bench.iter().filter(|_| self.wheel_visible))
            .chain(self.trace.iter().filter(|_| self.wheel_visible && self.wet))
    }
}
