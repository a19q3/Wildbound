//! Resolve each load from current terrain. An unfunded part or a missing
//! support must not stall a different part the carrier can build now.
use super::*;
use common::orun::{
    crew::{Assembly, Freight, Trail},
    work::orders::Product,
};

fn pause(reason: Outcome) -> Pause {
    use Outcome::*;
    match reason {
        WorkOccupied => Pause::Occupied,
        NoExit => Pause::NoExit,
        NeedPost | NeedBase | NeedPier | NeedStair | NeedSpan | Bearing | NeedRoofSeat => {
            Pause::Bearing
        },
        NeedBrick | NeedTimber | NeedShingle | NeedFill | NeedBoards | NeedCord => Pause::Supplies,
        _ => Pause::Obstacle,
    }
}

fn route(y: Yard, site: Option<Vec3<i32>>, ground: &Ground<'_>) -> Result<Trail, Pause> {
    if site.is_some_and(|p| ground.taken(p)) || ground.taken(y.feet) {
        return Err(Pause::Occupied);
    }
    ground.assembly(y, site).ok_or_else(|| {
        let clear = Ground {
            drips: ground.drips,
            grid: ground.grid,
            actors: &[],
        };
        if clear.assembly(y, site).is_some() {
            Pause::Occupied
        } else {
            Pause::Obstacle
        }
    })
}

impl Session {
    /// Re-run the worker's own loaded route and placement checks at the
    /// flag. A job can still be paused from before the last terrain edit.
    pub(in crate::orun) fn roof_access(
        &self,
        roof: common_net::msg::orun::parcel::Roof,
        grid: &TerrainGrid,
        actors: &[Vec3<f32>],
    ) -> bool {
        let Some(y) = self.state.yard.filter(|y| y.source == roof.flag) else {
            return false;
        };
        let Some(j) = y.job.filter(|j| j.id == roof.job) else {
            return false;
        };
        let Some((_, e)) = j
            .assembly
            .zip(self.state.joinery.drawing)
            .and_then(|(a, sheet)| a.parts(&sheet).find(|(bit, _)| *bit == roof.bit))
        else {
            return false;
        };
        e.tile == Tile::Panel
            && e.pos == roof.panel
            && self
                .inspect_part(
                    y,
                    e,
                    &Ground {
                        grid,
                        actors,
                        drips: &[],
                    },
                    e.tile.cost(),
                )
                .is_ok()
    }

    fn inspect_part(
        &self,
        y: Yard,
        edit: Edit,
        ground: &Ground<'_>,
        stock: work::Bill,
    ) -> Result<Trail, Pause> {
        if !y.contains(edit.pos)
            || edit.pos.xy() == y.source.xy()
            || self.work_tile(edit.pos).is_some_and(|t| t != Tile::Cut)
        {
            return Err(Pause::Obstacle);
        }
        let path = route(y, Some(edit.pos), ground)?;
        let face = *path.loaded.last().unwrap();
        if let Some(reason) =
            self.placement_denial(edit, ground.grid, centre(face), ground.actors, stock)
        {
            return Err(pause(reason));
        }
        Ok(path)
    }

    pub(super) fn assemble(&self, y: Yard, j: Haul, a: Assembly, ground: &Ground<'_>) -> Step {
        // After each installation walk all the way back. A recall also
        // brings the exact unspent kit back, even if the site is blocked.
        if a.remaining == 0 || (!j.carrying && y.feet != y.source) {
            return match route(y, None, ground) {
                Err(reason) => Step::Wait(reason),
                Ok(path) => path.home.get(1).copied().map_or(Step::Home, Step::Walk),
            };
        }
        let Some(sheet) = self.state.joinery.drawing.filter(|s| s.pin.is_some()) else {
            return Step::Wait(Pause::Permission);
        };
        if let Some(tile) = a.load {
            let edit = Edit {
                pos: j.target,
                tile,
            };
            if !a.parts(&sheet).any(|(_, e)| e == edit) {
                return Step::Wait(Pause::Permission);
            }
            return match self.inspect_part(y, edit, ground, tile.cost()) {
                Ok(path) => path.loaded.get(1).copied().map_or(Step::Tap, Step::Walk),
                Err(reason) => Step::Wait(reason),
            };
        }

        let stock = self
            .state
            .joinery
            .reserves
            .spendable(work::Bill::available(self.state, self.builder.is_some()));
        let mut waiting = None;
        let mut missing = work::Bill::default();
        for (_, edit) in a.parts(&sheet) {
            if self.work_tile(edit.pos) == Some(edit.tile) {
                continue;
            }
            match self.inspect_part(y, edit, ground, stock) {
                Ok(_) => return Step::Load(edit),
                Err(reason) => {
                    waiting.get_or_insert(reason);
                    // A shortage cannot override a bad seat, blocked face or exit.
                    if a.supply.is_some() && reason == Pause::Supplies {
                        let cost = edit.tile.cost();
                        if (cost.boards > stock.boards || cost.cord > stock.cord)
                            && self.inspect_part(y, edit, ground, cost).is_ok()
                        {
                            missing.boards = missing.boards.max(cost.boards - stock.boards);
                            missing.cord = missing.cord.max(cost.cord - stock.cord);
                        }
                    }
                },
            }
        }
        // Exhaust runnable kits first. Take only one finished pair, then
        // quote the drawing again at the flag, including any hand work.
        if missing.boards > 0 || missing.cord > 0 {
            return self.supply_run(y, j, ground, missing);
        }
        waiting.map_or(Step::Home, Step::Wait)
    }

    fn supply_run(&self, y: Yard, j: Haul, ground: &Ground<'_>, missing: work::Bill) -> Step {
        let mut pause = Pause::Supplies;
        let mut best = None;
        for e in self.yard_edits(y) {
            let product = match e.tile {
                Tile::Bench if missing.boards > 0 => Product::Boards,
                Tile::DryingRack if missing.cord > 0 => Product::Cord,
                _ => continue,
            };
            let p = e.pos;
            if j.workshop.is_some()
                && !self
                    .home
                    .as_ref()
                    .and_then(|h| h.workshop(j.actor))
                    .is_some_and(|site| site.permits_station(p, product))
            {
                continue;
            }
            if y.held(p)
                || self.state.tank.is_some_and(|t| t.plan.holds(p))
                || !self
                    .work_clock(p)
                    .and_then(|c| c.order)
                    .is_some_and(|o| o.product == product && o.ready > 0)
            {
                continue;
            }
            let Ok(path) = ground.freight(y, p, Freight::pair(product, None), false) else {
                pause = Pause::Obstacle;
                continue;
            };
            let rank = (path.approach.len() + path.loaded.len(), p.into_array());
            if best.is_none_or(|(old, _)| rank < old) {
                best = Some((rank, Step::Fetch(p, product)));
            }
        }
        best.map_or(Step::Wait(pause), |(_, step)| step)
    }
}
