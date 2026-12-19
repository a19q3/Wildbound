use super::*;
use common::vol::WriteVol;
use common_net::msg::orun::voyage::{Action, Chart, Crossing, Port, Request, TreadPlan, refuge};
use vek::{Rgb, Vec2};

pub(super) fn key() -> Vec2<i32> { orun::world(Vec2::new(110, 405)).wpos_to_cpos() }

// Inlaid end caps on the chart rail reflect the two delivered techniques.
pub(super) fn caps(chart: &Chart) -> [(Vec3<i32>, Block); 2] {
    let lamp = |x, on, colour: [u8; 3]| (
        orun::world(Vec2::new(x,407)).with_z(orun::SEA + 25),
        if on { Block::new(common::terrain::BlockKind::GlowingRock, Rgb::from(colour)) }
        else { Block::new(common::terrain::BlockKind::Misc, Rgb::new(225,154,69)) }
    );
    [lamp(109, chart.tools.timing, [61,226,201]), lamp(111, chart.tools.collar, [255,108,21])]
}

pub(super) fn lanterns(pulse: Pulse) -> [(Vec3<i32>, Block); 2] {
    use common::terrain::BlockKind::{GlowingRock, Misc};
    let lamp = match pulse.refuge() {
        None => Block::new(Misc, Rgb::new(215, 146, 68)),
        Some(refuge::Signal::High) => Block::new(GlowingRock, Rgb::new(70, 237, 198)),
        Some(refuge::Signal::Low) => Block::new(GlowingRock, Rgb::new(255, 161, 51)),
    };
    refuge::lamps().map(|p| (p, lamp))
}

