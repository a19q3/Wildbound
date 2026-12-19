//! Publication checks against the same native volumes used by collision.
use super::{
    Overlay, SITES, route, surface,
    water::{self, native},
};
use common::{
    orun,
    terrain::{Block, BlockKind},
    vol::ReadVol,
};
use vek::{Vec2, Vec3};

type Point = Vec3<i32>;

/// Keep construction off the spring ravine and both current and future paths.
pub fn public_way(p: Vec2<i32>) -> bool {
    let routes = Overlay { stairs: true, ..Overlay::default() };
    (0..orun::WIDTH).contains(&p.x)
        && (0..orun::WIDTH).contains(&p.y)
        && (surface(p, routes).1 || water::in_cut(p) || orun::vault::passage(p))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Missing(Point),
    Rise(Point),
    Dry(Point),
    Leak(Point),
    Flood(Point),
    NoBank(Point),
    NoWater(Point),
    Blocked(Point, Point),
    Marker(Point),
    Hidden(&'static str, Point),
    Exposed(&'static str, Point),
}

pub fn channel(
    diverted: bool,
    mut get: impl FnMut(Point) -> Option<Block>,
) -> Result<usize, Failure> {
    let mut read = |p| get(p).ok_or(Failure::Missing(p));
    let mut wet = 0;
    let path = water::channel();
    let mut last = path[0];
    for (i, &p) in path.iter().enumerate() {
        if i != 0 && (p.xy() - last.xy()).magnitude_squared() != 1 {
            return Err(Failure::Leak(p));
        }
        if !read(p - Vec3::unit_z())?.is_solid() {
            return Err(Failure::Leak(p));
        }
        // Measure the bed before checking the water. A newly raised blocker
        // can make a level reach climb even if the authored gradient is valid.
        let mut z = p.z;
        while z < p.z + 3 && read(p.with_z(z))?.is_solid() {
            z += 1;
        }
        if z > last.z {
            return Err(Failure::Rise(p));
        }
        if z != p.z || last.z - z > 1 {
            return Err(Failure::Leak(p));
        }
        for h in z..=last.z {
            let cell = p.with_z(h);
            let liquid = read(cell)?.kind() == BlockKind::Water;
            if i == 0 || diverted {
                if !liquid {
                    return Err(Failure::Dry(cell));
                }
                wet += 1;
            } else if liquid {
                return Err(Failure::Flood(cell));
            }
            for side in [
                Vec3::unit_x(),
                -Vec3::unit_x(),
                Vec3::unit_y(),
                -Vec3::unit_y(),
            ] {
                let q = cell + side;
                if last.xy() != q.xy()
                    && path.get(i + 1).is_none_or(|next| next.xy() != q.xy())
                    && !read(q)?.is_solid()
                {
                    return Err(Failure::Leak(q));
                }
            }
        }
        last = p;
    }
    Ok(wet)
}

pub fn watering(overlay: Overlay, get: impl Fn(Point) -> Option<Block>) -> Result<(), Failure> {
    for (site, water, bank) in [
        (SITES[5].1, water::NIGHT_WATER, Point::new(198, 133, 36)),
        (
            SITES[2].1,
            Point::new(258, 330, 20),
            Point::new(258, 329, 21),
        ),
    ] {
        let w = native(water);
        if get(w).is_none_or(|b| b.kind() != BlockKind::Water) {
            return Err(Failure::NoWater(w));
        }
        if get(w + Vec3::unit_z()).is_none_or(|b| b.is_solid()) {
            return Err(Failure::NoBank(w));
        }
        for (start, end, height) in [(site, bank, 2), (bank, site, 3)] {
            if route(start, end, overlay, height, &get).is_none() {
                return Err(Failure::Blocked(start, end));
            }
        }
    }
    Ok(())
}

pub struct View {
    pub name: &'static str,
    pub eye: Point,
    pub target: Point,
    pub reveal: bool,
    pub first: Point,
}

pub fn views(grid: &impl ReadVol<Vox = Block>, overlay: Overlay) -> Result<Vec<View>, Failure> {
    let garden = Point::new(197, 130, 44);
    let mut samples = Vec::new();
    for (name, x, y, marker, reveal) in [
        ("arch", 170, 347, Point::new(174, 331, 29), true),
        ("pump-ring", 118, 398, Point::new(110, 223, 82), true),
        ("ring-roof", 110, 222, Point::new(103, 390, 32), true),
        ("pool-ridge", 258, 326, Point::new(344, 252, 50), true),
        ("pump-garden", 112, 398, garden, false),
        ("pool-garden", 258, 326, garden, false),
        ("before-bend", 309, 160, garden, false),
        ("after-bend", 295, 150, garden, true),
    ] {
        let xy = Vec2::new(x, y);
        let eye = orun::world(xy).with_z(surface(xy, overlay).0 + 1);
        let target = native(marker);
        if grid.get(target).ok().is_none_or(|b| !b.is_solid()) {
            return Err(Failure::Marker(marker));
        }
        let mut first = None;
        let center = |p: Point| p.as_::<f32>() + Vec3::broadcast(0.5);
        let (_, hit) = grid
            .ray(center(eye), center(target))
            .max_iter(2048)
            .for_each(|b, p| {
                if b.is_solid() {
                    first = Some(p)
                }
            })
            .until(Block::is_solid)
            .cast();
        if hit.is_err() {
            return Err(Failure::Missing(target));
        }
        let first = first.ok_or(Failure::Marker(marker))?;
        if first != target && reveal {
            return Err(Failure::Hidden(name, first));
        }
        if first == target && !reveal {
            return Err(Failure::Exposed(name, first));
        }
        samples.push(View {
            name,
            eye,
            target,
            reveal,
            first,
        });
    }
    Ok(samples)
}
