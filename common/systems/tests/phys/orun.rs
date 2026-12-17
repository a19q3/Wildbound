//! Offline collision regression. No network, save, credentials or simulated
//! login.
use super::utils;
use common::{
    comp::{Controller, PhysicsState, humanoid},
    event::{BonkEvent, EventBus},
    orun::{self, Intent, SITES, TREE, jug},
    terrain::{Block, CoordinateConversions},
    vol::ReadVol,
};
use common_state::State;
use serde_json::{Value, json};
use specs::{Entity, WorldExt};
use std::{fs, path::PathBuf, sync::Arc, time::Duration};
use vek::{Vec2, Vec3};
use world::orun::{self as district, FORK, Overlay, water};

// Dedicated-server cadence and Voxygen's default walking input multiplier.
const TPS: usize = 30;
const WALK: f32 = 0.35;

struct Walk {
    state: State,
    actor: Entity,
    overlay: Overlay,
    // End of tick. Feet in local millimetres, native horizontal input in millionths.
    samples: Vec<[i32; 5]>,
    legs: Vec<Value>,
}

fn site(p: Vec3<i32>) -> char {
    if p == FORK {
        return 'Y';
    }
    let index = SITES.iter().position(|&(_, s)| s == p).unwrap();
    (b'A' + index as u8) as char
}

impl Walk {
    fn new(overlay: Overlay) -> Self { Self::at(overlay, SITES[0].1) }

    fn at(overlay: Overlay, spawn: Vec3<i32>) -> Self {
        let mut state = utils::setup(utils::add_char_and_phys_systems);
        state.ecs_mut().insert(EventBus::<BonkEvent>::default());
        let min = orun::world(Vec2::new(0, orun::WIDTH - 1)).wpos_to_cpos();
        for x in 0..16 {
            for y in 0..16 {
                let key = min + Vec2::new(x, y);
                let chunk = district::generate(key, overlay).unwrap();
                state.terrain_mut().insert(key, Arc::new(chunk));
            }
        }
        let mut human = humanoid::Body::iter()
            .find(|b| {
                b.species == humanoid::Species::Human && b.body_type == humanoid::BodyType::Male
            })
            .unwrap();
        human.height_scale = 128;
        let actor = utils::spawn(&mut state, human.into(), orun::feet(spawn));
        Self {
            state,
            actor,
            overlay,
            samples: vec![],
            legs: vec![],
        }
    }

    fn pos(&self) -> Vec3<f32> {
        let (pos, _, _) = utils::get_transform(&self.state, self.actor).unwrap();
        pos.0
    }

    fn jug_action(&mut self, intent: Intent) {
        let (water, _) = self
            .overlay
            .jug
            .change(intent)
            .expect("valid water transfer");
        self.overlay.jug = water;
        for key in district::terrace::keys() {
            for (p, b) in district::terrace::updates(key, water) {
                self.state.set_block(p, b);
            }
        }
        self.state.apply_terrain_changes(|_, _| {});
    }

    fn step(&mut self, direction: Vec2<f32>) {
        let before = self.pos();
        let mut control = Controller::default();
        let input = direction * WALK;
        control.inputs.move_dir = input;
        utils::set_control(&mut self.state, self.actor, control).unwrap();
        utils::tick(&mut self.state, Duration::from_secs_f64(1. / TPS as f64));
        let p = self.pos();
        if self.overlay.jug.carried == jug::ROWS
            && !self.overlay.planked
            && jug::crossed_lip(before, p)
        {
            self.jug_action(Intent::Spill);
        }
        assert!(
            !self
                .state
                .get_block((p + Vec3::unit_z()).map(|v| v.floor() as i32))
                .unwrap()
                .is_solid(),
            "inside obstacle at {p}"
        );
        let offset = p - orun::feet(Vec3::zero());
        let mm = (offset * 1000.).map(|v| v.round() as i32);
        let stick = (input * 1e6).map(|v| v.round() as i32);
        self.samples.push([mm.x, -mm.y, mm.z, stick.x, stick.y]);
    }

