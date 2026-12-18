//! The east trail, night swim and sight all end at the same native bank.
use super::{
    pollen::{build, hidden},
    *,
};
use common_net::msg::orun::spring::{self, Glass, STOPS, SWIM, Survey};
use std::f32::consts::PI;

#[derive(Default)]
pub struct Guides {
    cast: Option<[Carrier; 3]>,
    signs: Vec<Carrier>,
    count: usize,
    display: bool,
    // Smooth only the pose between committed stops.
    stride: Option<(f32, f32)>,
    polished: Option<f32>,
}
fn load(r: &mut Renderer) -> [Carrier; 3] {
    [
        build(r, "sighstep", 6),
        build(r, "moonseam", 7),
        build(r, "palesleeve", 4),
    ]
}
fn tr(v: Vec3<f32>) -> Mat4<f32> { Mat4::translation_3d(v) }
fn tilt(p: Vec3<f32>, m: Mat4<f32>) -> Mat4<f32> { tr(p) * m * tr(-p) }
fn sigh(r: &mut Renderer, m: &mut Carrier, pos: Vec3<f32>, yaw: f32, t: f32, beat: f32) {
    let mut b = [hidden(); 16];
    let root = Mat4::rotation_z(yaw);
    b[0] = root * tr(Vec3::unit_z() * (0.025 * (3. * t).sin() - 0.098 * beat.abs()));
    b[1] = b[0]
        * tilt(
            Vec3::unit_z() * 0.85,
            Mat4::rotation_x(-0.28 * beat.abs()) * Mat4::rotation_z(0.22 * (t * 2.).sin()),
        );
    for (i, dir) in [-1., 1.].into_iter().enumerate() {
        let lift = (beat * dir).max(0.);
        b[i + 4] = root * tr(Vec3::new(0., 0.19 * dir * beat, 0.174 * lift));
        b[i + 2] = b[i + 4]
            * tilt(
                Vec3::unit_z() * 0.1,
                Mat4::scaling_3d(Vec3::new(1., 1., 1. - 0.37 * lift - 0.128 * beat.abs())),
            );
    }
    m.upload(r, pos, root, b);
}
fn moon(r: &mut Renderer, m: &mut Carrier, pos: Vec3<f32>, yaw: f32, t: f32, awake: bool) {
    let mut b = [hidden(); 16];
    let root = Mat4::rotation_z(yaw);
    let beat = if awake { (t * 6.).sin() } else { 0. };
    b[0] = root * tr(Vec3::unit_z() * (0.016 * (t * 3.).sin() + beat * 0.04));
    b[1] = b[0]
        * tilt(
            Vec3::new(0., 0.23, 0.28),
            Mat4::rotation_x(if awake { 0.16 } else { -0.36 }) * Mat4::rotation_z(beat * 0.17),
        );
    b[2] = b[0]
        * tilt(
            Vec3::new(0., -0.24, 0.27),
            Mat4::rotation_z(0.65 * beat + if awake { 0. } else { 1.13 }),
        );
    b[if awake { 3 } else { 6 }] = b[1];
    for (i, dir) in [-1., 1.].into_iter().enumerate() {
        b[4 + i] = b[0] * Mat4::rotation_z(0.56 * dir * beat);
    }
    m.upload(r, pos, root, b);
}
fn pale(r: &mut Renderer, m: &mut Carrier, pos: Vec3<f32>, yaw: f32, t: f32, wipe: f32) {
    let mut b = [hidden(); 16];
    let root = Mat4::rotation_z(yaw);
    b[0] = root * tr(Vec3::unit_z() * 0.017 * (3.4 * t).sin());
    b[1] = b[0]
        * tilt(
            Vec3::unit_z() * 0.8,
            Mat4::rotation_z(0.28 * (t * 2.).sin()),
        );
    for (i, dir) in [-1., 1.].into_iter().enumerate() {
        let p = Vec3::new(dir * 0.36, 0.14, 0.8);
        let wave = 0.27 * (t * 8. + dir).sin();
        b[2 + i] = b[0]
            * tilt(
                p,
                Mat4::rotation_x(wipe * (1.91 + wave))
                    * Mat4::rotation_y(dir * (wipe * 0.44 - 0.11)),
            );
    }
    m.upload(r, pos, root, b);
}

