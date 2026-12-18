//! A branch joins a side of the header to the front of the outlet.
//! A free surface loses pressure on the descent. A sealed run keeps its
//! source head across a dip, but cannot lift above that head.
use super::{Cell, Plan, header};
use crate::orun::work::Tile;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Line {
    #[default]
    Detached,
    Gap,
    Uphill,
    Shut,
    Joined {
        sections: u32,
        open: u32,
        rows: u8,
    },
}

impl Line {
    pub fn valid(self, plan: Plan) -> bool {
        if plan.connected() || !(1..=2).contains(&plan.head()) {
            return self == Self::Detached;
        }
        match self {
            Self::Joined {
                sections,
                open,
                rows,
            } => {
                sections > 0
                    && open <= sections
                    && (1..=plan.head()).contains(&i32::from(rows))
                    && (open > 0 || i32::from(rows) == plan.head())
            },
            _ => true,
        }
    }

    /// Search by distance, then prefer more rows and a usable return pipe.
    /// Keep alternate pressure states at a junction. A shorter open path
    /// must not discard a longer sealed path that can reach the upper bed.
    pub fn trace(plan: Plan, parts: &HashMap<Cell, Tile>) -> Self {
        if plan.connected() || !(1..=2).contains(&plan.head()) || !plan.valid() {
            return Self::Detached;
        }
        let mut queue = VecDeque::new();
        let mut seen = HashSet::new();
        let mut best = None;
        let mut found = false;
        let mut uphill = false;
        let mut shut = false;
        let z = Cell::unit_z();
        let x = Cell::unit_x();
        let y = Cell::unit_y();
        let head = plan.head() as u8;
        let mut enqueue = |queue: &mut VecDeque<_>,
                           from: Cell,
                           dir: Cell,
                           rows: u8,
                           steps: u32,
                           open: u32,
                           closed: bool| {
            for dz in [0, -1, 1] {
                let p = from + dir + z * dz;
                let Some(t @ (Tile::Gutter | Tile::Sleeve | Tile::Valve | Tile::ShutValve)) =
                    parts.get(&p).copied()
                else {
                    continue;
                };
                found = true;
                let level = p.z - header().z;
                if level > i32::from(rows) || (t == Tile::Gutter && (dz > 0 || level < 1)) {
                    uphill = true;
                    continue;
                }
                let rows = if t == Tile::Gutter { level as u8 } else { rows };
                let open = open + u32::from(t == Tile::Gutter);
                let closed = closed || t == Tile::ShutValve;
                if seen.insert((p, rows, open == 0, closed)) {
                    queue.push_back((p, rows, steps + 1, open, closed));
                }
            }
        };
        enqueue(&mut queue, plan.outlet, plan.face(), head, 0, 0, false);
        while let Some((p, rows, steps, open, closed)) = queue.pop_front() {
            let offset = p - header();
            if offset.x.abs() + offset.y.abs() == 1 && (0..=2).contains(&offset.z) {
                if closed {
                    // Only diagnose a shut valve if it really separates the
                    // outlet from the header. Other branches may still work.
                    shut = true;
                    continue;
                }
                let key = (
                    rows,
                    open == 0,
                    std::cmp::Reverse(steps),
                    std::cmp::Reverse(open),
                );
                if best.is_none_or(|b| key > b) {
                    best = Some(key);
                }
            }
            for dir in [y, -y, x, -x] {
                enqueue(&mut queue, p, dir, rows, steps, open, closed);
            }
        }
        if let Some((rows, _, std::cmp::Reverse(sections), std::cmp::Reverse(open))) = best {
            Self::Joined {
                sections,
                open,
                rows,
            }
        } else if shut {
            Self::Shut
        } else if uphill {
            Self::Uphill
        } else if found {
            Self::Gap
        } else {
            Self::Detached
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Tile::*;

    #[test]
    fn the_same_grade_can_water_one_or_two_rows_and_a_break_is_dry() {
        let y = Cell::unit_y();
        let z = Cell::unit_z();
        let high = Plan::new(header() + 3 * y + 2 * z, 0);
        let a = header() + 2 * y + z;
        let b = a - y;
        let mut parts = HashMap::from([(a, Gutter), (b, Gutter)]);
        assert_eq!(Line::trace(high, &parts), Line::Joined {
            sections: 2,
            open: 2,
            rows: 1
        });
        parts.remove(&b);
        assert_eq!(Line::trace(high, &parts), Line::Gap);
        parts.insert(b + z, Gutter);
        assert_eq!(Line::trace(high, &parts), Line::Uphill);
        parts.insert(a, Sleeve);
        parts.insert(b + z, Sleeve);
        assert_eq!(Line::trace(high, &parts), Line::Joined {
            sections: 2,
            open: 0,
            rows: 2
        });
        assert_eq!(
            Line::trace(Plan::new(high.outlet - z, 0), &parts),
            Line::Uphill
        );
        assert_eq!(
            Line::trace(Plan::new(high.outlet, 1), &parts),
            Line::Detached
        );
    }

    #[test]
    fn valves_isolate_one_branch_without_starving_the_bypass() {
        let x = Cell::unit_x();
        let y = Cell::unit_y();
        let z = Cell::unit_z();
        let source = Plan::new(header() + y * 3 + z * 2, 0);
        let a = source.outlet - y;
        let b = a - y;
        let mut parts = HashMap::from([(a, Tile::Valve), (b, Tile::ShutValve)]);
        assert_eq!(Line::trace(source, &parts), Line::Shut);
        for p in [a + x, b + x, b + x - y] {
            parts.insert(p, Sleeve);
        }
        assert_eq!(Line::trace(source, &parts), Line::Joined {
            sections: 4,
            open: 0,
            rows: 2
        });
        parts.insert(a, Tile::ShutValve);
        assert_eq!(Line::trace(source, &parts), Line::Shut);
        parts.remove(&a);
        assert_eq!(Line::trace(source, &parts), Line::Detached);
    }

    #[test]
    fn alternate_sealed_loop_beats_a_shorter_open_branch() {
        let x = Cell::unit_x();
        let y = Cell::unit_y();
        let z = Cell::unit_z();
        let high = Plan::new(header() + 4 * y + 2 * z, 0);
        let a = high.outlet - y;
        let mut parts = HashMap::from([(a, Sleeve), (a - y - z, Gutter), (a - 2 * y - z, Gutter)]);
        for i in 0..=3 {
            parts.insert(a - x - i * y, Sleeve);
        }
        assert_eq!(Line::trace(high, &parts), Line::Joined {
            sections: 5,
            open: 0,
            rows: 2
        });
        parts.remove(&(a - x - y));
        assert_eq!(Line::trace(high, &parts), Line::Joined {
            sections: 3,
            open: 2,
            rows: 1
        });
    }
}
