//! One hand-work unit occupies [p, p + 1). The palette is shared by the
//! chalk preview, the authoritative room and the native chunk projection.
use super::{Outcome, REACH, SITES, local};
use crate::{
    terrain::{Block, BlockKind as K, CoordinateConversions, TerrainGrid, exploration},
    vol::ReadVol,
};
use serde::{Deserialize, Serialize};
use vek::{Rgb, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Tile {
    Cut = 0,
    Fill = 1,
    Footing = 2,
    Deck = 3,
}

impl Tile {
    pub fn next(self) -> Self {
        match self {
            Self::Cut => Self::Fill,
            Self::Fill => Self::Footing,
            Self::Footing => Self::Deck,
            Self::Deck => Self::Cut,
        }
    }

    pub fn block(self) -> Block {
        match self {
            Self::Cut => Block::empty(),
            Self::Fill => Block::new(K::Earth, Rgb::new(155, 100, 60)),
            Self::Footing => Block::new(K::Rock, Rgb::new(116, 143, 149)),
            Self::Deck => Block::new(K::Wood, Rgb::new(188, 121, 58)),
        }
    }

    /// The same bill applies to construction and dismantling. A socketless
    /// footing is packed from two loads of spoil, a deck from one shared log.
    pub fn cost(self) -> (i64, i64) {
        match self {
            Self::Cut => (0, 0),
            Self::Fill => (1, 0),
            Self::Footing => (2, 0),
            Self::Deck => (0, 1),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    pub pos: Vec3<i32>,
    pub tile: Tile,
}

pub fn in_bounds(pos: Vec3<i32>) -> bool {
    let min = exploration::MIN;
    (min.x..min.x + exploration::SIDE).contains(&pos.x)
        && (min.y..min.y + exploration::SIDE).contains(&pos.y)
        && (-1024..4096).contains(&pos.z)
}

pub fn reserved(p: Vec3<i32>) -> bool {
    if !in_bounds(p) {
        return true;
    }
    let q = local(p.xy());
    let at = |x: i32, y: i32, r: i32| (q.x - x).abs() <= r && (q.y - y).abs() <= r;
    // Spawn, the pump and its bearing plates, gallery roof and service
    // pocket, and the two landings of the shared tread. Dynamic verification
    // sets (including the channels) are checked separately by the caller.
    SITES.iter().any(|(_, s)| at(s.x, s.y, 2))
        || ((96..=123).contains(&q.x) && (388..=410).contains(&q.y))
        // Keep the start-to-fork route available during recovery.
        || ((107..=117).contains(&q.x) && (369..=387).contains(&q.y))
        || ((340..=347).contains(&q.x) && (242..=249).contains(&q.y))
        || at(super::PLANK.x, super::PLANK.y, 2)
}

pub fn occupied(p: Vec3<i32>, feet: Vec3<f32>) -> bool {
    let d = feet - p.as_::<f32>();
    (-0.45..1.45).contains(&d.x) && (-0.45..1.45).contains(&d.y) && (-1.95..1.15).contains(&d.z)
}

fn soil(b: Block) -> bool {
    matches!(
        b.kind(),
        K::Grass | K::Earth | K::Rock | K::WeakRock | K::Sand | K::Snow
    )
}

impl Edit {
    pub fn target(self) -> Vec3<f32> { self.pos.as_::<f32>() + Vec3::broadcast(0.5) }

    pub fn check(
        self,
        terrain: &TerrainGrid,
        feet: Vec3<f32>,
        fill: i64,
        logs: i64,
        installed: impl Fn(Vec3<i32>) -> Option<Tile>,
        protected: impl Fn(Vec3<i32>) -> bool,
    ) -> Result<(), Outcome> {
        let p = self.pos;
        if reserved(p) || protected(p) {
            return Err(Outcome::Protected);
        }
        let eye = feet + Vec3::unit_z();
        let range = self.target().distance(eye);
        if !range.is_finite() || range > REACH {
            return Err(Outcome::OutOfReach);
        }
        let read = |q: Vec3<i32>| {
            if !terrain.contains_key_real(q.xy().wpos_to_cpos()) {
                return Err(Outcome::Obstructed);
            }
            terrain.get(q).copied().map_err(|_| Outcome::Obstructed)
        };
        let old = read(p)?;
        let previous = installed(p);
        if previous.is_some_and(|tile| tile.block() != old) {
            return Err(Outcome::Stale);
        }
        if occupied(p, feet) {
            return Err(Outcome::WorkOccupied);
        }
        let up = Vec3::unit_z();
        // Centre rays can hit the bank in front of a visible floor.
        // Test the centres of the faces that actually face the keeper.
        let visible = |point| {
            let mut first = None;
            let mut loaded = true;
            let (_, hit) = terrain
                .ray(eye, point)
                .for_each(|b, q| {
                    loaded &= terrain.contains_key_real(q.xy().wpos_to_cpos());
                    if b.is_solid() {
                        first = Some(q);
                    }
                })
                .until(Block::is_solid)
                .cast();
            loaded
                && match self.tile {
                    Tile::Cut => first == Some(p) && matches!(hit, Ok(Some(_))),
                    _ => matches!(hit, Ok(None)),
                }
        };
        if self.tile == Tile::Cut {
            let center = self.target();
            let seen = [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()]
                .into_iter()
                .any(|axis: Vec3<f32>| {
                    let distance = (eye - center).dot(axis);
                    distance.abs() >= 0.5 && visible(center + axis * (distance.signum() * 0.49))
                });
            if !seen || !(soil(old) || previous == Some(Tile::Deck)) {
                return Err(Outcome::Obstructed);
            }
            if installed(p + up).is_some_and(|t| t != Tile::Cut) {
                return Err(Outcome::Bearing);
            }
            // Do not undermine a built-in instrument or open a hole under
            // a liquid without a measured hydraulic edge.
            let above = read(p + up)?;
            if protected(p + up) || above.kind().is_liquid() || (above.is_solid() && !soil(above)) {
                return Err(Outcome::Protected);
            }
        } else {
            if old != Block::empty() || !visible(self.target()) {
                return Err(Outcome::Obstructed);
            }
            let base = p - up;
            let supported = match self.tile {
                Tile::Deck => installed(base) == Some(Tile::Footing),
                _ => soil(read(base)?) && !protected(base),
            };
            if !supported {
                return Err(Outcome::Bearing);
            }
            let (earth, timber) = self.tile.cost();
            if fill < earth {
                return Err(Outcome::NeedFill);
            }
            if logs < timber {
                return Err(Outcome::NeedTimber);
            }
        }
        Ok(())
    }
}

pub const EXIT_RADIUS: i32 = 12;

// Compare walkable escapes before and after a change. Limit the search to
// the work site. Missing chunks, liquids and head-high ledges are not exits.
pub fn blocks_exit(
    grid: &TerrainGrid,
    feet: Vec3<f32>,
    origin: Vec3<i32>,
    replace: impl Fn(Vec3<i32>) -> Option<Block>,
) -> bool {
    use std::collections::{HashSet, VecDeque};
    let target = origin.as_::<f32>() + Vec3::broadcast(0.5);
    if !feet.distance(target).is_finite() || feet.distance(target) >= EXIT_RADIUS as f32 {
        return false;
    }
    let start = (feet + Vec3::unit_z() * 0.05).map(|v| v.floor() as i32);
    let pass = |changed: bool| {
        let read = |p: Vec3<i32>| {
            if changed && let Some(b) = replace(p) {
                return Some(b);
            }
            if !grid.contains_key_real(p.xy().wpos_to_cpos()) {
                return None;
            }
            grid.get(p).ok().copied()
        };
        let up = Vec3::unit_z();
        let free = |p| read(p).is_some_and(|b| !b.is_solid() && !b.kind().is_liquid());
        let stands = |p| free(p) && free(p + up) && read(p - up).is_some_and(|b| b.is_solid());
        if !stands(start) {
            return false;
        }
        let mut queue = VecDeque::from([start]);
        let mut seen = HashSet::from([start]);
        while let Some(p) = queue.pop_front() {
            let delta = (p - origin).map(i32::abs);
            if delta.x.max(delta.y).max(delta.z) >= EXIT_RADIUS {
                return true;
            }
            for d in [
                Vec3::unit_x(),
                -Vec3::unit_x(),
                Vec3::unit_y(),
                -Vec3::unit_y(),
            ] {
                for rise in [0, 1, -1] {
                    let q = p + d + up * rise;
                    if !seen.contains(&q)
                        && stands(q)
                        && (rise == 0 || free(if rise > 0 { p } else { q } + up * 2))
                    {
                        seen.insert(q);
                        queue.push_back(q);
                    }
                }
            }
        }
        false
    };
    !pass(true) && pass(false)
}
