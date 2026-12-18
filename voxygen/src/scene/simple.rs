use crate::{
    Settings,
    render::{
        Consts, FirstPassDrawer, GlobalModel, Globals, GlobalsBindGroup, Light, Model,
        PointLightMatrix, RainOcclusionLocals, Renderer, Shadow, ShadowLocals, SkyboxVertex,
        create_skybox_mesh,
    },
    scene::{
        CloudsLocals, Lod, PostProcessLocals,
        camera::{self, Camera, CameraMode},
        dewgullet::quay::Quay,
        figure::{FigureAtlas, FigureModelCache, FigureState, FigureUpdateCommonParameters},
    },
    window::{Event, PressState},
};
use anim::{Animation, character::CharacterSkeleton};
use client::Client;
use common::{
    comp::{
        humanoid,
        inventory::{Inventory, slot::EquipSlot},
        item::ItemKind,
    },
    terrain::{BlockKind, CoordinateConversions},
    util::Dir,
    uuid::Uuid,
    vol::{BaseVol, ReadVol},
};

use vek::*;
use winit::event::MouseButton;

use super::figure::{ModelEntry, ModelEntryRef};

struct VoidVol;
impl BaseVol for VoidVol {
    type Error = ();
    type Vox = ();
}
impl ReadVol for VoidVol {
    fn get(&self, _pos: Vec3<i32>) -> Result<&'_ Self::Vox, Self::Error> { Ok(&()) }
}

struct Skybox {
    model: Model<SkyboxVertex>,
}

pub struct Scene {
    data: GlobalModel,
    globals_bind_group: GlobalsBindGroup,
    camera: Camera,

    skybox: Skybox,
    lod: Lod,
    map_bounds: Vec2<f32>,

    stage: Register,
    turning_camera: bool,
    preview_rear: Option<bool>,

    char_pos: Vec3<f32>,
}

pub struct SceneData {
    pub time: f64,
    pub delta_time: f32,
    pub tick: u64,
    pub receipt: Option<Uuid>,
    pub body: Option<humanoid::Body>,
    pub gamma: f32,
    pub exposure: f32,
    pub ambiance: f32,

    pub mouse_smoothing: bool,
}

impl SceneData {
    pub(crate) fn desk_exposure(&self) -> f32 {
        // The desk and paper receive full skylight in the figure pass.
        (self.exposure + 1.) * 0.29 - 1.
    }
}

impl Scene {
    pub fn new(renderer: &mut Renderer, client: &mut Client, settings: &Settings) -> Self {
        let start_angle = -90.0f32.to_radians();
        let resolution = renderer.resolution().map(|e| e as f32);

        let map_bounds = Vec2::new(
            client.world_data().min_chunk_alt(),
            client.world_data().max_chunk_alt(),
        );

        let mut camera = Camera::new(resolution.x / resolution.y, CameraMode::ThirdPerson);
        camera.set_orientation(Vec3::new(start_angle, 0.1, 0.0));

        let data = GlobalModel {
            globals: renderer.create_consts(&[Globals::default()]),
            lights: renderer.create_consts(&[Light::default(); crate::scene::MAX_LIGHT_COUNT]),
            shadows: renderer.create_consts(&[Shadow::default(); crate::scene::MAX_SHADOW_COUNT]),
            shadow_mats: renderer.create_shadow_bound_locals(&[ShadowLocals::default()]),
            rain_occlusion_mats: renderer
                .create_rain_occlusion_bound_locals(&[RainOcclusionLocals::default()]),
            point_light_matrices: Box::new(
                [PointLightMatrix::default(); crate::scene::MAX_POINT_LIGHT_MATRICES_COUNT],
            ),
        };
        let lod = Lod::new(renderer, client, settings);

        let globals_bind_group = renderer.bind_globals(&data, lod.get_data());

        let world = client.world_data();
        let char_chunk = world.chunk_size().map(|e| e as i32 / 2);
        let char_pos = char_chunk
            .cpos_to_wpos()
            .map(|e| e as f32)
            .with_z(world.alt_at(char_chunk).unwrap_or(0.0) + 200.0);
        client.set_lod_pos_fallback(char_pos.xy());
        client.set_lod_distance(settings.graphics.lod_distance);

        Self {
            globals_bind_group,
            skybox: Skybox {
                model: renderer.create_model(&create_skybox_mesh()).unwrap(),
            },
            map_bounds,

            stage: Register::new(renderer),
            lod,
            data,

            camera,

            turning_camera: false,
            preview_rear: None,
            char_pos,
        }
    }

    pub fn globals(&self) -> &Consts<Globals> { &self.data.globals }

    pub fn camera_mut(&mut self) -> &mut Camera { &mut self.camera }

