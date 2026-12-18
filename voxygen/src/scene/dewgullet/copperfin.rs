//! Local animation only. A school follows the room's chosen gate and
//! appears upstream during the next flood while the reed channel runs.
use super::*;
use common_net::msg::orun::voyage::{self, Branch, Chart, Intake, Port};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Run {
    Mouth,
    Canal,
}

impl Run {
    pub fn current(chart: &Chart, ms: i64) -> Option<Self> {
        let trip = chart.passage.as_ref()?;
        if chart.port != Port::Pelagos || ms >= trip.closes() {
            return None;
        }
        if chart.intake() == Intake::Set(Branch::Fish) {
            return Some(Self::Mouth);
        }
        (chart.fish_run(trip.encounter) && chart.flowing(ms)).then_some(Self::Canal)
    }

    pub fn centre(self) -> Vec3<f32> {
        match self {
            Self::Mouth => voyage::delta(12, 3) - Vec3::unit_z(),
            Self::Canal => voyage::delta(13, 22) + Vec3::unit_y() * 0.5,
        }
    }

    fn stroke(self, slot: usize, seconds: f32) -> (Vec3<f32>, Vec3<f32>) {
        // A closed circuit through the restored water. Stagger the turns
        // so that only one fish breaks the surface at a time.
        let i = slot as f32;
        let period = if self == Self::Mouth { 4.8 } else { 15. };
        let t = (seconds + period * (i / 4. - 0.38)).rem_euclid(period);
        let speed = TAU / period;
        // Breach on the walkway side of the falling water.
        let angle = speed * t + if self == Self::Mouth { 1.13 } else { 0. };
        let (s, c) = angle.sin_cos();
        let (p, v) = match self {
            Self::Mouth => (
                Vec3::new(0.77 * c, 2.23 * s, 0.),
                Vec3::new(-0.77 * s, 2.23 * c, 0.),
            ),
            Self::Canal => (
                Vec3::new(11.8 * s, 0.54 * c, 0.),
                Vec3::new(11.8 * c, -0.54 * s, 0.),
            ),
        };
        let dt = if t > period * 0.5 { t - period } else { t };
        let depth = -0.29 + 0.047 * (t * speed * 4. + i).sin();
        let leap = 0.86 - 0.08 * i - 4.905 * dt * dt;
        let vz = if leap > depth { -9.81 * dt } else { 0. };
        (
            self.centre() + p + Vec3::unit_z() * leap.max(depth),
            v * speed + Vec3::unit_z() * vz,
        )
    }
}

#[derive(Default)]
pub struct Copperfin {
    fish: Option<[Carrier; 4]>,
    visible: bool,
}

impl Copperfin {
    pub fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.fish.iter().flatten().filter(|_| self.visible)
    }

    pub fn update(&mut self, r: &mut Renderer, run: Option<Run>, time: f32) {
        self.visible = run.is_some();
        let Some(run) = run else { return };
        let school = self.fish.get_or_insert_with(|| {
            let first = pollen::build(r, "copperfin", 5);
            [
                first.instance(r),
                first.instance(r),
                first.instance(r),
                first,
            ]
        });
        for (slot, animal) in school.iter_mut().enumerate() {
            let (pos, v) = run.stroke(slot, time);
            let phase = time * 19. + slot as f32 * 1.71;
            let scale = 0.71 - slot as f32 * 0.069;
            let tr = Mat4::<f32>::translation_3d;
            let spine = Vec3::unit_z() * 0.47;
            let yaw = (-v.x).atan2(v.y);
            let body = Mat4::rotation_z(yaw + 0.057 * phase.sin())
                * Mat4::rotation_x(v.z.atan2(v.xy().magnitude()))
                * Mat4::scaling_3d(Vec3::broadcast(scale))
                * tr(-spine);
            let mut bones = [Mat4::identity(); 16];
            bones[0] = body;
            for (i, y) in [-0.36, -0.61].into_iter().enumerate() {
                let p = spine + Vec3::unit_y() * y;
                let curl = 0.44 * (phase - 0.83 * (i + 1) as f32).sin();
                bones[i + 1] = bones[i] * tr(p) * Mat4::rotation_z(curl) * tr(-p);
            }
            for (k, side) in [-1., 1.].into_iter().enumerate() {
                let p = Vec3::new(0.17 * side, 0.16, 0.405);
                bones[k + 3] =
                    body * tr(p) * Mat4::rotation_y(side * 0.48 * (phase * 0.56).cos()) * tr(-p);
            }
            animal.upload(r, pos, Mat4::rotation_z(yaw), bones);
        }
    }
}

