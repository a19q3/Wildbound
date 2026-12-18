//! Replace a solid component in one revision. No intermediate hole, free
//! material or window for another keeper to spend the recovered part.
use super::{Action, Bill, Cycle, Edit, Outcome, TerrainGrid, Tile, Workshop};
use serde::{Deserialize, Serialize};
use vek::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refit {
    pub from: Tile,
    pub edit: Edit,
}

impl Tile {
    /// Only single-cell solids with the same function and collision envelope.
    /// Live machinery, service lines and ground cuts have their own tools.
    fn family(self) -> &'static [Tile] {
        use Tile::*;
        match self {
            Fill | Footing => &[Fill, Footing],
            Post | Pier | Beam | Lintel => &[Post, Pier, Beam, Lintel],
            Deck | Stair | Floor => &[Deck, Stair, Floor],
            Roof | Panel => &[Roof, Panel],
            _ => &[],
        }
    }
}

impl Refit {
    pub fn first(pos: Vec3<i32>, from: Tile) -> Option<Self> {
        let tile = *from.family().iter().find(|&&t| t != from)?;
        Some(Self {
            from,
            edit: Edit { pos, tile },
        })
    }

    pub fn cycle(&mut self) {
        let family = self.from.family();
        for tile in family
            .iter()
            .chain(family)
            .skip_while(|&&t| t != self.edit.tile)
            .skip(1)
        {
            if *tile != self.from {
                self.edit.tile = *tile;
                break;
            }
        }
    }

    pub fn reserved(self, s: crate::orun::Snapshot) -> bool {
        let p = self.edit.pos;
        s.tank.is_some_and(|t| t.plan.holds(p))
            || s.yard.is_some_and(|y| {
                y.held(p)
                    || (y.job.is_some_and(|j| j.assembly.is_some())
                        && s.joinery.drawing.is_some_and(|sheet| {
                            sheet.includes(Edit {
                                pos: p,
                                tile: self.from,
                            })
                        }))
            })
    }

    pub fn permits(self, workshop: Workshop) -> bool {
        workshop.permits(self.edit)
            && workshop.permits(Edit {
                tile: self.from,
                ..self.edit
            })
    }

    /// The same board can go straight back into the structure. Only the
    /// difference goes through shared stock, including a zero-change receipt.
    pub fn delta(self) -> Bill {
        let a = self.from.cost();
        let b = self.edit.tile.cost();
        Bill {
            fill: a.fill - b.fill,
            logs: a.logs - b.logs,
            bricks: a.bricks - b.bricks,
            shingles: a.shingles - b.shingles,
            boards: a.boards - b.boards,
            cord: a.cord - b.cord,
            ..Bill::default()
        }
    }

    pub fn check(
        self,
        terrain: &TerrainGrid,
        feet: Vec3<f32>,
        stock: Bill,
        cycle: Option<Cycle>,
        installed: impl Fn(Vec3<i32>) -> Option<Tile>,
        protected: impl Fn(Vec3<i32>) -> bool,
    ) -> Result<(), Outcome> {
        self.edit.inspect(
            terrain,
            feet,
            Action::Refit(self.from, stock),
            cycle,
            installed,
            protected,
        )
    }

    pub fn quote(
        self,
        stock: Bill,
        cycle: Option<Cycle>,
        installed: impl Fn(Vec3<i32>) -> Option<Tile>,
    ) -> Result<Bill, Outcome> {
        let Edit { pos: p, tile } = self.edit;
        if super::reserved(p)
            || installed(p) != Some(self.from)
            || self.from == tile
            || !self.from.family().contains(&tile)
            || cycle.is_some()
        {
            return Err(Outcome::Stale);
        }
        // Quote placement against an empty socket. Its cost is covered here
        // only to isolate the structural test from the final net stock test.
        self.edit.quote(
            tile.cost(),
            None,
            |q| if q == p { None } else { installed(q) },
        )?;
        self.bearings(&installed).map_err(|_| Outcome::Bearing)?;
        let bill = self.delta();
        stock.covers(bill)?;
        Ok(bill)
    }

