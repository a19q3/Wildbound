//! Three workers share the same committed plot as Pleatwing. A missed
//! render frame cannot punch a hole, collect a drop or change shade.
use super::{
    pollen::{build, hidden},
    *,
};
use common_net::msg::orun::{
    pollen::{Plot, Seed},
    terrace::{HOLES, STRIDE, Spot, Terrace},
};
use std::f32::consts::PI;

#[derive(Default)]
pub(crate) struct Garden {
    workers: Option<[Carrier; 3]>,
    ground: Option<[Carrier; 6]>,
    motion: Option<(f32, f32, f32)>,
}

fn load(r: &mut Renderer) -> [Carrier; 3] {
    [
        build(r, "thimbleroot", 4),
        build(r, "dapplelid", 5),
        build(r, "beadwalker", 10),
    ]
}

fn roots(r: &mut Renderer, m: &mut Carrier, pos: Vec3<f32>, yaw: f32, time: f32, press: f32) {
    let root = Mat4::rotation_z(yaw);
    let tr = Mat4::<f32>::translation_3d;
    let mut b = [hidden(); 16];
    b[0] = root
        * tr(Vec3::new(
            0.,
            0.04 * press,
            0.018 * (time * 3.).sin() - 0.088 * press,
        ));
    b[1] = b[0]
        * tr(Vec3::unit_z() * 0.81)
        * Mat4::rotation_x(-0.26 * press)
        * Mat4::rotation_z(0.19 * (time * 1.85).sin())
        * tr(-Vec3::unit_z() * 0.81);
    b[2] = root * tr(Vec3::new(0., 0.102 * press, 0.13 * press));
    b[3] = root * tr(Vec3::new(0., -0.045 * press, -0.025 * press));
    m.upload(r, pos, root, b);
}

fn hood(r: &mut Renderer, m: &mut Carrier, pos: Vec3<f32>, yaw: f32, time: f32, spread: f32) {
    let root = Mat4::rotation_z(yaw);
    let tr = Mat4::<f32>::translation_3d;
    let mut b = [hidden(); 16];
    b[0] = root;
    b[1] = root
        * tr(Vec3::new(0., 0., 0.015 * (time * 2.75).sin()))
        * Mat4::rotation_z(-0.14 * spread);
    // A two-link petiole swings out while the cap stays level.
    let base = Vec3::new(0., -0.113, 0.58);
    let end = Vec3::<f32>::new(1.6 * spread, 0., 0.61 + 0.09 * spread);
    let lean = end.x.atan2(end.z);
    let bend = (end.magnitude() / 1.77).clamp(0., 1.).acos();
    let elbow = Vec3::new((lean + bend).sin(), 0., (lean + bend).cos()) * 0.885;
    b[2] = root * tr(base) * Mat4::rotation_y(lean + bend) * tr(-base);
    b[3] = root * tr(base + elbow) * Mat4::rotation_y(lean - bend) * tr(-base);
    b[4] = root
        * tr(base + end + Vec3::unit_y() * 0.113)
        * Mat4::rotation_x(0.025 * (time * 2.).sin())
        * tr(-Vec3::unit_z() * 1.18);
    m.upload(r, pos, root, b);
}

fn walker(
    r: &mut Renderer,
    m: &mut Carrier,
    pos: Vec3<f32>,
    yaw: f32,
    time: f32,
    beads: u8,
    beat: f32,
) {
    let root = Mat4::rotation_z(yaw);
    let tr = Mat4::<f32>::translation_3d;
    let mut b = [hidden(); 16];
    b[0] = root * tr(Vec3::unit_z() * (0.02 * (time * 2.4).sin() + 0.043 * beat.abs()));
    b[1] = b[0] * Mat4::rotation_x(-0.19 * beat.abs());
    for i in 0..4 {
        let sign = if i == 0 || i == 3 { 1. } else { -1. };
        let foot = root
            * tr(Vec3::new(
                0.,
                0.08 * beat * sign,
                0.108 * (sign * beat).max(0.),
            ));
        b[2 + i] = foot;
        if i < usize::from(beads) {
            b[6 + i] = foot;
        }
    }
    m.upload(r, pos, root, b);
}

fn trail(i: u8) -> Vec3<f32> { Spot::Basin.feet() - Vec3::unit_x() * (0.95 + f32::from(i) * 1.12) }

