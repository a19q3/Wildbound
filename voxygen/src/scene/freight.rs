//! Chalk preview in world space. Only the writer can move a worker or a
//! parcel. A stale local view cannot authorise pickup or credit stock.
use super::{Debug, DebugShape, DebugShapeId, SceneData};
use common::{
    comp::{Player, Pos},
    orun::{
        crew::{Freight, Ground, Pause, Trail, centre},
        work::{Edit, Tile},
    },
};
use common::orun::crew::caravan::{Leg, Run, Trail as PackTrail};
use common_net::msg::orun::pump::PackRoad;
use specs::{Join, WorldExt};
use vek::Vec3;

type Cell = Vec3<i32>;

/// Keep chalk and particles just outside the projecting face.
pub(super) fn drip_lip(d: common::orun::work::eaves::Drip) -> Vec3<f32> {
    let lip = centre(d.roof);
    lip + (centre(d.feet) - lip).with_z(0.) * 0.54 + Vec3::unit_z() * 0.83
}
const OUT: [f32; 4] = [0.41, 0.96, 1., 1.];
const BACK: [f32; 4] = [1., 0.73, 0.26, 1.];
const HOME: [f32; 4] = [0.47, 1., 0.52, 1.];
const STOP: [f32; 4] = [1., 0.31, 0.21, 1.];

#[derive(PartialEq)]
pub(super) struct Route {
    flag: Cell,
    rack: Cell,
    beam: Option<Cell>,
    turn: Option<Cell>,
    drips: Vec<common::orun::work::eaves::Drip>,
    pub(super) trail: Result<Trail, Cell>,
}

#[derive(Default)]
pub(super) struct Chalk {
    marks: Vec<DebugShapeId>,
    pack: Option<DebugShapeId>,
    route: Option<Route>,
}

impl Chalk {
    pub(super) fn update(
        &mut self,
        debug: &mut Debug,
        scene: &SceneData<'_>,
        aim: Option<Cell>,
        frame: bool,
        drawing: bool,
        pack_chalk: bool,
    ) {
        let active = scene
            .client
            .orun
            .and_then(|s| s.yard?.job)
            .filter(|j| j.assembly.is_some());
        let next = aim
            .or_else(|| active.filter(|_| drawing).map(|j| j.target))
            .and_then(|p| {
                let client = scene.client;
                let y = client.orun?.yard?;
                let (rack, loaded, freight) = if let Some(j) = active.filter(|j| j.freight.is_none()) {
                    (y.source, j.carrying, None)
                } else if let Some(j) = y.job {
                    (j.target, j.carrying, Some(j.freight?))
                } else if frame {
                    let common::orun::crew::Order::Frame { rack, beam } =
                        client.frame_order(Edit {
                            pos: p,
                            tile: Tile::Beam,
                        })?
                    else {
                        return None;
                    };
                    (rack, false, Some(Freight::pair(common::orun::work::orders::Product::Boards, Some(beam))))
                } else {
                    if !y.contains(p) {
                        return None;
                    }
                    let tile = client.sample_work(p);
                    if !matches!(tile, Tile::Kiln | Tile::Bench | Tile::DryingRack) {
                        return None;
                    }
                    let product = client.work_cycle(Edit { pos: p, tile })?.1.order?.product;
                    if !client.can_dispatch(common::orun::crew::Order::Supply {rack:p,product}) {
                        return None;
                    }
                    (p, false, Some(Freight::pair(product, None)))
                };
                let terrain = scene.state.terrain();
                let positions = scene.state.ecs().read_storage::<Pos>();
                let players = scene.state.ecs().read_storage::<Player>();
                let dew = client.dewgullet();
                let actors: Vec<_> = (&positions, &players)
                    .join()
                    .map(|(p, _)| p.0)
                    .chain(client.local_carrier().map(|d| d.pos))
                    .chain(dew.and_then(|d| d.family?.child).map(|c| c.pos))
                    .collect();
                let drips = client.wet_eaves(y.source, common::orun::crew::RADIUS as u32 + 1);
                let ground = Ground {
                    drips: &drips,
                    grid: &terrain,
                    actors: &actors,
                };
                Some(self.trace(y, rack, loaded, freight, ground))
            });
        let client = scene.client;
        let saw = client.orun_pulse().and_then(|pulse| pulse.river_saw);
        let trip = saw.and_then(|s| s.caravan);
        let forecast = (|| {
            if !pack_chalk || next.is_some() {
                return None;
            }
            pack_marks(trip?, saw?.road?, &scene.state.terrain(), client.position()?)
        })();
        self.draw_pack(debug, forecast);

        // An explicit yard preview takes precedence. Otherwise show the
        // nearest confirmed public obstruction, even before pickup.
        let next = next.or_else(|| {
            let eye = client.position()?;
            let bridge = client.orun?.arch_run.and_then(|r| match r.pause {
                Some(Pause::Turn(p)) => Some(p),
                _ => None,
            });
            let pack = trip.and_then(|run| match run.trail {
                PackTrail::Turn(p) => Some((p, false)),
                PackTrail::Gap(g) if pack_chalk => Some((g.pos, true)),
                _ => None,
            });
            let (p, gap) = [bridge.map(|p| (p, false)), pack].into_iter().flatten()
                .filter(|&(p, _)| centre(p).distance(eye) <= 42.)
                .min_by(|&(a, _), &(b, _)| centre(a).distance(eye).total_cmp(&centre(b).distance(eye)))?;
            Some(if gap {
                Route {
                    flag: p, rack: p, beam: Some(p), turn: None,
                    drips: Vec::new(), trail: Err(p + Cell::unit_z()),
                }
            } else {
                Self::low_corner(p)
            })
        });
        self.draw(debug, next);
    }

