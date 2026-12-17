//! The terrain and settlement streams may arrive in either order. Observe
//! native chunks without editing them or retaining them after an unload.
use common::{
    orun::{self, Snapshot},
    terrain::{CoordinateConversions, TerrainChunk, TerrainGrid},
};
use common_net::msg::orun::{Check, Layer, valid_plan};
use std::{
    sync::{Arc, Weak},
    time::{Duration, Instant},
};
use vek::Vec2;

const GRACE: Duration = Duration::from_millis(400);
const RETRY: Duration = Duration::from_secs(3);

struct Watch {
    check: Check,
    chunk: Weak<TerrainChunk>,
    variant: usize,
    retry: Option<Retry>,
}

struct Retry {
    first: Instant,
    next: Instant,
}

impl Watch {
    fn new(check: Check) -> Self {
        Self {
            check,
            chunk: Weak::new(),
            variant: 0,
            retry: None,
        }
    }

    fn observe(&mut self, chunk: Option<&Arc<TerrainChunk>>, state: &Snapshot, now: Instant) {
        let Some(chunk) = chunk else {
            self.chunk = Weak::new();
            self.retry = None;
            return;
        };
        let index = self.check.layer.index(state);
        // VolGrid2d uses Arc::make_mut. Our weak reference is dissociated
        // even on a write to an otherwise uniquely owned chunk.
        if self.variant == index && self.chunk.as_ptr() == Arc::as_ptr(chunk) {
            return;
        }
        if self.check.matches(chunk, index) {
            self.retry = None;
        } else if self.retry.is_none() || self.variant != index {
            self.retry = Some(Retry {
                first: now + GRACE,
                next: now + GRACE,
            });
        }
        self.chunk = Arc::downgrade(chunk);
        self.variant = index;
    }

    fn loaded(&self) -> bool { self.chunk.strong_count() > 0 }

    fn matches(&self, state: &Snapshot) -> bool {
        self.loaded() && self.retry.is_none() && self.variant == self.check.layer.index(state)
    }
}

#[derive(Default)]
pub(crate) struct TerrainSync {
    watches: Vec<Watch>,
    pub(super) refreshing: bool,
    trace: bool,
    visible: Option<Snapshot>,
}

impl TerrainSync {
    pub(crate) fn install(&mut self, checks: Vec<Check>) -> Result<(), crate::Error> {
        if !valid_plan(&checks) {
            return Err(crate::Error::OrunMismatch);
        }
        *self = Self {
            watches: checks.into_iter().map(Watch::new).collect(),
            trace: std::env::var_os("ORUN_TRACE").is_some(),
            ..Self::default()
        };
        Ok(())
    }

    /// Leave missing keys to the streamer. Only request a replacement for
    /// a real, nearby chunk that has remained wrong beyond the grace period.
    pub(crate) fn poll(
        &mut self,
        terrain: &TerrainGrid,
        state: &Snapshot,
        center: Vec2<i32>,
        distance: u32,
        now: Instant,
        available: impl Fn(Vec2<i32>) -> bool,
    ) -> Option<Vec2<i32>> {
        self.refreshing = false;
        let mut candidate = None;
        for w in &mut self.watches {
            let key = w.check.key;
            let nearby = key.distance_squared(center) <= (distance as i32).pow(2);
            let chunk = terrain.get_key_arc_real(key).filter(|_| nearby);
            w.observe(chunk, state, now);
            if let Some(retry) = &w.retry {
                self.refreshing |= retry.first <= now;
                let due = retry.next;
                if due <= now && available(key) && candidate.is_none_or(|(at, _)| due < at) {
                    candidate = Some((due, key));
                }
            }
        }
        let (_, key) = candidate?;
        for w in &mut self.watches {
            if w.check.key == key
                && let Some(retry) = &mut w.retry
            {
                retry.next = now + RETRY;
            }
        }
        if self.trace {
            tracing::info!(?key, revision = state.revision, "orun terrain refresh");
        }
        Some(key)
    }

    pub(super) fn settled(&self, state: &Snapshot) -> bool {
        !self.watches.is_empty() && self.watches.iter().all(|w| !w.loaded() || w.matches(state))
    }

