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
        // An explicit yard preview takes precedence. Otherwise show the
        // nearest confirmed public obstruction, even before pickup.
        let next = next.or_else(|| {
            let client = scene.client;
            let eye = client.position()?;
            let bridge = client.orun?.arch_run.and_then(|r| match r.pause {
                Some(Pause::Turn(p)) => Some(p),
                _ => None,
            });
            let pack = client.orun_pulse().and_then(|pulse| match pulse.river_saw?.caravan?.trail {
                common::orun::crew::caravan::Trail::Turn(p) => Some(p),
                _ => None,
            });
            let p = [bridge, pack].into_iter().flatten()
                .filter(|&p| centre(p).distance(eye) <= 42.)
                .min_by(|&a, &b| centre(a).distance(eye).total_cmp(&centre(b).distance(eye)))?;
            Some(Self::low_corner(p))
        });
        self.draw(debug, next);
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
