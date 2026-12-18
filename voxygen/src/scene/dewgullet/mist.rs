//! The same public leg drives the throat, carried light and contact shadow.
use super::*;
use common_net::msg::orun::mist::{BANK, DRINK, ROOT, Site};

pub(super) fn pose(f: Family, time: f32) -> Pose {
    let l = f.lane;
    let (pos, yaw) = l.pose();
    let target = match l.leg {
        BANK..=DRINK => Some(common_net::msg::orun::spring::source()),
        ROOT.. => Some(plant()),
        _ => None,
    };
    let action = match l.leg {
        0 => Home,
        n if n < BANK => Return,
        n if n <= DRINK => Drink,
        n if n < ROOT => Haul,
        _ => Pour,
    };
    Pose {
        pos,
        yaw: if l.leg == 0 {
            1.64 + 0.25 * (time * 0.72).sin()
        } else if let Some(point) = target {
            let delta = point - pos;
            (-delta.x).atan2(delta.y)
        } else {
            yaw
        },
        action,
        pouch: match l.leg {
            n if n < BANK + 15 || n >= ROOT + 30 => 0,
            n if n < DRINK - 15 || n >= ROOT + 15 => 1,
            _ => 2,
        },
        peek: false,
        tuck: 0.,
        sleeping: !f.night || !l.covered && f.keeper.is_none(),
        size: 0.96,
        moving: matches!(action, Haul | Return),
    }
}

pub(super) fn plant() -> Vec3<f32> { nursery::garden() + Vec3::new(-0.14, 1.37, 0.) }

pub(super) fn lamp() -> Vec3<f32> { nursery::garden() + Vec3::new(1.82, -1., 1.09) }

#[derive(Default)]
pub(super) struct Markers {
    slots: [Option<Carrier>; 5],
    mask: u8,
}

impl Markers {
    pub(super) fn clear(&mut self) { self.mask = 0; }

    pub(super) fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.slots.iter().enumerate().filter_map(|(i, a)| {
            if self.mask & (1 << i) == 0 {
                None
            } else {
                a.as_ref()
            }
        })
    }

    pub(super) fn update(
        &mut self,
        r: &mut Renderer,
        f: Family,
        time: f32,
        visible: impl Fn(Vec3<f32>) -> bool,
    ) {
        self.mask = 0;
        let lane = f.lane;
        for (i, (name, site, at, yaw, size)) in [
            (
                "mist_print",
                Site::Pool,
                Site::Pool.feet() + Vec3::unit_z() * 0.012,
                -0.27,
                0.93,
            ),
            (
                "mist_dew",
                Site::Saddle,
                Site::Saddle.feet() + Vec3::unit_z() * 0.012,
                1.34,
                0.93,
            ),
            ("mist_lamp", Site::Lamp, lamp(), 0., 0.52),
            ("mist_pod", Site::Lamp, plant(), 0., 0.61),
            (
                "mist_mat",
                Site::Lamp,
                nursery::garden() + Vec3::new(-0.55, -2.58, 3.77),
                0.,
                1.21,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if (i == 4 && !lane.covered) || !visible(site.feet()) {
                continue;
            }
            self.mask |= 1 << i;
            let part =
                self.slots[i].get_or_insert_with(|| pollen::build(r, name, [1, 1, 2, 7, 1][i]));
            let tr = Mat4::<f32>::translation_3d;
            let mut bones = [Mat4::identity(); 16];
            let root = Mat4::rotation_z(yaw);
            let body = root * Mat4::scaling_3d(Vec3::broadcast(size));
            bones[0] = body;
            bones[1] = match i {
                2 if !lane.covered => {
                    body * tr(Vec3::unit_z() * 0.927) * Mat4::scaling_3d(Vec3::new(1., 1., 0.21))
                },
                3 => {
                    let p = Vec3::unit_z() * 0.76;
                    let scale = if lane.ripe {
                        1.
                    } else if lane.leg >= ROOT {
                        0.25 + 0.75 * f32::from(lane.leg - ROOT)
                            / f32::from(common_net::msg::orun::mist::FINISH - ROOT)
                    } else {
                        0.25
                    };
                    body * tr(p)
                        * Mat4::rotation_y(0.115 * (time * 2.).sin())
                        * Mat4::scaling_3d(Vec3::broadcast(scale))
                        * tr(-p)
                },
                _ => body,
            };
            if i == 3 {
                let toward = (plant() - nursery::garden()).normalized();
                let bill = nursery::garden() + toward * 0.875 + Vec3::unit_z() * 0.49;
                let end = plant() - toward * 0.18 + Vec3::unit_z() * 0.11;
                for (j, drop) in bones[2..7].iter_mut().enumerate() {
                    *drop = if lane.leg >= ROOT + 3 && lane.leg < ROOT + 39 {
                        let t = (time * 3.4 + j as f32 * 0.2).fract();
                        let arc = (end - bill).xy().with_z((end.z - bill.z) * t);
                        tr(bill - at + arc * t) * Mat4::scaling_3d(Vec3::broadcast(0.72))
                    } else {
                        Mat4::scaling_3d(Vec3::broadcast(0.00001))
                    };
                }
            }
            part.upload(r, at, root, bones);
        }
    }
}
