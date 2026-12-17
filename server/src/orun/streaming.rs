//! Exercise the same terrain encoder and copy-on-write grid as a room, with
//! old payloads still in flight when the harvest or gate change is committed.
use super::{clear_cut, district, orun};
use crate::chunk_serialize::{ChunkSource, Delivery};
use common::{
    terrain::{Block, CoordinateConversions, MapSizeLg, TerrainChunk, TerrainGrid},
    vol::{ReadVol, WriteVol},
};
use common_net::msg::SerializedTerrainChunk;
use district::{Overlay, water};
use std::sync::Arc;
use vek::{Vec2, Vec3};

fn grid() -> TerrainGrid {
    TerrainGrid::new(
        MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
        Arc::new(TerrainChunk::water(0)),
    )
    .unwrap()
}

fn encode(
    grid: &TerrainGrid,
    key: Vec2<i32>,
    lossy: bool,
) -> (ChunkSource, SerializedTerrainChunk) {
    let chunk = grid.get_key_arc_real(key).unwrap();
    (
        ChunkSource::new(key, chunk),
        SerializedTerrainChunk::via_heuristic(chunk, lossy),
    )
}

#[test]
fn a_delayed_chunk_cannot_restore_either_half_of_the_tree() {
    for lossy in [true, false] {
        let mut live = grid();
        let mut peer = grid();
        let tree = orun::world(orun::TREE);
        let keys = [tree, tree + Vec2::unit_y()].map(|p| p.wpos_to_cpos());
        for key in keys {
            live.insert(
                key,
                Arc::new(district::generate(key, Overlay::default()).unwrap()),
            );
        }
        let eye = orun::trunk() - Vec3::unit_y() * 3.;
        assert!(clear_cut(&live, eye, orun::trunk() - eye));
        let pending = keys.map(|key| {
            let (source, old) = encode(&live, key, lossy);
            assert_eq!(source.delivery(&live), Delivery::Current);
            peer.insert(key, Arc::new(old.to_chunk().unwrap()));
            source
        });
        assert_eq!(
            district::crossing(false, |p| peer.get(p).ok().copied()),
            Some(31_796)
        );
        district::tree_voxels(|p, _| {
            live.set(p, Block::empty()).unwrap();
            peer.set(p, Block::empty()).unwrap();
        });
        for (source, key) in pending.into_iter().zip(keys) {
            assert_eq!(source.delivery(&live), Delivery::Refresh(key));
            let (fresh, msg) = encode(&live, key, lossy);
            assert_eq!(fresh.delivery(&live), Delivery::Current);
            peer.insert(key, Arc::new(msg.to_chunk().unwrap()));
            live.remove(key);
            assert_eq!(fresh.delivery(&live), Delivery::Unloaded);
            let mut regenerated = district::generate(key, Overlay::default()).unwrap();
            district::restore(key, &mut regenerated, Overlay {
                felled: true,
                ..Overlay::default()
            });
            live.insert(key, Arc::new(regenerated));
            assert_eq!(fresh.delivery(&live), Delivery::Refresh(key));
        }
        for terrain in [&peer, &live] {
            district::tree_voxels(|p, _| assert!(!terrain.get(p).unwrap().is_solid()));
            assert_eq!(
                district::crossing(true, |p| terrain.get(p).ok().copied()),
                Some(26_000)
            );
        }
    }
}

#[test]
fn concurrent_gate_encodes_are_invalidated_on_both_transitions() {
    let mut live = grid();
    for &key in water::keys() {
        live.insert(
            key,
            Arc::new(district::generate(key, Overlay::default()).unwrap()),
        );
        for open in [true, false] {
            // Keep the worker's strong reference alive during the edit as well.
            let worker = Arc::clone(live.get_key_arc_real(key).unwrap());
            let pending = ChunkSource::new(key, &worker);
            for (p, b) in water::updates(key, open) {
                live.set(p, b).unwrap();
            }
            assert_eq!(pending.delivery(&live), Delivery::Refresh(key));
            let (fresh, msg) = encode(&live, key, false);
            assert_eq!(fresh.delivery(&live), Delivery::Current);
            let peer = msg.to_chunk().unwrap();
            let origin = key.cpos_to_wpos().with_z(0);
            for (p, b) in water::updates(key, open) {
                assert_eq!(*peer.get(p - origin).unwrap(), b);
            }
        }
    }
}