    pub(super) fn ready(&self, layer: Layer, state: &Snapshot) -> bool {
        let board = orun::world(orun::BOARD.xy()).wpos_to_cpos();
        !self.watches.is_empty()
            && self
                .watches
                .iter()
                .filter(|w| w.check.layer == layer)
                .all(|w| {
                    // The spring reaches across the district. The handle must
                    // be present, while distant reaches need not be streamed.
                    (layer == Layer::Spring && w.check.key != board && !w.loaded())
                        || w.matches(state)
                })
    }

    pub(crate) fn trace_orchard(&mut self, state: &Snapshot, host: bool, tick: u64) {
        if !self.trace {
            return;
        }
        let visible = state.route_mm.is_some() && self.ready(Layer::Orchard, state);
        let current = visible.then_some(*state);
        if self.visible != current {
            self.visible = current;
            tracing::info!(tick, host, visible, epoch=state.epoch, revision=state.revision,
                felled=state.felled, logs=state.logs, route_mm=?state.route_mm, "orun client orchard");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::{
        orun::jug::Jug,
        terrain::{Block, MapSizeLg, SpriteKind},
        vol::WriteVol,
    };
    use vek::Vec3;

    fn grid() -> TerrainGrid {
        TerrainGrid::new(
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(0)),
        )
        .unwrap()
    }

    fn snapshot() -> Snapshot {
        Snapshot {
            epoch: 1,
            revision: 0,
            felled: false,
            logs: 0,
            planked: false,
            gallery: 0,
            jug: Jug::default(),
            diverted: false,
            crop_flow: 0,
            route_mm: Some(31_796),
        }
    }

    fn cell(key: Vec2<i32>, x: i32) -> Vec3<i32> {
        key.cpos_to_wpos().with_z(2) + Vec3::unit_x() * x
    }

    fn watch(key: Vec2<i32>, layer: Layer, x: i32) -> Watch {
        let p = cell(key, x);
        Watch::new(Check::build(key, layer, [vec![(p, Block::empty())], vec![
            (p, Block::air(SpriteKind::OrunTrack)),
        ]]))
    }

    #[test]
    fn late_half_and_cow_edit_are_observed_without_holding_chunks() {
        let mut grid = grid();
        let mut state = snapshot();
        let near = orun::world(orun::TREE).wpos_to_cpos();
        let far = near + Vec2::unit_y();
        let t = Instant::now();
        let mut sync = TerrainSync {
            watches: vec![
                watch(near, Layer::Orchard, 1),
                watch(far, Layer::Orchard, 1),
            ],
            trace: true,
            ..Default::default()
        };
        let poll = |sync: &mut TerrainSync, grid: &TerrainGrid, state: &Snapshot, now| {
            sync.poll(grid, state, near, 2, now, |_| true)
        };
        grid.insert(near, Arc::new(TerrainChunk::water(0)));
        assert_eq!(poll(&mut sync, &grid, &state, t), None);
        assert!(!sync.ready(Layer::Orchard, &state));
        grid.insert(far, Arc::new(TerrainChunk::water(0)));
        assert_eq!(poll(&mut sync, &grid, &state, t), None);
        assert!(sync.ready(Layer::Orchard, &state));
        sync.trace_orchard(&state, false, 1);
        assert_eq!(sync.visible, Some(state));

        // The near update beats the snapshot, then the second half trails it.
        let changed = Block::air(SpriteKind::OrunTrack);
        grid.set(cell(near, 1), changed).unwrap();
        assert_eq!(poll(&mut sync, &grid, &state, t), None);
        assert!(!sync.settled(&state));
        state.felled = true;
        state.revision += 1;
        state.route_mm = Some(26_000);
        assert_eq!(poll(&mut sync, &grid, &state, t), None);
        assert!(!sync.ready(Layer::Orchard, &state));
        sync.trace_orchard(&state, false, 2);
        assert_eq!(sync.visible, None);
        grid.set(cell(far, 1), changed).unwrap();
        assert_eq!(poll(&mut sync, &grid, &state, t + GRACE), None);
        assert!(sync.ready(Layer::Orchard, &state));
        assert!(sync.settled(&state));
        assert!(!sync.refreshing);
        sync.trace_orchard(&state, false, 3);
        assert_eq!(sync.visible, Some(state));

        let weak = Arc::downgrade(grid.get_key_arc_real(far).unwrap());
        grid.remove(far);
        assert!(weak.upgrade().is_none());
        assert_eq!(poll(&mut sync, &grid, &state, t + RETRY), None);
        assert!(!sync.ready(Layer::Orchard, &state));
        grid.insert(far, Arc::new(TerrainChunk::water(0)));
        assert_eq!(poll(&mut sync, &grid, &state, t + RETRY), None);
        assert_eq!(poll(&mut sync, &grid, &state, t + RETRY + GRACE), Some(far));
    }

    #[test]
    fn refresh_shares_one_request_across_layers_and_waits_for_stream_budget() {
        let mut grid = grid();
        let key = orun::world(orun::PLANK.xy()).wpos_to_cpos();
        let mut state = snapshot();
        let mut sync = TerrainSync {
            watches: vec![watch(key, Layer::Tread, 1), watch(key, Layer::Splash, 2)],
            ..Default::default()
        };
        let t = Instant::now();
        grid.insert(key, Arc::new(TerrainChunk::water(0)));
        assert_eq!(sync.poll(&grid, &state, key, 2, t, |_| true), None);
        state.planked = true;
        state.jug.spilled = 1;
        assert!(!sync.settled(&state));
        assert_eq!(sync.poll(&grid, &state, key, 2, t, |_| true), None);
        // An unrelated revision and another old payload must not reset the grace
        // period.
        state.revision += 1;
        grid.insert(key, Arc::new(TerrainChunk::water(0)));
        let due = t + GRACE;
        assert_eq!(sync.poll(&grid, &state, key, 2, due, |_| false), None);
        assert!(sync.refreshing);
        assert_eq!(sync.poll(&grid, &state, key, 2, due, |_| true), Some(key));
        assert_eq!(sync.poll(&grid, &state, key, 2, due, |_| true), None);
        grid.set(cell(key, 1), Block::air(SpriteKind::OrunTrack))
            .unwrap();
        assert_eq!(
            sync.poll(&grid, &state, key, 2, due + GRACE, |_| true),
            None
        );
        assert!(sync.ready(Layer::Tread, &state));
        assert!(!sync.ready(Layer::Splash, &state));
        assert_eq!(
            sync.poll(&grid, &state, key, 2, due + RETRY, |_| true),
            Some(key)
        );
        grid.set(cell(key, 2), Block::air(SpriteKind::OrunTrack))
            .unwrap();
        assert_eq!(
            sync.poll(&grid, &state, key, 2, due + RETRY, |_| true),
            None
        );
        assert!(!sync.refreshing);
        assert!(sync.settled(&state));
    }

    #[test]
    fn sluice_requires_the_handle_but_does_not_fetch_remote_reaches() {
        let state = snapshot();
        let mut grid = grid();
        let key = orun::world(orun::BOARD.xy()).wpos_to_cpos();
        let reach = key - Vec2::unit_x() * 6;
        let mut sync = TerrainSync::default();
        assert!(sync.install(vec![]).is_err());
        assert!(!sync.settled(&state));
        sync.watches = vec![watch(key, Layer::Spring, 1), watch(reach, Layer::Spring, 1)];
        let t = Instant::now();
        grid.insert(reach, Arc::new(TerrainChunk::water(0)));
        grid.set(cell(reach, 1), Block::air(SpriteKind::OrunTrack))
            .unwrap();
        assert_eq!(sync.poll(&grid, &state, key, 2, t, |_| true), None);
        assert!(!sync.ready(Layer::Spring, &state));
        grid.insert(key, Arc::new(TerrainChunk::water(0)));
        assert_eq!(sync.poll(&grid, &state, key, 2, t + RETRY, |_| true), None);
        assert!(sync.ready(Layer::Spring, &state));
        assert_eq!(sync.poll(&grid, &state, key, 7, t + RETRY, |_| true), None);
        assert!(!sync.ready(Layer::Spring, &state));
        assert_eq!(
            sync.poll(&grid, &state, key, 7, t + RETRY + GRACE, |_| true),
            Some(reach)
        );
    }
}
