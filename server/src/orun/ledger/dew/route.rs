//! Feet are native world cells. Start at the intake bank and finish at the
//! beds. All intermediate cells come from the campaign's collision surface.
mod v1;
use super::{Carrier, Ledger, Overlay, Result, Road, Snapshot, district, jug, orun};
use common::{
    terrain::{Block, BlockKind, CoordinateConversions, SpriteKind, TerrainChunk, TerrainGrid},
    vol::ReadVol,
};
use common_net::msg::orun::dew::Action;
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
    sync::Arc,
};
use vek::{Vec2, Vec3};

type Cell = Vec3<i32>;
fn native(p: Cell) -> Cell { orun::world(p.xy()).with_z(p.z + orun::SEA) }
fn intake() -> Cell { native(jug::POOL - Vec3::unit_y()) }
fn beds() -> Cell { native(jug::BED - Vec3::unit_x() * 2) }

// A route only borrows the published chunks during a search. Outside the
// streaming window use the same generator, overlay and durable cell edits.
pub(super) struct Field<'a> {
    loaded: Option<&'a TerrainGrid>,
    overlay: Overlay,
    edits: HashMap<Cell, Block>,
    chunks: HashMap<Vec2<i32>, TerrainChunk>,
    floors: HashMap<Cell, Option<Floor>>,
    tank: Option<orun::tank::Plan>,
    terrace: common_net::msg::orun::terrace::Terrace,
}

#[derive(Clone, Copy)]
struct Floor {
    offset: i32,
    cost: u32,
}

impl<'a> Field<'a> {
    pub(super) fn new(
        loaded: Option<&'a TerrainGrid>,
        overlay: Overlay,
        edits: HashMap<Cell, Block>,
    ) -> Self {
        Self {
            loaded,
            overlay,
            edits,
            chunks: HashMap::new(),
            floors: HashMap::new(),
            tank: None,
            terrace: Default::default(),
        }
    }

    fn read(&mut self, p: Cell) -> Option<Block> {
        // Keep the carrier's search area identical across streaming windows.
        if !orun::inside(orun::local(p.xy())) {
            return None;
        }
        let k = p.xy().wpos_to_cpos();
        let off = p - k.cpos_to_wpos().with_z(0);
        if let Some(chunk) = self.loaded.and_then(|g| g.get_key_real(k)) {
            return chunk.get(off).ok().copied();
        }
        if let Some(&b) = self.edits.get(&p) {
            return Some(b);
        }
        let chunk = match self.chunks.entry(k) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(district::generate(k, self.overlay)?)
            },
        };
        chunk.get(off).ok().copied()
    }

    fn free(&mut self, p: Cell) -> bool {
        self.read(p)
            .is_some_and(|b| !b.is_solid() && !b.kind().is_liquid())
    }

    fn inspect(&mut self, p: Cell) -> Option<Floor> {
        // An empty reservoir can fill mid-stride. Keep the carrier
        // outside the basin even when its water cells are currently air.
        if self.terrace.blocks(p) || self.tank.is_some_and(|plan| plan.contains(p)) {
            return None;
        }
        let support = self.read(p - Vec3::unit_z())?;
        if !support.kind().is_filled() {
            return None;
        }
        let feet = self.read(p)?;
        let tread = feet.get_sprite() == Some(SpriteKind::OrunTread);
        let base = p + Vec3::unit_z() * i32::from(tread);
        if !self.free(base) || !self.free(base + Vec3::unit_z()) {
            return None;
        }
        // A loaded carrier prefers packed trail to soft turf. Distances
        // and scores use integer millimetres with stable coordinate ties.
        let cost = if self.edits.get(&(p - Vec3::unit_z())) == Some(&support) {
            0
        } else {
            match support.kind() {
                BlockKind::Earth | BlockKind::Wood => 350,
                BlockKind::Rock | BlockKind::WeakRock => 640,
                _ => 1100,
            }
        };
        Some(Floor {
            offset: if tread {
                (feet.solid_height() * 1000.).round() as i32
            } else {
                0
            },
            cost,
        })
    }

    fn floor(&mut self, p: Cell) -> Option<Floor> {
        if let Some(v) = self.floors.get(&p) {
            return *v;
        }
        let v = self.inspect(p);
        self.floors.insert(p, v);
        v
    }

    fn climb(&mut self, a: Cell, b: Cell) -> Option<u32> {
        let start = self.floor(a)?;
        let end = self.floor(b)?;
        let rise = ((b.z - a.z) * 1000 + end.offset - start.offset).unsigned_abs();
        let top = (a.z + i32::from(start.offset > 0)).max(b.z + i32::from(end.offset > 0)) + 1;
        if rise > 1000 || !self.free(a.with_z(top)) || !self.free(b.with_z(top)) {
            return None;
        }
        Some(rise)
    }

    fn edge(&mut self, a: Cell, b: Cell) -> Option<u32> {
        let f = self.floor(b)?;
        let rise = self.climb(a, b)?;
        let diagonal = a.x != b.x && a.y != b.y;
        if diagonal {
            for side in [a.with_x(b.x), a.with_y(b.y)] {
                if !(a.z.min(b.z)..=a.z.max(b.z)).any(|z| {
                    let c = side.with_z(z);
                    self.climb(a, c).is_some() && self.climb(c, b).is_some()
                }) {
                    return None;
                }
            }
        }
        let horizontal = if diagonal { 2_000_000 } else { 1_000_000 };
        Some((horizontal + rise * rise).isqrt() + f.cost)
    }

    fn path(&mut self, start: Cell, end: Cell) -> Option<Vec<Cell>> {
        self.floor(start)?;
        self.floor(end)?;
        let estimate = |p: Cell| {
            let (x, y) = (p.x.abs_diff(end.x), p.y.abs_diff(end.y));
            1000 * x.max(y) + 414 * x.min(y)
        };
        let mut open = BinaryHeap::from([Reverse((estimate(start), 0u32, start.into_array()))]);
        let mut previous = HashMap::from([(start, (0u32, start))]);
        while let Some(Reverse((_, dist, xyz))) = open.pop() {
            let p = Cell::from(xyz);
            if dist != previous[&p].0 {
                continue;
            }
            if p == end {
                let mut v = vec![end];
                let mut cursor = end;
                while cursor != start {
                    cursor = previous[&cursor].1;
                    v.push(cursor);
                }
                v.reverse();
                return Some(v);
            }
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    for dz in [0, 1, -1] {
                        let q = p + Cell::new(dx, dy, dz);
                        let Some(cost) = self.edge(p, q) else {
                            continue;
                        };
                        let next = dist + cost;
                        if previous.get(&q).is_some_and(|(old, _)| *old <= next) {
                            continue;
                        }
                        previous.insert(q, (next, p));
                        open.push(Reverse((next + estimate(q), next, q.into_array())));
                    }
                }
            }
        }
        None
    }

    pub(super) fn plan(&mut self) -> Option<Road> { Some(road(self.path(intake(), beds())?)) }
}