fn swimmer(s: Survey, night: bool) -> Vec3<f32> {
    if !night || s.swim == 0 {
        return spring::shore();
    }
    let v = f32::from(s.swim - 1) / f32::from(SWIM);
    let arc = Vec3::new(-0.48, -0.24, 0.) * (PI * v).sin();
    spring::shore() + (spring::source() - spring::shore()) * v + arc
        - Vec3::unit_z() * (v * 1.5).min(0.19)
}
fn stop(s: Survey) -> f32 { f32::from(STOPS[usize::from(s.stops)]) }
fn animal(step: f32) -> Vec3<f32> {
    let start = spring::track(step as u8);
    let d = step.fract();
    let end = spring::track(step as u8 + 1);
    let rise = (d * PI).sin() * 0.14;
    // Step aside on arrival so the keeper can stand in the survey ring.
    let aside = (step - 17.).clamp(0., 1.);
    start + (end - start) * d + Vec3::unit_z() * rise - Vec3::unit_x() * aside
}
fn sleeve() -> Vec3<f32> { spring::lens() + Vec3::new(0.27, 0.88, 0.) }
impl Guides {
    pub fn lights(s: Survey, night: bool) -> impl Iterator<Item = crate::render::Light> {
        night
            .then(|| {
                crate::render::Light::new(
                    swimmer(s, true) + Vec3::new(-0.53, 0.58, 1.22),
                    Rgb::new(0.45, 0.9, 1.),
                    6.1,
                )
            })
            .into_iter()
    }

    pub fn shadows(s: Survey, night: bool) -> impl Iterator<Item = (Vec3<f32>, f32)> {
        [
            (animal(stop(s)), 0.83),
            (swimmer(s, night), 0.85),
            (sleeve(), 0.82),
            (spring::lens(), 0.65),
        ]
        .into_iter()
    }

    pub fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.cast
            .iter()
            .flatten()
            .chain(self.signs.iter().take(self.count))
            .filter(|_| self.display)
    }

    pub fn update(&mut self, r: &mut Renderer, reading: Option<(Survey, bool)>, t: f32) {
        self.display = reading.is_some();
        let Some((s, night)) = reading else {
            self.stride = None;
            self.polished = None;
            return;
        };
        let figs = self.cast.get_or_insert_with(|| load(r));
        let target = stop(s);
        let step = match self.stride {
            Some((last, prev)) if t > last && t - last < 0.5 && prev <= target => {
                (prev + 4.2 * (t - last)).min(target)
            },
            _ => target,
        };
        self.stride = Some((t, step));
        sigh(
            r,
            &mut figs[0],
            animal(step),
            PI * 0.62,
            t,
            (step * PI).sin(),
        );
        moon(
            r,
            &mut figs[1],
            swimmer(s, night),
            if night && s.swim > 0 { 0.67 } else { PI * 0.64 },
            t,
            night,
        );
        let wipe = if s.glass == Glass::Fog {
            self.polished = None;
            0.
        } else {
            let since = t - *self.polished.get_or_insert(t);
            if s.glass == Glass::Aligned {
                0.
            } else {
                (1.7 - since).clamp(0., 1.)
            }
        };
        pale(r, &mut figs[2], sleeve(), 2.82, t, wipe);
        self.count = 0;
        let mut mark = |p, root, b: [Mat4<f32>; 16]| {
            if self.count == self.signs.len() {
                let instance = if let Some(first) = self.signs.first() {
                    first.instance(r)
                } else {
                    build(r, "surveyglass", 7)
                };
                self.signs.push(instance);
            }
            self.signs[self.count].upload(r, p, root, b);
            self.count += 1;
        };
        let id = Mat4::identity();
        let mut b = [hidden(); 16];
        let aim = Mat4::rotation_z(1.3);
        b[0] = aim;
        b[if s.glass == Glass::Fog { 1 } else { 2 }] = aim;
        mark(spring::lens(), aim, b);
        let mut single = |part: usize, p, root| {
            let mut b = [hidden(); 16];
            b[part] = root;
            mark(p, root, b);
        };
        for &i in &STOPS[..usize::from(s.stops)] {
            single(3, spring::track(i), Mat4::rotation_z(PI / 2.));
        }
        if s.glass != Glass::Fog {
            single(4, spring::sight(), id);
        }
        if s.glass == Glass::Aligned {
            for k in 1..16 {
                single(5, spring::bearing(k as f32 / 16.), aim);
            }
        }
        if s.clues() > 0 {
            single(4, spring::bank(), id);
        }
        if s.charted {
            single(
                6,
                spring::bank() + Vec3::unit_x() * 0.64,
                Mat4::rotation_z(0.17 * (t * 2.4).sin()),
            );
        }
    }

    #[cfg(test)]
    pub(crate) fn pose(
        &mut self,
        r: &mut Renderer,
        id: &str,
        p: Vec3<f32>,
        yaw: f32,
        work: bool,
    ) -> &Carrier {
        let figs = self.cast.get_or_insert_with(|| load(r));
        let stroke = if work { 1. } else { 0. };
        match id {
            "022" => {
                sigh(r, &mut figs[0], p, yaw, 1.85, stroke);
                &figs[0]
            },
            "033" => {
                moon(r, &mut figs[1], p, yaw, 1.33, work);
                &figs[1]
            },
            "034" => {
                pale(r, &mut figs[2], p, yaw, 1.7, stroke);
                &figs[2]
            },
            _ => unreachable!(),
        }
    }
}
