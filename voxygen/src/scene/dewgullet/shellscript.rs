//! A single shared crossing. Only the idle sways depend on local time.
use super::*;
use common_net::msg::orun::voyage::{self, Shore, TRAIL_MS};
use std::f32::consts::{FRAC_PI_2, PI};

#[derive(Default)]
pub struct Shellscript {
    animal: Option<Carrier>,
    ink: Option<[Carrier; 7]>,
    banks: Option<[Carrier; 2]>,
    marks: usize,
}

fn crossing(phase: Shore) -> (Vec3<f32>, f32, usize) {
    let t = match phase {
        Shore::West => 0.,
        Shore::Crossing(ms) => (ms as f32 / TRAIL_MS as f32).clamp(0., 1.),
        Shore::East | Shore::Learned => 1.,
    };
    let smooth = |v: f32| {
        let v = v.clamp(0., 1.);
        v * v * (3. - 2. * v)
    };
    // Leave both lips of the deck clear before diving. The optional tread
    // runs one cell north, so the same swim works with either route.
    let edge = t.min(1. - t) * 4.;
    let dive = smooth((edge - 1.14) / 0.49);
    let hop = 0.16 * (PI * smooth(edge / 1.33)).sin();
    let p = voyage::delta(13, 17) + Vec3::new(t * 4., 0., hop - 1.14 * dive);
    let yaw = -FRAC_PI_2 + 1.73 * (1. - smooth(t * 5.)) - 2.10 * smooth(t * 5. - 4.);
    let marks = if t >= 1. { 7 } else { (1.7 + 4. * t) as usize };
    (p, yaw, marks)
}

impl Shellscript {
    pub fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.animal
            .iter()
            .filter(|_| self.marks > 0)
            .chain(self.ink.iter().flatten().take(self.marks))
            .chain(
                self.banks
                    .iter()
                    .flatten()
                    .take(usize::from(self.marks >= 2) + usize::from(self.marks == 7)),
            )
    }

    pub fn update(&mut self, r: &mut Renderer, phase: Option<Shore>, time: f32) {
        let Some(phase) = phase else {
            self.marks = 0;
            return;
        };
        let animal = self
            .animal
            .get_or_insert_with(|| pollen::build(r, "shellscript", 6));
        let ink = self.ink.get_or_insert_with(|| {
            let first = pollen::build(r, "shellscript_ink", 1);
            [
                first.instance(r),
                first.instance(r),
                first.instance(r),
                first.instance(r),
                first.instance(r),
                first.instance(r),
                first,
            ]
        });
        let banks = self.banks.get_or_insert_with(|| {
            let first = pollen::build(r, "shellscript_staff", 1);
            [first.instance(r), first]
        });
        let (mut p, yaw, count) = crossing(phase);
        self.marks = count;
        let swim = p.z < voyage::delta(13, 17).z - 0.8;
        let beat = time * if swim { 8.3 } else { 3.2 };
        if swim {
            p.z += 0.055 * beat.sin();
        }
        let tr = Mat4::<f32>::translation_3d;
        let mut bones = [Mat4::identity(); 16];
        let body = Mat4::rotation_z(yaw + 0.051 * beat.sin())
            * Mat4::scaling_3d(Vec3::new(0.71, 0.71, 0.71 + 0.019 * beat.cos()));
        bones[0] = body;
        let pivot = Vec3::new(0., -0.2, 0.36);
        bones[1] = body * tr(pivot) * Mat4::rotation_x(0.071 * beat.cos()) * tr(-pivot);
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let base = Vec3::new(0.225 * side, 0.534, 0.57);
            bones[2 + i] = body
                * tr(base)
                * Mat4::rotation_y(0.18 * (beat + side).cos())
                * Mat4::rotation_x(0.13 * beat.sin())
                * tr(-base);
            let foot = Vec3::new(0.27 * side, 0.15, 0.232);
            let scoop = if swim { 0.83 } else { 0.19 };
            bones[4 + i] = body
                * tr(foot)
                * Mat4::rotation_y(side * scoop * beat.cos())
                * Mat4::rotation_z(side * scoop * 0.46 * beat.sin())
                * tr(-foot);
        }
        animal.upload(r, p, Mat4::rotation_z(yaw), bones);
        for (bank, x) in banks.iter_mut().zip([0.53, 3.47]) {
            let mut bones = [Mat4::identity(); 16];
            bones[0] = Mat4::scaling_3d(Vec3::broadcast(0.5));
            let at = voyage::delta(13, 17) + Vec3::new(x, 0., -1.);
            bank.upload(r, at, Mat4::identity(), bones);
        }
        for (i, stroke) in ink.iter_mut().take(count).enumerate() {
            let mut at = voyage::delta(12 + i as i32, 17);
            let float = (2..=4).contains(&i);
            at.z += if float {
                -0.965 + 0.013 * (time * 3. - i as f32).cos()
            } else {
                0.014
            };
            let mut bones = [Mat4::identity(); 16];
            let width = if float { 0.46 } else { 0.57 };
            let turn = if i % 2 == 0 { -0.22 } else { 0.27 };
            at.y += turn * 0.19;
            bones[0] = Mat4::rotation_z(turn) * Mat4::scaling_3d(Vec3::new(width, width, 0.72));
            stroke.upload(r, at, Mat4::identity(), bones);
        }
    }
}

#[test]
fn the_ink_lane_clears_both_banks_and_the_temporary_tread() {
    use common::{terrain::CoordinateConversions, vol::ReadVol};
    for walk in [voyage::Walk::Flooded, voyage::Walk::Bridged] {
        let mut chunks = std::collections::HashMap::new();
        let mut last = crossing(Shore::West);
        for ms in (0..=TRAIL_MS).step_by(10) {
            let current = crossing(Shore::Crossing(ms));
            let (p, _, marks) = current;
            assert!(marks >= last.2 && p.distance(last.0) < 0.03);
            for x in [-0.62, 0., 0.62] {
                for y in [-0.46, 0., 0.46] {
                    let q = (p + Vec3::new(x, y, 0.)).map(|v| v.floor() as i32);
                    let key = q.xy().wpos_to_cpos();
                    let chunk = chunks.entry(key).or_insert_with(|| {
                        let mut chunk = world::pelagos::generate(key);
                        world::pelagos::restore_walk(key, &mut chunk, walk);
                        chunk
                    });
                    assert!(
                        !chunk
                            .get(q - key.cpos_to_wpos().with_z(0))
                            .unwrap()
                            .is_solid()
                    );
                }
            }
            last = current;
        }
        assert_eq!(last, crossing(Shore::East));
        assert_eq!(last, crossing(Shore::Learned));
    }
}
