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

#[test]
fn spring_cut_gallery_and_dry_roof_share_plan_coordinates() {
    use orun::gallery;
    let east = Vec3::new(347, 246, 42);
    let west = Vec3::new(340, 246, 42);
    let mut lower = Walk::at(Overlay::default(), east);
    // Trying to walk through the unexcavated face stops the keeper.
    for _ in 0..TPS * 2 {
        lower.step(-Vec2::unit_x());
    }
    assert!(lower.pos().x > orun::feet(Vec3::new(345, 246, 42)).x + 0.5);
    lower.approach(east, true);
    let path = |walk: &Walk, height| {
        district::route(east, west, walk.overlay, height, |p| {
            walk.state.terrain().get(p).ok().copied()
        })
    };
    assert_ne!(path(&lower, 2), Some(7000));
    let cut = |walk: &mut Walk, index: u8, dig| {
        let edit = gallery::Edit { index, dig };
        walk.overlay.gallery = edit.apply(walk.overlay.gallery).unwrap();
        walk.state.set_block(gallery::cell(index).unwrap(), district::gallery::block(index, dig));
        walk.state.apply_terrain_changes(|_, _| {});
    };
    // Dig from both mouths. Two metres suffice for a keeper. A tall load
    // still needs the upper four blocks removed.
    for i in [7, 19, 6, 18, 4, 16, 5, 17] {
        assert_eq!(orun::sounding::read(lower.overlay.gallery, Default::default(), i).unwrap().tone,
            orun::sounding::Tone::Hollow);
        cut(&mut lower, i, true);
    }
    assert_eq!(orun::sounding::passage(lower.overlay.gallery), 15);
    assert_eq!(path(&lower, 2), Some(7000));
    assert_ne!(path(&lower, 3), Some(7000));
    lower.approach(west, true);
    for i in 28..=31 {
        cut(&mut lower, i, true);
    }
    assert_eq!(path(&lower, 3), Some(7000));
    lower.approach(east, true);
    let full = lower.overlay;
    cut(&mut lower, 7, false);
    assert_eq!(orun::sounding::passage(lower.overlay.gallery), 7);
    assert_ne!(path(&lower, 2), Some(7000));
    lower.save("gallery.json");

    let north = Vec3::new(343, 236, 42);
    let south = Vec3::new(343, 255, 42);
    let mut upper = Walk::at(full, north);
    upper.approach(Vec3::new(343, 246, 46), true);
    assert!(!gallery::occupied(upper.pos()));
    upper.approach(south, true);
    upper.approach(north, true);
    upper.save("roof.json");
    // Reopen the lower passage with the pocket drained. The ledge and
    // the same dry support remain available in either state.
    let mut reopened = Walk::at(Overlay { diverted: true, ..full }, west);
    reopened.approach(east, true);
    println!("gallery path=7000 mm lower_ticks={} roof_ticks={} reopen_ticks={}",
        lower.samples.len(), upper.samples.len(), reopened.samples.len());
}

#[test]
fn reach_the_rescue_bell_before_any_excavation() {
    use orun::{clutch::Trail, sill::Task, sounding};
    let mut walk = Walk::at(Overlay::default(), Trail::Turn.point());
    walk.approach(Trail::North.point(), false);
    walk.approach(Trail::Shoulder.point(), false);
    walk.approach(Vec3::new(340, 245, 42), true);
    walk.approach(Vec3::new(340, 248, 42), true);
    let eyes = walk.pos() + Vec3::unit_z();
    for task in [Task::CastHead, Task::Shore] {
        let target = sounding::target(task);
        assert!(eyes.x < target.x - 0.5 && eyes.distance(target) <= orun::REACH);
    }
    assert_eq!(walk.overlay.gallery, 0);
}

