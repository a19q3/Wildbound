//! Wild companions on the east landing. Read the same committed joint
//! in the room and the capture harness. Animation never advances the flow.
use super::*;
use common::orun::{
    self,
    sill::{Seal, Siphon},
};
use common_net::msg::orun::pump::Joint;
use serde::Deserialize;

/// A warning earned by effective public work. All observers use the
/// current load and water connection, even before another danger pulse.
pub(crate) fn spring_call(j: Joint) -> bool {
    j.restoration.lessons.count() > 0 && j.restoration.open.is_none() && j.exposed
        && (!j.rinsed || j.load > orun::sill::LIMIT)
}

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
    track: Option<(f32, [Vec3<f32>; 3])>,
    gait: [f32; 3],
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
        // The two paved columns east of the gallery (346..=347) are
        // outside the editable wall. Each animal keeps its own lane.
        let come = [
            joint.bank.siphon != Siphon::Empty
                || (joint.exposed && joint.rinsed && joint.wash().vent > 0),
            joint.exposed && !joint.rinsed && joint.mineral >= 2,
            joint.bank.ridge || matches!(joint.bank.seal, Seal::Wet(_) | Seal::Drying),
        ];
        for (i, here) in come.into_iter().enumerate() {
            if !here {
                feet[i].x += [0.85, 0.45, 0.85][i];
            }
        }
        if joint.bank.ridge {
            feet[1] = orun::sill::ridge_target() + Vec3::unit_z() * 0.5;
        }
        feet
    }

    pub fn shadow_feet(&self, joint: Joint) -> [Vec3<f32>; 3] {
        self.track.map_or_else(|| Self::positions(joint), |(_, feet)| feet)
    }

    pub fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.models.iter().filter(|_| self.visible).flatten()
    }

    pub fn update(&mut self, r: &mut Renderer, observation: Option<Joint>, time: f32) {
        self.visible = observation.is_some();
        let Some(j) = observation else {
            self.track = None;
            self.gait = [0.; 3];
            return;
        };
        let mut angles = [0.42, -0.15, -0.36].map(|a| a - std::f32::consts::FRAC_PI_2);
        let mut feet = Self::positions(j);
        self.gait = [0.; 3];
        if let Some((then, last)) = self.track {
            let dt = time - then;
            if (0.0..0.5).contains(&dt) {
                for i in 0..3 {
                    // A raised or removed ridge changes the floor immediately.
                    if feet[i].z != last[i].z {
                        continue;
                    }
                    let dx = feet[i].x - last[i].x;
                    if dx.abs() > 0.001 {
                        let step = 1.25 * dt;
                        feet[i].x = last[i].x + dx.clamp(-step, step);
                        angles[i] = -dx.signum() * std::f32::consts::FRAC_PI_2;
                        self.gait[i] = (time * 15. + i as f32).sin();
                    }
                }
            }
        }
        self.track = Some((time, feet));
        self.pose_at(r, j, time, feet, angles);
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
                let step = sign * self.gait[i];
                bones[2 + side] = root * tr(Vec3::new(0., step * 0.085, step.max(0.) * 0.07));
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
            model.upload(r, pos, root, bones);
        }
        models
    }
}

#[test]
fn work_cues_bring_each_species_to_its_lane() {
    let mut j = Joint { exposed: true, ..Joint::default() };
    let rest = ChannelFigures::positions(j);
    let work = ChannelFigures::landing();
    assert!((0..3).all(|i| rest[i].x > work[i].x));
    j.mineral = 2;
    assert_eq!(ChannelFigures::positions(j), [rest[0], work[1], rest[2]]);
    j.bank.ridge = true;
    assert_eq!(ChannelFigures::positions(j)[2], work[2]);
    j.bank.ridge = false;
    j.rinsed = true;
    j.flex = true;
    assert_eq!(ChannelFigures::positions(j), [work[0], rest[1], rest[2]]);
}

#[test]
fn channel_rigs_load() {
    assert_eq!(compile().map(|(_, parts)| parts.len()), [7; 3]);
}
