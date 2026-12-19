//! Walk from the flag to the mill and across real district terrain. Missing
//! core chunks are reconstructed with the same work and water overlays.
use super::*;
use common::{
    orun::crew::{self, ArchLeg, ArchRun, LoadAxis},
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
        let step = match travel(&g, trip, yard.source, lo, hi) {
            Ok(step) => step,
            Err(reason) if reason != Pause::Occupied && !actors.is_empty() => {
                // A resident can block the walk to the only usable loading face.
                let clear = Ground { actors: &[], ..g };
                Step::Wait(
                    travel(&clear, trip, yard.source, lo, hi)
                        .err()
                        .unwrap_or(Pause::Occupied),
                )
            },
            Err(reason) => Step::Wait(reason),
        };
        // A stalled worker still checks for revoked assignments and permits.
        self.crew_pending = self
            .jobs
            .try_send(Job::Step(self.state, step, Default::default()))
            .is_ok();
    }
}

fn travel(
    g: &Ground<'_>,
    trip: ArchRun,
    home: Vec3<i32>,
    lo: Vec3<i32>,
    hi: Vec3<i32>,
) -> Result<Step, Pause> {
    let seats = orun::plank_cells();
    let within = |p: Vec3<i32>| {
        (lo.x..=hi.x).contains(&p.x)
            && (lo.y..=hi.y).contains(&p.y)
            && (lo.z..=hi.z).contains(&p.z)
            && !seats.contains(&p)
            && p != trip.bench
    };
    let dock = |p| crew::at_arch(p).then_some(LoadAxis::X);
    if g.taken(trip.feet) {
        return Err(Pause::Occupied);
    }
    match trip.leg {
        ArchLeg::Fetch => {
            let mut tried = Vec::new();
            let mut blocked = Pause::Obstacle;
            while let Some(approach) = g.walk(
                trip.feet,
                |p| crew::at_rack(p, trip.bench) && !tried.contains(&p),
                within,
            ) {
                let pickup = *approach.last().ok_or(Pause::Obstacle)?;
                match g.transport(pickup, LoadAxis::along(trip.bench, pickup), dock, within) {
                    Ok(_) => return Ok(approach.get(1).copied().map_or(Step::Pick, Step::Walk)),
                    Err(Pause::Occupied) => blocked = Pause::Occupied,
                    Err(p @ Pause::Turn(_)) if blocked == Pause::Obstacle => blocked = p,
                    _ => {},
                }
                tried.push(pickup);
            }
            Err(blocked)
        },
        ArchLeg::Loaded => {
            let path = g.transport(trip.feet, trip.axis, dock, within)?;
            if let Some(&p) = path.get(1) {
                return Ok(Step::Walk(p));
            }
            if seats.iter().any(|p| g.taken(*p)) {
                return Err(Pause::Occupied);
            }
            if district::arch::matches(false, |p| g.grid.get(p).ok().copied())
                && district::arch::matches(true, |p| {
                    if seats.contains(&p) {
                        Some(district::arch::surface(true))
                    } else {
                        g.grid.get(p).ok().copied()
                    }
                })
            {
                Ok(Step::Tap)
            } else {
                Err(Pause::Obstacle)
            }
        },
        ArchLeg::Home => g
            .walk(trip.feet, |p| p == home, within)
            .map(|path| path.get(1).copied().map_or(Step::Home, Step::Walk))
            .ok_or(Pause::Obstacle),
    }
}
