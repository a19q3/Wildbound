//! Build the read-only verification plan from the very same voxel edits
//! used by regeneration, including every tree cell on both sides of the seam.
use common::{
    orun::{
        self,
        jug::{Jug, RESERVE, ROWS},
    },
    terrain::{Block, CoordinateConversions},
};
use common_net::msg::orun::{Check, Layer};
use vek::Vec2;
use world::orun::{arch, terrace, tree_voxels, water};

pub(super) fn build() -> Vec<Check> {
    let mut checks = Vec::new();
    let tree = orun::world(orun::TREE);
    for key in [tree, tree + Vec2::unit_y()].map(|p| p.wpos_to_cpos()) {
        checks.push(Check::build(
            key,
            Layer::Orchard,
            [false, true].map(|felled| {
                let mut cells = Vec::new();
                tree_voxels(|p, b| {
                    if p.xy().wpos_to_cpos() == key {
                        cells.push((p, if felled { Block::empty() } else { b }));
                    }
                });
                cells
            }),
        ));
    }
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
    assert!(common_net::msg::orun::valid_plan(&checks));
    checks
}