    pub(crate) fn draw_pack(&mut self, debug: &mut Debug, trail: Option<DebugShape>) {
        if self.pack.and_then(|id| debug.get_shape(id)) == trail.as_ref() {
            return;
        }
        if let Some(id) = self.pack.take() {
            debug.remove_shape(id);
        }
        if let Some(shape) = trail {
            let id = debug.add_shape(shape);
            debug.set_context(id, [0.; 4], [1.; 4], [0., 0., 0., 1.]);
            self.pack = Some(id);
        }
    }

    pub(super) fn low_corner(p: Cell) -> Route {
        Route {
            flag: p, rack: p, beam: None, turn: Some(p),
            drips: Vec::new(), trail: Err(p),
        }
    }

    pub(super) fn trace(
        &self,
        y: common::orun::crew::Yard,
        rack: Cell,
        loaded: bool,
        freight: Option<Freight>,
        ground: Ground<'_>,
    ) -> Route {
        if let Some(j) = y.job.filter(|j| j.assembly.is_some() && j.freight.is_none()) {
            let a = j.assembly.unwrap();
            let site = (a.remaining != 0 && j.carrying).then_some(j.target);
            let trail = ground
                .assembly(y, site)
                .filter(|_| matches!(j.pause, None | Some(common::orun::crew::Pause::Drip(_))) || site.is_none())
                .ok_or(site.unwrap_or(y.feet));
            return Route {
                flag: y.source,
                rack: y.source,
                beam: None,
                turn: None,
                drips: ground.drips.to_vec(),
                trail,
            };
        }
        let f = freight.or_else(|| y.job?.freight).expect("freight trip or assembly");
        let route = |g: &Ground<'_>| g.freight(y, rack, f, loaded);
        let site = f.beam.filter(|_| f.trips > 0);
        let mut turn = None;
        let trail = if let Some(p) = site.filter(|p| {
            ground.taken(*p)
                || !ground.clear(*p)
                || y.job
                    .is_some_and(|j| j.pause == Some(common::orun::crew::Pause::Bearing))
        }) {
            Err(p)
        } else {
            route(&ground).map_err(|reason| {
                if let Pause::Turn(p) = reason {
                    turn = Some(p);
                    return p;
                }
                let empty = Ground {
                    drips: ground.drips,
                    grid: ground.grid,
                    actors: &[],
                };
                let detour = route(&empty).ok();
                let previous = self
                    .route
                    .as_ref()
                    .filter(|r| r.flag == y.source && r.rack == rack && r.beam == site && r.turn.is_none());
                let blocked = |p: Cell| !ground.stands(p) || ground.taken(p);
                if let Some(Err(p)) = previous.map(|r| &r.trail)
                    && blocked(*p)
                {
                    return *p;
                }
                detour
                    .as_ref()
                    .or_else(|| previous?.trail.as_ref().ok())
                    .and_then(|t| {
                        t.approach
                            .iter()
                            .chain(&t.loaded)
                            .chain(&t.home)
                            .copied()
                            .find(|&p| blocked(p))
                    })
                    .unwrap_or(y.feet)
            })
        };
        Route {
            flag: y.source,
            rack,
            beam: site,
            turn,
            drips: ground.drips.to_vec(),
            trail,
        }
    }

