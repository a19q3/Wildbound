//! Local inspection of the same two wind lanes used for paid production.
use super::{Client, drawing::Ink};
use common::{
    orun::work::{
        Cycle, Tile,
        loft::{self, Air},
    },
    terrain::CoordinateConversions,
};
use vek::Vec3;

type Cell = Vec3<i32>;

#[derive(Clone, Copy)]
pub struct Rack {
    pub pos: Cell,
    pub air: Air,
    pub cycle: Option<Cycle>,
}

pub fn marks(p: Cell, air: Air) -> Vec<(Cell, Ink)> {
    let z = Cell::unit_z();
    let mut lines = Vec::new();
    if !air.covered {
        lines.push((p + z * 2, Ink::Waiting));
    }
    if !air.overhead {
        lines.push((p + z, Ink::Blocked));
    }
    let crosswind = air.faces.chunks_exact(2).any(|pair| pair[0] && pair[1]);
    for (i, side) in loft::sides(p).into_iter().enumerate() {
        if air.faces[i] && air.faces[i ^ 1] {
            lines.push((side, Ink::Source));
        } else if !air.faces[i] && !crosswind {
            lines.push((side, Ink::Blocked));
        }
    }
    lines
}

impl Client {
    pub fn loft_air(&self, pos: Cell) -> Air {
        let grid = self.state().terrain();
        loft::inspect(pos, |q| loft::contact(&grid, q, self.installed_work(q)))
    }

    pub fn visible_racks(&self, focus: Vec3<f32>) -> Vec<Rack> {
        if self.orun.is_none() {
            return Vec::new();
        }
        const RANGE: f32 = 48.;
        let [lo, hi] = [-RANGE, RANGE].map(|r| {
            let p: Cell = (focus + Vec3::broadcast(r)).floor().as_();
            (p.xy().wpos_to_cpos(), p.z.div_euclid(4))
        });
        let mut near = self
            .orun_sync
            .work_patches()
            .filter(|p| {
                (lo.0.x..=hi.0.x).contains(&p.key.x)
                    && (lo.0.y..=hi.0.y).contains(&p.key.y)
                    && (lo.1..=hi.1).contains(&p.band)
            })
            .flat_map(|p| p.edits())
            .filter_map(|edit| {
                let p = edit.pos;
                (edit.tile == Tile::DryingRack
                    && focus.distance_squared(p.as_()) < RANGE * RANGE
                    && self.state().get_block(p) == Some(edit.tile.block()))
                .then_some(p)
            })
            .collect::<Vec<_>>();
        near.sort_by(|a, b| {
            focus
                .distance_squared(a.as_())
                .total_cmp(&focus.distance_squared(b.as_()))
        });
        near.into_iter()
            .take(12)
            .map(|pos| Rack {
                pos,
                air: self.loft_air(pos),
                cycle: self.orun_sync.patch(pos).and_then(|p| p.cycle(pos)),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_shade_does_not_mark_a_useful_support_for_removal() {
        let p = Cell::zero();
        let air = loft::inspect(p, |q| (q == Cell::unit_y()).then_some(Tile::Post));
        assert_eq!(marks(p, air), vec![
            (Cell::unit_z() * 2, Ink::Waiting),
            (-Cell::unit_x(), Ink::Source),
            (Cell::unit_x(), Ink::Source),
        ]);
        let closed = Air {
            faces: [true, false, true, false],
            covered: true,
            ..air
        };
        assert_eq!(marks(p, closed), vec![
            (Cell::unit_x(), Ink::Blocked),
            (Cell::unit_y(), Ink::Blocked)
        ]);
    }
}
