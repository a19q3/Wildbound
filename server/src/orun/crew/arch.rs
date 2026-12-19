//! Walk from the flag to the mill and across real district terrain. Missing
//! core chunks are reconstructed with the same work and water overlays.
use super::*;
use common::{
    orun::crew::{self, ArchLeg, ArchRun},
    vol::ReadVol,
};

impl Session {
    pub(super) fn walk_arch(
        &mut self,
        grid: &TerrainGrid,
        keepers: &[Vec3<f32>],
        yard: Yard,
        trip: ArchRun,
        weather: &common::weather::WeatherGrid,
    ) {
        if self.crew_pending || self.crew_time < Duration::from_millis(STEP_MS) || !self.live() {
            return;
        }
        self.crew_time = Duration::ZERO;
        let arch = orun::plank_cells()[1];
        let lo = yard.source.map2(arch, i32::min) - Vec3::broadcast(12);
        let hi = yard.source.map2(arch, i32::max) + Vec3::broadcast(12);
        let surface = self.haul_surface(grid, lo, hi);
        let grid = surface.as_ref().unwrap_or(grid);
        let actors: Vec<_> = keepers
            .iter()
            .copied()
            .chain(
                self.dew
                    .filter(|_| !self.fleet.carrier_away())
                    .map(|d| d.pos),
            )
            .chain(self.dew.and_then(|d| d.family?.child).map(|y| y.pos))
            .collect();
        let drips = self.wet_eaves(grid, weather, lo, hi);
        let g = Ground {
            drips: &drips,
            grid,
            actors: &actors,
        };
        let seats = orun::plank_cells();
        let goal = |p| match trip.leg {
            ArchLeg::Fetch => crew::at_rack(p, trip.bench),
            ArchLeg::Loaded => crew::at_arch(p),
            ArchLeg::Home => p == yard.source,
        };
        let step = if !g.stands(trip.feet) || g.taken(trip.feet) {
            Step::Wait(Pause::Occupied)
        } else if goal(trip.feet) {
            match trip.leg {
                ArchLeg::Fetch => Step::Pick,
                ArchLeg::Home => Step::Home,
                ArchLeg::Loaded if seats.iter().any(|p| g.taken(*p)) => Step::Wait(Pause::Occupied),
                ArchLeg::Loaded
                    if district::arch::matches(false, |p| grid.get(p).ok().copied())
                        && district::arch::matches(true, |p| {
                            if seats.contains(&p) {
                                Some(district::arch::surface(true))
                            } else {
                                grid.get(p).ok().copied()
                            }
                        }) =>
                {
                    Step::Tap
                },
                ArchLeg::Loaded => Step::Wait(Pause::Obstacle),
            }
        } else {
            let within = |p: Vec3<i32>| {
                (lo.x..=hi.x).contains(&p.x)
                    && (lo.y..=hi.y).contains(&p.y)
                    && (lo.z..=hi.z).contains(&p.z)
                    && !seats.contains(&p)
                    && p != trip.bench
            };
            let route = if trip.leg == ArchLeg::Loaded {
                g.haul(trip.feet, goal, within)
            } else {
                g.walk(trip.feet, goal, within)
            };
            route.and_then(|route| route.get(1).copied())
            .map_or(Step::Wait(Pause::Obstacle), Step::Walk)
        };
        // A stalled worker still checks for revoked assignments and permits.
        self.crew_pending = self
            .jobs
            .try_send(Job::Step(self.state, step, Default::default()))
            .is_ok();
    }
}
