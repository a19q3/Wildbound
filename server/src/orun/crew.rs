//! The game thread owns collision and occupancy. Resolve one edge from
//! the last committed feet every time, including after a map edit.
use super::{Job, Session};
use common::{
    orun::{
        Outcome,
        crew::{Haul, Order, Pause, STEP_MS, Yard, centre},
        work::{self, Edit, Tile},
    },
    terrain::{CoordinateConversions, TerrainGrid},
    uuid::Uuid,
    vol::ReadVol,
};
use std::{
    collections::{HashSet, VecDeque},
    time::Duration,
};
use vek::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Walk(Vec3<i32>),
    Pick,
    Tap,
    Wait(Pause),
}

pub(super) fn at_face(p: Vec3<i32>, target: Vec3<i32>) -> bool {
    p.z == target.z && p.x.abs_diff(target.x) + p.y.abs_diff(target.y) == 1
}

struct Ground<'a> {
    grid: &'a TerrainGrid,
    actors: &'a [Vec3<f32>],
}
impl Ground<'_> {
    fn clear(&self, p: Vec3<i32>) -> bool {
        self.grid.contains_key_real(p.xy().wpos_to_cpos())
            && self
                .grid
                .get(p)
                .is_ok_and(|b| !b.is_solid() && !b.kind().is_liquid())
    }

    fn stands(&self, p: Vec3<i32>) -> bool {
        self.clear(p)
            && self.clear(p + Vec3::unit_z())
            && self
                .grid
                .get(p - Vec3::unit_z())
                .is_ok_and(|b| b.is_solid())
    }

    fn taken(&self, p: Vec3<i32>) -> bool { self.actors.iter().any(|a| work::occupied(p, *a)) }

    fn path(
        &self,
        y: Yard,
        goal: impl Fn(Vec3<i32>) -> bool,
        target: Vec3<i32>,
    ) -> Option<Vec3<i32>> {
        if !self.stands(y.feet) {
            return None;
        }
        let mut seen = HashSet::from([y.feet]);
        let mut queue = VecDeque::from([(y.feet, None)]);
        while let Some((p, first)) = queue.pop_front() {
            if goal(p) {
                return Some(first.unwrap_or(p));
            }
            for axis in [
                Vec3::unit_x(),
                Vec3::unit_y(),
                -Vec3::unit_x(),
                -Vec3::unit_y(),
            ] {
                for rise in [0, 1, -1] {
                    let q = p + axis + Vec3::unit_z() * rise;
                    if !y.contains(q)
                        || seen.contains(&q)
                        || q == target
                        || self.taken(q)
                        || !self.stands(q)
                    {
                        continue;
                    }
                    let lower = if rise < 0 { q } else { p };
                    if rise != 0 && !self.clear(lower + Vec3::unit_z() * 2) {
                        continue;
                    }
                    seen.insert(q);
                    queue.push_back((q, Some(first.unwrap_or(q))));
                }
            }
        }
        None
    }
}

impl Session {
    pub(super) fn order_denial(
        &self,
        actor: Uuid,
        epoch: i64,
        order: Order,
        grid: &TerrainGrid,
        feet: Vec3<f32>,
        keepers: &[Vec3<f32>],
    ) -> Option<Outcome> {
        if epoch != self.state.epoch {
            return Some(Outcome::Stale);
        }
        let ground = Ground {
            grid,
            actors: keepers,
        };
        match order {
            Order::Grant(Some(guest)) if !self.guests.contains(guest) => Some(Outcome::HostOnly),
            Order::Pitch(pos) => self
                .footing_denial(
                    Edit {
                        pos,
                        tile: Tile::Footing,
                    },
                    grid,
                    feet,
                    keepers,
                    2,
                )
                .or_else(|| (!ground.stands(pos)).then_some(Outcome::NoApproach)),
            Order::Brace(pos) => {
                let Some(y) = self.state.yard else {
                    return Some(Outcome::OutsideYard);
                };
                if !y.contains(pos) {
                    return Some(Outcome::OutsideYard);
                }
                let edit = Edit {
                    pos,
                    tile: Tile::Footing,
                };
                if actor != self.host && !y.permits(actor, edit) {
                    return Some(Outcome::HostOnly);
                }
                if y.job.is_some() {
                    return Some(Outcome::Reserved);
                }
                if let Some(reason) = self.work_denial(edit, grid, feet, keepers) {
                    return Some(reason);
                }
                let fetched = Yard {
                    feet: y.source,
                    ..y
                };
                (ground.path(y, |q| q == y.source, pos).is_none()
                    || ground.path(fetched, |q| at_face(q, pos), pos).is_none())
                .then_some(Outcome::NoApproach)
            },
            Order::Pack if self.state.yard.is_some_and(|y| y.job.is_some()) => {
                Some(Outcome::Reserved)
            },
            _ => None,
        }
    }

    fn step(&self, y: Yard, j: Haul, ground: &Ground<'_>, authorised: bool) -> Step {
        if !authorised {
            return Step::Wait(Pause::Permission);
        }
        let target = j.target;
        if [y.source, y.feet, target]
            .iter()
            .any(|p| !ground.grid.contains_key_real(p.xy().wpos_to_cpos()))
        {
            return Step::Wait(Pause::Unloaded);
        }
        if ground.taken(target) || ground.taken(y.feet) {
            return Step::Wait(Pause::Occupied);
        }
        if !ground.clear(target) || !ground.stands(y.feet) {
            return Step::Wait(Pause::Obstacle);
        }
        if !j.carrying && y.feet == y.source {
            return Step::Pick;
        }
        if j.carrying && at_face(y.feet, target) {
            let edit = Edit {
                pos: target,
                tile: Tile::Footing,
            };
            return match self.footing_denial(edit, ground.grid, centre(y.feet), ground.actors, 2) {
                None => Step::Tap,
                Some(Outcome::WorkOccupied) => Step::Wait(Pause::Occupied),
                Some(Outcome::NoExit) => Step::Wait(Pause::NoExit),
                _ => Step::Wait(Pause::Bearing),
            };
        }
        ground
            .path(
                y,
                |p| {
                    if j.carrying {
                        at_face(p, target)
                    } else {
                        p == y.source
                    }
                },
                target,
            )
            .map_or(Step::Wait(Pause::Obstacle), Step::Walk)
    }

    pub(super) fn advance_crew(
        &mut self,
        grid: &TerrainGrid,
        keepers: &[Vec3<f32>],
        visitors: &[Uuid],
    ) {
        let Some(y) = self.state.yard else { return };
        let Some(j) = y.job else { return };
        if j.pause == Some(Pause::StoreFull) {
            return;
        }
        if self.crew_pending || self.crew_time < Duration::from_millis(STEP_MS) || !self.live() {
            return;
        }
        self.crew_time = Duration::ZERO;
        let authorised = j.actor == self.host
            || (y.grant.is_some_and(|g| g.builder == j.actor)
                && self.guests.contains(j.actor)
                && visitors.contains(&j.actor));
        let actors: Vec<_> = keepers
            .iter()
            .copied()
            .chain(self.dew.map(|d| d.pos))
            .chain(self.dew.and_then(|d| d.family?.child).map(|y| y.pos))
            .collect();
        let step = self.step(
            y,
            j,
            &Ground {
                grid,
                actors: &actors,
            },
            authorised,
        );
        if matches!(step,Step::Wait(reason) if j.pause==Some(reason)) {
            return;
        }
        self.crew_pending = self.jobs.try_send(Job::Step(self.state, step)).is_ok();
    }
}
