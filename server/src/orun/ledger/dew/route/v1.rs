//! Frozen cursor interpretation for pre-routing saves. This path is
//! never selected for a new trip.
use super::{Overlay, Road, district, orun};
use common::{orun::SITES, terrain::CoordinateConversions, vol::ReadVol};
use std::collections::HashMap;
use vek::Vec3;

// Version 1 saved only an index. Reconstruct the old coordinate system
// exactly once on import, before settling any deferred movement.
impl Road {
    pub(super) fn saved_v1(felled: bool) -> Option<Self> {
        let overlay = Overlay {
            felled,
            ..Default::default()
        };
        let chunks = std::cell::RefCell::new(HashMap::new());
        let mut nodes = Vec::new();
        let mut points = Vec::new();
        for pair in [
            Vec3::new(258, 329, 21),
            SITES[2].1,
            Vec3::new(180, 337, 27),
            orun::PLANK,
            Vec3::new(178, 337, 28),
            SITES[1].1,
            district::FORK,
            SITES[0].1,
            Vec3::new(114, 398, 24),
        ]
        .windows(2)
        {
            district::trace_route(
                pair[0],
                pair[1],
                overlay,
                2,
                |p| {
                    let key = p.xy().wpos_to_cpos();
                    let mut chunks = chunks.borrow_mut();
                    let chunk = chunks
                        .entry(key)
                        .or_insert_with(|| district::generate(key, overlay));
                    chunk
                        .as_ref()?
                        .get(p - key.cpos_to_wpos().with_z(0))
                        .ok()
                        .copied()
                },
                Some(&mut nodes),
            )?;
            for &node in &nodes {
                let p = orun::feet(node.into());
                if points.last() != Some(&p) {
                    points.push(p);
                }
            }
        }
        Some(Self(points))
    }
}
