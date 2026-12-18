//! Direct the same register and keeper the player sees, without a login or UI.
use super::*;
use crate::scene::simple::{Register, SceneData, framing};
use common::{
    character::register::{Entry, Keepsake, Origin},
    comp::humanoid,
    uuid::Uuid,
};

#[test]
#[ignore = "needs an X11 Vulkan display and ORUN_REGISTER_DIR"]
fn photograph_register() {
    let output = std::path::PathBuf::from(std::env::var_os("ORUN_REGISTER_DIR").unwrap());
    fs::create_dir_all(&output).unwrap();
    let (_events, _runtime, mut renderer, mut data) = studio();
    let r = &mut renderer;
    let size = r.resolution();
    let lod = LodData::dummy(r);
    let bindings = r.bind_globals(&data, &lod);
    let sky = r.create_model(&create_skybox_mesh()).unwrap();
    let mut desk = Register::new(r);
    let mut body = humanoid::Body::iter()
        .find(|b| b.species == humanoid::Species::Human)
        .unwrap();
    body.height_scale = 153;
    body.hair_style = 4;
    body.hair_color = 2;
    body.validate();
    let mut idx = 0;
    let stamp = Uuid::from_u128(1);
    for origin in Origin::ALL {
        let kit = Entry {
            origin,
            keepsake: Keepsake::Book,
        }
        .kit();
        for pose in ["front", "back", "ink", "tracks"] {
            if matches!(pose, "ink" | "tracks") && origin != Origin::Orun {
                continue;
            }
            let (receipt, age) = match pose {
                "ink" => (Some(stamp), 0.),
                "tracks" => (Some(stamp), 2.),
                _ => (None, 0.),
            };
            let time = 15. + age;
            let rear = pose == "back";
            let yaw = if rear {
                std::f32::consts::FRAC_PI_2
            } else {
                -std::f32::consts::FRAC_PI_2
            };
            let scene = SceneData {
                time,
                delta_time: 1. / 10.,
                tick: idx,
                receipt,
                body: Some(body),
                gamma: 1.,
                exposure: 1.,
                ambiance: 0.5,
                mouse_smoothing: false,
            };
            let base = Vec3::new(512., 512., 200.);
            desk.pose(r, base, &scene, Some(&kit), yaw);
            let (look, distance) = framing(Some(body), rear, if age > 0. { 1. } else { 0. });
            let pitch: f32 = if rear { 0.21 } else { 0.10 };
            let eye = look + Vec3::new(-yaw.sin() * pitch.cos(), 0., pitch.sin()) * distance;
            let view = Mat4::look_at_rh(eye, look, Vec3::unit_z());
            let proj = perspective_rh_zo_general(
                1.1,
                size.x as f32 / size.y as f32,
                1. / FAR_PLANE,
                1. / NEAR_PLANE,
            );
            r.update_clouds_locals(CloudsLocals::new(proj.inverted(), view.inverted()));
            r.update_postprocess_locals(PostProcessLocals::new(proj.inverted(), view.inverted()));
            r.update_consts(&mut data.globals, &[Globals::new(
                view,
                proj,
                eye,
                base,
                0.,
                1.,
                Vec2::new(100., 230.),
                11. * 3600.,
                time,
                0.,
                size.as_(),
                r.internal_resolution().as_(),
                Vec2::new(0.25, 1.),
                0,
                0,
                0,
                BlockKind::Air,
                None,
                scene.gamma,
                scene.desk_exposure(),
                (Vec3::zero(), -1000.),
                Vec2::zero(),
                scene.ambiance,
                CameraMode::ThirdPerson,
                250.,
                0.,
                1.,
            )]);
            photograph(
                r,
                &bindings,
                &output.join(format!("{origin:?}-{pose}.png")),
                |r| {
                    let mut frame = r.start_recording_frame(&bindings).unwrap().unwrap();
                    frame.clear_shadows();
                    {
                        let mut pass = frame.first_pass().unwrap();
                        desk.draw(&mut pass, idx, Some(body), Some(&kit));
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
            idx += 1;
        }
    }
}
