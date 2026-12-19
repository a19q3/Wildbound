//! Contact, clearance and stair traversal shared by the room and chalk overlay.
use super::{Yard, work};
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

    pub fn wet(&self, p: Cell) -> bool {
        self.drips.iter().any(|d| d.feet == p)
    }

    /// Take a dry detour with a load. A storm alone must never turn
    /// a passable road into a paid repair or strand the last delivery.
    pub fn haul(
        &self,
        start: Cell,
        goal: impl Fn(Cell) -> bool,
        within: impl Fn(Cell) -> bool,
    ) -> Option<Vec<Cell>> {
        if !self.drips.is_empty()
            && let Some(dry) = self.walk(start, &goal, |p| within(p) && !self.wet(p))
        {
            return Some(dry);
        }
        self.walk(start, goal, within)
    }

    /// Reuse the same headroom, stair and occupancy rules beyond a flag's
    /// radius. The caller supplies the surveyed limits of the work route.
    pub fn walk(
        &self,
        start: Cell,
        goal: impl Fn(Cell) -> bool,
        within: impl Fn(Cell) -> bool,
    ) -> Option<Vec<Cell>> {
        if !self.stands(start) {
            return None;
        }
        let mut from = HashMap::from([(start, start)]);
        let mut queue = VecDeque::from([start]);
        while let Some(p) = queue.pop_front() {
            if goal(p) {
                let mut result = vec![p];
                let mut q = p;
                while q != start {
                    q = from[&q];
                    result.push(q);
                }
                result.reverse();
                return Some(result);
            }
            for axis in [
                Vec3::unit_x(),
                Vec3::unit_y(),
                -Vec3::unit_x(),
                -Vec3::unit_y(),
            ] {
                for rise in [0, 1, -1] {
                    let q = p + axis + Vec3::unit_z() * rise;
                    if from.contains_key(&q)
                        || !within(q)
                        || self.taken(q)
                        || !self.stands(q)
                    {
                        continue;
                    }
                    let lower = if rise < 0 { q } else { p };
                    if rise != 0 && !self.clear(lower + Vec3::unit_z() * 2) {
                        continue;
                    }
                    from.insert(q, p);
                    queue.push_back(q);
                }
            }
        }
        None
    }

    pub fn path(&self, y: Yard, goal: impl Fn(Cell) -> bool, target: Cell, loaded: bool) -> Option<Cell> {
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

    // Keep the beam column clear on every leg, even before construction.
    // This keeps the selected working face connected to the flag after the
    // final tap. Live occupancy and support are rechecked by the room.
    pub fn frame(
        &self,
        y: Yard,
        rack: Cell,
        beam: Cell,
        carrying: bool,
        returning: bool,
    ) -> Option<Trail> {
        let avoid = |q: Cell| q.xy() == rack.xy() || q.xy() == beam.xy();
        if avoid(y.feet) || self.taken(y.feet) {
            return None;
        }
        let approach = if carrying || returning {
            vec![y.feet]
        } else {
            self.find(y, |p| at_rack(p, rack), avoid)?
        };
        let pickup = *approach.last()?;
        let loaded = if returning {
            vec![pickup]
        } else {
            self.haul(pickup, |p| at_rack(p, beam), |q| y.contains(q) && !avoid(q))?
        };
        let home = self.find(
            Yard {
                feet: *loaded.last()?,
                ..y
            },
            |p| p == y.source,
            avoid,
        )?;
        Some(Trail {
            approach,
            loaded,
            home,
        })
    }

    // Never use the hot work surface as a tread. The same two-cell clearance
    // applies to the empty and loaded animal. Every edge is reversible.
    pub fn delivery(&self, y: Yard, rack: Cell, carrying: bool) -> Option<Trail> {
        let avoid = |q: Cell| q.xy() == rack.xy();
        let approach = if carrying {
            vec![y.feet]
        } else {
            self.find(y, |p| at_rack(p, rack), avoid)?
        };
        let face = *approach.last()?;
        let loaded = self.haul(face, |q| q == y.source, |q| y.contains(q) && !avoid(q))?;
        Some(Trail {
            approach,
            loaded,
            home: Vec::new(),
        })
    }
}