fn patrol(t: Terrace) -> (Vec3<f32>, f32, f32) {
    let home = Spot::Basin.feet();
    if !t.walking() {
        return (home, PI - 0.42, 0.);
    }
    let v = f32::from(t.step) / f32::from(STRIDE);
    let other = trail(t.mist - 1);
    let dist = (PI * v).sin();
    (
        home + (other - home) * dist,
        if v < 0.5 { PI / 2. } else { -PI / 2. },
        (v * 8. * PI).sin(),
    )
}

pub(super) fn shadows(t: Terrace) -> impl Iterator<Item = (Vec3<f32>, f32)> {
    [
        (Spot::Track(t.holes).feet(), 0.85),
        (Spot::Hood.feet(), 0.83),
        (patrol(t).0, 0.72),
    ]
    .into_iter()
    .chain(
        t.shade
            .then(|| (Spot::Hood.feet() - Vec3::unit_x() * 1.6, 1.5)),
    )
}

impl Garden {
    pub(super) fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.workers
            .iter()
            .flatten()
            .chain(self.ground.iter().flatten())
    }

    pub(super) fn update(&mut self, r: &mut Renderer, p: Plot, time: f32) {
        let t = p.terrace;
        let target = f32::from(t.holes);
        let spread = if t.shade { 1. } else { 0. };
        let (x, open) = match self.motion {
            Some((last, x, old)) if time > last && time - last < 0.5 => {
                let reach = (time - last) * 1.7;
                (
                    x + (target - x).clamp(-reach, reach),
                    old + (spread - old).clamp(-reach, reach),
                )
            },
            _ => (target, spread),
        };
        self.motion = Some((time, x, open));
        let workers = self.workers.get_or_insert_with(|| load(r));
        let stamp = (PI * x.fract()).sin();
        let pos = Spot::Track(0).feet() - Vec3::unit_x() * x;
        roots(r, &mut workers[0], pos, PI * 0.76, time, stamp);
        hood(
            r,
            &mut workers[1],
            Spot::Hood.feet(),
            PI,
            time,
            open * open * (3. - 2. * open),
        );
        let (pos, yaw, beat) = patrol(t);
        walker(r, &mut workers[2], pos, yaw, time, t.beads, beat);
        let marks = self.ground.get_or_insert_with(|| {
            let mark = build(r, "seedtrack", 6);
            [
                mark.instance(r),
                mark.instance(r),
                mark.instance(r),
                mark.instance(r),
                mark.instance(r),
                mark,
            ]
        });
        for (slot, m) in marks.iter_mut().enumerate() {
            let mut b = [hidden(); 16];
            let i = slot as u8;
            let pos = if i < HOLES {
                if i < t.holes {
                    b[0] = Mat4::identity();
                }
                if i < t.plants
                    && let Some((seed, _)) = p.crop
                {
                    b[1] = Mat4::rotation_y(0.063 * (time * 2. + f32::from(i)).sin());
                    b[if seed == Seed::Honey { 2 } else { 3 }] = b[1];
                }
                Spot::Track(i).feet()
            } else if i == HOLES {
                b[5] = Mat4::identity();
                Spot::Basin.feet()
            } else {
                let drop = i - HOLES - 1;
                if drop < t.mist {
                    b[4] = Mat4::translation_3d(
                        Vec3::unit_z() * (0.04 + 0.03 * (time * 3. + f32::from(drop)).sin()),
                    );
                }
                trail(drop)
            };
            m.upload(r, pos, Mat4::identity(), b);
        }
    }

    #[cfg(test)]
    pub(crate) fn pose(
        &mut self,
        r: &mut Renderer,
        id: &str,
        pos: Vec3<f32>,
        yaw: f32,
        work: bool,
    ) -> &Carrier {
        let workers = self.workers.get_or_insert_with(|| load(r));
        let stroke = if work { 1. } else { 0. };
        match id {
            "004" => {
                roots(r, &mut workers[0], pos, yaw, 1., stroke);
                &workers[0]
            },
            "013" => {
                hood(r, &mut workers[1], pos, yaw, 1., stroke);
                &workers[1]
            },
            "026" => {
                walker(
                    r,
                    &mut workers[2],
                    pos,
                    yaw,
                    1.,
                    if work { 4 } else { 0 },
                    stroke,
                );
                &workers[2]
            },
            _ => unreachable!(),
        }
    }
}