#[test]
fn a_school_stays_in_the_selected_channel() {
    use common::{terrain::CoordinateConversions, vol::ReadVol};
    for run in [Run::Mouth, Run::Canal] {
        let mut chunks = std::collections::HashMap::new();
        let mut clear = |p: Vec3<f32>| {
            let q = p.map(|v| v.floor() as i32);
            let key = q.xy().wpos_to_cpos();
            let chunk = chunks.entry(key).or_insert_with(|| {
                let mut chunk = world::pelagos::generate(key);
                if run == Run::Mouth {
                    world::pelagos::restore_intake(key, &mut chunk, Intake::Set(Branch::Fish));
                } else {
                    world::pelagos::restore(key, &mut chunk, true, false);
                }
                chunk
            });
            let b = chunk.get(q - key.cpos_to_wpos().with_z(0)).unwrap();
            assert!(!b.is_solid(), "{run:?} fish hit {q:?} at {p:?}");
        };
        let mut breaches = 0;
        for tick in 0..900 {
            let mut air = 0;
            for i in 0..4 {
                let (p, v) = run.stroke(i, tick as f32 / 60.);
                let d = p - run.centre();
                let size = 0.71 - i as f32 * 0.069;
                let heading = v.normalized() * size;
                let side = Vec3::new(-v.y, v.x, 0.).normalized() * size;
                clear(p);
                clear(p + heading * 0.82);
                clear(p - heading * 0.95);
                clear(p - side * 0.46);
                clear(p + side * 0.46);
                assert!(v.xy().magnitude() > 0.1);
                assert!((-0.35..0.88).contains(&d.z));
                if d.z > 0. {
                    air += 1;
                }
                let (x, y) = if run == Run::Mouth {
                    (0.8, 2.25)
                } else {
                    (11.81, 0.56)
                };
                assert!(d.x.abs() <= x && d.y.abs() <= y);
            }
            assert!(air <= 1);
            breaches += air;
        }
        assert!(breaches > 0);
    }
}

#[test]
fn sighting_moves_only_after_a_successful_fish_passage() {
    use common::uuid::Uuid;
    use voyage::{Passage, Sounding, Yield};
    let id = Uuid::new_v4();
    let mut c = Chart {
        port: Port::Pelagos,
        first_landing: Some(1),
        passage: Some(Passage {
            id,
            encounter: 3,
            opens: 0,
            flooded: false,
            packages: [[0; 32], voyage::package()],
            crew: Vec::new(),
            span: None,
            deck: None,
        }),
        ..Default::default()
    };
    assert_eq!(Run::current(&c, 1), None);
    c.sounding = Some(Sounding {
        voyage: id,
        encounter: 3,
        keeper: id,
        active_ms: 1,
        branch: Branch::Draw,
        result: Yield::Aboard,
    });
    assert_eq!(Run::current(&c, 1), None);
    c.sounding.as_mut().unwrap().branch = Branch::Fish;
    assert_eq!(Run::current(&c, 1), Some(Run::Mouth));
    assert_eq!(Run::current(&c, voyage::CONTACT), None);
    c.port = Port::Orun;
    assert_eq!(Run::current(&c, 1), None);
    c.port = Port::Pelagos;
    c.passage.as_mut().unwrap().encounter = 4;
    c.passage.as_mut().unwrap().flooded = true;
    c.latch_until = Some(100);
    c.sounding.as_mut().unwrap().result = Yield::Lost;
    assert_eq!(Run::current(&c, 99), None);
    c.sounding.as_mut().unwrap().result = Yield::Shoal;
    assert_eq!(Run::current(&c, 99), Some(Run::Canal));
    assert_eq!(Run::current(&c, 100), None);
}