    // Feed only directional input. Never correct the transform or skip blocked
    // waypoints. Brake at a test boundary, carry momentum across the seven sites.
    fn approach(&mut self, end: Vec3<i32>, stop: bool) {
        let goal = orun::feet(end);
        for _ in 0..TPS * 6 {
            let (pos, vel, _) = utils::get_transform(&self.state, self.actor).unwrap();
            let delta = goal.xy() - pos.0.xy();
            if !stop && delta.magnitude() < 0.42 {
                return;
            }
            if stop
                && goal.distance(pos.0) < 0.25
                && vel.0.magnitude() < 0.2
                && self
                    .state
                    .ecs()
                    .read_storage::<PhysicsState>()
                    .get(self.actor)
                    .unwrap()
                    .on_ground
                    .is_some()
            {
                return;
            }
            let steer = delta * 1.7 - vel.0.xy() * 0.12;
            self.step(steer / steer.magnitude().max(1.));
        }
        panic!(
            "stuck seed={} tick={} pos={} target={end} world={goal} {:?}",
            orun::SEED,
            self.samples.len(),
            self.pos(),
            self.overlay
        );
    }

    fn leg(&mut self, start: Vec3<i32>, end: Vec3<i32>) -> u32 { self.follow(start, end, false) }

    fn follow(&mut self, start: Vec3<i32>, end: Vec3<i32>, detour: bool) -> u32 {
        assert!(self.pos().distance(orun::feet(start)) < 0.5);
        let mut path = Vec::new();
        let terrain = self.state.terrain();
        let mm = district::trace_route(
            start,
            end,
            self.overlay,
            3,
            |p| {
                // Only the planner avoids the three seats. The walk still
                // collides with unmodified terrain and can hit the edge.
                if detour && orun::plank_cells().contains(&p) {
                    None
                } else {
                    terrain.get(p).ok().copied()
                }
            },
            Some(&mut path),
        )
        .unwrap();
        drop(terrain);
        let begin = self.samples.len();
        for &node in path.iter().skip(1) {
            self.approach(Vec3::from(node), false);
        }
        assert!(
            self.pos().distance(orun::feet(end)) < 0.5,
            "missed {end} at {}",
            self.pos()
        );
        let finish = self.samples.len();
        let ticks = finish - begin;
        let (a, b) = (site(start), site(end));
        println!(
            "walk {a} -> {b} route_mm={mm} ticks={ticks} seconds={:.2} feet={}",
            ticks as f64 / TPS as f64,
            self.pos()
        );
        self.legs.push(json!({"from":a,"to":b,"mm":mm,"begin":begin,"end":finish,"open":self.overlay.diverted,"stairs":self.overlay.stairs,"felled":self.overlay.felled,"planked":self.overlay.planked}));
        mm
    }

    fn valve(&mut self, open: bool) {
        assert!((self.pos() + Vec3::unit_z()).distance(orun::board()) < orun::REACH);
        for &key in water::keys() {
            for (p, block) in water::updates(key, open) {
                self.state.set_block(p, block);
            }
        }
        self.state.apply_terrain_changes(|_, _| {});
        self.overlay.diverted = open;
    }

    fn save(&self, name: &str) {
        let Some(dir) = std::env::var_os("ORUN_WALK_DIR").map(PathBuf::from) else {
            return;
        };
        let trace = json!({
            "seed":orun::SEED, "package":orun::Profile::new("probe".into()).package,
            "tps":TPS, "multiplier":WALK, "legs":self.legs, "samples":self.samples
        });
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(name), serde_json::to_vec(&trace).unwrap()).unwrap();
    }
}

#[test]
fn orchard_and_seven_sites() {
    let mut walk = Walk::new(Overlay::default());
    let [a, b, c, d, e, f, g] = SITES.map(|s| s.1);
    let tree = orun::world(TREE);
    for _ in 0..TPS * 6 {
        walk.step(Vec2::unit_y());
        assert!(walk.pos().y < tree.y as f32);
    }
    let blocked = walk.pos();
    println!("straight approach blocked at {blocked}");
    assert!((tree.y as f32 - 1. ..tree.y as f32).contains(&blocked.y));
    walk.approach(a, true);
    let begin = walk.samples.len();
    let detour = walk.leg(a, FORK);
    for pair in [FORK, b, c, d, e, f, g, b, FORK, a].windows(2) {
        walk.leg(pair[0], pair[1]);
    }
    println!(
        "circuit seconds={:.2}",
        (walk.samples.len() - begin) as f64 / TPS as f64
    );

    walk.approach(a, true);
    district::tree_voxels(|p, _| walk.state.set_block(p, Block::empty()));
    walk.state.apply_terrain_changes(|_, _| {});
    walk.overlay.felled = true;
    let start = walk.samples.len();
    let direct = walk.leg(a, FORK);
    assert!(detour > direct && direct == 26_000);
    assert!(
        walk.samples[start..]
            .iter()
            .all(|s| s[0].abs_diff(TREE.x * 1000) < 500)
    );
    for pair in [FORK, b, g, f, e, d, c, b, FORK, a].windows(2) {
        walk.leg(pair[0], pair[1]);
    }
    walk.save("orchard.json");
}