#[test]
fn west_clutch_reaches_the_roof_on_foot() {
    use orun::clutch;
    let west = Vec3::new(340, 245, 42);
    let roof = Vec3::new(343, 244, 46);
    for diverted in [false, true] {
        // A solo keeper can reach the basket from the stop board through
        // the two-block passage, even with an exposed and spilling sill.
        let gallery = [7, 19, 6, 18, 4, 16, 5, 17, orun::sill::SILL]
            .into_iter().fold(0_u64, |mask, i| mask | (1 << i));
        let mut w = Walk::at(Overlay { diverted, gallery, ..Overlay::default() }, orun::SITES[3].1);
        assert!((w.pos() + Vec3::unit_z()).distance(orun::board()) <= orun::REACH);
        w.approach(Vec3::new(340, 246, 42), true);
        w.approach(west, true);
        assert!((w.pos() + Vec3::unit_z()).distance(clutch::target(false)) <= orun::REACH);
        let approach = w.samples.len();
        assert!(approach < TPS * 3 * usize::from(clutch::FLOOD - 1));
        for _ in 0..6 {
            let way = clutch::Trail::from_feet(w.pos());
            let done = way == clutch::Trail::Cradle;
            w.approach(way.point(), done);
            if done { break; }
        }
        assert!(w.pos().distance(orun::feet(roof)) < 0.25);
        assert!(w.pos().z > clutch::target(true).z - 0.1);
        assert!((w.pos() + Vec3::unit_z()).distance(clutch::target(true)) <= orun::REACH);
        let carry = w.samples.len() - approach;
        assert!(carry < TPS * 3 * usize::from(clutch::CARRY - 1));
        println!("Spring Cut clutch diverted={diverted} approach={:.2}s carry={:.2}s",
            approach as f64 / TPS as f64, carry as f64 / TPS as f64);
        w.save(if diverted { "clutch-diverted.json" } else { "clutch.json" });
    }
}

#[test]
fn veilmist_spring_on_foot() {
    use common_net::msg::orun::spring::{
        Find::{self, *},
        SWIM, Survey,
    };
    let mut walk = Walk::at(Overlay::default(), SITES[5].1);
    let key = world::orun_nursery::garden_key();
    let mut garden = district::generate(key, walk.overlay).unwrap();
    world::orun_nursery::restore(key, &mut garden, false);
    walk.state.terrain_mut().insert(key, Arc::new(garden));
    // Walk out between the violet post and the reed supports before turning east.
    walk.approach(Vec3::new(198, 133, 36), true);
    let mut pods = 1;
    for (approach, route) in [
        (Vec3::new(202, 133, 37), vec![
            Listen(0),
            Listen(1),
            Listen(2),
            Listen(3),
        ]),
        (Vec3::new(200, 133, 36), vec![Wake]),
        (Vec3::new(202, 133, 37), vec![Polish, Align]),
    ] {
        let mut survey = Survey::default();
        let start = walk.samples.len();
        let night = route[0] == Wake;
        let first = route[0];
        walk.approach(approach, true);
        for place in route.into_iter().chain([Chart]) {
            if place == Chart {
                walk.approach(approach, true);
            } else if place == Listen(0) {
                walk.approach(Vec3::new(209, 133, 38), true);
            }
            let delta = (place.point() - orun::feet(Vec3::zero())).map(|v| v.round() as i32);
            walk.approach(Vec3::new(delta.x, -delta.y, delta.z), true);
            assert_eq!(Find::at(walk.pos()), Some(place));
            assert!(place.supported(|p| walk.state.get_block(p)));
            survey.apply(place, night, &mut pods).unwrap();
            if night {
                for _ in 0..SWIM {
                    walk.step(Vec2::zero());
                    survey.tick(night);
                }
            }
        }
        assert!(survey.charted && survey.clues() == 1);
        println!(
            "Reached the spring via {first:?} in {} ticks",
            walk.samples.len() - start
        );
    }
    assert_eq!(pods, 0);
}

