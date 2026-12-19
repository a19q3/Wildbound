//! Walk the actual Reedmaze boardwalk, including the private copy of a
//! workshop span. This small rectangle is protected from free edits and
//! uses the same columns and crossings for live and unloaded expeditions.
use super::{CENTRE, SEA, column, crossing_cells};
use common::{
    orun::work::plan::Span,
    terrain::{Block, BlockKind},
};
use common_net::msg::orun::voyage::{
    Chart,
    relay::{BED, Foot, MAX_FEET, Relay, SOURCE},
};
use std::collections::{HashMap, VecDeque};
use vek::{Vec2, Vec3};

// The span starts one cell above the wharf and can add two risers.
const TOP: i8 = 3 + Span::MAX_RISE as i8;

fn deck(chart: &Chart) -> HashMap<Vec2<i8>, Foot> {
    let patches: HashMap<_, _> = crossing_cells(chart.walk(), chart.installed_span()).collect();
    let mut map = HashMap::new();
    // Stay inside the boards. The twin intake ends at y=6 and the wet
    // channel starts at y=21. Neither can affect this surface.
    for y in 9..=19 {
        for x in 2..=22 {
            let mut cells = [Block::empty(); TOP as usize + 2];
            column(x, y, |z, b| {
                if (0..cells.len() as i32).contains(&z) {
                    cells[z as usize] = b;
                }
            });
            let xy = CENTRE + Vec2::new(x, y);
            for (z, cell) in cells.iter_mut().enumerate() {
                if let Some(value) = patches.get(&xy.with_z(SEA + z as i32)) {
                    *cell = *value;
                }
            }
            // The carrier needs a dry landing and two clear cells.
            if let Some(z) = (2..=TOP as usize).rev().find(|&z| {
                let support = cells[z - 1];
                support.is_solid()
                    && !matches!(support.kind(), BlockKind::Leaves | BlockKind::Misc)
                    && cells[z].kind().is_air()
                    && cells[z + 1].kind().is_air()
            }) {
                let foot = Vec3::new(x as i8, y as i8, z as i8);
                map.insert(foot.xy(), foot);
            }
        }
    }
    map
}

/// Replan only the future. A keeper can fit a shortcut behind a running
/// carrier, or pull up a span before it gets there. Both feet of a stride
/// must still have support, so lifting an occupied board must wait.
pub fn route(chart: &Chart, now: i64) -> Option<Vec<Foot>> {
    let map = deck(chart);
    let mut path = if let Some(r) = &chart.relay {
        let (i, j, _) = r.stride(now);
        if r.feet
            .get(i..=j)?
            .iter()
            .any(|p| map.get(&p.xy()) != Some(p))
        {
            return None;
        }
        r.feet[..=j].to_vec()
    } else {
        vec![SOURCE]
    };
    let start = *path.last()?;
    if map.get(&start.xy()) != Some(&start) {
        return None;
    }
    let mut queue = VecDeque::from([start]);
    let mut from = HashMap::from([(start, start)]);
    while let Some(p) = queue.pop_front() {
        if p == BED {
            let mut cursor = p;
            let last = path.len();
            while cursor != start {
                path.push(cursor);
                cursor = from[&cursor];
            }
            path[last..].reverse();
            return (path.len() <= MAX_FEET).then_some(path);
        }
        for step in [
            Vec2::unit_x(),
            Vec2::unit_y(),
            -Vec2::unit_y(),
            -Vec2::unit_x(),
        ] {
            if let Some(&q) = map.get(&(p.xy() + step))
                && p.z.abs_diff(q.z) <= 1
                && !from.contains_key(&q)
            {
                from.insert(q, p);
                queue.push_back(q);
            }
        }
    }
    None
}

pub fn valid(chart: &Chart, r: &Relay, now: i64) -> bool {
    let (Some(seat), Some(trip), Some(end)) = (chart.handler(), &chart.passage, chart.latch_until)
    else {
        return false;
    };
    if r.started < trip.opens
        || r.started >= trip.closes()
        || r.opened < r.started
        || r.opened > now
        || end <= r.opened
        || r.feet.len() > MAX_FEET
        || r.feet.first() != Some(&SOURCE)
        || r.feet.last() != Some(&BED)
        || r.feet.iter().any(|p| {
            !(2..=22).contains(&p.x) || !(9..=19).contains(&p.y) || !(2..=TOP).contains(&p.z)
        })
        || r.feet.windows(2).any(|w| {
            w[0].x.abs_diff(w[1].x) + w[0].y.abs_diff(w[1].y) != 1 || w[0].z.abs_diff(w[1].z) > 1
        })
        || r.delivered.is_some_and(|at| {
            at != r.due()
                || at > now
                || at >= trip.closes()
                || at >= end
                || chart.sample != seat.cargo
        })
    {
        return false;
    }
    let map = deck(chart);
    // A board under a past stride may have been fitted or recovered.
    // Only allow historical footing on an actual layout from this trip.
    use common_net::msg::orun::voyage::Site;
    let previous = (trip.packed() && chart.site != Site::Empty).then(|| {
        let mut old = chart.clone();
        old.site = if chart.site == Site::Installed {
            Site::Empty
        } else {
            Site::Installed
        };
        deck(&old)
    });
    let current = r.stride(now).0;
    r.feet.iter().enumerate().all(|(i, p)| {
        map.get(&p.xy()) == Some(p)
            || (i < current && previous.as_ref().is_some_and(|m| m.get(&p.xy()) == Some(p)))
    })
}
