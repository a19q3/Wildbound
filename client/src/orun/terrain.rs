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
use vek::{Vec2, Vec3};
use common_net::msg::orun::work::Patch;

const GRACE: Duration = Duration::from_millis(400);
const RETRY: Duration = Duration::from_secs(3);

mod tank;

enum Probe {
    Fixed(Check),
    Work(Patch),
    Basin(tank::Band),
}

impl Probe {
    fn key(&self) -> Vec2<i32> {
        match self {
            Self::Fixed(c) => c.key,
            Self::Work(p) => p.key,
            Self::Basin(b) => b.key,
        }
    }

    fn index(&self, state: &Snapshot) -> usize {
        match self {
            Self::Fixed(c) => c.layer.index(state),
            Self::Work(_) | Self::Basin(_) => 0,
        }
    }

    fn matches(&self, chunk: &TerrainChunk, index: usize, state: &Snapshot) -> bool {
        match self {
            Self::Fixed(c) => c.matches(chunk, index),
            Self::Work(p) => p.under(chunk,state.tank),
            Self::Basin(b) => b.matches(chunk),
        }
    }
}

struct Watch {
    check: Probe,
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
        Self::watch(Probe::Fixed(check))
    }

    fn watch(check: Probe) -> Self {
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
        let index = self.check.index(state);
        // VolGrid2d uses Arc::make_mut. Our weak reference is dissociated
        // even on a write to an otherwise uniquely owned chunk.
        if self.variant == index && self.chunk.as_ptr() == Arc::as_ptr(chunk) {
            return;
        }
        if self.check.matches(chunk, index,state) {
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
        self.loaded() && self.retry.is_none() && self.variant == self.check.index(state)
    }
}

#[derive(Default)]
pub(crate) struct TerrainSync {
    watches: Vec<Watch>,
    pub(super) refreshing: bool,
    trace: bool,
    visible: Option<Snapshot>,
    tank: Option<orun::tank::Tank>,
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

    pub(super) fn protected(&self, pos: Vec3<i32>) -> bool {
        self.watches.iter().any(|w| matches!(&w.check, Probe::Fixed(c) if c.covers(pos)))
    }

    pub(super) fn tile(&self, pos: Vec3<i32>) -> Option<orun::work::Tile> {
        self.patch(pos)?.tile(pos)
    }