#[test]
fn both_tiles_are_in_walking_range_of_the_brass_key() {
    use common_net::msg::orun::spray::{FIRE, Lane, by_rinse, rinse_socket};
    let caller = common::uuid::Uuid::from_u128(1);
    assert!(orun::work::reserved(rinse_socket().floor().as_()));
    for south in [false, true] {
        let mut walk = Walk::new(Overlay::default());
        assert!(!by_rinse(walk.pos()));
        walk.approach(Vec3::new(109, 400, 24), true);
        assert!(by_rinse(walk.pos()));
        let start = walk.samples.len();
        walk.approach(Vec3::new(112, if south { 401 } else { 397 }, 24), true);
        let steps = walk.samples.len() - start;
        assert!(steps < usize::from(FIRE));
        for _ in steps..usize::from(FIRE) {
            walk.step(Vec2::zero());
        }
        assert!(Lane::sample(caller, std::iter::once((caller, walk.pos()))).hit());
        println!("Rinse south={south} reached tile in {steps} of {FIRE} ticks");
        walk.save(if south { "rinse-south.json" } else { "rinse-north.json" });
    }
}

#[test]
fn wet_boot_sidestep_and_every_apron_run_have_support() {
    use common_net::msg::orun::{
        pump::Plate,
        spray::{END, FIRE, Lane, Run},
        wild::{COUNT, Call, Gesture},
    };
    let caller = common::uuid::Uuid::from_u128(1);
    for south in [false, true] {
        let mut walk = Walk::new(Overlay::default());
        let key = world::orun_plate::key();
        let mut chunk = district::generate(key, walk.overlay).unwrap();
        world::orun_plate::restore(&mut chunk, Plate { full: south, braced: false });
        walk.state.terrain_mut().insert(key, Arc::new(chunk));
        for slot in 0..COUNT as u8 {
            for gesture in [Gesture::Lure, Gesture::Screen] {
                let call = Call { slot, south: south && gesture == Gesture::Lure, gesture };
                for age in 0..END {
                    let run = Run { caller, call, age, impact: None };
                    let p = run.pose().0.floor().as_::<i32>();
                    assert!(orun::work::reserved(p));
                    for h in [-1, 0, 1] {
                        let b = walk.state.get_block(p + Vec3::unit_z() * h).unwrap();
                        assert_eq!(b.is_solid(), h == -1, "{call:?} tick {age} at {:?} h {h}", orun::local(p.xy()));
                    }
                }
            }
        }
        let call = Call { slot: 5, south, gesture: Gesture::Lure };
        walk.approach(Vec3::new(112, 399, 24), true);
        assert!(call.near(walk.pos()));
        let start = walk.samples.len();
        walk.approach(Vec3::new(112, if south { 401 } else { 397 }, 24), true);
        let steps = walk.samples.len() - start;
        assert!(Lane::sample(caller, std::iter::once((caller, walk.pos()))).hit());
        assert!(steps < usize::from(FIRE));
        println!("Wet boot south={south} sidestep={steps} ticks");
        walk.save(if south { "boot-south.json" } else { "boot-north.json" });
    }
}

#[test]
fn ledge_founding_and_return_route_use_real_pump_floor() {
    use common_net::msg::orun::{
        pump::Plate,
        wild::{Call, Gesture, Runner, COUNT, ROUND, SETTLE},
    };
    let mut walk = Walk::new(Overlay::default());
    let key = world::orun_plate::key();
    for south in [false,true] {
        let mut chunk = district::generate(key,walk.overlay).unwrap();
        world::orun_plate::restore(&mut chunk,Plate{full:south,braced:false});
        walk.state.terrain_mut().insert(key, Arc::new(chunk));
        for slot in 0..COUNT as u8 {
            for perch in 0..COUNT as u8 {
                let mut r = Runner {id:Default::default(),keeper:Default::default(),
                    origin:slot, south, drops:0, full:true, settling:SETTLE, trip:0};
                for step in 0..SETTLE+ROUND {
                    r.settling=SETTLE.saturating_sub(step);
                    r.trip=step.saturating_sub(SETTLE);
                    let p = r.pose(perch).0.floor().as_::<i32>();
                    let q = orun::local(p.xy());
                    assert!(orun::work::reserved(p));
                    for h in [-1,0,1] {
                        let b=walk.state.get_block(p+Vec3::unit_z()*h).unwrap();
                        assert_eq!(b.is_solid(),h == -1,"slot {slot} south {south} seat {perch} step {step} at {q} h {h} {b:?}");
                    }
                }
            }
        }
        if !south {
            let call=Call{slot:5,south:false,gesture:Gesture::Whistle};
            for p in [(108,395),(107,395)] { walk.approach(Vec3::new(p.0,p.1,24),true); }
            assert!(call.near(walk.pos()),"{}",walk.pos());
            walk.approach(Vec3::new(106,394,24),true);
            assert!(Call{gesture:Gesture::Bond,..call}.near(walk.pos()));
            walk.approach(Vec3::new(107,395,24),true);
            walk.approach(Vec3::new(108,396,24),true);
            assert!(Call{slot:0,gesture:Gesture::Send,..call}.near(walk.pos()));
        }
    }
}

