//! A route is a forecast for the current load. The next simulation beat can
//! replace it. No cell in this message authorises a move or a handoff.
use serde::{Deserialize, Serialize};
use vek::Vec3;

type Cell = Vec3<i32>;

/// Four headings and three possible grades fit in one nibble. A winding
/// road longer than the preview keeps its full distance on the chalk card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackRoad {
    steps: u32,
    edges: [u32; 32],
}

impl PackRoad {
    pub const LIMIT: usize = 256;

    /// The first cell is the new committed foot position.
    pub fn from_path(path: &[Cell]) -> Option<Self> {
        let steps = u32::try_from(path.len().checked_sub(1)?).ok()?;
        let mut road = Self { steps, edges: [0; 32] };
        for (i, pair) in path.windows(2).take(Self::LIMIT).enumerate() {
            let d = pair[1] - pair[0];
            let bearing = match (d.x, d.y) {
                (1, 0) => 0,
                (0, 1) => 1,
                (-1, 0) => 2,
                (0, -1) => 3,
                _ => return None,
            };
            if !(-1..=1).contains(&d.z) {
                return None;
            }
            let code = bearing + 4 * (d.z + 1) as u32;
            road.edges[i / 8] |= code << (4 * (i % 8));
        }
        Some(road)
    }

    pub fn steps(&self) -> u32 { self.steps }

    /// Include the foot position, then only the steps actually transmitted.
    pub fn cells(&self, feet: Cell) -> impl Iterator<Item = Cell> + '_ {
        let moves = (0..Self::LIMIT.min(self.steps as usize)).scan(feet, |at, i| {
            let code = (self.edges[i / 8] >> (4 * (i % 8))) & 15;
            let dz = (code / 4) as i32 - 1;
            if dz > 1 {
                return None;
            }
            let (dx, dy) = [(1, 0), (0, 1), (-1, 0), (0, -1)][(code % 4) as usize];
            *at += Vec3::new(dx, dy, dz);
            Some(*at)
        });
        std::iter::once(feet).chain(moves)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_heading_and_grade_round_trips_without_inventing_a_long_tail() {
        let start = Cell::new(159, 31, 14);
        let mut cells = vec![start];
        for _ in 0..24 {
            for dz in -1..=1 {
                for (x, y) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                    cells.push(*cells.last().unwrap() + Cell::new(x, y, dz));
                }
            }
        }
        for size in [1, 2, 8, 9, 10, 256, 257, cells.len()] {
            let road = PackRoad::from_path(&cells[..size]).unwrap();
            assert_eq!(road.steps() as usize, size - 1);
            assert!(road.cells(start).eq(cells[..size.min(257)].iter().copied()));
        }
        for d in [Cell::zero(), Cell::new(1, 1, 0), Cell::new(0, -1, 2)] {
            assert!(PackRoad::from_path(&[start, start + d]).is_none());
        }
        assert!(PackRoad::from_path(&[]).is_none());
    }
}