// The brass chart rail and blue locker sit in the protected forecourt.
pub(super) fn mark(k: Vec2<i32>, chunk: &mut TerrainChunk, chart: &Chart, pulse: Pulse) {
    if k != key() {
        return;
    }
    for (p, block) in chart.basin(pulse.ms) {
        let local = p - k.cpos_to_wpos().with_z(0);
        chunk.set(local - Vec3::unit_z(), Block::new(common::terrain::BlockKind::Rock, Rgb::new(55, 112, 122))).expect("basin tiles");
        chunk.set(local, block).expect("basin water");
    }
    refuge::build(|p, block| {
        chunk.set(p - k.cpos_to_wpos().with_z(0), block).expect("refuge deck");
    });
    for (p, block) in lanterns(pulse) {
        chunk.set(p - k.cpos_to_wpos().with_z(0), block).expect("refuge light");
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
    for (p, block) in caps(chart) {
        chunk.set(p - k.cpos_to_wpos().with_z(0), block).expect("rail caps");
    }
}

// The bollard operates one rig. Reject a partial load, an altered bed or
// headroom, and a keeper on any part of the installation during recovery.
fn clear_span(chart: &Chart, grid: &TerrainGrid, keepers: &[Vec3<f32>], actor: Vec3<f32>) -> bool {
    let crossing = chart.passage.as_ref().and_then(|t| t.span);
    let empty = |p| !keepers.iter().copied().chain([actor]).any(|feet| orun::work::occupied(p, feet));
    let read = |p: Vec3<i32>| {
        if !grid.contains_key_real(p.xy().wpos_to_cpos()) { return None; }
        grid.get(p).ok().copied()
    };
    let (row, left, right) = if let Some(c) = crossing {
        let Some(layout) = c.layout() else { return false };
        let mut left = i32::MAX;
        let mut right = i32::MIN;
        for e in layout.parts {
            if !empty(e.pos) { return false; }
            left = left.min(e.pos.x);
            right = right.max(e.pos.x);
        }
        let mid = Crossing::centre();
        for x in left..=right {
            let base = Vec3::new(x, mid.y, orun::SEA);
            if !(5..=6).all(|z| read(base + Vec3::unit_z()*z).is_some_and(|b| b.kind().is_air()))
                || (x-mid.x).abs() <= 1 && !read(base-Vec3::unit_z()*2).is_some_and(|b| b.is_solid())
            {
                return false;
            }
        }
        (mid.y, left, right)
    } else {
        let p = TreadPlan::pier();
        if !TreadPlan::cells().into_iter().chain([p, p-Vec3::unit_z()]).all(empty) {
            return false;
        }
        (p.y, p.x-1, p.x+1)
    };
    world::pelagos::crossing_cells(chart.walk(), chart.installed_span())
        .filter(|(p, _)| p.y == row && (left..=right).contains(&p.x))
        .all(|(p, block)| read(p) == Some(block))
}

impl Room {
    pub(crate) fn voyage(
        &self,
        actor: Uuid,
        pos: Vec3<f32>,
        grid: &TerrainGrid,
        crew: &[Uuid],
        keepers: &[Vec3<f32>],
        req: Request,
    ) -> bool {
        let Some(r) = &self.0 else { return false };
        let chart = r.fleet.view(&r.chart, actor);
        let station = req.action.station(chart.port);
        if matches!(req.action, Action::Chip | Action::Finish(_)) {
            let anchor = station.pos().floor().as_::<i32>();
            if chart.port != Port::Mordane || (pos.z - station.pos().z).abs() > 0.8
                || !grid.get(anchor - Vec3::unit_z()).is_ok_and(|b| b.is_solid())
                || world::mordane::face_cells(chart.face())
                    .filter(|(p, _)| (p.x - anchor.x).abs() <= 1)
                    .any(|(p,b)| !grid.contains_key_real(p.xy().wpos_to_cpos()) || grid.get(p).ok() != Some(&b))
            {
                return false;
            }
        }
        let Some((here, rail)) = chart.rail(pos, r.pump.refuge()) else { return false };
        if here != station { return false; }
        let loft = rail == refuge::landing();
        if loft {
            let feet = pos.floor().as_::<i32>();
            if !grid.contains_key_real(feet.xy().wpos_to_cpos())
                || !grid.get(feet - Vec3::unit_z()).is_ok_and(|b| b.is_solid())
                || !grid.get(feet).is_ok_and(|b| b.kind().is_air())
                || !grid.get(feet + Vec3::unit_z()).is_ok_and(|b| b.kind().is_air())
            {
                return false;
            }
        }
        let target = rail + Vec3::unit_z();
        let eye = pos + Vec3::unit_z();
        if matches!(req.action, Action::FollowInk | Action::ReadInk | Action::EastLatch) {
            use common_net::msg::orun::voyage::{CENTRE, SHORE_DROP, SHORE_SPAN};
            // Both approaches must be loaded. A sighting from another flood
            // teaches the rigging, but cannot stand in for water here today.
            let block = |q: Vec3<i32>| {
                if !grid.contains_key_real(q.xy().wpos_to_cpos()) { return None; }
                grid.get(q).ok().copied()
            };
            let deck = orun::SEA + 1;
            let surface = deck - i32::from(SHORE_DROP);
            let water = (14..14 + i32::from(SHORE_SPAN)).all(|x| {
                let q = (CENTRE + Vec2::new(x, 17)).with_z(surface);
                block(q).is_some_and(|b| b.kind() == common::terrain::BlockKind::Water)
                    && (1..=2).all(|i| block(q + Vec3::unit_z() * i).is_some_and(|b| b.kind().is_air()))
            });
            if !water || (pos.z - station.pos().z).abs() > 0.8
                || [13, 17].into_iter().any(|x| {
                    let p = (CENTRE + Vec2::new(x, 17)).with_z(deck);
                    !block(p).is_some_and(|b| b.is_solid())
                })
            {
                return false;
            }
        }
        if let Action::Scrape(choice) = req.action {
            use common_net::msg::orun::voyage::CENTRE;
            let cell = |y| (CENTRE + Vec2::new(7, y)).with_z(orun::SEA + 1);
            if !chart.can_scrape(r.pump.ms, choice) || (pos.z - station.pos().z).abs() > 0.8
                || !grid.contains_key_real(cell(22).xy().wpos_to_cpos())
                || !grid.get(cell(20)).is_ok_and(|b| b.is_solid())
                || !grid.get(cell(22)).is_ok_and(|b| b.kind() == common::terrain::BlockKind::Water)
                || !grid.get(cell(22) + Vec3::unit_z()).is_ok_and(|b| b.kind().is_air())
            {
                return false;
            }
        }
        if let Action::FitDeck(install) = req.action {
            let crossing = chart.passage.as_ref().and_then(|t| t.span);
            let winch = if crossing.is_some() { Crossing::centre() } else { TreadPlan::pier() };
            if !chart.can_work(r.pump.ms, install)
                || eye.distance(winch.as_::<f32>() + Vec3::broadcast(0.5)) > orun::REACH
                || !clear_span(&chart, grid, keepers, pos)
            {
                return false;
            }
        }
        if r.live()
            && self.admitted(actor)
            && r.state.epoch == req.epoch
            && chart.sequence == req.sequence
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
            let party = r.fleet.present(actor, req.action, crew);
            r.jobs
                .try_send(Job::Voyage { actor, crew: party, req, sent: Instant::now(), loft })
                .is_ok()
        } else {
            false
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

    pub(super) fn project_chart(&mut self, (home, fleet): super::fleet::Dispatch, state: &State) {
        let chart = fleet.coast(&home, Port::Pelagos);
        let old_delta = self.fleet.coast(&self.chart, Port::Pelagos);
        if self.chart.tools != chart.tools && state.terrain().contains_key_real(key()) {
            for (p, block) in caps(&chart) {
                state.set_block(p, block);
            }
        }
        let face = fleet.coast(&home, Port::Mordane).face();
        if self.fleet.coast(&self.chart, Port::Mordane).face() != face {
            let grid = state.terrain();
            for (p, b) in world::mordane::face_cells(face) {
                if grid.contains_key_real(p.xy().wpos_to_cpos()) {
                    state.set_block(p, b);
                }
            }
        }
        if old_delta.walk() != chart.walk() || old_delta.installed_span() != chart.installed_span() {
            let grid = state.terrain();
            // Compare committed overlays. Two changes may be queued in a
            // single frame before the terrain grid has caught up.
            for ((p, b), (old, previous)) in world::pelagos::crossing_cells(chart.walk(), chart.installed_span())
                .zip(world::pelagos::crossing_cells(old_delta.walk(), old_delta.installed_span()))
            {
                debug_assert_eq!(p, old);
                if b != previous && grid.contains_key_real(p.xy().wpos_to_cpos()) {
                    state.set_block(p, b);
                }
            }
        }
        if old_delta.intake() != chart.intake() {
            let grid = state.terrain();
            for ((p, b), (old, previous)) in world::pelagos::intake_cells(chart.intake())
                .zip(world::pelagos::intake_cells(old_delta.intake()))
            {
                debug_assert_eq!(p, old);
                if b != previous && grid.contains_key_real(p.xy().wpos_to_cpos()) {
                    state.set_block(p, b);
                }
            }
        }
        if old_delta.latch_until != chart.latch_until || old_delta.sample != chart.sample {
            self.project_channel(&chart, self.pump.ms, state);
        }
        if !fleet.listed && chart.port != Port::Orun && self.chart.port != chart.port {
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
        self.chart = home;
        self.fleet = fleet;
    }
}