#[test]
fn sluice_and_stairs() {
    let mut walk = Walk::new(Overlay {
        stairs: true,
        ..Overlay::default()
    });
    let [a, b, c, d, _, _, g] = SITES.map(|s| s.1);
    for pair in [a, FORK, g, FORK, b, c, d].windows(2) {
        walk.leg(pair[0], pair[1]);
    }
    walk.valve(true);
    walk.leg(d, b);
    walk.leg(b, d);
    walk.valve(false);
    walk.leg(d, c);
    walk.leg(c, b);
    walk.save("shortcuts.json");
}

#[test]
fn broken_arch_step() {
    let pool = SITES[2].1;
    let arch = SITES[1].1;
    let mut walk = Walk::at(Overlay::default(), pool);
    for fitted in [false, true, false] {
        for (p, b) in district::arch::updates(fitted) {
            walk.state.set_block(p, b);
        }
        walk.state.apply_terrain_changes(|_, _| {});
        walk.overlay.planked = fitted;
        assert!(district::arch::matches(fitted, |p| walk.state.get_block(p)));
        for (from, to) in [(pool, arch), (arch, pool)] {
            let begin = walk.samples.len();
            let mm = walk.leg(from, to);
            let heights: Vec<_> = walk.samples[begin..]
                .iter()
                .filter(|p| {
                    p[0].abs_diff(orun::PLANK.x * 1000) < 480
                        && p[1].abs_diff(orun::PLANK.y * 1000) < 1500
                })
                .map(|p| p[2])
                .collect();
            println!("arch fitted={fitted} goal={to} heights_mm={heights:?}");
            assert!(!heights.is_empty());
            assert_eq!(heights.iter().any(|z| z.abs_diff(27_545) < 5), fitted);
            assert_eq!(mm, if fitted { 93_112 } else { 93_290 });
        }
    }
    walk.save("arch.json");
}

#[test]
fn hand_water_from_reed_pool_through_the_open_orchard() {
    let [pump, arch, pool, ..] = SITES.map(|s| s.1);
    for (planked, detour) in [(false, false), (true, false), (false, true)] {
        let mut walk = Walk::new(Overlay {
            planked,
            felled: true,
            ..Overlay::default()
        });
        let mut trips = 0;
        let mut distance = 0;
        while walk.overlay.jug.watered < jug::ROWS {
            assert!(trips < 2);
            trips += 1;
            for pair in [pump, FORK, arch, pool].windows(2) {
                distance += walk.leg(pair[0], pair[1]);
            }
            assert!((walk.pos() + Vec3::unit_z()).distance(jug::pool()) <= orun::REACH);
            assert!(district::terrace::accessible(true, walk.overlay.jug, |p| {
                walk.state.get_block(p)
            }));
            walk.jug_action(Intent::DrawWater);
            distance += walk.follow(pool, arch, detour);
            distance += walk.leg(arch, FORK);
            distance += walk.leg(FORK, pump);
            assert!((walk.pos() + Vec3::unit_z()).distance(jug::bed()) <= orun::REACH);
            assert!(district::terrace::accessible(
                false,
                walk.overlay.jug,
                |p| walk.state.get_block(p)
            ));
            walk.jug_action(Intent::WaterHerbs);
        }
        let water = walk.overlay.jug;
        println!(
            "hand_water planked={planked} detour={detour} trips={trips} distance_mm={distance} \
             ticks={} water={water:?} remaining={}",
            walk.samples.len(),
            water.remaining()
        );
        let loss = i16::from(!planked && !detour);
        assert_eq!(
            (trips, water.spilled, water.remaining()),
            (1 + loss, loss, 1 - loss)
        );
        assert_eq!((water.carried, water.watered), (0, 2));
    }
}