#[test]
fn arch_checks_both_landings_and_replaces_late_chunks() {
    use district::arch;
    let key = arch::key();
    let center = orun::feet(orun::PLANK);
    let from_east = center + Vec3::new(2., 1., 1.);
    let from_west = center + Vec3::new(-2., 1., 2.);
    assert!(!super::on_plank(from_west - Vec3::unit_z()));
    for pos in orun::plank_cells() {
        let foot = pos.as_::<f32>() + Vec3::new(0.5, 0.5, 0.);
        assert!(super::on_plank(foot));
        assert!(super::on_plank(foot + Vec3::unit_z() * (6. / 11.)));
    }
    for lossy in [true, false] {
        let mut live = grid();
        let mut peer = grid();
        let mut saved = district::generate(key, Overlay::default()).unwrap();
        live.insert(key, Arc::new(saved.clone()));
        for fitted in [true, false] {
            // The pier south of the approach must block interaction.
            assert!(!super::clear_plank(
                &live,
                from_west - Vec3::unit_y() * 2.,
                !fitted,
                fitted
            ));
            for eye in [from_east, from_west] {
                assert!(
                    super::clear_plank(&live, eye, !fitted, fitted),
                    "eye={eye:?} fitted={fitted}"
                );
            }
            let (old, _) = encode(&live, key, lossy);
            for (pos, b) in arch::updates(fitted) {
                live.set(pos, b).unwrap();
            }
            assert_eq!(old.delivery(&live), Delivery::Refresh(key));
            let (_, fresh) = encode(&live, key, lossy);
            peer.insert(key, Arc::new(fresh.to_chunk().unwrap()));
            assert!(arch::matches(fitted, |p| peer.get(p).ok().copied()));
            district::restore(key, &mut saved, Overlay {
                planked: fitted,
                ..Overlay::default()
            });
            assert!(arch::matches(fitted, |p| saved
                .get(p - key.cpos_to_wpos().with_z(0))
                .ok()
                .copied()));
        }
        let p = orun::plank_cells()[0];
        let support = p - Vec3::unit_z();
        let rock = *live.get(support).unwrap();
        for (cell, replace) in [
            (support, Block::empty()),
            (p + Vec3::unit_z() * 3, rock),
            (p + Vec3::unit_x() - Vec3::unit_z(), Block::empty()),
            (orun::plank_cells()[1] + Vec3::unit_z(), rock),
        ] {
            let original = *live.get(cell).unwrap();
            live.set(cell, replace).unwrap();
            assert!(!super::clear_plank(&live, from_east, false, true));
            live.set(cell, original).unwrap();
        }
    }
}

#[test]
fn hand_watering_preserves_the_bank_and_survives_chunk_replacement() {
    use district::terrace;
    use orun::{Intent, jug};
    let [home, _, pool, ..] = orun::SITES.map(|s| orun::feet(s.1) + Vec3::unit_z());
    for lossy in [false, true] {
        let mut live = grid();
        let mut peer = grid();
        let mut overlay = Overlay::default();
        for key in terrace::keys() {
            live.insert(key, Arc::new(district::generate(key, overlay).unwrap()));
        }
        let inlet = water::native(jug::POOL) - Vec3::unit_z();
        let source = *live.get(inlet).unwrap();
        live.set(inlet, Block::empty()).unwrap();
        assert!(!super::carry::reachable(&live, pool, true, overlay.jug));
        live.set(inlet, source).unwrap();
        let front = water::native(jug::BED) - Vec3::unit_x();
        let lip = *live.get(water::native(jug::BED)).unwrap();
        live.set(front, lip).unwrap();
        assert!(!super::carry::reachable(&live, home, false, overlay.jug));
        live.set(front, Block::empty()).unwrap();
        for action in [
            Intent::DrawWater,
            Intent::Spill,
            Intent::WaterHerbs,
            Intent::DrawWater,
            Intent::WaterHerbs,
        ] {
            let key = match action {
                Intent::DrawWater => terrace::pool_key(),
                Intent::WaterHerbs => terrace::bed_key(),
                _ => district::arch::key(),
            };
            let (pending, _) = encode(&live, key, lossy);
            let mut old = district::generate(key, overlay).unwrap();
            overlay.jug = overlay.jug.change(action).unwrap().0;
            for (p, b) in terrace::updates(key, overlay.jug) {
                live.set(p, b).unwrap();
            }
            assert_eq!(pending.delivery(&live), Delivery::Refresh(key));
            let (_, encoded) = encode(&live, key, lossy);
            peer.insert(key, Arc::new(encoded.to_chunk().unwrap()));
            district::restore(key, &mut old, overlay);
            let regenerated = district::generate(key, overlay).unwrap();
            for (p, b) in terrace::updates(key, overlay.jug) {
                let local = p - key.cpos_to_wpos().with_z(0);
                assert_eq!(old.get(local).ok(), Some(&b));
                assert_eq!(regenerated.get(local).ok(), Some(&b));
                // Lossy terrain may quantize soil. Collision and plant
                // identity have to agree independently of the RGB value.
                let other = peer.get(p).unwrap();
                assert_eq!(
                    (other.kind(), other.get_sprite()),
                    (b.kind(), b.get_sprite())
                );
            }
            assert!(super::carry::reachable(&live, pool, true, overlay.jug));
            assert!(super::carry::reachable(&live, home, false, overlay.jug));
            assert!(district::arch::matches(false, |p| live
                .get(p)
                .ok()
                .copied()));
            assert_eq!(*live.get(inlet).unwrap(), source);
        }
    }
}
