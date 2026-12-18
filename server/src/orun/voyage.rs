use super::*;
use common::vol::WriteVol;
use common_net::msg::orun::voyage::{Chart, Port, Request};
use vek::{Rgb, Vec2};

pub(super) fn key() -> Vec2<i32> { orun::world(Vec2::new(110, 405)).wpos_to_cpos() }

// The brass chart rail and blue locker sit in the protected forecourt.
pub(super) fn mark(k: Vec2<i32>, chunk: &mut TerrainChunk) {
    if k != key() {
        return;
    }
    for (x, ink) in [(110, [225, 154, 69]), (103, [62, 153, 164])] {
        for dx in -1..=1 {
            for dz in 0..=1 {
                let p = orun::world(Vec2::new(x + dx, 407)).with_z(orun::SEA + 24 + dz);
                let block = if dz == 0 {
                    Block::new(common::terrain::BlockKind::Wood, Rgb::new(97, 61, 39))
                } else {
                    Block::new(common::terrain::BlockKind::Misc, Rgb::from(ink))
                };
                chunk
                    .set(p - k.cpos_to_wpos().with_z(0), block)
                    .expect("chart rail");
            }
        }
    }
}

impl Room {
    pub(crate) fn voyage(
        &self,
        actor: Uuid,
        pos: Vec3<f32>,
        grid: &TerrainGrid,
        crew: &[Uuid],
        req: Request,
    ) {
        let Some(r) = &self.0 else { return };
        let station = req.action.station();
        let target = station.pos() + Vec3::unit_z();
        let eye = pos + Vec3::unit_z();
        if r.live()
            && self.admitted(actor)
            && r.state.epoch == req.epoch
            && r.chart.sequence == req.sequence
            && r.chart.at(pos) == Some(station)
            && grid.contains_key_real(target.xy().map(|a| a.floor() as i32).wpos_to_cpos())
            && grid
                .get(target.map(|a| a.floor() as i32))
                .is_ok_and(|b| !b.is_solid())
            && (eye.distance_squared(target) < 0.0001
                || matches!(
                    grid.ray(eye, target).until(Block::is_solid).cast().1,
                    Ok(None)
                ))
        {
            let _ = r
                .jobs
                .try_send(Job::Voyage(actor, crew.to_vec(), req, Instant::now()));
        }
    }
}

impl Session {
    pub(super) fn project_channel(&self, chart: &Chart, now: i64, state: &State) {
        for (p, b) in world::pelagos::channel(chart.flowing(now), chart.sample.is_some()) {
            if state.terrain().contains_key_real(p.xy().wpos_to_cpos()) {
                state.set_block(p, b);
            }
        }
    }

    pub(super) fn project_chart(&mut self, chart: Chart, state: &State) {
        if self.chart.latch_until != chart.latch_until || self.chart.sample != chart.sample {
            self.project_channel(&chart, self.pump.ms, state);
        }
        if chart.port == Port::Pelagos && self.chart.port != chart.port {
            let ecs = state.ecs();
            for (e, p) in (&ecs.entities(), &ecs.read_storage::<Player>()).join() {
                if !chart.allowed(p.uuid()) {
                    state.emit_event_now(ClientDisconnectEvent(
                        e,
                        comp::DisconnectReason::ClientRequested,
                    ));
                }
            }
        }
        self.chart = chart;
    }
}
