//! Orun travel limits in world blocks. Sampling and rendering continue past
//! the boundary. Only an active keeper uses these limits.
use crate::{
    comp::{Pos, Vel},
    orun,
};
use vek::Vec2;

pub const SIDE: i32 = 2048;
// The catchment sits on a south-west inlet. Retain 160 m of open shore
// on both seaward sides and put the remaining reach on the inland rib.
const SHORE: i32 = 160;
pub const MIN: Vec2<i32> = Vec2::new(
    orun::NORTH_WEST.x - SHORE,
    orun::NORTH_WEST.y + 1 - orun::WIDTH - SHORE,
);

/// Keep the keeper's centre half a block inside. A normal step can still
/// slide along the limit, turn back immediately or fall under gravity.
/// A stale position far outside the chart has no reliable ground height.
pub fn constrain(pos: &mut Pos, vel: &mut Vel) -> bool {
    let low = MIN.as_::<f32>() + 0.5;
    let high = low + (SIDE - 1) as f32;
    if !pos
        .0
        .into_array()
        .into_iter()
        .chain(vel.0.into_array())
        .all(f32::is_finite)
        || (0..2).any(|i| pos.0[i] < low[i] - 8. || pos.0[i] > high[i] + 8.)
    {
        *pos = Pos(orun::feet(orun::SITES[0].1));
        *vel = Vel::zero();
        return true;
    }
    let mut changed = false;
    for i in 0..2 {
        let p = pos.0[i];
        let clamped = p.clamp(low[i], high[i]);
        if p != clamped {
            changed = true;
            pos.0[i] = clamped;
            if (p - clamped) * vel.0[i] > 0. {
                vel.0[i] = 0.;
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use vek::Vec3;

    #[test]
    fn keeper_slides_at_each_outer_edge_and_can_turn_back() {
        assert_eq!(MIN, Vec2::new(864, 864));
        for axis in 0..2 {
            for sign in [-1., 1.] {
                let edge = MIN[axis] as f32 + if sign < 0. { 0.5 } else { SIDE as f32 - 0.5 };
                let mut p = Pos(Vec3::new(1280., 1280., 168.));
                let mut v = Vel(Vec3::new(2., 2., -3.));
                p.0[axis] = edge + sign;
                v.0[axis] = sign * 4.;
                assert!(constrain(&mut p, &mut v));
                assert_eq!((p.0[axis], v.0[axis]), (edge, 0.));
                assert_eq!((p.0[1 - axis], v.0[1 - axis]), (1280., 2.));
                assert_eq!((p.0.z, v.0.z), (168., -3.));
                p.0[axis] += sign;
                v.0[axis] = -sign;
                assert!(constrain(&mut p, &mut v));
                assert_eq!(v.0[axis], -sign);
                assert!(!constrain(&mut p, &mut v));
            }
        }
    }

    #[test]
    fn district_is_open_and_unusable_positions_return_to_pump() {
        for x in [1023., 1024., 1535., 1536.] {
            for y in [1023., 1024., 1535., 1536.] {
                assert!(!constrain(
                    &mut Pos(Vec3::new(x, y, 160.)),
                    &mut Vel::zero()
                ));
            }
        }
        for x in [0., f32::NAN, f32::INFINITY, 8192.] {
            let mut p = Pos(Vec3::new(x, 1182., 0.));
            let mut v = Vel(Vec3::unit_y());
            assert!(constrain(&mut p, &mut v));
            assert_eq!(p.0, orun::feet(orun::SITES[0].1));
            assert_eq!(v, Vel::zero());
        }
    }
}