    pub(super) fn draw(&mut self, debug: &mut Debug, next: Option<Route>) {
        if next == self.route {
            return;
        }
        for mark in self.marks.drain(..) {
            debug.remove_shape(mark);
        }
        self.route = next;
        let Some(Route {
            flag,
            rack,
            beam,
            turn,
            drips,
            trail,
        }) = &self.route
        else {
            return;
        };
        let mut mark = |line, color| {
            let id = debug.add_shape(DebugShape::Line(line, 0.053));
            debug.set_context(id, [0.; 4], color, [0., 0., 0., 1.]);
            self.marks.push(id);
        };
        let x = Vec3::unit_x() * 0.28;
        let y = Vec3::unit_y() * 0.28;
        let z = Vec3::unit_z() * 0.075;
        for drip in drips {
            let blue = [0.15, 0.60, 1.0, 1.0];
            let base = centre(drip.feet) + z;
            mark([drip_lip(*drip), base], blue);
            for (a, b) in [(x, y), (y, -x), (-x, -y), (-y, x)] {
                mark([base + a, base + b], blue);
            }
        }
        if let Some(p) = turn.or(*beam) {
            let mid = centre(p) + Vec3::unit_z() * 0.50;
            let half = if turn.is_some() { 0.53 } else { 0.49 };
            let color = if trail.is_ok() { BACK } else { STOP };
            for (axis, a, b) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] {
                for i in [-half, half] {
                    for j in [-half, half] {
                        let mut v = mid;
                        v[a] += i;
                        v[b] += j;
                        let mut edge = Vec3::zero();
                        edge[axis] = half;
                        mark([v - edge, v + edge], color);
                    }
                }
            }
        }
        if let Err(block) = trail {
            let mut p = centre(*block) + z;
            if turn.is_some() {
                // Keep the witness above the ears. Leave room for the
                // set-down gesture between the ceiling and floor cross.
                p.z -= 2.;
                let tip = p + Vec3::unit_z() * 1.78;
                for side in [x, -x, y, -y] {
                    mark([tip, tip + side * 0.75 - Vec3::unit_z() * 0.22], STOP);
                }
            }
            for d in [x + y, x - y] {
                mark([p - d, p + d], STOP);
            }
            return;
        }
        if let Ok(t) = trail {
            for (way, color) in [(&t.approach, OUT), (&t.loaded, BACK), (&t.home, HOME)] {
                for edge in way.windows(2) {
                    for line in chevron(edge[0], edge[1]) {
                        mark(line, color);
                    }
                }
            }
        }
        let returning = trail.as_ref().is_ok_and(|t| !t.home.is_empty());
        for (point, color) in [
            (centre(*flag) + z, if returning { HOME } else { BACK }),
            (centre(*rack) + Vec3::unit_z() + z, OUT),
        ] {
            if returning && beam.is_none() && color == OUT {
                continue;
            }
            for (a, b) in [(x, y), (y, -x), (-x, -y), (-y, x)] {
                mark([point + a, point + b], color);
            }
        }
    }
}

/// Keep the server's choices, including its approach face and wet-weather
/// detours. Draw only the part visible on streamed, supported terrain.
pub(crate) fn pack_marks(
    run: Run,
    road: PackRoad,
    grid: &common::terrain::TerrainGrid,
    eye: Vec3<f32>,
) -> Option<DebugShape> {
    if run.trail != PackTrail::Clear {
        return None;
    }
    let feet = run.feet?;
    let ground = Ground { grid, actors: &[], drips: &[] };
    let mut strokes = Vec::new();
    let mut prev = feet;
    for p in road.cells(feet).skip(1) {
        let from = std::mem::replace(&mut prev, p);
        if centre(from).distance_squared(eye) > 42. * 42.
            || !ground.stands(from) || !ground.stands(p)
        {
            continue;
        }
        // Keep the leg readable in hard sunlight and without colour.
        let head = chevron(from, p);
        let d = (p - from).with_z(0).as_::<f32>();
        strokes.extend(head);
        match run.leg {
            Leg::Payment => {},
            Leg::Boards => strokes.extend(head.map(|line| line.map(|v| v - d * 0.285))),
            Leg::Recall => {
                let tip = head[0][1];
                strokes.push([tip, tip - d * 0.62]);
            },
        }
    }
    if common::orun::crew::at_rack(prev, run.destination())
        && ground.stands(prev) && centre(prev).distance_squared(eye) <= 42. * 42.
    {
        let dock = centre(prev) + Vec3::unit_z() * 0.075;
        let x = Vec3::unit_x() * 0.33;
        let y = Vec3::unit_y() * 0.33;
        for (a, b) in [(x, y), (y, -x), (-x, -y), (-y, x)] {
            strokes.push([dock + a, dock + b]);
        }
    }
    // Batched vertex colours go to the shader in linear space.
    let color = match run.leg {
        Leg::Payment => [0.95, 0.29, 0.012, 1.],
        Leg::Boards => [0.018, 0.61, 0.18, 1.],
        Leg::Recall => [0.015, 0.37, 0.97, 1.],
    };
    (!strokes.is_empty()).then_some(DebugShape::PackTrail(strokes, color))
}

