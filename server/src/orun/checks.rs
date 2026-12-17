//! Build the read-only verification plan from the very same voxel edits
//! used by regeneration, including every tree cell on both sides of the seam.
use common::{
    orun::{
        self,
        jug::{Jug, RESERVE, ROWS},
    },
    terrain::{Block, CoordinateConversions},
    vol::ReadVol,
};
use common_net::msg::orun::{Check, Layer};
use std::collections::{HashMap, HashSet};
use vek::{Vec2, Vec3};
use world::orun::{self as district, Overlay, arch, terrace, tree_voxels, water};

/// Include the floor, headroom and both diagonal shoulders sampled by
/// the route solver. The detour and the shortcut share a single footprint
/// so the existing terrain watches can switch digests without a new plan.
fn orchard() -> Vec<Check> {
    let tree = orun::world(orun::TREE);
    let keys = [tree, tree + Vec2::unit_y()].map(|p| p.wpos_to_cpos());
    let mut cells = HashSet::new();
    tree_voxels(|p, _| {
        cells.insert(p);
    });
    let variants = [false, true].map(|felled| {
        let overlay = Overlay {
            felled,
            ..Default::default()
        };
        let chunks = keys.map(|key| district::generate(key, overlay).expect("orchard chunk"));
        let sampled = std::cell::RefCell::new(HashMap::<_, Vec<_>>::new());
        let mut path = Vec::new();
        district::trace_route(
            orun::SITES[0].1,
            district::FORK,
            overlay,
            3,
            |p| {
                let key = p.xy().wpos_to_cpos();
                let idx = keys.iter().position(|&k| k == key)?;
                let b = chunks[idx].get(p - key.cpos_to_wpos().with_z(0)).ok()?;
                sampled.borrow_mut().entry(p.xy()).or_default().push(p);
                Some(*b)
            },
            Some(&mut path),
        )
        .expect("orchard approach must be walkable");
        let sampled = sampled.into_inner();
        let mut include = |xy| cells.extend(sampled[&xy].iter().copied());
        for step in &path {
            include(orun::world(Vec2::new(step[0], step[1])));
        }
        for pair in path.windows(2) {
            let [x, y, _] = pair[0];
            let [u, v, _] = pair[1];
            if x != u && y != v {
                include(orun::world(Vec2::new(x, v)));
                include(orun::world(Vec2::new(u, y)));
            }
        }
        chunks
    });
    keys.into_iter()
        .enumerate()
        .map(|(i, key)| {
            let origin = key.cpos_to_wpos().with_z(0);
            let local: Vec<Vec3<i32>> = cells
                .iter()
                .copied()
                .filter(|p| p.xy().wpos_to_cpos() == key)
                .collect();
            Check::build(
                key,
                Layer::Orchard,
                variants.each_ref().map(|chunks| {
                    local
                        .iter()
                        .map(|&p| (p, *chunks[i].get(p - origin).expect("route cell")))
                        .collect()
                }),
            )
        })
        .collect()
}

pub(super) fn build() -> Vec<Check> {
    let mut checks = orchard();
    for &key in water::keys() {
        checks.push(Check::build(
            key,
            Layer::Spring,
            [false, true].map(|open| water::updates(key, open).collect()),
        ));
    }
    checks.push(Check::build(
        arch::key(),
        Layer::Tread,
        [false, true].map(|fitted| arch::updates(fitted).collect()),
    ));
    checks.push(Check::build(
        terrace::pool_key(),
        Layer::Shallows,
        (0..=RESERVE).map(|left| {
            let drawn = RESERVE - left;
            terrace::updates(terrace::pool_key(), Jug {
                watered: drawn.min(ROWS),
                spilled: (drawn - ROWS).max(0),
                ..Jug::default()
            })
        }),
    ));
    checks.push(Check::build(
        terrace::bed_key(),
        Layer::Herbs,
        (0..=ROWS).map(|watered| {
            terrace::updates(terrace::bed_key(), Jug {
                watered,
                ..Jug::default()
            })
        }),
    ));
    let splash = terrace::updates(arch::key(), Jug {
        spilled: 1,
        ..Jug::default()
    });
    let dry = splash.iter().map(|(p, _)| (*p, Block::empty())).collect();
    checks.push(Check::build(arch::key(), Layer::Splash, [dry, splash]));
    for i in 0..orun::gallery::CELLS {
        let p = orun::gallery::cell(i).unwrap();
        checks.push(Check::build(
            orun::gallery::key(),
            Layer::Gallery(i),
            [false, true].map(|open| vec![(p, district::gallery::block(i, open))]),
        ));
    }
    assert!(common_net::msg::orun::valid_plan(&checks));
    checks
}
