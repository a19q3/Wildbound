//! Resolve each load from current terrain. An unfunded part or a missing
//! support must not stall a different part the carrier can build now.
use super::*;
use common::orun::crew::{Assembly, Trail};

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
        if j.actor != self.host {
            return Step::Wait(Pause::Permission);
        }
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
        for (_, edit) in a.parts(&sheet) {
            if self.work_tile(edit.pos) == Some(edit.tile) {
                continue;
            }
            match self.inspect_part(y, edit, ground, stock) {
                Ok(_) => return Step::Load(edit),
                Err(reason) => {
                    waiting.get_or_insert(reason);
                },
            }
        }
        waiting.map_or(Step::Home, Step::Wait)
    }
}