    /// The chalk marks the first part that would lose its support. Inspect
    /// in a fixed order so every keeper sees the same part on a shared seam.
    pub fn bearings(self, installed: impl Fn(Vec3<i32>) -> Option<Tile>) -> Result<(), Vec3<i32>> {
        use Tile::*;
        let Edit { pos: p, tile } = self.edit;
        let up = Vec3::unit_z();
        let after = |q| if q == p { Some(tile) } else { installed(q) };
        // A socket can support the cell above, a side span, a stair on
        // the next level, or a seated roof that carries an adjacent eave.
        let neighbours = [
            Vec3::unit_x(),
            -Vec3::unit_x(),
            Vec3::unit_y(),
            -Vec3::unit_y(),
        ];
        for q in [p + up]
            .into_iter()
            .chain(neighbours.into_iter().flat_map(|d| [p + d, p + d + up]))
        {
            let Some(dep) = installed(q).filter(|t| *t != Cut) else {
                continue;
            };
            if q == p + up && !dep.can_rest_on(tile) {
                return Err(q);
            }
            if matches!(
                dep,
                Footing
                    | Fill
                    | Deck
                    | Press
                    | Splitter
                    | Kiln
                    | Pier
                    | Lintel
                    | Roof
                    | Post
                    | Beam
                    | Panel
                    | Floor
                    | Stair
            ) {
                Edit { pos: q, tile: dep }
                    .quote(dep.cost(), None, |v| if v == q { None } else { after(v) })
                    .map_err(|_| q)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orun::{SEA, world};
    use Tile::*;
    use vek::Vec2;

    fn at(from: Tile, tile: Tile) -> Refit {
        let pos = world(Vec2::new(124, 384)).with_z(SEA + 25);
        Refit {
            from,
            edit: Edit { pos, tile },
        }
    }

    #[test]
    fn every_offered_exchange_is_reversible_and_respects_both_permissions() {
        let public = Workshop {
            east: 124,
            south: 384,
            level: 24,
            timber: false,
        };
        let mut count = 0;
        for from in [
            Fill, Footing, Post, Pier, Beam, Lintel, Deck, Stair, Floor, Roof, Panel,
        ] {
            let mut op = Refit::first(at(from, from).edit.pos, from).unwrap();
            let first = op;
            let mut options = Vec::new();
            loop {
                let to = op.edit.tile;
                assert_ne!(from, to);
                assert!(!options.contains(&to));
                options.push(to);
                assert_eq!(op.delta(), -at(to, from).delta());
                assert_eq!(op.permits(public), from != Deck && to != Deck);
                assert!(from.block().is_solid() && to.block().is_solid());
                count += 1;
                op.cycle();
                if op == first {
                    break;
                }
            }
            assert_eq!(options.len() + 1, from.family().len());
        }
        assert_eq!(count, 22);
        for denied in [
            Cut, Valve, ShutValve, Gutter, Sleeve, Press, Kiln, Coppice, Bench,
        ] {
            let op = at(denied, Footing);
            assert!(Refit::first(op.edit.pos, denied).is_none());
            assert_eq!(
                op.quote(Footing.cost(), None, |_| Some(denied)),
                Err(Outcome::Stale)
            );
        }
    }

    #[test]
    fn check_the_eave_beyond_the_seat_and_every_kind_of_live_service() {
        let up = Vec3::unit_z();
        let east = Vec3::unit_x();
        let op = at(Roof, Panel);
        let p = op.edit.pos;
        let work = |eave| {
            op.quote(Panel.cost(), None, |q| {
                if q == p || (eave && q == p + east) {
                    Some(Roof)
                } else if q == p - up {
                    Some(Pier)
                } else {
                    None
                }
            })
        };
        assert_eq!(work(true), Err(Outcome::Bearing));
        assert_eq!(work(false), Ok(op.delta()));
        let tread = at(Floor, Stair);
        for service in [
            Bench, Gutter, Valve, ShutValve, Sleeve, Twister, SplitBlock, Post,
        ] {
            let installed = |q| {
                if q == p {
                    Some(Floor)
                } else if q == p - up {
                    Some(Footing)
                } else if q == p + up {
                    Some(service)
                } else if q == p + east {
                    Some(Post)
                } else {
                    None
                }
            };
            assert_eq!(tread.bearings(installed), Err(p + up));
            assert_eq!(
                tread.quote(Bill::default(), None, installed),
                Err(Outcome::Bearing),
                "{service:?}"
            );
        }
    }

    #[test]
    fn charge_just_one_more_board_and_preserve_the_beams_load() {
        let op = at(Post, Beam);
        let p = op.edit.pos;
        let east = Vec3::unit_x();
        let installed = |q| {
            if q == p || q == p + east {
                Some(Post)
            } else if q == p - east {
                Some(Floor)
            } else {
                None
            }
        };
        assert_eq!(
            op.quote(Bill::default(), None, installed),
            Err(Outcome::NeedBoards)
        );
        assert_eq!(op.quote(Post.cost(), None, installed), Ok(-Post.cost()));
        let stock = Pier.cost();
        let pier = at(Post, Pier);
        assert_eq!(
            pier.quote(stock, None, |q| if q == p { Some(Post) } else { None }),
            Err(Outcome::NeedPier)
        );
    }
}