#[test]
fn south_bell_is_reachable_from_spawn_and_both_donors() {
    use common_net::msg::orun::{pollen::Bloom, wing};
    let mut walk = Walk::new(Overlay::default());
    // Match the two-block obstacles that the hosted room adds to this chunk.
    for x in [103, 110] {
        for dx in -1..=1 {
            for z in 24..=25 {
                let rail = orun::world(Vec2::new(x + dx, 407)).with_z(orun::SEA + z);
                let wood = Block::new(common::terrain::BlockKind::Wood, vek::Rgb::zero());
                walk.state.set_block(rail, wood);
            }
        }
    }
    walk.state.apply_terrain_changes(|_, _| {});
    for b in [Bloom::Bell, Bloom::Sun, Bloom::Bell, Bloom::Wild, Bloom::Bell] {
        let delta = (wing::downwind(b) - orun::feet(Vec3::zero())).map(|v| v.round() as i32);
        walk.approach(Vec3::new(delta.x, -delta.y, delta.z), true);
        for _ in 0..TPS*2 {
            walk.step(Vec2::zero());
            assert_eq!(wing::at(walk.pos()), Some(b));
            assert_eq!(Bloom::at(walk.pos()), None);
        }
    }
}

#[test]
fn a_keeper_can_reach_the_wind_screen_between_both_leaves() {
    use common_net::msg::orun::{pollen::Bloom, terrace::Spot};
    let mut w = Walk::new(Overlay::default());
    for x in [113, 119] {
        w.approach(Vec3::new(116, 391, 24), true);
        assert_eq!(Spot::at(w.pos()), Some(Spot::Screen));
        assert_eq!(Bloom::at(w.pos()), None);
        w.approach(Vec3::new(x, 392, 24), true);
        for _ in 0..TPS * 2 {
            w.step(Vec2::zero());
            assert_eq!(Bloom::at(w.pos()), Some(if x == 113 { Bloom::Sun } else { Bloom::Bell }));
            assert!(Spot::at(w.pos()).is_none());
        }
    }
}

#[test]
fn walk_up_and_back_over_a_joinery_floor_across_the_chunk_seam() {
    use orun::work::{Bill, Edit, Tile::*};
    let start = Vec3::new(123, 385, 24);
    let landing = Vec3::new(128, 385, 27);
    let mut walk = Walk::at(Overlay::default(), start);
    let mut built = std::collections::HashMap::new();
    let mut stock = Bill { fill: 2, boards: 3, ..Bill::default() };
    for (x, rise, tile) in [(125,0,Footing),(126,1,Stair),(127,2,Stair),(128,2,Floor)] {
        let pos = orun::world(Vec2::new(x,385)).with_z(orun::SEA + 24 + rise);
        let edit = Edit { pos, tile };
        let (_, delta) = edit.quote(stock, None, |p| built.get(&p).copied()).unwrap();
        stock.fill += delta.fill;
        stock.boards += delta.boards;
        built.insert(pos,tile);
        walk.state.set_block(pos, tile.block());
    }
    assert_eq!(stock, Bill::default());
    walk.state.apply_terrain_changes(|_, _| {});
    walk.approach(landing,true);
    walk.approach(start,true);
}
