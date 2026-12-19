//! Offline photography through Voxygen's LOD, sky, cloud and postprocess
//! passes. No player, room, credentials or alternative admission path.
use super::{LodData, create_lod_terrain_mesh, weather};
use crate::{
    render::{CloudMode, ExperimentalShader, RenderMode, ShadowMode},
    scene::{
        camera::{FAR_PLANE, NEAR_PLANE, perspective_rh_zo_general},
        *,
    },
};
use common::terrain::BlockKind;
use std::{
    fs,
    path::Path,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use winit::{
    dpi::PhysicalSize, event_loop::EventLoop, platform::x11::EventLoopBuilderExtX11, window::Window,
};
use world::{
    IndexOwned,
    index::Index,
    sim::ancient::family::{SIDE, Specimen},
};

mod charts;
mod gallery;
mod register;

#[test]
#[ignore = "requires an X11 Vulkan display and ORUN_SURVEY_DIR"]
fn photograph_family() {
    let dest = std::env::var_os("ORUN_SURVEY_DIR").unwrap();
    let dir = Path::new(&dest);
    fs::create_dir_all(dir).unwrap();
    let (_events, _runtime, mut renderer, mut data) = studio();
    let r = &mut renderer;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(8)
        .build()
        .unwrap();
    const DETAIL: u32 = 1000;
    let mesh = r.create_model(&create_lod_terrain_mesh(DETAIL)).unwrap();
    let sky = r.create_model(&create_skybox_mesh()).unwrap();
    let size = r.resolution();
    let focus = Vec3::new(
        (SIDE * 16) as f32,
        (SIDE * 16) as f32,
        world::CONFIG.sea_level,
    );
    let eye = Vec3::new(0., -1450., 4250.);
    let view = Mat4::look_at_rh(eye, Vec3::new(0., -490., 0.), Vec3::unit_z());
    let proj = perspective_rh_zo_general(
        92_f32.to_radians(),
        size.x as f32 / size.y as f32,
        1. / FAR_PLANE,
        1. / NEAR_PLANE,
    );
    r.update_clouds_locals(CloudsLocals::new(proj.inverted(), view.inverted()));
    r.update_postprocess_locals(PostProcessLocals::new(proj.inverted(), view.inverted()));
    for specimen in Specimen::ALL {
        let tmp =
            std::env::temp_dir().join(format!("wildbound-flight-{:016x}", rand::random::<u64>()));
        let plan = specimen.plan();
        let (sim, hash) = plan.fresh(&pool, &tmp).unwrap();
        fs::remove_dir_all(tmp).unwrap();
        charts::export(specimen, &sim, hash, dir);
        let index = IndexOwned::new(Index::new(plan.ecology));
        let map = pool.install(|| sim.get_map(index.as_index_ref(), None));
        let [(wa, wh), (ea, eh)] = map.horizons;
        let horizon = (0..wa.len())
            .map(|i| u32::from_le_bytes([wa[i], wh[i], ea[i], eh[i]]))
            .collect::<Vec<_>>();
        let lod = LodData::new(
            r,
            sim.get_size(),
            map.rgba.raw(),
            map.alt.raw(),
            &horizon,
            sim.get_size() / weather::CHUNKS_PER_CELL,
            DETAIL,
        );
        let bindings = r.bind_globals(&data, &lod);
        r.update_consts(&mut data.globals, &[Globals::new(
            view,
            proj,
            eye,
            focus,
            1.,
            DETAIL as f32,
            Vec2::new(map.default_chunk.get_min_z() as f32, map.max_height),
            10.5 * 3600.,
            0.,
            0.,
            size.as_(),
            r.internal_resolution().as_(),
            Vec2::new(SHADOW_NEAR, SHADOW_FAR),
            0,
            0,
            NUM_DIRECTED_LIGHTS,
            BlockKind::Air,
            None,
            1.,
            1.,
            (Vec3::zero(), -1000.),
            Vec2::zero(),
            0.4,
            CameraMode::Freefly,
            0.,
            0.,
            1.,
        )]);
        photograph(
            r,
            &bindings,
            &dir.join(format!("{}-flight.png", specimen.name())),
            |r| {
                let mut frame = r.start_recording_frame(&bindings).unwrap().unwrap();
                frame.clear_shadows();
                {
                    let mut pass = frame.first_pass().unwrap();
                    pass.draw_lod_terrain(&mesh);
                    pass.draw_skybox(&sky);
                }
                if let Some(mut pass) = frame.volumetric_pass() {
                    pass.draw_clouds();
                }
                drop(frame.transparent_pass());
                frame.run_bloom_passes();
                frame.third_pass().draw_postprocess();
            },
        );
        println!(
            "Captured {specimen:?} via {:?}, {size:?}",
            r.graphics_backend()
        );
    }
}

fn studio() -> (
    EventLoop<()>,
    tokio::runtime::Runtime,
    Renderer,
    GlobalModel,
) {
    let event_loop = EventLoop::builder()
        .with_x11()
        .with_any_thread(true)
        .build()
        .unwrap();
    #[allow(deprecated)]
    let window = event_loop
        .create_window(
            Window::default_attributes()
                .with_title("Wildbound survey")
                .with_visible(false)
                .with_inner_size(PhysicalSize::new(1440, 1080)),
        )
        .unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut renderer = Renderer::new(
        Arc::new(window),
        RenderMode {
            cloud: CloudMode::Flat,
            fluid: match std::env::var("ORUN_SURVEY_FLUID").as_deref() {
                Ok("low") => crate::render::FluidMode::Low,
                Ok("high") => crate::render::FluidMode::High,
                _ => crate::render::FluidMode::default(),
            },
            experimental_shaders: [ExperimentalShader::NoLodVoxels].into_iter().collect(),
            shadow: ShadowMode::Cheap,
            ..RenderMode::default()
        },
        &runtime,
    )
    .unwrap();
    let r = &mut renderer;
    let data = GlobalModel {
        globals: r.create_consts(&[Globals::default()]),
        lights: r.create_consts(&[Light::default(); MAX_LIGHT_COUNT]),
        shadows: r.create_consts(&[Shadow::default(); MAX_SHADOW_COUNT]),
        shadow_mats: r.create_shadow_bound_locals(&[ShadowLocals::default()]),
        rain_occlusion_mats: r
            .create_rain_occlusion_bound_locals(&[RainOcclusionLocals::default()]),
        point_light_matrices: Box::new(
            [PointLightMatrix::default(); MAX_POINT_LIGHT_MATRICES_COUNT],
        ),
    };
    (event_loop, runtime, renderer, data)
}

fn photograph(
    r: &mut Renderer,
    bindings: &crate::render::pipelines::GlobalsBindGroup,
    path: &Path,
    draw: impl FnOnce(&mut Renderer),
) {
    let size = r.resolution();
    let start = Instant::now();
    while r.pipeline_creation_status().is_some() {
        assert!(start.elapsed() < Duration::from_secs(120));
        drop(r.start_recording_frame(bindings).unwrap());
        r.maintain();
        std::thread::sleep(Duration::from_millis(10));
    }
    let (sender, receiver) = mpsc::channel();
    r.create_screenshot(move |img| sender.send(img).unwrap());
    draw(r);
    let img = loop {
        r.maintain();
        match receiver.recv_timeout(Duration::from_millis(20)) {
            Ok(result) => break result.unwrap(),
            Err(mpsc::RecvTimeoutError::Timeout) if start.elapsed() < Duration::from_secs(150) => {
                continue;
            },
            Err(err) => panic!("Voxygen capture failed {err}"),
        }
    };
    assert_eq!(img.dimensions(), (size.x, size.y));
    img.save(path).unwrap();
}