    pub(super) fn racks(&self, yard: orun::crew::Yard)
        -> impl Iterator<Item = (Vec3<i32>, orun::work::orders::Product, u8)> + '_ {
        use orun::work::Tile;
        self.work_patches().flat_map(move |p| {
            p.edits().filter_map(move |e| {
                if !matches!(e.tile, Tile::Bench | Tile::DryingRack) || !yard.contains(e.pos) || yard.held(e.pos) {
                    return None;
                }
                let o = p.cycle(e.pos)?.order?;
                Some((e.pos, o.product, o.ready))
            })
        })
    }

    // Work patches precede the matching room update. A branch can cross
    // the edge of the rendered terrain, so include distant paid fittings.
    pub(super) fn installations(&self) -> impl Iterator<Item = orun::work::Edit> + '_ {
        self.work_patches().flat_map(Patch::edits)
    }

    pub(super) fn work_patches(&self) -> impl Iterator<Item = &Patch> + '_ {
        self.watches.iter().filter_map(|w| match &w.check {
            Probe::Work(p) => Some(p),
            _ => None,
        })
    }

    pub(super) fn patch(&self, pos: Vec3<i32>) -> Option<&Patch> {
        self.watches.iter().find_map(|w| match &w.check {
            Probe::Work(p) if p.key == pos.xy().wpos_to_cpos()
                && p.band == pos.z.div_euclid(4) => Some(p),
            _ => None,
        })
    }

    pub(crate) fn install_work(&mut self, patch: Patch) -> Result<(), crate::Error> {
        if self.watches.is_empty() || !patch.valid()
            || patch.edits().any(|edit| self.protected(edit.pos))
        {
            return Err(crate::Error::OrunMismatch);
        }
        self.watches.retain_mut(|w| {
            if let Probe::Basin(b) = &mut w.check && b.yield_to_work(&patch) {
                w.chunk = Weak::new();
                return !b.empty();
            }
            true
        });
        for watch in &mut self.watches {
            if let Probe::Work(old) = &watch.check
                && (old.key, old.band) == (patch.key, patch.band)
            {
                if (patch.revision, patch.sequence) > (old.revision, old.sequence) {
                    if old.edits().any(|e| patch.tile(e.pos).is_none()) {
                        return Err(crate::Error::OrunMismatch);
                    }
                    *watch = Watch::watch(Probe::Work(patch));
                }
                return Ok(());
            }
        }
        self.watches.push(Watch::watch(Probe::Work(patch)));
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
        self.observe_tank(state);
        self.refreshing = false;
        let mut candidate = None;
        for w in &mut self.watches {
            let key = w.check.key();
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
            if w.check.key() == key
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
        self.tank == state.tank
            && !self.watches.is_empty()
            && self.watches.iter().all(|w| !w.loaded() || w.matches(state))
    }

    pub(super) fn ready(&self, layer: Layer, state: &Snapshot) -> bool {
        let board = orun::world(orun::BOARD.xy()).wpos_to_cpos();
        !self.watches.is_empty()
            && self
                .watches
                .iter()
                .filter(|w| matches!(&w.check, Probe::Fixed(c) if c.layer == layer))
                .all(|w| {
                    // The spring reaches across the district. The handle must
                    // be present, while distant reaches need not be streamed.
                    (layer == Layer::Spring && w.check.key() != board && !w.loaded())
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
        vol::{ReadVol, WriteVol},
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
            yard: None,
            tank: None,
            epoch: 1,
            revision: 0,
            felled: false,
            fill: 0,
            bricks: None,
            shingles: None,
            joinery: Default::default(),
            logs: 0,
            arch: None,
            first_arch: None,
            arch_run: None,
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
    fn cistern_waits_for_native_water_and_dismantling_across_a_seam() {
        use common::{
            orun::tank::{Plan, Tank},
            uuid::Uuid,
        };
        let mut grid = grid();
        let pos = orun::world(Vec2::new(127, 384)).with_z(164);
        let key = pos.xy().wpos_to_cpos();
        let mut sync = TerrainSync {
            watches: vec![watch(key, Layer::Orchard, 1)],
            ..Default::default()
        };
        let mut room = snapshot();
        let mut now = Instant::now();
        let poll = |sync: &mut TerrainSync, grid: &TerrainGrid, room: &Snapshot, now| {
            sync.poll(grid, room, key, 3, now, |_| true)
        };
        let mut t = Tank::new(Uuid::new_v4(), Plan::new(pos, 0), false);
        let keys = t.plan.keys();
        assert_eq!(keys.len(), 4);
        for &k in &keys {
            grid.insert(k, Arc::new(TerrainChunk::water(0)));
        }
        room.tank = Some(t);
        room.revision = 1;
        assert!(!sync.settled(&room));
        poll(&mut sync, &grid, &room, now);
        assert!(!sync.settled(&room));
        for (p, b) in t.blocks() {
            grid.set(p, b).unwrap();
        }
        poll(&mut sync, &grid, &room, now);
        assert!(sync.settled(&room));

        t.lifted = 2;
        t.store(2);
        room.tank = Some(t);
        room.revision += 1;
        assert_eq!(poll(&mut sync, &grid, &room, now), None);
        assert!(!sync.settled(&room));
        now += GRACE;
        assert!(keys.contains(&poll(&mut sync, &grid, &room, now).unwrap()));
        for (p, b) in t.blocks() {
            grid.set(p, b).unwrap();
        }
        poll(&mut sync, &grid, &room, now);
        assert!(sync.settled(&room));

        room.tank = None;
        room.revision += 3;
        for (p, _) in t.blocks().filter(|(p, _)| *p != pos) {
            grid.set(p, Block::empty()).unwrap();
        }
        poll(&mut sync, &grid, &room, now);
        assert!(!sync.settled(&room));
        assert_eq!(poll(&mut sync, &grid, &room, now + GRACE), Some(key));
        grid.set(pos, Block::empty()).unwrap();
        poll(&mut sync, &grid, &room, now + GRACE);
        assert!(sync.settled(&room));

        // Reusing a packed tank site does not advance the public cursor.
        // The old tank must still verify the untouched part of this chunk.
        use orun::work::{Edit, Tile};
        let other = t.blocks().map(|(p, _)| p)
            .find(|p| *p != pos && p.xy().wpos_to_cpos() == key).unwrap();
        let fill = Tile::Fill;
        sync.install_work(Patch::new(Edit { pos, tile: fill }, 1)).unwrap();
        grid.set(pos, fill.block()).unwrap();
        grid.set(other, fill.block()).unwrap();
        poll(&mut sync, &grid, &room, now + GRACE);
        assert!(!sync.settled(&room));
        grid.set(other, Block::empty()).unwrap();
        poll(&mut sync, &grid, &room, now + GRACE);
        assert!(sync.settled(&room));
    }

    #[test]
    fn free_work_verifies_native_collision_on_reorder_and_reentry() {
        use orun::work::{Edit, Tile};
        let mut grid = grid();
        let pos = orun::world(Vec2::new(124, 383)).with_z(163);
        let key = pos.xy().wpos_to_cpos();
        let mut sync = TerrainSync {
            watches: vec![watch(key, Layer::Orchard, 1)],
            ..Default::default()
        };
        let mut room = snapshot();
        let mut now = Instant::now();
        let poll = |sync: &mut TerrainSync, grid: &TerrainGrid, room: &Snapshot, now| {
            sync.poll(grid, room, key, 3, now, |_| true)
        };
        grid.insert(key, Arc::new(TerrainChunk::water(0)));
        let fill = Patch::new(Edit { pos, tile: Tile::Fill }, 1);
        sync.install_work(fill.clone()).unwrap();
        room.revision = 1;
        assert_eq!(poll(&mut sync, &grid, &room, now), None);
        assert!(!sync.settled(&room));
        now += GRACE;
        assert_eq!(poll(&mut sync, &grid, &room, now), Some(key));
        assert_eq!(grid.get_key_real(key).unwrap().get(pos - key.cpos_to_wpos().with_z(0)).ok(),
            Some(&Block::empty()), "patch is not a block update");
        grid.set(pos, Tile::Fill.block()).unwrap();
        assert_eq!(poll(&mut sync, &grid, &room, now), None);
        assert!(sync.settled(&room));
        grid.set(pos, Block::empty()).unwrap();
        poll(&mut sync, &grid, &room, now);
        assert!(!sync.settled(&room));
        // Parcel edits do not bump the public world cursor. Two changes
        // in the same band must still order a delayed duplicate correctly.
        let mut dug = fill.clone();
        dug.set(Edit { pos, tile: Tile::Cut }, 1);
        sync.install_work(dug).unwrap();
        sync.install_work(fill).unwrap();
        poll(&mut sync, &grid, &room, now);
        assert_eq!(sync.tile(pos), Some(Tile::Cut));
        assert!(sync.settled(&room));
        let missing = Patch::new(Edit { pos: pos + Vec3::unit_x(), tile: Tile::Fill }, 3);
        assert!(sync.install_work(missing).is_err());
        grid.remove(key);
        poll(&mut sync, &grid, &room, now);
        assert!(sync.settled(&room));
        grid.insert(key, Arc::new(TerrainChunk::water(0)));
        grid.set(pos, Tile::Fill.block()).unwrap();
        poll(&mut sync, &grid, &room, now);
        assert!(!sync.settled(&room));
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
