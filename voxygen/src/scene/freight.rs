//! Chalk preview in world space. Only the writer can move a worker or a
//! parcel. A stale local view cannot authorise pickup or credit stock.
use super::{Debug, DebugShape, DebugShapeId, SceneData};
use common::{
    comp::{Player, Pos},
    orun::{
        crew::{Ground, Trail, centre},
        work::{Edit, Tile},
    },
};
use specs::{Join, WorldExt};
use vek::Vec3;

type Cell = Vec3<i32>;
const OUT: [f32; 4] = [0.41, 0.96, 1., 1.];
const BACK: [f32; 4] = [1., 0.73, 0.26, 1.];
const STOP: [f32; 4] = [1., 0.31, 0.21, 1.];

#[derive(Default)]
pub(super) struct Chalk {
    marks: Vec<DebugShapeId>,
    route: Option<(Cell, Cell, Result<Trail, Cell>)>,
}

impl Chalk {
    pub(super) fn update(&mut self, debug: &mut Debug, scene: &SceneData<'_>, aim: Option<Cell>) {
        let next = aim.and_then(|p| {
            let client = scene.client;
            let y = client.orun?.yard?;
            let (rack, loaded) = if let Some(j) = y.job {
                j.freight?;
                (j.target, j.carrying)
            } else {
                if !client.orun_is_host || !y.contains(p) {
                    return None;
                }
                let tile = client.sample_work(p);
                if !matches!(tile, Tile::Kiln | Tile::Bench) {
                    return None;
                }
                client.work_cycle(Edit { pos: p, tile })?.1.order?;
                (p, false)
            };
            let terrain = scene.state.terrain();
            let positions = scene.state.ecs().read_storage::<Pos>();
            let players = scene.state.ecs().read_storage::<Player>();
            let dew = client.dewgullet();
            let actors: Vec<_> = (&positions, &players)
                .join()
                .map(|(p, _)| p.0)
                .chain(dew.map(|d| d.pos))
                .chain(dew.and_then(|d| d.family?.child).map(|c| c.pos))
                .collect();
            let ground = Ground {
                grid: &terrain,
                actors: &actors,
            };
            Some((y.source, rack, self.trace(y, rack, loaded, ground)))
        });
        self.draw(debug, next);
    }

    pub(super) fn trace(
        &self,
        y: common::orun::crew::Yard,
        rack: Cell,
        loaded: bool,
        ground: Ground<'_>,
    ) -> Result<Trail, Cell> {
        let path = ground
            .delivery(y, rack, loaded)
            .filter(|_| !ground.taken(y.feet));
        path.ok_or_else(|| {
            let empty = Ground {
                grid: ground.grid,
                actors: &[],
            };
            let detour = empty.delivery(y, rack, loaded);
            let previous = self
                .route
                .as_ref()
                .filter(|(flag, r, _)| *flag == y.source && *r == rack);
            let blocked = |p: Cell| !ground.stands(p) || ground.taken(p);
            if let Some((_, _, Err(p))) = previous
                && blocked(*p)
            {
                return *p;
            }
            detour
                .as_ref()
                .or_else(|| previous?.2.as_ref().ok())
                .and_then(|t| {
                    t.approach
                        .iter()
                        .chain(&t.loaded)
                        .copied()
                        .find(|&p| blocked(p))
                })
                .unwrap_or(y.feet)
        })
    }

    pub(super) fn draw(
        &mut self,
        debug: &mut Debug,
        next: Option<(Cell, Cell, Result<Trail, Cell>)>,
    ) {
        if next == self.route {
            return;
        }
        for mark in self.marks.drain(..) {
            debug.remove_shape(mark);
        }
        self.route = next;
        let Some((flag, rack, trail)) = &self.route else {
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
        if let Err(block) = trail {
            let p = centre(*block) + z;
            for d in [x + y, x - y] {
                mark([p - d, p + d], STOP);
            }
            return;
        }
        if let Ok(t) = trail {
            for (way, color) in [(&t.approach, OUT), (&t.loaded, BACK)] {
                for edge in way.windows(2) {
                    for line in chevron(edge[0], edge[1]) {
                        mark(line, color);
                    }
                }
            }
        }
        for (point, color) in [
            (centre(*flag) + z, BACK),
            (centre(*rack) + Vec3::unit_z() + z, OUT),
        ] {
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
