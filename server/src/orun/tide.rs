//! The quay is a flight of horizontal terrain volumes. The native moving-ground
//! solver carries feet and loose cargo together. There is no per-rider
//! teleport.
use super::{Entity, Room, State, voyage};
use common::{
    comp::{self, Collider, Ori, Pos, Vel, ship::figuredata::VoxelCollider},
    orun,
    terrain::{Block, BlockKind as K},
};
use common_net::{msg::orun::voyage::tide::TRAVEL_MS, sync::WorldSyncExt};
use specs::{Builder, WorldExt};
use std::{sync::Arc, time::Duration};
use vek::{Rgb, Vec2, Vec3};

#[derive(Clone, Copy)]
pub(super) struct Ramp {
    pub(super) treads: [Entity; 3],
    pub(super) lift: f32,
}

// (western edge, width, height at contact). Keep every tread level.
// Even a moderate continuous slope lets a loose load slide off the quay.
const TREADS: [(i32, u32, f32); 3] = [(102, 2, 2.), (104, 2, 4. / 3.), (106, 3, 2. / 3.)];

fn top(i: usize, lift: f32) -> Vec3<f32> {
    let (x, width, height) = TREADS[i];
    let foot = orun::world(Vec2::new(x, 408))
        .with_z(orun::SEA + 24)
        .as_::<f32>();
    // A narrow wood sill keeps the boards clear of the static floor at low water.
    foot + Vec3::new(width as f32 / 2., 0., 0.04 + (height - 0.04) * lift)
}

fn deck(i: usize) -> Collider {
    let (x, width, _) = TREADS[i];
    // A solid skirt down past grade keeps the underside inaccessible at
    // full extension. The static floor and both fixed stairs stay in place.
    let mut wood = VoxelCollider::from_fn(Vec3::new(width, 2, 3), |p| {
        let (kind, rgb) = match (p.z, p.x + x - 102) {
            (2, 0 | 6) => (K::Misc, [217, 155, 79]),
            (2, 1 | 5) => (K::Wood, [63, 150, 145]),
            (2, 3) => (K::Wood, [182, 119, 71]),
            (2, _) => (K::Wood, [149, 87, 52]),
            (_, 0 | 3 | 6) => (K::Misc, [66, 88, 94]),
            _ => (K::Wood, [91, 55, 39]),
        };
        Block::new(kind, Rgb::from(rgb))
    });
    wood.translation.z = -3.;
    Collider::Volume(Arc::new(wood))
}

fn project(state: &mut State, previous: Option<Ramp>, target: f32, dt: Duration) -> Ramp {
    // A missed heartbeat, pressure change or frame hitch must never move
    // the floor the whole stroke under a standing passenger.
    let step = dt.as_secs_f32().min(0.1) * 1000.0 / TRAVEL_MS as f32;
    let lift = previous.map_or(target, |r| target.clamp(r.lift - step, r.lift + step));
    let treads = std::array::from_fn(|i| {
        let pos = Pos(top(i, lift));
        if let Some(r) = previous.filter(|r| state.ecs().is_alive(r.treads[i])) {
            if lift != r.lift {
                state
                    .ecs()
                    .write_storage::<Pos>()
                    .insert(r.treads[i], pos)
                    .unwrap();
            }
            return r.treads[i];
        }
        // Kinematic terrain. No mass or density for gravity to act on.
        state
            .ecs_mut()
            .create_entity_synced()
            .with(pos)
            .with(Vel::default())
            .with(Ori::default())
            .with(comp::Body::Ship(comp::ship::Body::Volume))
            .with(deck(i))
            .build()
    });
    Ramp { treads, lift }
}