    /// Handle an incoming user input event (e.g.: cursor moved, key pressed,
    /// window closed).
    ///
    /// If the event is handled, return true.
    pub fn handle_input_event(&mut self, event: Event) -> bool {
        match event {
            // When the window is resized, change the camera's aspect ratio
            Event::Resize(dims) => {
                self.camera.set_aspect_ratio(dims.x as f32 / dims.y as f32);
                true
            },
            Event::MouseButton(button, state) => {
                if state == PressState::Pressed {
                    self.turning_camera = button == MouseButton::Left;
                } else {
                    self.turning_camera = false;
                }
                true
            },
            Event::CursorMove(delta) => {
                if self.turning_camera {
                    self.camera.rotate_by(delta.with_z(0.0) * 0.01);
                }
                true
            },
            // All other events are unhandled
            _ => false,
        }
    }

    pub fn maintain(
        &mut self,
        renderer: &mut Renderer,
        scene_data: SceneData,
        inventory: Option<&Inventory>,
        client: &Client,
        preview_rear: Option<bool>,
    ) {
        self.stage.pose(
            renderer,
            self.char_pos,
            &scene_data,
            inventory,
            self.camera.get_orientation().x,
        );
        let close = self.stage.quay.closeup(scene_data.time);
        let rear = preview_rear.unwrap_or(false);
        // Snap only on a deliberate turn. The player can orbit from either pose.
        if self.preview_rear != preview_rear {
            let angle = if rear { 90.0f32 } else { -90.0f32 };
            self.camera.set_orientation(Vec3::new(
                angle.to_radians(),
                if rear { 0.21 } else { 0.1 },
                0.,
            ));
            self.preview_rear = preview_rear;
        }
        let (offset, distance) = framing(scene_data.body, rear, close);
        self.camera.set_distance(distance);
        self.camera.set_focus_pos(self.char_pos + offset);
        let ori = self.camera.get_tgt_orientation();
        self.camera
            .set_orientation(Vec3::new(ori.x, ori.y.max(0.04), ori.z));
        self.camera.update(
            scene_data.time,
            /* 1.0 / 60.0 */ scene_data.delta_time,
            scene_data.mouse_smoothing,
        );

        self.camera.compute_dependents_full(&VoidVol, |_| false);
        let camera::Dependents {
            view_mat,
            proj_mat,
            cam_pos,
            proj_mat_inv,
            view_mat_inv,
            ..
        } = self.camera.dependents();

        const VD: f32 = 0.0; // View Distance
        const SHADOW_NEAR: f32 = 0.25;
        const SHADOW_FAR: f32 = 1.0;

        self.lod
            .maintain(renderer, client, self.camera.get_focus_pos(), &self.camera);

        renderer.update_consts(&mut self.data.globals, &[Globals::new(
            view_mat,
            proj_mat,
            cam_pos,
            self.camera.get_focus_pos(),
            VD,
            self.lod.get_data().tgt_detail as f32,
            self.map_bounds,
            11. * 3600.,
            scene_data.time,
            0.0,
            renderer.resolution().as_(),
            renderer.internal_resolution().as_(),
            Vec2::new(SHADOW_NEAR, SHADOW_FAR),
            0,
            0,
            0,
            BlockKind::Air,
            None,
            scene_data.gamma,
            scene_data.desk_exposure(),
            (Vec3::zero(), -1000.0),
            Vec2::zero(),
            scene_data.ambiance,
            self.camera.get_mode(),
            250.0,
            0.0,
            1.0,
        )]);
        renderer.update_clouds_locals(CloudsLocals::new(proj_mat_inv, view_mat_inv));
        renderer.update_postprocess_locals(PostProcessLocals::new(proj_mat_inv, view_mat_inv));
    }

    pub fn global_bind_group(&self) -> &GlobalsBindGroup { &self.globals_bind_group }

    pub fn render<'a>(
        &'a self,
        drawer: &mut FirstPassDrawer<'a>,
        tick: u64,
        body: Option<humanoid::Body>,
        inventory: Option<&Inventory>,
    ) {
        self.stage.draw(drawer, tick, body, inventory);
        self.lod.render(drawer, Default::default());
        drawer.draw_skybox(&self.skybox.model);
    }
}

// Both the live register and the Foundry contact sheet use these models.
pub(crate) fn framing(body: Option<humanoid::Body>, rear: bool, close: f32) -> (Vec3<f32>, f32) {
    let height = body.map_or(1.05, |b| b.height() * 0.59);
    let focus = Vec3::new(0., 1.29 * close, height + (1.06 - height) * close);
    (focus, if rear { 5.8 } else { 3.32 - 1.76 * close })
}

pub(crate) struct Register {
    figure_atlas: FigureAtlas,
    char_state: Option<FigureState<CharacterSkeleton>>,
    char_model_cache: FigureModelCache<CharacterSkeleton>,
    quay: Quay,
}

