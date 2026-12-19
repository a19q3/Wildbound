//! Advance one laden animal from its committed position. Use the same
//! clearance, steps and collision rules on both sides of a streaming seam.
use common::{
    orun::{
        self,
        crew::{
            Ground, at_rack,
            caravan::{Leg, Run, Trail},
        },
        work::Tile,
    },
    terrain::TerrainGrid,
    vol::{ReadVol, WriteVol},
};
use vek::Vec3;

pub type Cell = Vec3<i32>;

pub fn served(farm: Cell, intake: Cell) -> bool {
    [farm, intake]
        .into_iter()
        .all(|p| orun::inside(orun::local(p.xy())))
        && farm.x.abs_diff(intake.x) <= 96
        && farm.y.abs_diff(intake.y) <= 96
        && farm.z.abs_diff(intake.z) <= 16
}

pub fn limits(run: Run) -> (Cell, Cell) {
    let margin = Vec3::broadcast(12);
    (
        run.farm.map2(run.intake, i32::min) - margin,
        run.farm.map2(run.intake, i32::max) + margin,
    )
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Step {
    Hold,
    Broken,
    Walk(Cell),
    Handoff,
}

pub struct Proposal {
    pub run: Run,
    pub revision: i64,
    pub step: Step,
    // Only produced on a new interruption, or to verify an advertised repair.
    // Chunks are shared until the counterfactual write.
    surface: Option<Box<TerrainGrid>>,
}

impl Proposal {
    pub fn survey(run: Run, revision: i64, ground: &Ground<'_>) -> Self {
        let step = next(run, ground);
        let inspect = run.feet.is_some()
            && run.leg != Leg::Recall
            && match run.trail {
                Trail::Clear | Trail::Occupied => step == Step::Broken && revision > run.surveyed,
                Trail::Gap(_) => step != Step::Broken,
                Trail::Broken => false,
            };
        Self {
            run,
            revision,
            step,
            surface: inspect.then(|| Box::new(ground.grid.clone())),
        }
    }

    pub fn inspecting(&self) -> bool { self.surface.is_some() }

    /// The missing support must change reachability in both directions.
    /// Test the actual replacement, independently of residents on the path.
    pub fn decisive(&self, pos: Cell, tile: Tile) -> bool {
        let Some(grid) = self.surface.as_deref() else {
            return false;
        };
        let opening = self.step == Step::Broken;
        let (present, swap) = if opening {
            (Tile::Cut, Tile::Fill)
        } else {
            (tile, Tile::Cut)
        };
        if grid.get(pos).ok() != Some(&present.block()) {
            return false;
        }
        let mut copy = grid.clone();
        if copy.set(pos, swap.block()).is_err() {
            return false;
        }
        let without_traffic = Ground {
            drips: &[],
            grid: &copy,
            actors: &[],
        };
        (path(self.run, &without_traffic) != Step::Hold) == opening
    }
}

pub fn next(run: Run, ground: &Ground<'_>) -> Step {
    let step = path(run, ground);
    if step == Step::Hold
        && (ground.actors.is_empty()
            || path(run, &Ground {
                drips: ground.drips,
                grid: ground.grid,
                actors: &[],
            }) == Step::Hold)
    {
        Step::Broken
    } else {
        step
    }
}

fn path(run: Run, ground: &Ground<'_>) -> Step {
    let (lo, hi) = limits(run);
    let within = |p: Cell| {
        p != run.farm
            && p != run.intake
            && orun::inside(orun::local(p.xy()))
            && (lo.x..=hi.x).contains(&p.x)
            && (lo.y..=hi.y).contains(&p.y)
            && (lo.z..=hi.z).contains(&p.z)
    };
    let goal = |p| at_rack(p, run.destination());
    if let Some(p) = run.feet {
        if !ground.stands(p) || ground.taken(p) {
            return Step::Hold;
        }
        if goal(p) {
            return Step::Handoff;
        }
        return ground
            .haul(p, goal, within)
            .and_then(|v| v.get(1).copied())
            .map_or(Step::Hold, Step::Walk);
    }
    // Before loading, choose the nearest reachable rack face. After
    // loading there is no search for a new origin on a blocked route.
    [
        Cell::unit_x(),
        Cell::unit_y(),
        -Cell::unit_x(),
        -Cell::unit_y(),
    ]
    .into_iter()
    .flat_map(|d| [run.farm + d, run.farm + d - Cell::unit_z()])
    .filter(|&p| within(p) && !ground.taken(p))
    .filter_map(|p| ground.haul(p, goal, within).map(|path| (path.len(), p)))
    .min_by_key(|&(distance, _)| distance)
    .map_or(Step::Hold, |(_, p)| Step::Walk(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::{
        orun::{crew::caravan::Leg, work::Tile},
        terrain::{Block, CoordinateConversions, MapSizeLg, TerrainChunk, TerrainGrid},
        uuid::Uuid,
        vol::WriteVol,
    };
    use std::sync::Arc;
    use vek::Vec2;

    #[test]
    fn laden_trip_crosses_four_chunks_and_waits_for_the_same_span_on_both_legs() {
        let farm = orun::world(Vec2::new(124, 384)).with_z(orun::SEA + 1);
        let east = Cell::unit_x();
        let intake = farm + east * 96;
        assert!(served(farm, intake));
        assert!(!served(farm, intake + east));
        let mut grid = TerrainGrid::new(
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(orun::SEA)),
        )
        .unwrap();
        let floor = |x: i32| farm + east * x - Cell::unit_z();
        let mut chunks = 0;
        let plank = Tile::Footing.block();
        for x in 0..=96 {
            let key = floor(x).xy().wpos_to_cpos();
            if !grid.contains_key_real(key) {
                grid.insert(key, Arc::new(TerrainChunk::water(orun::SEA)));
                chunks += 1;
            }
            grid.set(floor(x), plank).unwrap();
        }
        assert_eq!(chunks, 4);
        let mut trip = Run {
            order: Uuid::new_v4(),
            carrier: Uuid::new_v4(),
            actor: Uuid::new_v4(),
            farm,
            intake,
            feet: None,
            leg: Leg::Payment,
            price: orun::crew::caravan::Price::Two,
            cursor: 0,
            surveyed: 3,
            trail: Trail::Clear,
        };
        // The same consignment can bypass a wet short lane. Water
        // alone cannot strand it on a one-plank road.
        let p = farm + east;
        let side = Cell::unit_y();
        let mut bypass = grid.clone();
        for x in 1..=3 {
            let cell = floor(x) + side;
            let key = cell.xy().wpos_to_cpos();
            if !bypass.contains_key_real(key) {
                bypass.insert(key, Arc::new(TerrainChunk::water(orun::SEA)));
            }
            bypass.set(cell, plank).unwrap();
        }
        let drip = orun::work::eaves::Drip {
            feet: p + east,
            roof: p + east - side + Cell::unit_z() * 2,
        };
        let loaded = Run { feet: Some(p), ..trip };
        let road = Ground { grid: &bypass, actors: &[], drips: &[drip] };
        assert_eq!(next(loaded, &road), Step::Walk(p + side));
        assert_eq!(next(loaded, &Ground { grid: &grid, ..road }), Step::Walk(drip.feet));

        let step = |run, grid: &TerrainGrid| next(run, &Ground { drips: &[], grid, actors: &[] });
        for (leg, start, end, dx) in [(Leg::Payment, 1, 95, 1), (Leg::Boards, 95, 1, -1)] {
            trip.leg = leg;
            if trip.feet.is_none() {
                let first = farm + east * start;
                assert_eq!(step(trip, &grid), Step::Walk(first));
                trip.feet = Some(first);
            }
            let mut x = start;
            while x != end {
                if x + dx == 48 {
                    let gap = floor(48);
                    let bystander = [orun::crew::centre(gap + Cell::unit_z())];
                    let survey = |run, revision, grid: &TerrainGrid| {
                        Proposal::survey(run, revision, &Ground {
                            drips: &[],
                            grid,
                            actors: &bystander,
                        })
                    };
                    let traffic = survey(trip, 4, &grid);
                    assert_eq!(traffic.step, Step::Hold);
                    assert!(!traffic.inspecting());
                    grid.set(gap, Tile::Cut.block()).unwrap();
                    let blocked = survey(trip, 5, &grid);
                    assert_eq!(blocked.step, Step::Broken);
                    assert!(blocked.decisive(gap, Tile::Fill));
                    assert!(!blocked.decisive(gap + Cell::unit_y(), Tile::Fill));
                    assert!(
                        !survey(
                            Run {
                                leg: Leg::Recall,
                                ..trip
                            },
                            5,
                            &grid
                        )
                        .inspecting()
                    );
                    grid.set(gap, plank).unwrap();
                    trip.trail = Trail::Gap(orun::crew::caravan::Gap {
                        pos: gap,
                        damage: 5,
                        log: Some(Uuid::new_v4()),
                    });
                    let reopened = survey(trip, 6, &grid);
                    assert_eq!(reopened.step, Step::Hold);
                    assert!(reopened.decisive(gap, Tile::Footing));
                    assert!(!reopened.decisive(gap, Tile::Fill));
                    // A new parallel span already works without this tile.
                    for n in 47..=49 {
                        grid.set(floor(n) - Cell::unit_y(), plank).unwrap();
                    }
                    let detour = survey(trip, 7, &grid);
                    assert!(matches!(detour.step, Step::Walk(_)));
                    assert!(!detour.decisive(gap, Tile::Footing));
                    for n in 47..=49 {
                        grid.set(
                            floor(n) - Cell::unit_y(),
                            Block::air(common::terrain::SpriteKind::Empty),
                        )
                        .unwrap();
                    }
                    trip.trail = Trail::Clear;
                }
                x += dx;
                let at = farm + east * x;
                assert_eq!(step(trip, &grid), Step::Walk(at));
                trip.feet = Some(at);
            }
            assert_eq!(step(trip, &grid), Step::Handoff);
        }
    }
}