fn road(cells: Vec<Cell>) -> Road {
    Road(
        cells
            .into_iter()
            .map(|p| p.as_::<f32>() + Vec3::new(0.5, 0.5, 0.))
            .collect(),
    )
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Routes {
    // One optimal route for new trips. Separate transient legs keep
    // a sleeping parent and its moving child on their own current edge.
    regular: Option<Arc<Road>>,
    legs: [Option<Arc<Road>>; 2],
    waiting: [bool; 2],
}

fn cell(v: Vec3<f32>) -> Cell { v.map(|c| c.floor() as i32) }

impl Road {
    fn valid(&self) -> bool {
        self.0.len() >= 2
            && self.0.first().copied().map(cell) == Some(intake())
            && self.0.last().copied().map(cell) == Some(beds())
            && self.0.iter().all(|p| {
                let q = cell(*p);
                orun::work::in_bounds(q)
                    && orun::inside(orun::local(q.xy()))
                    && *p == q.as_::<f32>() + Vec3::new(0.5, 0.5, 0.)
            })
            && self.0.windows(2).all(|w| {
                let d = (w[1] - w[0]).map(f32::abs);
                d.x.max(d.y) == 1. && d.z <= 1.
            })
    }
}

impl Routes {
    pub(super) fn get(&self, shift: usize, felled: bool) -> Option<&Road> {
        self.legs[shift]
            .as_deref()
            .or(self.regular.as_deref())
            .or_else(|| Road::get(felled))
    }

    pub(super) fn valid(&self) -> bool {
        self.legs
            .iter()
            .chain([&self.regular])
            .flatten()
            .all(|r| r.valid())
    }

    pub(super) fn contains(&self, shift: usize, cleared: bool, cursor: f32) -> bool {
        self.get(shift, cleared)
            .is_some_and(|r| (0.0..=(r.0.len() - 1) as f32).contains(&cursor))
    }

    pub(super) fn blocked(&self, shift: usize) -> bool { self.waiting[shift] }

    pub(super) fn arrive(&mut self, shift: usize) { self.legs[shift] = None; }

    pub(super) fn exchange(&mut self) { self.legs.swap(0, 1); }

    // Preserve both endpoints of a fractional stride: replacing the
    // waypoint index with the same number on another road moves the animal.
    fn rebase(
        &mut self,
        field: &mut Field<'_>,
        next: &Arc<Road>,
        shift: usize,
        action: Action,
        cleared: bool,
        cursor: &mut f32,
    ) -> Result<()> {
        let old = self.get(shift, cleared).ok_or("missing saved road")?;
        let last = old.0.len() - 1;
        let i = (*cursor as usize).min(last);
        let j = (*cursor).ceil().min(last as f32) as usize;
        let segment = &old.0[i..=j];
        let at = match action {
            Action::Drink => Some(0),
            Action::Home | Action::Offer | Action::Pour => Some(next.0.len() - 1),
            _ => next.0.windows(segment.len()).position(|p| p == segment),
        };
        if let Some(at) = at {
            *cursor = at as f32 + if i == j { 0. } else { cursor.fract() };
            self.arrive(shift);
            self.waiting[shift] = false;
            return Ok(());
        }
        let a = cell(old.0[i]);
        let b = cell(old.0[j]);
        let detour = (|| {
            if a != b {
                field.edge(a, b)?;
            }
            let mut nodes = field.path(intake(), a)?;
            let cursor = nodes.len() - 1;
            if a != b {
                nodes.push(b);
            }
            nodes.extend(field.path(b, beds())?.into_iter().skip(1));
            Some((cursor, road(nodes)))
        })();
        if let Some((at, path)) = detour {
            *cursor = at as f32 + cursor.fract();
            self.legs[shift] = Some(Arc::new(path));
            self.waiting[shift] = false;
        } else {
            self.legs[shift] = Some(Arc::new(old.clone()));
            self.waiting[shift] = true;
        }
        Ok(())
    }
}

impl Carrier {
    pub(in crate::orun::ledger) fn import_routes(&mut self) -> Result<()> {
        if self.simulation == 1 {
            let active = [Some(self.cleared), self.child_leg().map(|(_, c, _)| c)];
            for (shift, cleared) in active.into_iter().enumerate() {
                if let Some(felled) = cleared {
                    self.routes.legs[shift] =
                        Some(Arc::new(Road::saved_v1(felled).ok_or("invalid v1 road")?));
                }
            }
            self.simulation = 2;
        }
        Ok(())
    }

    fn redirect(&mut self, field: &mut Field<'_>) -> Result<()> {
        self.settle()?;
        self.clock.input = None;
        let Some(next) = field.plan().map(Arc::new) else {
            self.routes.waiting = [true; 2];
            return Ok(());
        };
        self.routes
            .rebase(field, &next, 0, self.action, self.cleared, &mut self.cursor)?;
        self.routes.waiting[1] = false;
        if let Some((action, cleared, mut cursor)) = self.child_leg() {
            self.routes
                .rebase(field, &next, 1, action, cleared, &mut cursor)?;
            self.set_child_cursor(cursor);
        }
        self.routes.regular = Some(next);
        Ok(())
    }
}

impl Ledger {
    pub(in crate::orun) fn prepare_routes(
        &mut self,
        state: Snapshot,
        loaded: Option<&TerrainGrid>,
    ) -> Result<()> {
        if !self.route_dirty {
            return Ok(());
        }
        let works = self.works()?;
        self.dew.prepare_ground(state, loaded, works)?;
        self.route_dirty = false;
        Ok(())
    }
}

impl Carrier {
    pub(super) fn prepare_ground(
        &mut self,
        state: Snapshot,
        loaded: Option<&TerrainGrid>,
        works: Vec<(common::orun::work::Edit, i64)>,
    ) -> Result<()> {
        let mut edits: HashMap<_, _> = works.into_iter()
            .map(|(e, _)| (e.pos, e.tile.block()))
            .collect();
        if let Some(t) = state.tank {
            edits.extend(t.blocks());
        }
        edits.insert(orun::tank::header(), orun::tank::cap());
        let overlay = Overlay {
            felled: state.felled,
            planked: state.planked,
            diverted: state.diverted,
            gallery: state.gallery,
            jug: state.jug,
            ..Default::default()
        };
        let mut field = Field::new(loaded, overlay, edits);
        field.tank = state.tank.map(|t| t.plan);
        field.terrace = self.nest.map_or_else(Default::default, |n| n.plot.terrace);
        self.redirect(&mut field)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::{orun::work::Tile, terrain::MapSizeLg, vol::WriteVol};
    use common_net::msg::orun::species;

    fn hauling(road: &Road) -> Carrier {
        let i = road
            .0
            .iter()
            .position(|p| orun::local(cell(*p).xy()).x == 189)
            .unwrap();
        Carrier {
            action: Action::Haul,
            cursor: i as f32 + 0.375,
            pouch: 2,
            ..Default::default()
        }
    }

    fn pose(c: &Carrier) -> Vec3<f32> {
        c.routes.get(0, c.cleared).unwrap().pose(c.cursor, false).0
    }

    #[test]
    fn v1_save_rebases_the_stride_instead_of_the_index() -> Result<()> {
        let old = Road::saved_v1(false).unwrap();
        let c = hauling(&old);
        let initial = old.pose(c.cursor, false).0;
        let mut value = serde_json::to_value(&c)?;
        value["simulation"] = 1.into();
        value.as_object_mut().unwrap().remove("routes");
        let mut loaded: Carrier = serde_json::from_value(value)?;
        loaded.import_routes()?;
        loaded.validate(species::registry().unwrap())?;
        assert_eq!(pose(&loaded), initial);
        loaded.redirect(&mut Field::new(None, Overlay::default(), HashMap::new()))?;
        assert!(!loaded.routes.blocked(0));
        assert_eq!(
            (loaded.individual, loaded.pouch, pose(&loaded)),
            (c.individual, 2, initial)
        );
        let mut reopened: Carrier = serde_json::from_slice(&serde_json::to_vec(&loaded)?)?;
        reopened.import_routes()?;
        reopened.validate(species::registry().unwrap())?;
        assert_eq!(pose(&reopened), initial);
        assert_eq!(reopened.simulation, 2);
        reopened.cursor = reopened.routes.get(0, false).unwrap().0.len() as f32;
        assert!(reopened.validate(species::registry().unwrap()).is_err());
        Ok(())
    }

    #[test]
    fn a_live_wall_reroutes_a_partial_stride_and_unloaded_work_matches() -> Result<()> {
        let baseline = Road::get(false).unwrap();
        let mut c = hauling(baseline);
        let initial = pose(&c);
        let under = cell(baseline.0[c.cursor as usize]);
        let top = cell(baseline.0[c.cursor as usize + 4]) + Vec3::unit_z();
        let key = top.xy().wpos_to_cpos();
        let mut grid = TerrainGrid::new(
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(0)),
        )
        .unwrap();
        grid.insert(
            key,
            Arc::new(district::generate(key, Overlay::default()).unwrap()),
        );
        let wall = Tile::Footing.block();
        grid.set(top, wall).unwrap();
        // No edit is supplied here. Only the current live chunk contains
        // the obstruction, so reading a fresh base map would fail this test.
        c.redirect(&mut Field::new(
            Some(&grid),
            Overlay::default(),
            HashMap::new(),
        ))?;
        let live = c.routes.get(0, false).unwrap().clone();
        assert_ne!(live, *baseline);
        assert!(live.0.iter().all(|p| cell(*p) + Vec3::unit_z() != top));
        assert_eq!(pose(&c), initial);
        assert!(!c.routes.blocked(0));
        let mut edits = HashMap::from([(top, wall)]);
        c.redirect(&mut Field::new(None, Overlay::default(), edits.clone()))?;
        assert_eq!(c.routes.get(0, false), Some(&live));
        edits.insert(under - Vec3::unit_z(), Block::empty());
        c.redirect(&mut Field::new(None, Overlay::default(), edits))?;
        assert!(c.routes.blocked(0));
        assert_eq!((pose(&c), c.pouch), (initial, 2));
        c.redirect(&mut Field::new(None, Overlay::default(), HashMap::new()))?;
        assert!(!c.routes.blocked(0));
        assert_eq!((pose(&c), c.pouch), (initial, 2));
        Ok(())
    }

    #[test]
    fn strides_respect_loaded_speed_on_steps_and_corners() {
        let road = Road::get(false).unwrap();
        for back in [false, true] {
            let end = (road.0.len() - 1) as f32;
            let mut cursor = if back { end } else { 0. };
            let mut last = road.pose(cursor, true).0;
            for _ in 0..2400 {
                cursor = road.advance(cursor, 0.1, back, true);
                let pos = road.pose(cursor, true).0;
                assert!(pos.distance(last) <= if back { 0.521 } else { 0.356 });
                last = pos;
                if cursor == 0. || cursor == end {
                    break;
                }
            }
            assert_eq!(cursor, if back { 0. } else { end });
        }
    }
}

#[test]
fn a_dense_row_changes_the_loaded_approach_with_and_without_the_tree() {
    for felled in [false, true] {
        let plan = |holes| {
            let mut field = Field::new(
                None,
                Overlay {
                    felled,
                    planked: true,
                    ..Default::default()
                },
                HashMap::new(),
            );
            field.terrace.holes = holes;
            let cells = field.path(intake(), beds()).unwrap();
            assert!(cells.iter().all(|p| !field.terrace.blocks(*p)));
            cells
        };
        assert_eq!(plan(0), plan(1));
        assert_ne!(plan(0), plan(3));
    }
}