impl Register {
    pub(crate) fn new(renderer: &mut Renderer) -> Self {
        Self {
            figure_atlas: FigureAtlas::new(renderer),
            char_state: None,
            char_model_cache: FigureModelCache::new(),
            quay: Quay::new(renderer),
        }
    }

    pub(crate) fn pose(
        &mut self,
        renderer: &mut Renderer,
        pos: Vec3<f32>,
        scene_data: &SceneData,
        inventory: Option<&Inventory>,
        yaw: f32,
    ) {
        self.quay
            .pose(renderer, pos, scene_data.time, yaw, scene_data.receipt);
        self.char_model_cache
            .clean(&mut self.figure_atlas, scene_data.tick);
        let item_info = |equip_slot| {
            inventory
                .and_then(|inv| inv.equipped(equip_slot))
                .and_then(|i| {
                    if let ItemKind::Tool(tool) = &*i.kind() {
                        Some((Some(tool.kind), Some(tool.hands)))
                    } else {
                        None
                    }
                })
                .unwrap_or((None, None))
        };

        let (active_tool_kind, active_tool_hand) = item_info(EquipSlot::ActiveMainhand);
        let (second_tool_kind, second_tool_hand) = item_info(EquipSlot::ActiveOffhand);

        let hands = (active_tool_hand, second_tool_hand);

        fn figure_params(dt: f32, pos: Vec3<f32>) -> FigureUpdateCommonParameters<'static> {
            FigureUpdateCommonParameters {
                entity: None,
                offset: Vec3::default(),
                pos,
                ori: anim::vek::Quaternion::identity().rotated_z(std::f32::consts::PI * -0.5),
                scale: 1.0,
                mount_transform_pos: None,
                body: None,
                col: Rgba::broadcast(1.0),
                dt,
                is_player: false,
                terrain: None,
                ground_vel: Vec3::zero(),
                primary_trail_points: None,
                secondary_trail_points: None,
                squash: 1.0,
            }
        }

        if let Some(body) = scene_data.body {
            let char_state = self.char_state.get_or_insert_with(|| {
                FigureState::new(renderer, CharacterSkeleton::new(false, 0.0, 1.0), body)
            });
            let params = figure_params(scene_data.delta_time, pos);
            let tgt_skeleton = anim::character::IdleAnimation::update_skeleton(
                &char_state.skeleton,
                (
                    active_tool_kind,
                    second_tool_kind,
                    hands,
                    scene_data.time as f32,
                ),
                scene_data.time as f32,
                &mut 0.0,
                &anim::character::SkeletonAttr::from(&body),
            );
            let tgt_skeleton = anim::character::StandAnimation::update_skeleton(
                &tgt_skeleton,
                (
                    active_tool_kind,
                    second_tool_kind,
                    hands,
                    Dir::forward().to_vec(),
                    Dir::forward().to_vec(),
                    Dir::forward(),
                    scene_data.time as f32,
                    Vec3::zero(),
                ),
                scene_data.time as f32,
                &mut 0.0,
                &anim::character::SkeletonAttr::from(&body),
            );
            let dt_lerp = (scene_data.delta_time * 15.0).min(1.0);
            char_state.skeleton = Lerp::lerp(&char_state.skeleton, &tgt_skeleton, dt_lerp);
            let (model, _) = self.char_model_cache.get_or_create_model(
                renderer,
                &mut self.figure_atlas,
                body,
                inventory,
                (),
                scene_data.tick,
                CameraMode::default(),
                None,
                // Don't perform meshing work on a job pool since we need the model to update
                // immediately
                None,
                None,
            );
            char_state.update(
                renderer,
                None,
                &mut [Default::default(); anim::MAX_BONE_COUNT],
                &params,
                1.0,
                model,
                body,
            );
        }
    }

    pub(crate) fn draw<'a>(
        &'a self,
        drawer: &mut FirstPassDrawer<'a>,
        tick: u64,
        body: Option<humanoid::Body>,
        inventory: Option<&Inventory>,
    ) {
        let mut figure_drawer = drawer.draw_figures();
        if let Some(body) = body {
            let model = &self.char_model_cache.get_model(
                &self.figure_atlas,
                body,
                inventory,
                tick,
                CameraMode::default(),
                None,
                None,
            );

            if let Some((model, char_state)) = model.zip(self.char_state.as_ref())
                && let Some(lod) = model.lod_model(0)
            {
                figure_drawer.draw(
                    lod,
                    char_state.bound(),
                    self.figure_atlas.texture(ModelEntryRef::Figure(model)),
                );
            }
        }
        self.quay.draw(&mut figure_drawer);
    }
}