pub(crate) fn tick(state: &mut State, dt: Duration) {
    if !state.terrain().contains_key_real(voyage::key()) {
        return;
    }
    let (last, target) = {
        let room = state.ecs().read_resource::<Room>();
        let Some(r) = room.0.as_ref().filter(|r| r.live()) else {
            return;
        };
        // The ledger publishes once per second. Interpolate at most one
        // heartbeat, keeping the last committed support and flow throughout.
        let mut sample = r.pump;
        let ms = r.pump_sampled.elapsed().as_millis().min(1000) as i64;
        sample.ms = sample.ms.saturating_add(ms);
        (r.ramp, r.chart.lift(&sample))
    };
    let ramp = project(state, last, target, dt);
    if let Some(r) = &mut state.ecs().write_resource::<Room>().0 {
        r.ramp = Some(ramp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::{
        comp::{Body, humanoid},
        resources::GameMode,
        shared_server_config::ServerConstants,
        terrain::{MapSizeLg, TerrainChunk},
        vol::ReadVol,
    };
    use common_net::msg::orun::{pump::Pulse, voyage::Chart};

    const STEP: Duration = Duration::from_millis(50);

    fn harbour() -> State {
        let mut state = State::server(
            State::pools(GameMode::Server),
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(0)),
            |builder| common_ecs::dispatch::<common_systems::phys::Sys>(builder, &[]),
        );
        crate::events::register_event_busses(state.ecs_mut());
        let key = voyage::key();
        let mut chunk = world::orun::generate(key, Default::default()).unwrap();
        voyage::mark(key, &mut chunk, &Chart::default(), Pulse::default());
        state.insert_chunk(key, Arc::new(chunk));
        state
    }

    fn keeper_body() -> Body {
        let mut body = humanoid::Body::iter()
            .find(|b| b.species == humanoid::Species::Human)
            .unwrap();
        body.height_scale = 128;
        body.into()
    }

    fn place(state: &mut State, body: Body, x: i32, y: i32) -> Entity {
        state
            .ecs_mut()
            .create_entity_synced()
            .with(Pos(orun::feet(Vec3::new(x, y, 24))))
            .with(Vel::default())
            .with(Ori::default())
            .with(body.mass())
            .with(body.density())
            .with(body.collider())
            .with(body)
            .build()
    }

    fn step(state: &mut State) {
        state.tick(
            STEP,
            false,
            None,
            &ServerConstants {
                day_cycle_coefficient: 24.,
            },
            |_, _| {},
        );
    }

    fn position(state: &State, e: Entity) -> Vec3<f32> {
        state.ecs().read_storage::<Pos>().get(e).unwrap().0
    }

    #[test]
    fn a_keeper_and_freight_ride_the_same_quay_through_a_pressure_loss() {
        let mut state = harbour();
        let mut ramp = project(&mut state, None, 0., STEP);
        let initial = ramp.treads;
        let human = keeper_body();
        let keeper = place(&mut state, human, 103, 408);
        let cargo = place(
            &mut state,
            comp::body::item::Body::Ingredient.into(),
            105,
            409,
        );
        let bypass = place(&mut state, human, 103, 410);
        for _ in 0..5 {
            step(&mut state);
        }
        let base = (orun::SEA + 24) as f32;
        for target in [1., 0.] {
            for i in 0..105 {
                let old = [keeper, cargo].map(|e| position(&state, e));
                ramp = project(&mut state, Some(ramp), target, STEP);
                step(&mut state);
                assert_eq!(ramp.treads, initial);
                for (n, e) in initial.into_iter().enumerate() {
                    assert_eq!(position(&state, e), top(n, ramp.lift));
                }
                for (e, was) in [keeper, cargo].into_iter().zip(old) {
                    let now = position(&state, e);
                    assert!(now.distance(was) < 0.1, "step {i}: {was:?} -> {now:?}");
                    assert!(now.z >= base - 0.02);
                }
                assert!((position(&state, bypass).z - base).abs() < 0.02);
            }
            for (i, e) in [keeper, cargo].into_iter().enumerate() {
                let at = position(&state, e);
                let height = top(i, target).z;
                assert!((at.z - height).abs() < 0.18, "target {target}, {i}: {at:?}");
            }
        }
    }

    #[test]
    fn walk_both_directions_past_a_load_at_full_tide() {
        let mut state = harbour();
        let ramp = project(&mut state, None, 1., STEP);
        let human = keeper_body();
        let walker = place(&mut state, human, 110, 408);
        let load = place(
            &mut state,
            comp::body::item::Body::Ingredient.into(),
            105,
            409,
        );
        state
            .ecs()
            .write_storage::<Pos>()
            .get_mut(load)
            .unwrap()
            .0
            .z = top(1, 1.).z;
        for _ in 0..4 {
            step(&mut state);
        }
        let cargo = position(&state, load);
        let mut last = position(&state, walker);
        for (x, z, speed) in [(101, 26, -3.0), (110, 24, 3.0)] {
            let goal = orun::feet(Vec3::new(x, 408, z));
            for _ in 0..100 {
                let dx = goal.x - last.x;
                state
                    .ecs()
                    .write_storage::<Vel>()
                    .get_mut(walker)
                    .unwrap()
                    .0
                    .x = if dx.abs() > 0.12 { speed } else { 0. };
                step(&mut state);
                let now = position(&state, walker);
                assert!((now.z - last.z).abs() < 1.05, "{last:?} -> {now:?}");
                last = now;
            }
            assert!(last.distance(goal) < 0.15, "aim {goal:?}, actual {last:?}");
            assert!(position(&state, load).distance(cargo) < 0.05);
            for (i, e) in ramp.treads.into_iter().enumerate() {
                assert_eq!(position(&state, e), top(i, 1.));
            }
        }
    }

    #[test]
    fn a_level_step_does_not_let_a_walker_climb_a_two_metre_wall() {
        let mut state = harbour();
        let _ramp = project(&mut state, None, 1., STEP);
        let walker = place(&mut state, keeper_body(), 103, 410);
        for _ in 0..50 {
            state
                .ecs()
                .write_storage::<Vel>()
                .get_mut(walker)
                .unwrap()
                .0
                .y = 3.;
            step(&mut state);
            let foot = position(&state, walker);
            assert!(foot.y < top(0, 1.).y - 1.);
            assert!(foot.z < top(0, 1.).z - 1.95);
        }
    }

    #[test]
    fn a_streamed_tread_rejoins_its_neighbours_at_the_current_height() {
        let mut state = harbour();
        let first = project(&mut state, None, 0.6, STEP);
        let [west, lost, east] = first.treads;
        state.ecs_mut().delete_entity(lost).unwrap();
        let again = project(&mut state, Some(first), 0., Duration::from_secs(6));
        assert_eq!(again.treads[0], west);
        assert_ne!(again.treads[1], lost);
        assert_eq!(again.treads[2], east);
        assert!((again.lift - 0.58).abs() < 0.001);
        assert_eq!(position(&state, again.treads[1]), top(1, again.lift));
    }

    #[test]
    fn the_upper_lip_meets_the_loft_and_the_towpath_remains_walkable() {
        let state = harbour();
        let grid = state.terrain();
        for x in 102..=109 {
            for y in 408..=410 {
                let foot = orun::feet(Vec3::new(x, y, 24)).floor().as_::<i32>();
                assert!(grid.get(foot - Vec3::unit_z()).unwrap().is_solid());
                for dz in 0..4 {
                    assert!(!grid.get(foot + Vec3::unit_z() * dz).unwrap().is_solid());
                }
            }
        }
        let lip = top(0, 1.) + Vec3::new(-1., 0.5, 0.);
        let stair = orun::feet(Vec3::new(101, 408, 26));
        assert!(lip.distance(stair + Vec3::unit_x() * 0.5) < 0.001);
        assert!(
            grid.get(stair.floor().as_::<i32>() - Vec3::unit_z())
                .unwrap()
                .is_solid()
        );
    }
}
