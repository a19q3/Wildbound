//! One ledge runner per player can ride on a pack. Both the night glow
//! and the pose come from the same seat. Its trip always wins over a ride.
use super::{Vec3, wild};
use common::uuid::Uuid;

#[derive(Default, Clone, Copy)]
pub(crate) struct Rides([Option<(Vec3<f32>, f32)>; wild::COUNT]);

impl Rides {
    pub(crate) fn gather(
        shoal: wild::Shoal,
        keeper: impl Fn(Uuid) -> Option<(Vec3<f32>, Vec3<f32>, f32)>,
    ) -> Self {
        Self(std::array::from_fn(|i| {
            let r = shoal.roost[i]?;
            if r.settling != 0
                || r.trip != 0
                || shoal.at_wheel(i as u8, true)
                || shoal.roost[..i]
                    .iter()
                    .flatten()
                    .any(|other| other.keeper == r.keeper)
            {
                return None;
            }
            let (feet, forward, height) = keeper(r.keeper)?;
            let perch = wild::perch(i as u8);
            // Stay on the roost throughout the interaction radius. Hop
            // onto the left strap as the keeper leaves the apron.
            let t = ((feet.distance(perch) - 1.75) / 2.25).clamp(0., 1.);
            if t <= 0. {
                return None;
            }
            let left = Vec3::new(-forward.y, forward.x, 0.);
            let strap = feet + (left * 0.193 - forward * 0.118 + Vec3::unit_z() * 0.735) * height;
            let hop = (strap - perch) * t + Vec3::unit_z() * (2.8 * t * (1. - t));
            Some((perch + hop, (-forward.x).atan2(forward.y)))
        }))
    }

    pub(super) fn pose(self, i: usize, r: wild::Runner) -> (Vec3<f32>, f32) {
        self.0[i].unwrap_or_else(|| r.pose(i as u8))
    }
}

#[test]
fn work_and_the_interaction_radius_always_win() {
    let mut s = wild::Shoal::default();
    let rider = wild::Runner {
        id: Uuid::new_v4(),
        keeper: Uuid::new_v4(),
        origin: 3,
        south: false,
        drops: 1,
        full: true,
        trip: 0,
        settling: 0,
    };
    s.roost[0] = Some(rider);
    s.roost[1] = Some(wild::Runner {
        id: Uuid::new_v4(),
        origin: 4,
        ..rider
    });
    let home = wild::perch(0);
    let at = |d| move |_| Some((home + Vec3::unit_x() * d, Vec3::unit_y(), 2.));
    assert_eq!(Rides::gather(s, at(1.35)).pose(0, rider), rider.pose(0));
    let ride = Rides::gather(s, at(8.));
    assert!(ride.0[1].is_none());
    let p = ride.pose(0, rider).0;
    assert!(p.x > home.x + 7. && p.z > home.z + 1.4);
    s.roost[0].as_mut().unwrap().trip = 5;
    assert!(Rides::gather(s, at(8.)).0.iter().all(Option::is_none));
    s.roost[0] = None;
    assert!(Rides::gather(s, at(8.)).0[1].is_some());
    assert!(Rides::gather(s, |_| None).0[1].is_none());
}
