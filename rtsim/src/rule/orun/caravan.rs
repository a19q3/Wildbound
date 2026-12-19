//! Advance one laden animal from its committed position. Use the same
//! clearance, steps and collision rules on both sides of a streaming seam.
use common::{
    orun::{
        self,
        crew::{
            Ground, LoadAxis, Pause, at_rack,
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
        run.farm.map2(run.pickup, i32::min) - margin,
        run.farm.map2(run.pickup, i32::max) + margin,
    )
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Step {
    Hold,
    Broken,
    Turn(Cell),
    Walk(Cell),
    Handoff,
}

pub struct Proposal {
    pub run: Run,
    pub revision: i64,
    pub step: Step,
    /// The chosen dock-to-dock search, starting at the last surveyed feet.
    path: Vec<Cell>,
    // Only produced on a new interruption, or to verify an advertised repair.
    // Chunks are shared until the counterfactual write.
    surface: Option<Box<TerrainGrid>>,
}

impl Proposal {
    pub fn survey(run: Run, revision: i64, ground: &Ground<'_>) -> Self {
        let (step, path) = route(run, ground);
        let inspect = run.feet.is_some()
            && run.leg != Leg::Recall
            && match run.trail {
                Trail::Clear | Trail::Occupied | Trail::Turn(_) => {
                    step == Step::Broken && revision > run.surveyed
                },
                Trail::Gap(_) => matches!(step, Step::Hold | Step::Walk(_) | Step::Handoff),
                Trail::Broken => false,
            };
        Self {
            run,
            revision,
            step,
            path,
            surface: inspect.then(|| Box::new(ground.grid.clone())),
        }
    }

    /// The writer may publish this suffix only after accepting the step.
    /// The loading face is itself the first step of a new trip.
    pub fn after_walk(&self) -> Option<&[Cell]> {
        let Step::Walk(feet) = self.step else { return None };
        let rest = self.path.get(usize::from(self.run.feet.is_some())..)?;
        (rest.first() == Some(&feet)).then_some(rest)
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
        matches!(
            next(self.run, &without_traffic),
            Step::Walk(_) | Step::Handoff
        ) == opening
    }
}

pub fn next(run: Run, ground: &Ground<'_>) -> Step { route(run, ground).0 }

fn route(run: Run, ground: &Ground<'_>) -> (Step, Vec<Cell>) {
    let (lo, hi) = limits(run);
    let within = |p: Cell| {
        p != run.farm
            && p != run.pickup
            && orun::inside(orun::local(p.xy()))
            && (lo.x..=hi.x).contains(&p.x)
            && (lo.y..=hi.y).contains(&p.y)
            && (lo.z..=hi.z).contains(&p.z)
    };
    let rack = run.destination();
    let dock = |p| at_rack(p, rack).then(|| LoadAxis::along(p, rack));
    if let Some(p) = run.feet {
        return match ground.transport(p, run.axis, dock, within) {
            Ok(path) => (path.get(1).copied().map_or(Step::Handoff, Step::Walk), path),
            Err(Pause::Turn(c)) => (Step::Turn(c), vec![]),
            Err(Pause::Occupied) => (Step::Hold, vec![]),
            Err(_) => (Step::Broken, vec![]),
        };
    }
    // Only an unladen animal can choose another loading face. A face
    // with a clear road and a bystander is better than a low passage.
    let mut blocked = Step::Broken;
    [
        Cell::unit_x(),
        Cell::unit_y(),
        -Cell::unit_x(),
        -Cell::unit_y(),
    ]
    .into_iter()
    .flat_map(|d| [run.farm + d, run.farm + d - Cell::unit_z()])
    .filter(|&p| within(p))
    .filter_map(|p| {
        match ground.transport(p, LoadAxis::along(run.farm, p), dock, within) {
            Ok(path) => return Some((p, path)),
            Err(Pause::Occupied) => blocked = Step::Hold,
            Err(Pause::Turn(c)) if blocked == Step::Broken => blocked = Step::Turn(c),
            _ => {},
        }
        None
    })
    .min_by_key(|(_, path)| path.len())
    .map_or_else(|| (blocked, vec![]), |(p, path)| (Step::Walk(p), path))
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
            pickup: intake,
            from_wheel: false,
            boards: Uuid::new_v4(),
            feet: None,
            leg: Leg::Payment,
            price: orun::crew::caravan::Price::Two,
            cursor: 0,
            axis: LoadAxis::Free,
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
        let loaded = Run {
            feet: Some(p),
            axis: LoadAxis::X,
            ..trip
        };
        let road = Ground {
            grid: &bypass,
            actors: &[],
            drips: &[drip],
        };
        let dry = Proposal::survey(loaded, 4, &road);
        assert_eq!(dry.step, Step::Walk(p + side));
        let path = dry.after_walk().unwrap();
        assert_eq!(path.first(), Some(&(p + side)));
        assert_eq!(path.last(), Some(&(intake - east)));
        assert!(!path.contains(&drip.feet));
        assert_eq!(
            next(loaded, &Ground {
                grid: &grid,
                ..road
            }),
            Step::Walk(drip.feet)
        );

        let step = |run, grid: &TerrainGrid| {
            next(run, &Ground {
                drips: &[],
                grid,
                actors: &[],
            })
        };
        for (leg, start, end, dx) in [(Leg::Payment, 1, 95, 1), (Leg::Boards, 95, 1, -1)] {
            trip.leg = leg;
            if trip.feet.is_none() {
                let first = farm + east * start;
                assert_eq!(step(trip, &grid), Step::Walk(first));
                trip.feet = Some(first);
                trip.axis = LoadAxis::X;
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
                    assert!(traffic.after_walk().is_none());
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

    #[test]
    fn strapped_logs_and_boards_need_the_same_clearance_even_on_recall() {
        let farm = orun::world(Vec2::new(124, 384)).with_z(orun::SEA + 1);
        let x = Cell::unit_x();
        let y = Cell::unit_y();
        let z = Cell::unit_z();
        let corner = farm + x;
        let intake = corner + y * 3;
        let low = corner + z * 2;
        let gap = corner + y - z;
        let mut grid = TerrainGrid::new(
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(orun::SEA)),
        )
        .unwrap();
        for feet in [corner, corner + y, corner + y * 2] {
            let key = feet.xy().wpos_to_cpos();
            if !grid.contains_key_real(key) {
                grid.insert(key, Arc::new(TerrainChunk::water(orun::SEA)));
            }
            grid.set(feet - z, Tile::Footing.block()).unwrap();
        }
        grid.set(low, Tile::Panel.block()).unwrap();
        let mut run = Run {
            order: Uuid::new_v4(),
            carrier: Uuid::new_v4(),
            actor: Uuid::new_v4(),
            farm,
            pickup: intake,
            from_wheel: false,
            boards: Uuid::new_v4(),
            leg: Leg::Payment,
            price: orun::crew::caravan::Price::One,
            feet: None,
            axis: LoadAxis::Free,
            cursor: 0,
            surveyed: 3,
            trail: Trail::Clear,
        };
        let probe = |run, grid: &TerrainGrid, actors: &[Vec3<f32>]| {
            Proposal::survey(run, 4, &Ground {
                grid,
                actors,
                drips: &[],
            })
        };
        assert_eq!(probe(run, &grid, &[]).step, Step::Turn(low));
        // Another loading face can get through. A paid trip cannot teleport there.
        let mut extra = grid.clone();
        extra.set(farm + y - z, Tile::Footing.block()).unwrap();
        assert_eq!(probe(run, &extra, &[]).step, Step::Walk(farm + y));
        run.feet = Some(corner);
        run.axis = LoadAxis::X;
        assert_eq!(probe(run, &extra, &[]).step, Step::Turn(low));
        let traffic = [orun::crew::centre(corner + y)];
        let held = probe(run, &grid, &traffic);
        assert_eq!(held.step, Step::Turn(low));
        assert!(!held.inspecting());
        let mut cut = grid.clone();
        cut.set(gap, Tile::Cut.block()).unwrap();
        let broken = probe(run, &cut, &[]);
        assert_eq!(broken.step, Step::Broken);
        assert!(!broken.decisive(gap, Tile::Fill));
        run.leg = Leg::Recall;
        assert_eq!(probe(run, &grid, &[]).step, Step::Handoff);
        run.axis = LoadAxis::Y;
        for leg in [Leg::Recall, Leg::Boards] {
            run.leg = leg;
            run.feet = Some(corner);
            assert_eq!(probe(run, &grid, &[]).step, Step::Turn(low));
            run.feet = Some(corner + y * 2);
            assert_eq!(probe(run, &grid, &[]).step, Step::Turn(low));
        }
        grid.set(low, Tile::Cut.block()).unwrap();
        assert_eq!(probe(run, &grid, &traffic).step, Step::Hold);
        assert_eq!(probe(run, &grid, &[]).step, Step::Walk(corner + y));
    }
}
