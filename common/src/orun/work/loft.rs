//! Sun and crosswind are local to the drying rack. A blocked pair keeps its
//! paid reeds until the keeper restores shade and two opposite open faces.
use super::{TerrainGrid, Tile};
use crate::{terrain::CoordinateConversions, vol::ReadVol};
use vek::Vec3;

type Cell = Vec3<i32>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Air {
    pub covered: bool,
    pub overhead: bool,
    pub faces: [bool; 4],
}

impl Air {
    pub fn ready(self) -> bool {
        self.covered && self.overhead && self.faces.chunks_exact(2).any(|pair| pair[0] && pair[1])
    }
}

pub fn sides(p: Cell) -> [Cell; 4] {
    let x = Cell::unit_x();
    let y = Cell::unit_y();
    [p - x, p + x, p - y, p + y]
}

/// Read the same obstructions for a placed workbench and a drying rack.
/// Native banks, fluids and unknown terrain never count as a clear face.
pub fn contact(grid: &TerrainGrid, p: Cell, overlay: Option<Tile>) -> Option<Tile> {
    if let Some(t @ (Tile::Roof | Tile::Panel)) = overlay {
        Some(t)
    } else if grid.contains_key_real(p.xy().wpos_to_cpos())
        && grid
            .get(p)
            .is_ok_and(|b| !b.is_solid() && !b.kind().is_liquid())
    {
        None
    } else {
        Some(Tile::Fill)
    }
}

pub fn inspect(p: Cell, at: impl Fn(Cell) -> Option<Tile>) -> Air {
    let z = Cell::unit_z();
    let free = |q| matches!(at(q), None | Some(Tile::Cut));
    Air {
        covered: matches!(at(p + z * 2), Some(Tile::Panel | Tile::Roof)),
        overhead: free(p + z),
        faces: sides(p).map(|q| free(q) && free(q + z)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orun::{
        Outcome,
        work::{Bill, Edit, Refit, Tile::*},
    };
    #[test]
    fn only_opposite_faces_under_a_local_roof_dry_reeds() {
        let p = Cell::zero();
        let z = Cell::unit_z();
        for mask in 0..16 {
            let air = inspect(p, |q| {
                if q == p + 2 * z {
                    return Some(Panel);
                }
                sides(p).iter().enumerate().find_map(|(i, side)| {
                    (q == *side + z * (i as i32 % 2) && mask & (1 << i) == 0).then_some(Post)
                })
            });
            assert_eq!(air.ready(), mask & 3 == 3 || mask & 12 == 12);
        }
        assert!(!inspect(p, |q| (q == p + 3 * z).then_some(Roof)).ready());
        assert!(!inspect(p, |q| (q.z > 0 && q.xy() == p.xy()).then_some(Roof)).ready());
        assert!(inspect(p, |q| (q == p + 2 * z).then_some(Roof)).ready());
    }

    #[test]
    fn keep_the_slatted_floor_until_the_rack_comes_down() {
        let p = Cell::zero();
        let base = p - Cell::unit_z();
        let edit = Edit {
            pos: p,
            tile: DryingRack,
        };
        let paid = DryingRack.cost();
        assert_eq!(
            edit.quote(paid, None, |q| (q == base).then_some(Deck)),
            Err(Outcome::NeedLoft)
        );
        assert_eq!(
            edit.quote(paid, None, |q| (q == base).then_some(Floor)),
            Ok((Outcome::Built, -paid))
        );
        let built = |q| {
            if q == p {
                Some(DryingRack)
            } else if q == base {
                Some(Floor)
            } else {
                None
            }
        };
        let op = Refit {
            from: Floor,
            edit: Edit {
                pos: base,
                tile: Stair,
            },
        };
        assert_eq!(op.bearings(built), Err(p));
        assert_eq!(
            Edit {
                pos: base,
                tile: Cut
            }
            .quote(Bill::default(), None, built),
            Err(Outcome::Bearing)
        );
    }
}
