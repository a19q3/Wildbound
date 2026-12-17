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
