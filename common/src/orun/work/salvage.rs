//! Inspect an installed component. The list is a local projection only.
//! The room and the locked ledger always inspect one live edit at a time.
use super::{Edit, Tile};
use vek::Vec3;

type Cell = Vec3<i32>;

impl Edit {
    pub fn removal(self) -> Self {
        Self {
            pos: self.pos,
            tile: Tile::Cut,
        }
    }
}

fn sides(p: Cell) -> [Cell; 4] {
    let x = Vec3::unit_x();
    let y = Vec3::unit_y();
    [p + x, p - x, p + y, p - y]
}

/// First component that would lose its seat after removing or exchanging p.
/// Each check reads at most two cells out, including an eave beyond a ridge.
pub(super) fn dependant(
    p: Cell,
    replacement: Option<Tile>,
    installed: &dyn Fn(Cell) -> Option<Tile>,
) -> Option<Cell> {
    use Tile::*;
    let up = Vec3::unit_z();
    let after = |q| if q == p { replacement } else { installed(q) };
    let old = installed(p);
    for q in [p + up]
        .into_iter()
        .chain(sides(p).into_iter().flat_map(|v| [v, v + up]))
    {
        let Some(tile) = installed(q).filter(|&t| t != Cut) else {
            continue;
        };
        if q == p + up {
            match replacement {
                Some(base) if !tile.can_rest_on(base) => return Some(q),
                // Only known spans can bridge a removed component. Never
                // dig out natural ground underneath an installation.
                None if old.is_none_or(|t| t == Cut)
                    || !matches!(tile, Beam | Panel | Floor | Stair | Roof | Lintel) =>
                {
                    return Some(q);
                },
                _ => {},
            }
        } else if q.z == p.z {
            if !matches!(tile, Beam | Floor | Lintel | Roof) {
                continue;
            }
        } else if !matches!(tile, Stair | Panel | Roof) {
            continue;
        }
        if (Edit { pos: q, tile }).placement(after).is_err() {
            return Some(q);
        }
    }
    None
}

/// Entries name installed parts, in removal order, with the selection last.
/// Limit the review to one small section. Nothing is queued or partially
/// approved if tracing reaches the boundary or encounters a cycle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    pub parts: Vec<Edit>,
    pub shores: Vec<Edit>,
}

pub const LIMIT: usize = 32;

impl Review {
    pub fn survey(root: Cell, installed: impl Fn(Cell) -> Option<Tile>) -> Option<Self> {
        let mut parts = Vec::<Edit>::new();
        let mut stack = vec![root];
        let mut shores = vec![];
        while let Some(&p) = stack.last() {
            let tile = installed(p).filter(|t| *t != Tile::Cut)?;
            let live = |q| {
                if parts.iter().any(|e| e.pos == q) {
                    None
                } else {
                    installed(q)
                }
            };
            if let Some(load) = dependant(p, None, &live) {
                if stack.len() + parts.len() >= LIMIT || stack.contains(&load) {
                    return None;
                }
                if p == root && parts.is_empty() {
                    shores = props(p, load, &installed);
                }
                stack.push(load);
            } else {
                parts.push(Edit { pos: p, tile });
                stack.pop();
            }
        }
        Some(Self { parts, shores })
    }
}

// A shore is a real, recoverable post or pier. It has to take the entire
// load without resting on the part it replaces. Terrain, stock, reach,
// occupancy and grants are checked by the usual placement path.
fn props(root: Cell, load: Cell, installed: &dyn Fn(Cell) -> Option<Tile>) -> Vec<Edit> {
    use Tile::*;
    let lower = load - Vec3::unit_z();
    let mut options = vec![];
    for pos in [lower].into_iter().chain(sides(load)).chain(sides(lower)) {
        if pos == root || installed(pos).is_some_and(|t| t != Cut) {
            continue;
        }
        for tile in [Post, Pier] {
            let edit = Edit { pos, tile };
            if edit.placement(installed).is_err() {
                continue;
            }
            let shored = |q| if q == pos { Some(tile) } else { installed(q) };
            if dependant(root, None, &shored).is_none() {
                options.push(edit);
            }
        }
    }
    options
}

