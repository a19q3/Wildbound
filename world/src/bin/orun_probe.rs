//! Native Orun district verifier, using the same blocks as server collision.
use common::{
    orun::{self, SEA, SITES, TREE_ID},
    terrain::{Block, BlockKind, CoordinateConversions, TerrainChunk},
    vol::{ReadVol, WriteVol},
};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use vek::{Rgb, Vec2, Vec3};
use wildbound_world::orun::{self as district, Overlay};

type Grid = HashMap<Vec2<i32>, TerrainChunk>;
fn get(grid: &Grid, p: Vec3<i32>) -> Option<Block> {
    let k = p.xy().wpos_to_cpos();
    grid.get(&k)?
        .get(p - k.cpos_to_wpos().with_z(0))
        .ok()
        .copied()
}
fn set(grid: &mut Grid, p: Vec3<i32>, b: Block) {
    let k = p.xy().wpos_to_cpos();
    grid.get_mut(&k)
        .unwrap()
        .set(p - k.cpos_to_wpos().with_z(0), b)
        .unwrap();
}
fn digest(chunk: &TerrainChunk) -> [u8; 32] {
    let mut h = Sha256::new();
    for z in SEA - 8..SEA + 90 {
        for y in 0..32 {
            for x in 0..32 {
                let b = chunk.get(Vec3::new(x, y, z)).unwrap();
                h.update(b.to_u32().to_le_bytes());
            }
        }
    }
    h.finalize().into()
}
fn main() {
    let min = orun::world(Vec2::new(0, orun::WIDTH - 1)).wpos_to_cpos();
    let keys: Vec<_> = (0..16)
        .flat_map(|y| (0..16).map(move |x| min + Vec2::new(x, y)))
        .collect();
    let initial = Overlay::default();
    let build = |overlay| {
        keys.iter()
            .map(|&k| (k, district::generate(k, overlay).unwrap()))
            .collect::<Grid>()
    };
    let mut grid = build(initial);
    let mut hash = Sha256::new();
    hash.update(orun::SEED.to_le_bytes());
    hash.update(orun::VERSION.to_le_bytes());
    hash.update(TREE_ID);
    for &key in keys.iter().rev() {
        let d = digest(&grid[&key]);
        assert_eq!(
            d,
            digest(&district::generate(key, initial).unwrap()),
            "request order {key}"
        );
        hash.update(d);
    }
    println!(
        "seed={} chunks={} order=forward+reverse sha256={}",
        orun::SEED,
        keys.len(),
        hash.finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let blocked = district::crossing(false, |p| get(&grid, p)).expect("orchard detour");
    let mut changed = 0;
    let cleared = Overlay {
        felled: true,
        ..initial
    };
    for (&key, c) in &mut grid {
        if district::at_tree(key) {
            let before = digest(c);
            district::restore(key, c, cleared);
            assert_ne!(before, digest(c));
            assert_eq!(
                digest(c),
                digest(&district::generate(key, cleared).unwrap())
            );
            changed += 1;
        }
    }
    assert_eq!(changed, 2);
    let open = district::crossing(true, |p| get(&grid, p)).unwrap();
    assert!(blocked > open && open == 26000);
    println!("tree={TREE_ID} chunks={changed} detour_mm={blocked} open_mm={open}");
    for stairs in [false, true] {
        for diverted in [false, true] {
            let ov = Overlay {
                stairs,
                diverted,
                ..initial
            };
            let mut grid = build(ov);
            for height in [2, 3] {
                let walk = |a, b| district::route(a, b, ov, height, |p| get(&grid, p));
                // The original northeast bank caught a walking character at
                // this corner even though the route finder could go around it.
                let bank = Vec3::new(269, 315, 23);
                let exit = Vec3::new(270, 314, 24);
                assert_eq!(walk(bank, exit), Some(1732), "pool exit {ov:?} h={height}");
                assert_eq!(walk(exit, bank), Some(1732), "pool entry {ov:?} h={height}");
                let mut distances = Vec::new();
                for w in district::PATH.windows(2) {
                    let len = walk(w[0], w[1])
                        .unwrap_or_else(|| panic!("unreachable {w:?} {ov:?} h={height}"));
                    assert_eq!(walk(w[1], w[0]), Some(len));
                    distances.push(len);
                }
                if stairs {
                    assert!(
                        walk(SITES[6].1, district::FORK).unwrap() < distances[7] + distances[1]
                    );
                }
                if diverted {
                    let direct = walk(SITES[3].1, SITES[1].1).unwrap();
                    let via_pool = distances[3] + distances[2];
                    assert!(
                        direct < via_pool,
                        "service cut {direct} mm vs pool {via_pool} mm"
                    );
                }
                println!(
                    "stairs={stairs} diverted={diverted} height={height} \
                     first_circuit_mm={distances:?}"
                );
            }
            let wall = Block::new(BlockKind::Rock, Rgb::new(80, 80, 80));
            for y in 300..=360 {
                for z in SEA..SEA + 50 {
                    set(&mut grid, orun::world(Vec2::new(220, y)).with_z(z), wall);
                }
            }
            assert!(
                district::route(SITES[1].1, SITES[2].1, ov, 2, |p| get(&grid, p)).is_none(),
                "wall across C"
            );
        }
    }
}
