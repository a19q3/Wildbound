//! Contact, clearance and stair traversal shared by the room and chalk overlay.
use super::{Freight, LoadAxis, Pause, Yard, work};
use crate::{
    terrain::{CoordinateConversions, TerrainGrid},
    vol::ReadVol,
};
use std::collections::{HashMap, VecDeque};
use vek::Vec3;

type Cell = Vec3<i32>;

pub fn at_rack(p: Cell, rack: Cell) -> bool {
    (0..=1).contains(&(rack.z - p.z)) && p.x.abs_diff(rack.x) + p.y.abs_diff(rack.y) == 1
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trail {
    pub approach: Vec<Cell>,
    pub loaded: Vec<Cell>,
    pub home: Vec<Cell>,
}

pub struct Ground<'a> {
    pub drips: &'a [work::eaves::Drip],
    pub grid: &'a TerrainGrid,
    pub actors: &'a [Vec3<f32>],
}
impl Ground<'_> {
    pub fn clear(&self, p: Vec3<i32>) -> bool {
        self.grid.contains_key_real(p.xy().wpos_to_cpos())
            && self
                .grid
                .get(p)
                .is_ok_and(|b| !b.is_solid() && !b.kind().is_liquid())
    }

    pub fn stands(&self, p: Vec3<i32>) -> bool {
        self.clear(p)
            && self.clear(p + Vec3::unit_z())
            && self
                .grid
                .get(p - Vec3::unit_z())
                .is_ok_and(|b| b.is_solid())
    }

    pub fn taken(&self, p: Vec3<i32>) -> bool { self.actors.iter().any(|a| work::occupied(p, *a)) }

    fn find(
        &self,
        y: Yard,
        goal: impl Fn(Cell) -> bool,
        avoid: impl Fn(Cell) -> bool,
    ) -> Option<Vec<Cell>> {
        self.walk(y.feet, goal, |q| y.contains(q) && !avoid(q))
    }

    pub fn wet(&self, p: Cell) -> bool { self.drips.iter().any(|d| d.feet == p) }

    /// Take a dry detour with a load. A storm alone must never turn
    /// a passable road into a paid repair or strand the last delivery.
    pub fn haul(
        &self,
        start: Cell,
        goal: impl Fn(Cell) -> bool,
        within: impl Fn(Cell) -> bool,
    ) -> Option<Vec<Cell>> {
        self.laden(start, LoadAxis::Free, |p, _| goal(p), within)
    }

    /// A strapped load must also swing into line with its receiving rack.
    /// Check this inside the search so another approach can still succeed.
    pub fn transport(
        &self,
        start: Cell,
        axis: LoadAxis,
        dock: impl Fn(Cell) -> Option<LoadAxis>,
        within: impl Fn(Cell) -> bool,
    ) -> Result<Vec<Cell>, Pause> {
        let aligned =
            |p, prev| dock(p).is_some_and(|a| a == prev || self.clear(p + Cell::unit_z() * 2));
        if !self.taken(start)
            && let Some(path) = self.laden(start, axis, aligned, &within)
        {
            return Ok(path);
        }
        let clear = Ground {
            actors: &[],
            ..*self
        };
        if !self.actors.is_empty() && clear.laden(start, axis, aligned, &within).is_some() {
            return Err(Pause::Occupied);
        }
        if let Some(path) = clear.walk(start, |p| dock(p).is_some(), within)
            && let Some(ceiling) = self.low_turn(&path, axis, path.last().and_then(|&p| dock(p)))
        {
            return Err(Pause::Turn(ceiling));
        }
        Err(Pause::Obstacle)
    }

    // Relax only the sweep to locate the first low block on a complete walk.
    fn low_turn(&self, path: &[Cell], mut axis: LoadAxis, dock: Option<LoadAxis>) -> Option<Cell> {
        for (i, &p) in path.iter().enumerate() {
            let next = path.get(i + 1).map(|&q| LoadAxis::along(p, q)).or(dock)?;
            let ceiling = p + Cell::unit_z() * 2;
            if axis != next && !self.clear(ceiling) {
                return Some(ceiling);
            }
            axis = next;
        }
        None
    }

    fn laden(
        &self,
        start: Cell,
        axis: LoadAxis,
        goal: impl Fn(Cell, LoadAxis) -> bool,
        within: impl Fn(Cell) -> bool,
    ) -> Option<Vec<Cell>> {
        if !self.drips.is_empty()
            && let Some(dry) = self.search(start, axis, &goal, |p| within(p) && !self.wet(p))
        {
            return Some(dry);
        }
        self.search(start, axis, goal, within)
    }

    pub fn walk(
        &self,
        start: Cell,
        goal: impl Fn(Cell) -> bool,
        within: impl Fn(Cell) -> bool,
    ) -> Option<Vec<Cell>> {
        self.search(start, LoadAxis::Free, |p, _| goal(p), within)
    }

    // The caller supplies a cardinal neighbour at the same height or one
    // stair away. On a stair the lower column also needs room for the rise.
    fn can_step(&self, p: Cell, q: Cell) -> bool {
        let lower = if q.z < p.z { q } else { p };
        !self.taken(q) && self.stands(q) && (p.z == q.z || self.clear(lower + Cell::unit_z() * 2))
    }

    /// Length of a complete unloaded walk. A partial A* result never grants
    /// access to a resource. An animal can leave a newly occupied start.
    pub fn walk_distance(&self, start: Cell, end: Cell, budget: usize, limit: u16) -> Option<u16> {
        use crate::astar::{Astar, PathResult};
        use std::hash::BuildHasherDefault;
        let estimate = |p: &Cell| {
            let horizontal = p.x.abs_diff(end.x) + p.y.abs_diff(end.y);
            horizontal.max(p.z.abs_diff(end.z)) as f32
        };
        if estimate(&start) > f32::from(limit)
            || !self.stands(start)
            || self.taken(end)
            || !self.stands(end)
        {
            return None;
        }
        let mut search = Astar::new(
            budget,
            start,
            BuildHasherDefault::<fxhash::FxHasher64>::default(),
        )
        .with_max_cost(f32::from(limit));
        let neighbours = |&p: &Cell| {
            let x = Cell::unit_x();
            let y = Cell::unit_y();
            [x, y, -x, -y].into_iter().filter_map(move |dir| {
                [0, 1, -1]
                    .into_iter()
                    .map(|rise| p + dir + Cell::unit_z() * rise)
                    .find(|&q| self.can_step(p, q))
                    .map(|q| (q, 1.0))
            })
        };
        match search.poll(budget, estimate, neighbours, |p| *p == end) {
            PathResult::Path(_, cost) if cost <= f32::from(limit) => Some(cost as u16),
            _ => None,
        }
    }

    // The same corner can be reached with either end of a board facing
    // the opening. Visiting a cell on one axis must not close the other.
    fn search(
        &self,
        start: Cell,
        axis: LoadAxis,
        goal: impl Fn(Cell, LoadAxis) -> bool,
        within: impl Fn(Cell) -> bool,
    ) -> Option<Vec<Cell>> {
        if !self.stands(start) {
            return None;
        }
        let start = (start, axis);
        let mut from = HashMap::from([(start, start)]);
        let mut queue = VecDeque::from([start]);
        while let Some(state @ (p, prev)) = queue.pop_front() {
            if goal(p, prev) {
                let mut result = vec![p];
                let mut q = state;
                while q != start {
                    q = from[&q];
                    result.push(q.0);
                }
                result.reverse();
                return Some(result);
            }
            for dir in [
                Cell::unit_x(),
                Cell::unit_y(),
                -Cell::unit_x(),
                -Cell::unit_y(),
            ] {
                let next = if prev == LoadAxis::Free {
                    prev
                } else {
                    LoadAxis::along(p, p + dir)
                };
                if prev != next && !self.clear(p + Cell::unit_z() * 2) {
                    continue;
                }
                for rise in [0, 1, -1] {
                    let q = p + dir + Cell::unit_z() * rise;
                    if from.contains_key(&(q, next)) || !within(q) || !self.can_step(p, q) {
                        continue;
                    }
                    from.insert((q, next), state);
                    queue.push_back((q, next));
                }
            }
        }
        None
    }

    pub fn path(
        &self,
        y: Yard,
        goal: impl Fn(Cell) -> bool,
        target: Cell,
        loaded: bool,
    ) -> Option<Cell> {
        let within = |q| y.contains(q) && q != target;
        let route = if loaded {
            self.haul(y.feet, goal, within)?
        } else {
            self.walk(y.feet, goal, within)?
        };
        Some(route.get(1).copied().unwrap_or(y.feet))
    }

    /// Keep the construction column out of both walks. The last approach
    /// is also traversable after the piece becomes solid.
    pub fn assembly(&self, y: Yard, site: Option<Cell>) -> Option<Trail> {
        let avoid = |p: Cell| site.is_some_and(|t| p.xy() == t.xy());
        if self.taken(y.feet) || avoid(y.feet) {
            return None;
        }
        let loaded = match site {
            Some(p) => self.haul(y.feet, |q| at_rack(q, p), |q| y.contains(q) && !avoid(q))?,
            None => vec![y.feet],
        };
        let home = self.find(
            Yard {
                feet: *loaded.last()?,
                ..y
            },
            |q| q == y.source,
            avoid,
        )?;
        Some(Trail {
            approach: vec![y.feet],
            loaded,
            home,
        })
    }

    /// The same probe drives route selection, chalk and the next paid step.
    /// A moving actor or a broken floor must not trigger a turn gesture.
    pub fn freight(&self, y: Yard, rack: Cell, f: Freight, carrying: bool) -> Result<Trail, Pause> {
        if self.taken(y.feet) {
            return Err(Pause::Occupied);
        }
        if let Some(trail) = self.plan(y, rack, f, carrying, true) {
            return Ok(trail);
        }
        let clear = Ground {
            actors: &[],
            grid: self.grid,
            drips: self.drips,
        };
        if !self.actors.is_empty() && clear.plan(y, rack, f, carrying, true).is_some() {
            return Err(Pause::Occupied);
        }
        // Relax only the overhead sweep. A full ordinary route is a
        // witness that raising a particular ceiling can help.
        if f.trips > 0
            && f.product == work::orders::Product::Boards
            && let Some(trail) = clear.plan(y, rack, f, carrying, false)
        {
            let axis = if carrying {
                f.axis
            } else {
                f.pickup_axis(rack, trail.loaded[0])
            };
            if let Some(ceiling) = clear.low_turn(&trail.loaded, axis, None) {
                return Err(Pause::Turn(ceiling));
            }
        }
        Err(Pause::Obstacle)
    }

    fn plan(&self, y: Yard, rack: Cell, f: Freight, carrying: bool, sweep: bool) -> Option<Trail> {
        let avoid = |q: Cell| q.xy() == rack.xy() || f.beam.is_some_and(|b| q.xy() == b.xy());
        if avoid(y.feet) {
            return None;
        }
        let returning = f.trips == 0;
        let mut tried = Vec::new();
        loop {
            // Try another accessible rack face before declaring the saw
            // blocked. A paid load can never choose a new pickup location.
            let approach = if carrying || returning {
                vec![y.feet]
            } else {
                self.find(y, |p| at_rack(p, rack) && !tried.contains(&p), avoid)?
            };
            let pickup = *approach.last()?;
            let axis = if !sweep {
                LoadAxis::Free
            } else if carrying {
                f.axis
            } else {
                f.pickup_axis(rack, pickup)
            };
            let route = if returning {
                Some(vec![pickup])
            } else {
                self.laden(
                    pickup,
                    axis,
                    |p, _| f.beam.map_or(p == y.source, |b| at_rack(p, b)),
                    |q| y.contains(q) && !avoid(q),
                )
            };
            let Some(loaded) = route else {
                if carrying || axis == LoadAxis::Free {
                    return None;
                }
                tried.push(pickup);
                continue;
            };
            let home = if f.beam.is_some() {
                self.find(
                    Yard {
                        feet: *loaded.last()?,
                        ..y
                    },
                    |q| q == y.source,
                    avoid,
                )?
            } else {
                Vec::new()
            };
            return Some(Trail {
                approach,
                loaded,
                home,
            });
        }
    }
}