#[cfg(test)]
mod tests {
    use super::{Tile::*, *};
    use crate::orun::{Outcome, work::Bill};
    use std::collections::HashMap;

    fn replay(built: &mut HashMap<Cell, Tile>, root: Cell) -> Vec<Tile> {
        let review = Review::survey(root, |p| built.get(&p).copied()).unwrap();
        for part in &review.parts {
            let cut = Edit {
                pos: part.pos,
                tile: Cut,
            };
            assert_eq!(
                cut.quote(Bill::default(), None, |p| built.get(&p).copied()),
                Ok((Outcome::Reclaimed, part.tile.cost()))
            );
            assert_eq!(built.remove(&part.pos), Some(part.tile));
        }
        review.parts.iter().map(|e| e.tile).collect()
    }

    #[test]
    fn walk_both_branches_and_never_claim_a_second_seat() {
        let p = Cell::zero();
        let x = Cell::unit_x();
        let y = Cell::unit_y();
        let z = Cell::unit_z();
        let mut frame = HashMap::from([
            (p, Post),
            (p + x, Beam),
            (p + x * 2, Floor),
            (p - x, Beam),
            (p - x * 2 + z, Panel),
            (p + x + y, Floor),
            (p + x + y + y, Post),
        ]);
        let list = Review::survey(p, |q| frame.get(&q).copied()).unwrap();
        assert!(list.shores.is_empty());
        assert_eq!(replay(&mut frame, p), [Floor, Beam, Panel, Beam, Post]);
        assert_eq!(frame.len(), 2);
    }

    #[test]
    fn a_single_corner_post_can_take_two_crossing_beams() {
        let p = Cell::zero();
        let x = Cell::unit_x();
        let y = Cell::unit_y();
        let frame = HashMap::from([(p, Post), (p + x, Beam), (p + y, Beam)]);
        let list = Review::survey(p, |q| frame.get(&q).copied()).unwrap();
        assert_eq!(list.shores, [Edit {
            pos: p + x + y,
            tile: Post
        }]);
    }

    #[test]
    fn a_prop_must_hold_the_load_after_the_original_post_goes() {
        let p = Cell::zero();
        let x = Cell::unit_x();
        let z = Cell::unit_z();
        let mut frame = HashMap::from([(p, Post), (p + z, Beam), (p + x, Post)]);
        let review = Review::survey(p, |q| frame.get(&q).copied()).unwrap();
        assert_eq!(review.parts.len(), 2);
        assert!(review.shores.contains(&Edit {
            pos: p + x + z,
            tile: Post
        }));
        assert!(review.shores.iter().all(|e| e.pos != p && e.pos != p + z));
        frame.insert(p + x + z, Post);
        assert_eq!(replay(&mut frame, p), [Post]);
        assert_eq!(frame.get(&(p + z)), Some(&Beam));
        assert_eq!(replay(&mut frame, p + x + z), [Beam, Post]);
    }

    #[test]
    fn retain_the_roof_with_its_other_seat_and_stop_at_a_live_pad() {
        let p = Cell::zero();
        let x = Cell::unit_x();
        let z = Cell::unit_z();
        let mut frame = HashMap::from([
            (p, Pier),
            (p + z, Roof),
            (p + z - x, Roof),
            (p + x, Pier),
            (p + x + z, Roof),
        ]);
        assert_eq!(replay(&mut frame, p), [Roof, Pier]);
        assert_eq!(frame.get(&(p + z)), Some(&Roof));
        for service in [Kiln, Press, Bench, Valve, ShutValve, Gutter, Coppice] {
            let mut pad = HashMap::from([(p, Footing), (p + z, service)]);
            assert_eq!(replay(&mut pad, p), [service, Footing]);
        }
    }

    #[test]
    fn never_approve_a_truncated_tower() {
        let p = Cell::zero();
        let tower =
            |q: Cell| (q.x == 0 && q.y == 0 && (0..=LIMIT as i32).contains(&q.z)).then_some(Post);
        assert_eq!(Review::survey(p, tower), None);
        assert_eq!(
            Review::survey(p + Cell::unit_z(), tower)
                .unwrap()
                .parts
                .len(),
            LIMIT
        );
    }
}
