use super::{Block, Outcome, Session, State, TerrainChunk, TerrainGrid, Uuid, Vec3};
use common::{
    orun::{
        crew, jug,
        tank::{self, Op, Tank},
        work,
    },
    terrain::CoordinateConversions,
    vol::{ReadVol, WriteVol},
};
use vek::Vec2;

pub(super) fn restore(key: Vec2<i32>, chunk: &mut TerrainChunk, tank: Option<Tank>) {
    let origin = key.cpos_to_wpos().with_z(0);
    let mut patch = |p: Vec3<i32>, b| {
        if p.xy().wpos_to_cpos() == key {
            chunk.set(p - origin, b).expect("validated cistern cell");
        }
    };
    patch(tank::header(), tank::cap());
    if let Some(t) = tank {
        for (p, b) in t.blocks() {
            patch(p, b);
        }
    }
}

pub(super) fn project(state: &State, old: Option<Tank>, new: Option<Tank>) {
    if old == new {
        return;
    }
    let terrain = state.terrain();
    let apply = |p: Vec3<i32>, b| {
        if terrain.contains_key_real(p.xy().wpos_to_cpos()) && terrain.get(p).ok() != Some(&b) {
            state.set_block(p, b);
        }
    };
    if let Some(t) = old {
        for (p, _) in t.blocks() {
            if !new.is_some_and(|n| n.plan.contains(p)) {
                apply(p, Block::empty());
            }
        }
    }
    if let Some(t) = new {
        for (p, b) in t.blocks() {
            apply(p, b);
        }
    }
}

impl Session {
    pub(super) fn tank_denial(
        &self,
        actor: Uuid,
        epoch: i64,
        op: Op,
        grid: &TerrainGrid,
        feet: Vec3<f32>,
        keepers: &[Vec3<f32>],
    ) -> Option<Outcome> {
        use Outcome::*;
        let sites = self.home.as_ref().map_or(&[][..], |h| h.workshops(actor));
        if actor != self.host && sites.is_empty() {
            return Some(HostOnly);
        }
        if epoch != self.state.epoch {
            return Some(Stale);
        }
        let s = self.state;
        let plan = match op {
            Op::Place(plan) => {
                if !plan.valid() {
                    return Some(Protected);
                }
                if s.tank.is_some() {
                    return Some(Reserved);
                }
                if s.joinery.free_elbows(false, self.dew.is_some_and(|d| d.cistern.is_some())) <= 0 {
                    return Some(NeedElbow);
                }
                plan
            },
            _ => match s.tank {
                Some(t) if Some(t.id) == op.unit() => t.plan,
                _ => return Some(Stale),
            },
        };
        if actor != self.host && !sites.iter().any(|&w| plan.permitted(w)) {
            return Some(HostOnly);
        }
        let eye = feet + Vec3::unit_z();
        if matches!(op, Op::Fetch(_)) {
            if eye.distance(jug::pool()) > common::orun::REACH {
                return Some(OutOfReach);
            }
            return (!super::carry::reachable(grid, eye, true, s.jug)).then_some(Obstructed);
        }
        if !matches!(op, Op::Place(_) | Op::Pack(_)) {
            if !eye.distance(plan.tap()).is_finite()
                || eye.distance(plan.tap()) > common::orun::REACH
            {
                return Some(OutOfReach);
            }
            if !grid.contains_key_real(plan.inlet().xy().wpos_to_cpos())
                || !matches!(
                    grid.ray(eye, plan.tap()).until(Block::is_solid).cast().1,
                    Ok(None)
                )
            {
                return Some(Obstructed);
            }
            return None;
        }
        let placing = matches!(op, Op::Place(_));
        if plan.connected() && grid.get(tank::header()).ok() != Some(&tank::cap()) {
            return Some(TankOffline);
        }
        let actors = keepers
            .iter()
            .copied()
            .chain(self.dew.map(|d| d.pos))
            .chain(self.dew.and_then(|d| d.family?.child).map(|y| y.pos))
            .chain(s.yard.map(|y| crew::centre(y.feet)));
        if let Err(reason) = plan.check(
            grid,
            feet,
            placing,
            |p| self.checks.iter().any(|c| c.covers(p)) || s.yard.is_some_and(|y| y.held(p)),
            |p| actors.clone().any(|a| work::occupied(p, a)),
        ) {
            return Some(reason);
        }
        if actors
            .into_iter()
            .any(|a| plan.blocks_exit(grid, a, placing))
        {
            return Some(NoExit);
        }
        None
    }
}

pub(super) struct Conditions {
    pub weather: common::weather::WeatherGrid,
    pub rain: Option<Gauge>,
}

#[derive(Clone, Copy)]
pub(super) struct Gauge {
    pub unit: Uuid,
    pub revision: i64,
    pub catchment: tank::Catchment,
}

impl Session {
    pub(super) fn conditions(&mut self, state: &State) -> Conditions {
        use specs::WorldExt;
        let weather = (*state.ecs().read_resource::<common::weather::WeatherGrid>()).clone();
        let rain = self.state.tank.map(|t| {
            let grid = state.terrain();
            // A distant resident should not have to keep the roof rendered.
            // Reuse the workers' invalidated-on-edit terrain cache.
            let centre = t.plan.outlet.xy();
            for dx in [-5, 5] {
                for dy in [-5, 5] {
                    let key = (centre + Vec2::new(dx, dy)).wpos_to_cpos();
                    if grid.contains_key_real(key) || self.crew_chunks.contains_key(&key) {
                        continue;
                    }
                    if let Some(mut chunk) = super::district::generate(key, self.overlay()) {
                        self.restore_plate(key, &mut chunk);
                        self.crew_chunks.insert(key, std::sync::Arc::new(chunk));
                    }
                }
            }
            let catchment = t.plan.survey_eaves(
                |key| grid.get_key_real(key).or_else(|| self.crew_chunks.get(&key).map(|c| c.as_ref())),
                |p| self.work_tile(p),
                |p| !self.surfaces.values().any(|s| s.cells.iter().any(|(e, _)| e.pos == p)),
                |p| weather.get_interpolated(p.xy().as_::<f32>() + 0.5).rain,
            );
            Gauge { unit: t.id, revision: self.state.revision, catchment }
        });
        Conditions { weather, rain }
    }
}