// Draw on the tread, including when the next step is higher. The
// right-hand offset keeps opposing arrows apart in a single-cell lane.
fn chevron(start: Cell, end: Cell) -> [[Vec3<f32>; 2]; 2] {
    let d = (end - start).with_z(0).as_::<f32>();
    let right = Vec3::new(d.y, -d.x, 0.);
    let tip = centre(start) + right * 0.17 + d * 0.30 + Vec3::unit_z() * 0.075;
    [-1., 1.].map(|sign| [tip - d * 0.29 + right * (0.105 * sign), tip])
}

#[test]
fn return_marks_use_the_opposite_lane_and_stay_above_the_tread() {
    let start = Cell::new(5, 8, 3);
    let end = Cell::new(6, 8, 4);
    let a = chevron(start, end);
    let b = chevron(end, start);
    for line in a {
        for p in line {
            assert!(p.z > 3. && p.z < 3.1 && p.y < 8.5);
        }
    }
    for line in b {
        for p in line {
            assert!(p.z > 4. && p.z < 4.1 && p.y > 8.5);
        }
    }
}

#[test]
fn pack_marks_need_streamed_treads_and_clear_loads_on_both_sides_of_a_seam() {
    use common::{
        orun::{self, crew::{LoadAxis, caravan::Price}},
        terrain::{CoordinateConversions, MapSizeLg, TerrainChunk, TerrainGrid},
        uuid::Uuid,
        vol::WriteVol,
    };
    use std::sync::Arc;
    use vek::Vec2;
    let feet = orun::world(Vec2::new(127, 385)).with_z(orun::SEA + 1);
    let eye = centre(feet);
    let east = Cell::unit_x();
    let dock = feet + east;
    let cart = Run {
        order: Uuid::new_v4(),
        carrier: Uuid::new_v4(),
        actor: Uuid::new_v4(),
        boards: Uuid::new_v4(),
        farm: dock + east,
        pickup: feet - east,
        from_wheel: true,
        feet: Some(feet),
        axis: LoadAxis::X,
        leg: Leg::Boards,
        price: Price::One,
        cursor: 5,
        surveyed: 11,
        trail: PackTrail::Clear,
    };
    let path = PackRoad::from_path(&[feet, dock]).unwrap();
    let mut grid = TerrainGrid::new(
        MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
        Arc::new(TerrainChunk::water(orun::SEA)),
    ).unwrap();
    for p in [feet, dock] {
        assert!(pack_marks(cart, path, &grid, eye).is_none());
        grid.insert(p.xy().wpos_to_cpos(), Arc::new(TerrainChunk::water(orun::SEA)));
        grid.set(p - Cell::unit_z(), Tile::Footing.block()).unwrap();
    }
    let shape = pack_marks(cart, path, &grid, eye).unwrap();
    let DebugShape::PackTrail(strokes, color) = &shape else { panic!("expected one pack trail") };
    assert_eq!(strokes.len(), 4 + 4);
    for (leg, count) in [(Leg::Payment, 2), (Leg::Recall, 3)] {
        let run = Run { leg, pickup: cart.farm, ..cart };
        let Some(DebugShape::PackTrail(lines, tint)) = pack_marks(run, path, &grid, eye)
        else { panic!("missing {leg:?} trail") };
        assert_ne!(tint, *color);
        assert_eq!(lines.len(), count + 4);
        assert_eq!(&lines[count..], &strokes[4..]);
    }
    assert!(shape.mesh().iter().all(|v| v.pos.into_iter().chain(v.normal).all(f32::is_finite)));
    let mut chalk = Chalk::default();
    let mut debug = Debug::new();
    chalk.draw_pack(&mut debug, Some(shape));
    let first = chalk.pack.unwrap();
    chalk.draw_pack(&mut debug, pack_marks(cart, path, &grid, eye));
    assert_eq!(chalk.pack, Some(first));
    for trail in [PackTrail::Broken, PackTrail::Occupied, PackTrail::Turn(feet + Cell::unit_z() * 2)] {
        assert!(pack_marks(Run { trail, ..cart }, path, &grid, eye).is_none());
    }
    assert!(pack_marks(cart, path, &grid, eye + Vec3::unit_y() * 44.).is_none());
    grid.set(dock - Cell::unit_z(), Tile::Cut.block()).unwrap();
    chalk.draw_pack(&mut debug, pack_marks(cart, path, &grid, eye));
    assert!(chalk.pack.is_none());
}
