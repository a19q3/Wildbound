//! Route one integer rain budget through WorldSim's native downhill graph.
//! The cell that crosses a 16-chunk district boundary owns the sole transfer.
//! Receivers read that same transfer, including after a storage change.
pub mod habitat;
use super::super::WorldSim;
use common::terrain::CoordinateConversions;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::VecDeque, io};
use vek::Vec2;

pub const DISTRICT: usize = 16;
pub(super) const VERSION: u32 = 1;

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Outlet {
    /// Row-major source cell within this body. One downhill edge per cell.
    pub id: usize,
    pub from: [usize; 2],
    pub to: [usize; 2],
    pub source_cm: i32,
    pub receiving_cm: i32,
    pub units: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Dam {
    graph: [u8; 32],
    outlet: usize,
    capacity: u64,
    stored: u64,
    pulse: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Balance {
    pub pulse: u64,
    pub open: bool,
    pub before: u64,
    pub input: u64,
    pub release: u64,
    pub spill: u64,
    pub after: u64,
    pub rain: u64,
    pub sea: u64,
    pub changes: Vec<Outlet>,
}

pub struct Drainage {
    width: usize,
    height_cm: Vec<i32>,
    downstream: Vec<Option<usize>>,
    flow: Vec<u64>,
    order: Vec<usize>,
    rain: u64,
    hash: [u8; 32],
}

impl Dam {
    fn discharge(&self, input: u64, open: bool) -> (u64, u64, u64) {
        let available = self.stored + input;
        let release = if open { available } else { 0 };
        let after = self.capacity.min(available - release);
        (release, available - release - after, after)
    }
}

impl Drainage {
    pub fn build(sim: &WorldSim) -> io::Result<Self> {
        let size = sim.get_size().as_::<usize>();
        let mut downstream = Vec::with_capacity(size.x * size.y);
        let mut height_cm = Vec::with_capacity(size.x * size.y);
        let mut supply = Vec::with_capacity(size.x * size.y);
        for y in 0..size.y {
            for x in 0..size.x {
                let key = Vec2::new(x, y);
                let c = sim
                    .get(key.as_())
                    .ok_or_else(|| invalid("missing native sample"))?;
                let h = (c.alt.max(c.water_alt) - crate::CONFIG.sea_level) * 100.;
                if !h.is_finite() || !c.humidity.is_finite() {
                    return Err(invalid("invalid watershed field"));
                }
                height_cm.push(h.round() as i32);
                let next = match (c.downhill, c.river.is_ocean()) {
                    (None, true) => None,
                    (Some(p), false) => {
                        let k = p.wpos_to_cpos().as_::<usize>();
                        if k.x >= size.x
                            || k.y >= size.y
                            || k.x.abs_diff(x) > 1
                            || k.y.abs_diff(y) > 1
                        {
                            return Err(invalid("nonlocal runoff edge"));
                        }
                        Some(k.y * size.x + k.x)
                    },
                    _ => return Err(invalid("inland sink or draining ocean")),
                };
                downstream.push(next);
                // Prototype rain pulse. Native flux already includes upstream
                // flow. Using it as local rain would allocate that water twice.
                supply.push(if next.is_none() {
                    0
                } else {
                    (c.humidity.clamp(0., 1.) * 1000.).round() as u64
                });
            }
        }
        Self::route(size.x, height_cm, downstream, supply)
    }

    fn route(
        width: usize,
        height_cm: Vec<i32>,
        downstream: Vec<Option<usize>>,
        mut flow: Vec<u64>,
    ) -> io::Result<Self> {
        let mut digest = Sha256::new();
        digest.update(b"wildbound/drainage");
        digest.update(VERSION.to_le_bytes());
        digest.update((width as u64).to_le_bytes());
        let mut parents = vec![0usize; flow.len()];
        for (i, &next) in downstream.iter().enumerate() {
            digest.update(height_cm[i].to_le_bytes());
            digest.update(flow[i].to_le_bytes());
            digest.update(next.map_or(u64::MAX, |n| n as u64).to_le_bytes());
            if let Some(j) = next {
                if height_cm[j] > height_cm[i] {
                    return Err(invalid("uphill without lift"));
                }
                parents[j] += 1;
            }
        }
        let mut heads = (0..flow.len())
            .filter(|&i| parents[i] == 0)
            .collect::<VecDeque<_>>();
        let rain = flow.iter().sum();
        let mut sea = 0;
        let mut order = Vec::with_capacity(flow.len());
        while let Some(i) = heads.pop_front() {
            order.push(i);
            if let Some(j) = downstream[i] {
                flow[j] += flow[i];
                parents[j] -= 1;
                if parents[j] == 0 {
                    heads.push_back(j);
                }
            } else {
                sea += flow[i];
            }
        }
        if order.len() != flow.len() || rain != sea {
            return Err(invalid("cyclic or unbalanced drainage"));
        }
        Ok(Self {
            width,
            height_cm,
            downstream,
            flow,
            order,
            rain,
            hash: digest.finalize().into(),
        })
    }

    fn edge(&self, i: usize) -> Option<Outlet> {
        let j = self.downstream.get(i).copied().flatten()?;
        let xy = |k| [k % self.width, k / self.width];
        let (from, to) = (xy(i), xy(j));
        if from.map(|n| n / DISTRICT) == to.map(|n| n / DISTRICT) {
            return None;
        }
        Some(Outlet {
            id: i,
            from,
            to,
            source_cm: self.height_cm[i],
            receiving_cm: self.height_cm[j],
            units: self.flow[i],
        })
    }

    pub fn runoff(&self, key: Vec2<i32>) -> Option<u64> {
        let p = key.as_::<usize>();
        if p.x >= self.width || p.y >= self.flow.len() / self.width {
            return None;
        }
        Some(self.flow[p.y * self.width + p.x])
    }

    pub fn outlets(&self) -> impl DoubleEndedIterator<Item = Outlet> + '_ {
        (0..self.flow.len()).filter_map(|i| self.edge(i))
    }

    /// All boundary crossings from this cell to the sea, in flow order.
    pub fn transfers_from(&self, id: usize) -> impl Iterator<Item = Outlet> + '_ {
        std::iter::successors(Some(id), |&i| self.downstream.get(i).copied().flatten())
            .filter_map(|i| self.edge(i))
    }

    pub fn dam(&self, id: usize, capacity: u64) -> io::Result<Dam> {
        let outlet = self
            .edge(id)
            .ok_or_else(|| invalid("unknown district outlet"))?;
        if capacity == 0
            || capacity > self.rain
            || outlet.source_cm <= outlet.receiving_cm
            || outlet.units == 0
        {
            return Err(invalid(
                "a dam needs head, a wet outlet and bounded storage",
            ));
        }
        Ok(Dam {
            graph: self.hash,
            outlet: id,
            capacity,
            stored: 0,
            pulse: 0,
        })
    }

    /// Each pulse starts from the same rainfall. Only the downstream path
    /// can differ from the immutable free-flow solution.
    pub fn pulse(&self, dam: &mut Dam, expected: u64, open: bool) -> io::Result<Balance> {
        if dam.graph != self.hash || dam.stored > dam.capacity || dam.pulse != expected {
            return Err(invalid("wrong watershed, invalid storage or stale pulse"));
        }
        self.dam(dam.outlet, dam.capacity)?;
        let pulse = expected
            .checked_add(1)
            .ok_or_else(|| invalid("pulse overflow"))?;
        let input = self.flow[dam.outlet];
        let before = dam.stored;
        let (release, spill, after) = dam.discharge(input, open);
        let mut changes = Vec::new();
        if before != after {
            for mut edge in self.transfers_from(dam.outlet) {
                edge.units = edge.units + before - after;
                changes.push(edge);
            }
        }
        let sea = self.rain + before - after;
        dam.pulse = pulse;
        dam.stored = after;
        Ok(Balance {
            pulse,
            open,
            before,
            input,
            release,
            spill,
            after,
            rain: self.rain,
            sea,
            changes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::ancient::family::Specimen;
    use std::fs;

    #[test]
    fn one_address_per_crossing_and_no_free_lift() {
        // Two headwaters meet before the first boundary. A tributary joins
        // after it. A third district receives the discharge at cell 32.
        let mut next = vec![None; 68];
        let mut rain = vec![0; 68];
        let mut z = vec![0; 68];
        for i in 14..32 {
            next[i] = Some(i + 1);
            z[i] = 40 - i as i32;
        }
        next[49] = Some(15);
        next[54] = Some(20);
        z[49] = 40;
        z[54] = 36;
        rain[14] = 5;
        rain[49] = 6;
        rain[54] = 8;
        let network = Drainage::route(34, z.clone(), next.clone(), rain.clone()).unwrap();
        let edges = network
            .outlets()
            .map(|e| (e.id, e.units))
            .collect::<Vec<_>>();
        assert_eq!(edges, [(15, 11), (31, 19)]);
        let mut dam = network.dam(15, 16).unwrap();
        let closed = network.pulse(&mut dam, 0, false).unwrap();
        assert_eq!((closed.before, closed.after, closed.sea), (0, 11, 8));
        assert_eq!(
            closed.changes.iter().map(|o| o.units).collect::<Vec<_>>(),
            [0, 8]
        );
        let unchanged = dam.clone();
        assert!(network.pulse(&mut dam, 0, true).is_err());
        assert_eq!(dam, unchanged);
        let full = network.pulse(&mut dam, 1, false).unwrap();
        assert_eq!((full.after, full.spill, full.sea), (16, 6, 14));
        let opened = network.pulse(&mut dam, 2, true).unwrap();
        assert_eq!((opened.after, opened.release, opened.sea), (0, 27, 35));
        assert_eq!(opened.changes[1].units, 35);
        assert!(network.pulse(&mut dam, 3, true).unwrap().changes.is_empty());
        z[16] = z[15] + 1;
        assert!(Drainage::route(34, z.clone(), next.clone(), rain.clone()).is_err());
        z[16] = z[15];
        next[16] = Some(15);
        assert!(Drainage::route(34, z, next, rain).is_err());
    }

    #[test]
    fn reload_a_real_dam_and_compare_each_outlet_with_full_routing() {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(8)
            .build()
            .unwrap();
        let plan = Specimen::Orun.cross(Specimen::Iria, 42).unwrap().plan();
        let dir =
            std::env::temp_dir().join(format!("wildbound-dam-{:016x}", rand::random::<u64>()));
        let path = dir.join("dam.json");
        let (sim, hash) = plan.fresh(&pool, &dir).unwrap();
        let network = Drainage::build(&sim).unwrap();
        let dam = network
            .outlets()
            .filter_map(|edge| network.dam(edge.id, edge.units * 3 / 2).ok())
            .max_by_key(|d| d.capacity)
            .unwrap();
        let mut control = dam.clone();
        let mut saved = dam.clone();
        let a = network.pulse(&mut control, 0, false).unwrap();
        assert_eq!(a, network.pulse(&mut saved, 0, false).unwrap());
        fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
        drop(sim);
        let restored = plan.restore(&pool, &dir, hash).unwrap();
        let new = Drainage::build(&restored).unwrap();
        let mut saved: Dam = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert_eq!(new.hash, network.hash);
        assert!(
            new.outlets()
                .rev()
                .eq(network.outlets().collect::<Vec<_>>().into_iter().rev())
        );
        let mut balances = vec![a];
        for (n, open) in [(1, false), (2, true), (3, true), (4, false)] {
            let pulse = network.pulse(&mut control, n, open).unwrap();
            assert_eq!(new.pulse(&mut saved, n, open).unwrap(), pulse);
            assert_eq!(control, saved);
            balances.push(pulse);
        }
        // Independent reference: follow each individual rain contribution
        // all the way to the ocean, stopping at the dam. Then route only the
        // measured discharge past that cut.
        let mut partial = vec![0; new.flow.len()];
        for i in (0..partial.len()).rev() {
            if new.downstream[i].is_none() {
                continue;
            }
            let p = Vec2::new(i % new.width, i / new.width);
            let units =
                (restored.get(p.as_()).unwrap().humidity.clamp(0., 1.) * 1000.).round() as u64;
            let mut k = i;
            while k != dam.outlet {
                partial[k] += units;
                if let Some(j) = new.downstream[k] {
                    k = j;
                } else {
                    break;
                }
            }
        }
        for b in balances {
            let mut reference = partial.clone();
            let mut k = dam.outlet;
            loop {
                reference[k] += b.release + b.spill;
                if let Some(j) = new.downstream[k] {
                    k = j;
                } else {
                    break;
                }
            }
            assert_eq!(b.rain + b.before, b.sea + b.after);
            let sea: u64 = (0..reference.len())
                .filter(|&i| new.downstream[i].is_none())
                .map(|i| reference[i])
                .sum();
            assert_eq!(b.sea, sea);
            for edge in network.outlets() {
                let change = b.changes.iter().find(|o| o.id == edge.id);
                assert_eq!(reference[edge.id], change.unwrap_or(&edge).units);
            }
        }
        let mut wrong = saved.clone();
        wrong.graph[0] ^= 1;
        assert!(network.pulse(&mut wrong, 5, true).is_err());
    }
}
