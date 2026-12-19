//! Advance one laden animal from its committed position. Use the same
//! clearance, steps and collision rules on both sides of a streaming seam.
use common::orun::{
    self,
    crew::{Ground, at_rack, caravan::Run},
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
    Walk(Cell),
    Handoff,
}

#[derive(Debug, Copy, Clone)]
pub struct Proposal {
    pub run: Run,
    pub revision: i64,
    pub step: Step,
}

pub fn next(run: Run, ground: &Ground<'_>) -> Step {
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
            .walk(p, goal, within)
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
    .filter_map(|p| ground.walk(p, goal, within).map(|path| (path.len(), p)))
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
            stalled: false,
        };
        let step = |run, grid: &TerrainGrid| next(run, &Ground { grid, actors: &[] });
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
                    grid.set(floor(48), Block::air(common::terrain::SpriteKind::Empty))
                        .unwrap();
                    assert_eq!(step(trip, &grid), Step::Hold);
                    grid.set(floor(48), plank).unwrap();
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
