use super::*;
use crate::orun::{Overlay, generate};
use common::{orun, terrain::CoordinateConversions, vol::ReadVol};
use std::collections::HashMap;

#[test]
fn both_crossings_have_continuous_walkable_voxels_and_headroom() {
    let mut chunks = HashMap::new();
    let mut step = |p: Vec2<i32>, h: i32| {
        let world = orun::world(p);
        let key = world.wpos_to_cpos();
        let chunk = chunks.entry(key).or_insert_with(|| {
            generate(key, Overlay {
                planked: true,
                stairs: true,
                ..Overlay::default()
            })
            .unwrap()
        });
        let at = |k| {
            chunk
                .get((world - key.cpos_to_wpos()).with_z(SEA + h + k))
                .unwrap()
                .is_solid()
        };
        assert!(at(-1), "no floor {p:?} at {h}");
        for k in 0..4 {
            assert!(!at(k), "blocked {p:?} at {h}+{k}");
        }
        assert!(vault::passage(p));
        assert!(orun::work::reserved(world.with_z(SEA + h)));
        assert!(crate::orun::audit::public_way(p));
    };
    for y in 139..=334 {
        let (axis, height) = vault::trail(y).unwrap();
        let h = height.round() as i32;
        if let Some((prev, last)) = vault::trail(y - 1) {
            assert!(axis.abs_diff(prev) <= 1 && h.abs_diff(last.round() as i32) <= 1);
            step(Vec2::new(prev, y), h);
        }
        step(Vec2::new(axis, y), h);
    }
    for side in [-1, 1] {
        for x in 0..=29 {
            step(CENTRE + Vec2::new(side * x, 27), FLOOR);
            step(CENTRE + Vec2::new(side * x, 0), FLOOR + brow(x));
            if x > 0 {
                assert!(brow(x).abs_diff(brow(x - 1)) <= 1);
            }
        }
        for x in 28..=30 {
            for y in 0..=27 {
                step(
                    CENTRE + Vec2::new(side * x, y),
                    FLOOR + (brow(29) - y).max(0),
                );
            }
        }
    }
    assert!(chunks.len() >= 10);
}
