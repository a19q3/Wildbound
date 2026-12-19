//! Native figure meshes share one atlas and bone layout. Only the selected
//! vertex range changes. Work, collision and pose time remain authoritative.
use super::*;
use crate::{mesh::greedy::GreedyMesh, render::FigureSpriteAtlasData};
use common::vol::BaseVol;
use std::ops::Range;

pub(super) fn ranges<'a>(
    parts: &'a [Segment],
    offset: Vec3<f32>,
    greedy: &mut GreedyMesh<'a, FigureSpriteAtlasData>,
    mesh: &mut Mesh<TerrainVertex>,
    simplify: bool,
) -> [Range<u32>; 3] {
    let mut level = |scale: f32| {
        let start = mesh.vertices().len() as u32;
        for (bone, segment) in parts.iter().enumerate() {
            let before = mesh.vertices().len();
            if scale < 1. {
                let _ = generate_mesh_base_vol_figure(
                    segment.scaled_by(Vec3::broadcast(scale)),
                    (
                        greedy,
                        mesh,
                        offset * scale,
                        Vec3::one() / scale,
                        bone as u8,
                    ),
                );
            }
            // A thin strap or a small carried part can fall between samples.
            // Keep that part at its native resolution instead of losing a bone.
            if before == mesh.vertices().len() {
                let _ = generate_mesh_base_vol_figure(
                    segment,
                    (greedy, mesh, offset, Vec3::one(), bone as u8),
                );
            }
        }
        start..mesh.vertices().len() as u32
    };
    let full = level(1.);
    if simplify {
        [full, level(0.6), level(0.3)]
    } else {
        [full.clone(), full.clone(), full]
    }
}

#[derive(Clone, Copy)]
pub(crate) struct View {
    eye: Vec3<f32>,
    observer: Vec3<f32>,
    focal: f32,
}

impl View {
    pub(crate) fn new(eye: Vec3<f32>, observer: Vec3<f32>, height: f32, fov: f32) -> Self {
        Self {
            eye,
            observer,
            focal: 0.5 * height / (fov * 0.5).tan(),
        }
    }

    fn level(self, old: usize, pos: Vec3<f32>, height: f32) -> usize {
        let distance = self.eye.distance(pos);
        let pixels = height * self.focal / distance.max(0.1);
        if !pixels.is_finite() || self.observer.distance_squared(pos) <= 36. {
            return 0;
        }
        match old {
            _ if pixels >= 90. => 0,
            0 if pixels >= 72. => 0,
            _ if pixels < 20. => 2,
            2 if pixels < 28. => 2,
            _ => 1,
        }
    }
}

impl Carrier {
    pub(crate) fn select_detail(&mut self, view: View) {
        if let Some((pos, height)) = self.framing {
            self.detail = view.level(self.detail, pos, height);
        }
    }
}

impl Colony {
    pub(crate) fn select_detail(&mut self, view: View) {
        for animal in self.members.iter_mut().flatten() {
            animal.select_detail(view);
        }
    }
}

impl FamilyFigures {
    pub(crate) fn select_detail(&mut self, view: View) {
        for (_, animal) in self.slots.iter_mut().flatten() {
            animal.select_detail(view);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projected_size_has_two_stable_bands_and_protects_the_players_hand() {
        let at = Vec3::new(0., 10., 0.);
        let sample = |old, px: f32| {
            View::new(
                Vec3::zero(),
                Vec3::zero(),
                px * 20.,
                std::f32::consts::FRAC_PI_2,
            )
            .level(old, at, 1.)
        };
        assert_eq!([sample(0, 80.), sample(1, 80.), sample(1, 91.)], [0, 1, 0]);
        assert_eq!(
            [
                sample(1, 24.),
                sample(2, 24.),
                sample(1, 19.),
                sample(2, 29.)
            ],
            [1, 2, 2, 1]
        );
        assert_eq!(
            View::new(Vec3::broadcast(120.), at, 720., 1.).level(2, at, 0.8),
            0
        );
    }

    #[test]
    fn both_carriers_keep_three_ordered_ranges_in_a_single_atlas() {
        for (model, load, grid) in [
            (
                species::registry()
                    .unwrap()
                    .get(species::DEWGULLET)
                    .unwrap()
                    .model
                    .as_str(),
                None,
                species::registry()
                    .unwrap()
                    .get(species::DEWGULLET)
                    .unwrap()
                    .grid,
            ),
            (
                "voxygen.voxel.orun.wedgeknuckle",
                Some("voxygen.voxel.orun.wedge_loads"),
                48,
            ),
        ] {
            let parts = [Some(model), load]
                .into_iter()
                .flatten()
                .flat_map(|name| {
                    let handle = DotVox::load_expect(name);
                    let vox = handle.read();
                    (0..vox.0.models.len())
                        .map(|i| Segment::from_vox_model_index(&vox.0, i, None))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            let mut greedy = FigureModel::make_greedy();
            let mut mesh = Mesh::<TerrainVertex>::new();
            let half = grid as f32 * -0.5;
            let ranges = ranges(
                &parts,
                Vec3::new(half, half, 0.),
                &mut greedy,
                &mut mesh,
                true,
            );
            let (_, extent) = greedy.finalize();
            let counts = ranges.each_ref().map(|r| r.len() / 4);
            println!("{model}: {counts:?} faces, {extent:?} atlas");
            assert!(counts[0] > counts[1] && counts[1] > counts[2] && counts[2] > 0);
            assert_eq!(ranges[0].start, 0);
            assert!(ranges.windows(2).all(|w| w[0].end == w[1].start));
            assert_eq!(ranges[2].end as usize, mesh.vertices().len());
        }
    }
}
