//! Wild companions on the east landing. Read the same committed joint
//! in the room and the capture harness. Animation never advances the flow.
use super::*;
use common::orun::{
    self,
    sill::{Seal, Siphon},
};
use common_net::msg::orun::pump::Joint;
use serde::Deserialize;

const MANIFEST: &str = include_str!("../../../../assets/common/orun/channel.json");
const ROLES: [(u8, &str, &str, &str); 3] = [
    (5, "spoutail", "prime", "crook"),
    (7, "rillcomb", "rake", "comb"),
    (8, "claypalm", "press", "clay"),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pack {
    version: u8,
    habitat: String,
    species: [Study; 3],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Study {
    id: String,
    guide: u8,
    model: String,
    grid: u32,
    bones: [String; 7],
    work: String,
}

fn compile() -> [(species::Id, Vec<Segment>); 3] {
    let pack: Pack = serde_json::from_str(MANIFEST).expect("Spring Cut manifest");
    assert_eq!(pack.version, 1);
    assert_eq!(pack.habitat, orun::gallery::ID);
    std::array::from_fn(|i| {
        let (guide, name, action, tool) = ROLES[i];
        let s = &pack.species[i];
        assert_eq!((s.guide, s.work.as_str(), s.grid), (guide, action, 48));
        assert_eq!(s.id, format!("wildbound:{name}"));
        assert_eq!(s.model, format!("voxygen.voxel.orun.{name}"));
        assert_eq!(s.bones, [
            "trunk", "mask", "foot_l", "foot_r", "arm_l", "arm_r", tool
        ]);
        let asset = DotVox::load_expect(&s.model);
        let vox = asset.read();
        assert_eq!(vox.0.models.len(), s.bones.len());
        let parts = vox
            .0
            .models
            .iter()
            .enumerate()
            .map(|(index, m)| {
                assert_eq!([m.size.x, m.size.y, m.size.z], [s.grid; 3]);
                assert!(!m.voxels.is_empty());
                assert!(m.voxels.iter().all(|v| v.i >= 22));
                Segment::from_vox_model_index(&vox.0, index, None)
            })
            .collect();
        (s.id.parse().expect("species id"), parts)
    })
}

#[derive(Default)]
pub struct ChannelFigures {
    models: Option<[Carrier; 3]>,
    visible: bool,
}

impl ChannelFigures {
    pub fn landing() -> [Vec3<f32>; 3] {
        let centre = orun::feet(Vec3::new(346, 246, 42));
        [
            centre + Vec3::new(0.27, 1.76, 0.),
            centre + Vec3::new(0.51, 0., 0.),
            centre + Vec3::new(0.25, -1.66, 0.),
        ]
    }

    pub fn positions(joint: Joint) -> [Vec3<f32>; 3] {
        let mut feet = Self::landing();
        if joint.bank.ridge {
            feet[1] = orun::sill::ridge_target() + Vec3::unit_z() * 0.5;
        }
        feet
    }

    pub fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.models.iter().filter(|_| self.visible).flatten()
    }

    pub fn update(&mut self, r: &mut Renderer, observation: Option<Joint>, time: f32) {
        self.visible = observation.is_some();
        let Some(j) = observation else { return };
        let angles = [0.42, -0.15, -0.36].map(|a| a - std::f32::consts::FRAC_PI_2);
        self.pose_at(r, j, time, Self::positions(j), angles);
    }

    pub(crate) fn pose_at(
        &mut self, r: &mut Renderer, j: Joint, time: f32,
        feet: [Vec3<f32>; 3], angles: [f32; 3],
    ) -> &[Carrier; 3] {
        let models = self.models.get_or_insert_with(|| {
            compile().map(|(id, parts)| Carrier::from_segments(r, parts, 48, id))
        });
        for (i, (model, pos)) in models.iter_mut().zip(feet).enumerate() {
            let root = Mat4::<f32>::rotation_z(angles[i]);
            let tr = Mat4::<f32>::translation_3d;
            let pivot = |p: Vec3<f32>, m: Mat4<f32>| tr(p) * m * tr(-p);
            let active = match i {
                0 => j.bank.siphon != Siphon::Empty,
                1 => j.bank.ridge,
                _ => matches!(j.bank.seal, Seal::Wet(_) | Seal::Drying),
            };
            let breath = (time * 2.6 + 1.7 * i as f32).sin();
            let stroke = if active {
                0.5 - 0.5 * (time * 5.4).cos()
            } else {
                0.
            };
            let body = root * tr(Vec3::new(0., 0., 0.014 * breath - 0.038 * stroke));
            let head = body
                * pivot(
                    Vec3::new(0., 0.12, [0.59, 0.45, 0.86][i]),
                    Mat4::rotation_z(0.1 * breath)
                        * Mat4::rotation_x(0.05 * breath - 0.11 * stroke),
                );
            let hidden = Mat4::scaling_3d(Vec3::broadcast(0.00001));
            let mut bones = [hidden; 16];
            bones[0] = body;
            bones[1] = head;
            for (side, sign) in [-1., 1.].into_iter().enumerate() {
                bones[2 + side] = root;
                let reach = if i == 2 { stroke } else { 0. };
                bones[4 + side] = body
                    * tr(Vec3::new(-sign * 0.18 * reach, 0.18 * reach, -0.09 * reach))
                    * pivot(
                        Vec3::new(sign * 0.30, 0., 0.44),
                        Mat4::rotation_y(sign * 0.07 * breath),
                    );
            }
            bones[6] = match i {
                0 => {
                    body * pivot(
                        Vec3::new(0., -0.48, 0.48),
                        Mat4::rotation_y(0.16 * breath - 0.48 * stroke)
                            * Mat4::rotation_x(0.15 * stroke),
                    )
                },
                1 => head * tr(Vec3::new(0., 0.125 * stroke, 0.06 * stroke)),
                _ if active => root * tr(Vec3::new(0., 0., 0.22 * (1. - stroke))),
                _ if j.bank.seal == Seal::Set => root * Mat4::scaling_3d(Vec3::new(1.4, 1., 0.33)),
                _ => hidden,
            };
            let scale = Mat4::scaling_3d(Vec3::broadcast(2. / model.grid as f32));
            let data = bones.map(|m| FigureBoneData::new(m * scale, m.map_cols(Vec4::normalized)));
            r.update_consts(&mut model.locals.0, &[FigureLocals::new(
                root,
                Rgb::one(),
                pos,
                Vec2::zero(),
                false,
                1.,
                (Vec3::zero(), 0.),
            )]);
            r.update_consts(&mut model.locals.1, &data);
        }
        models
    }
}

#[test]
fn channel_rigs_load() {
    assert_eq!(compile().map(|(_, parts)| parts.len()), [7; 3]);
}
