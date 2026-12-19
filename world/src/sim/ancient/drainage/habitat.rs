//! A juvenile's drainage, shore patches and overland links. All decisions
//! after the initial WorldSim survey use frozen integer measurements.
//! A local address is meaningful only within a particular birth record.
use super::{Dam, Drainage, WorldSim, invalid};
use crate::sim::ancient::family::{SIDE, Specimen};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, VecDeque},
    io,
};
use vek::Vec2;

#[cfg(test)] mod tests;

pub const REVISION: u32 = 1;
const WIDTH: usize = SIDE as usize;
const CELLS: usize = WIDTH * WIDTH;
pub const STRIDE_M: u32 = 32;
pub const RISE_CM: i32 = 1200;
const RANGE: u8 = 10;
pub const DRINK: u64 = 400;

/// One row-major WorldSim cell, including 65535. Never use a sentinel.
pub type Cell = u16;
/// The final land cell before discharge into the ocean.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Basin(pub Cell);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Seam(pub i16);
/// The source of a spring. Its walkable bank can lie in another district.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Spring(pub Cell);
/// Endpoints in canonical order. A detour does not rename a corridor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Link(pub [Spring; 2]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Sample {
    head_cm: i32,
    next: Option<Cell>,
    rain: u16,
    seam: Seam,
    permeability: u8,
    heat: u8,
    cover: u8,
    moisture: u8,
    ground: Ground,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Ground {
    Ocean,
    Lake,
    Stream,
    Cliff,
    Dry,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Patch {
    pub spring: Spring,
    pub bank: Cell,
    pub seam: Seam,
    pub basin: Basin,
    pub cells: u16,
    pub edible: u32,
    pub cover: u32,
    pub intake: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Corridor {
    pub id: Link,
    pub path: Vec<Cell>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Stock {
    pub wet: u8,
    pub forage: u8,
    pub shelter: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reservoir {
    habitat: [u8; 32],
    dam: Dam,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pulse {
    pub rain: u64,
    pub sea: u64,
    pub drawn: u64,
    pub before: u64,
    pub after: u64,
    pub inflow: u64,
    pub discharge: u64,
    pub stock: BTreeMap<Spring, Stock>,
}

/// Canonical measurements are kept separately from the disposable route
/// index. The binding covers the ordered parents, saved anatomy, four
/// seeds, generator versions and actual native relief bytes.
#[derive(Serialize, Deserialize)]
struct Survey {
    version: u32,
    binding: [u8; 32],
    cells: Vec<Sample>,
}

pub struct Habitat {
    survey: Survey,
    digest: [u8; 32],
    drainage: Drainage,
    catchments: Vec<Option<Basin>>,
    patches: BTreeMap<Spring, Patch>,
    corridors: BTreeMap<Link, Corridor>,
}

fn binding(body: Specimen, relief: [u8; 32]) -> io::Result<[u8; 32]> {
    Ok(Sha256::digest(body.archive(relief)?).into())
}
fn checksum(bytes: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(b"wildbound/birth/habitat")
        .chain_update(bytes)
        .finalize()
        .into()
}

fn adjacent(i: Cell) -> impl Iterator<Item = Cell> {
    let x = i as usize % WIDTH;
    let y = i as usize / WIDTH;
    [
        (y > 0).then(|| i - WIDTH as u16),
        (x > 0).then(|| i - 1),
        (x + 1 < WIDTH).then(|| i + 1),
        (y + 1 < WIDTH).then(|| i + WIDTH as u16),
    ]
    .into_iter()
    .flatten()
}

pub fn xy(i: Cell) -> [usize; 2] { [i as usize % WIDTH, i as usize / WIDTH] }

impl Habitat {
    /// Generate from the same ordered contribution record that will own
    /// the relief and the graph. Never accept caller-selected field seeds.
    pub fn birth(
        body: Specimen,
        pool: &rayon::ThreadPool,
        dir: &std::path::Path,
    ) -> io::Result<(Self, [u8; 32])> {
        let (sim, relief) = body.plan().fresh(pool, dir)?;
        Ok((Self::build(body, relief, &sim)?, relief))
    }

    /// Compare an independent WorldSim load with the saved measurements.
    /// Reopening the frozen survey itself never regenerates those inputs.
    pub fn verify(
        &self,
        body: Specimen,
        pool: &rayon::ThreadPool,
        dir: &std::path::Path,
        relief: [u8; 32],
    ) -> io::Result<()> {
        let sim = body.plan().restore(pool, dir, relief)?;
        let actual = Self::build(body, relief, &sim)?;
        if self.digest != actual.digest
            || self.patches != actual.patches
            || self.corridors != actual.corridors
            || self.catchments != actual.catchments
            || !self.drainage.outlets().eq(actual.drainage.outlets())
        {
            return Err(invalid(
                "the regenerated habitat differs from its birth record",
            ));
        }
        Ok(())
    }

    pub(in crate::sim::ancient) fn build(
        body: Specimen,
        relief: [u8; 32],
        sim: &WorldSim,
    ) -> io::Result<Self> {
        if sim.get_size() != Vec2::broadcast(SIDE as u32) || sim.seed != body.seeds().terrain {
            return Err(invalid("habitat needs its own study terrain"));
        }
        let d = Drainage::build(sim)?;
        let mut rain = d.flow.clone();
        for (i, &next) in d.downstream.iter().enumerate() {
            if let Some(j) = next {
                rain[j] -= d.flow[i];
            }
        }
        let mut cells = Vec::with_capacity(CELLS);
        let scale = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
        for (i, units) in rain.into_iter().enumerate() {
            let k = Vec2::<usize>::from(xy(i as Cell)).as_::<i32>();
            let c = sim.get(k).ok_or_else(|| invalid("missing habitat cell"))?;
            if !c.tree_density.is_finite() {
                return Err(invalid("invalid canopy"));
            }
            let ground = if c.river.is_ocean() {
                Ground::Ocean
            } else if c.river.is_lake() {
                Ground::Lake
            } else if c.is_underwater() {
                Ground::Stream
            } else if c.near_cliffs() {
                Ground::Cliff
            } else {
                Ground::Dry
            };
            cells.push(Sample {
                head_cm: d.height_cm[i],
                next: d.downstream[i].map(|j| j as Cell),
                rain: units as u16,
                seam: Seam(body.joint(k)),
                permeability: scale(body.permeability(k)),
                heat: scale(body.geothermal(k)),
                cover: scale(c.tree_density),
                moisture: scale(c.humidity),
                ground,
            });
        }
        let survey = Survey {
            version: REVISION,
            binding: binding(body, relief)?,
            cells,
        };
        Self::compile(survey, d)
    }

    pub fn digest(&self) -> [u8; 32] { self.digest }

    pub fn archive(&self) -> io::Result<Vec<u8>> {
        let mut bytes = bincode::serde::encode_to_vec(&self.survey, bincode::config::standard())
            .map_err(|_| invalid("cannot encode habitat"))?;
        bytes.extend(self.digest);
        Ok(bytes)
    }

    pub fn reopen(body: Specimen, relief: [u8; 32], data: &[u8]) -> io::Result<Self> {
        let Some(len) = data.len().checked_sub(32) else {
            return Err(invalid("truncated survey"));
        };
        let (bytes, stamp) = data.split_at(len);
        if bytes.len() > 4 * 1024 * 1024 || checksum(bytes) != stamp {
            return Err(invalid("invalid habitat checksum"));
        }
        let (s, used): (Survey, _) = bincode::serde::decode_from_slice(
            bytes,
            bincode::config::standard().with_limit::<4194304>(),
        )
        .map_err(|_| invalid("cannot read habitat"))?;
        if s.version != REVISION
            || s.binding != binding(body, relief)?
            || s.cells.len() != CELLS
            || used != bytes.len()
        {
            return Err(invalid("different habitat rules or birth"));
        }
        for (i, c) in s.cells.iter().enumerate() {
            if (c.ground == Ground::Ocean) != c.next.is_none()
                || (c.next.is_none() && c.rain != 0)
                || c.rain > 1000
                || c.head_cm.unsigned_abs() > 1_000_000
                || c.next.is_some_and(|j| {
                    xy(j)
                        .into_iter()
                        .zip(xy(i as Cell))
                        .any(|(a, b)| a.abs_diff(b) > 1)
                })
            {
                return Err(invalid("invalid habitat sample"));
            }
        }
        let d = Drainage::route(
            WIDTH,
            s.cells.iter().map(|s| s.head_cm).collect(),
            s.cells.iter().map(|s| s.next.map(usize::from)).collect(),
            s.cells.iter().map(|s| u64::from(s.rain)).collect(),
        )?;
        let h = Self::compile(s, d)?;
        if h.digest != stamp {
            return Err(invalid("noncanonical habitat"));
        }
        Ok(h)
    }

    fn compile(survey: Survey, drainage: Drainage) -> io::Result<Self> {
        let mut catchments = vec![None; CELLS];
        for &i in drainage.order.iter().rev() {
            if let Some(j) = drainage.downstream[i] {
                catchments[i] = Some(catchments[j].unwrap_or(Basin(i as Cell)));
            }
        }
        let digest = checksum(
            &bincode::serde::encode_to_vec(&survey, bincode::config::standard())
                .map_err(|_| invalid("cannot bind habitat"))?,
        );
        let mut h = Self {
            survey,
            digest,
            drainage,
            catchments,
            patches: BTreeMap::new(),
            corridors: BTreeMap::new(),
        };
        h.springs();
        h.connect();
        Ok(h)
    }

    pub fn basin(&self, i: Cell) -> Option<Basin> { self.catchments[i as usize] }

    pub fn seam(&self, i: Cell) -> Seam { self.survey.cells[i as usize].seam }

    pub fn patches(&self) -> &BTreeMap<Spring, Patch> { &self.patches }

    pub fn corridors(&self) -> &BTreeMap<Link, Corridor> { &self.corridors }

    pub fn drainage(&self) -> &Drainage { &self.drainage }

    pub fn height_cm(&self, i: Cell) -> i32 { self.survey.cells[i as usize].head_cm }

    pub fn cover(&self, i: Cell) -> u8 { self.survey.cells[i as usize].cover }

    pub fn fresh_water(&self, i: Cell) -> bool {
        matches!(
            self.survey.cells[i as usize].ground,
            Ground::Lake | Ground::Stream
        )
    }

    pub fn ocean(&self, i: Cell) -> bool { self.survey.cells[i as usize].ground == Ground::Ocean }

    pub fn dry(&self, i: Cell) -> bool { self.survey.cells[i as usize].ground == Ground::Dry }

    pub fn step(&self, a: Cell, b: Cell) -> bool {
        self.dry(a)
            && self.dry(b)
            && adjacent(a).any(|i| i == b)
            && self.height_cm(a).abs_diff(self.height_cm(b)) <= RISE_CM as u32
    }

    // One spring per 8 x 8 survey tile. Runoff ranks possible banks,
    // but only a routed withdrawal can supply a resident.
    fn springs(&mut self) {
        use std::cmp::Reverse;
        let mut picks = BTreeMap::new();
        for (idx, c) in self.survey.cells.iter().enumerate() {
            let Some(next) = c.next else { continue };
            let i = idx as Cell;
            let flow = self.drainage.flow[idx];
            if c.ground == Ground::Lake
                || c.head_cm < 400
                || self.basin(next).is_none()
                || self.height_cm(next) >= c.head_cm
                || c.permeability < 10
                || flow < DRINK
            {
                continue;
            }
            let Some(bank) = adjacent(i)
                .filter(|&k| {
                    self.dry(k)
                        && self.height_cm(k).abs_diff(c.head_cm) <= RISE_CM as u32
                        && adjacent(k).any(|p| self.step(k, p))
                })
                .max_by_key(|&k| (self.survey.cells[k as usize].cover, Reverse(k)))
            else {
                continue;
            };
            let rank = (
                flow.min(4 * DRINK)
                    * u64::from(c.permeability)
                    * u64::from(256 - u16::from(c.heat) / 2),
                Reverse(i),
                bank,
            );
            let best = picks.entry(xy(i).map(|v| v / 8)).or_insert(rank);
            *best = (*best).max(rank);
        }
        let mut banks = std::collections::BTreeSet::new();
        for (_, Reverse(i), bank) in picks.into_values() {
            if !banks.insert(bank) {
                continue;
            }
            let c = self.survey.cells[i as usize];
            let spring = Spring(i);
            self.patches.insert(spring, Patch {
                spring,
                bank,
                seam: c.seam,
                basin: self.basin(i).unwrap(),
                intake: (1 + c.permeability / 16).min(3),
                cells: 0,
                edible: 0,
                cover: 0,
            });
        }
    }
}

#[derive(Clone, Copy)]
struct Reach {
    spring: Spring,
    previous: Cell,
    steps: u8,
}

impl Habitat {
    /// A multi-source flood assigns each reachable parcel to a single
    /// bank. Ties follow the lower spring id and a fixed cardinal order.
    fn connect(&mut self) {
        let mut owners = vec![None; CELLS];
        let mut queue = VecDeque::new();
        for p in self.patches.values() {
            owners[p.bank as usize] = Some(Reach {
                spring: p.spring,
                previous: p.bank,
                steps: 0,
            });
            queue.push_back(p.bank);
        }
        let mut bridges = BTreeMap::new();
        while let Some(i) = queue.pop_front() {
            let r = owners[i as usize].unwrap();
            let c = self.survey.cells[i as usize];
            let patch = self.patches.get_mut(&r.spring).unwrap();
            patch.cells += 1;
            // Moist, moderately open patches feed grazers. Either canopy
            // or reed cover shelters nests. Units remain integer after birth.
            let growth = u32::from(c.moisture) * (510 - u32::from(c.heat)) / 510;
            patch.edible += growth * (510 - u32::from(c.cover)) / 510;
            patch.cover += u32::from(c.cover).max(growth / 3);
            for j in adjacent(i).filter(|&j| self.step(i, j)) {
                if let Some(other) = owners[j as usize] {
                    if r.spring < other.spring {
                        let id = Link([r.spring, other.spring]);
                        let candidate = (r.steps + other.steps + 1, i, j);
                        let best = bridges.entry(id).or_insert(candidate);
                        *best = (*best).min(candidate);
                    }
                } else if r.steps < RANGE {
                    owners[j as usize] = Some(Reach {
                        spring: r.spring,
                        previous: i,
                        steps: r.steps + 1,
                    });
                    queue.push_back(j);
                }
            }
        }
        let back = |i| {
            std::iter::successors(Some(i), |&p| {
                let r = owners[p as usize]?;
                (r.steps != 0).then_some(r.previous)
            })
        };
        for (id, (_, a, b)) in bridges {
            let mut path = back(a).collect::<Vec<_>>();
            path.reverse();
            path.extend(back(b));
            self.corridors.insert(id, Corridor { id, path });
        }
    }

    /// A closed crossing may admit a detour in the same movement budget.
    pub fn path(&self, id: Link, blocked: Option<Cell>) -> Option<Vec<Cell>> {
        let path = &self.corridors.get(&id)?.path;
        let Some(cut) = blocked.filter(|i| path.contains(i)) else {
            return Some(path.clone());
        };
        self.crossing(*path.first()?, *path.last()?, Some(cut))
    }

    /// Bounded overland route at survey resolution. The budget matches
    /// two foraging radii plus the step between adjacent territories.
    pub fn crossing(&self, a: Cell, b: Cell, cut: Option<Cell>) -> Option<Vec<Cell>> {
        if !self.dry(a) || !self.dry(b) || Some(a) == cut || Some(b) == cut {
            return None;
        }
        let mut queue = VecDeque::from([(a, 0)]);
        let mut previous = BTreeMap::from([(a, a)]);
        while let Some((p, n)) = queue.pop_front() {
            if p == b {
                let mut route = vec![p];
                while *route.last()? != a {
                    route.push(previous[route.last()?]);
                }
                route.reverse();
                return Some(route);
            }
            if n >= 2 * RANGE + 1 {
                continue;
            }
            for j in adjacent(p) {
                if Some(j) != cut && self.step(p, j) && !previous.contains_key(&j) {
                    previous.insert(j, p);
                    queue.push_back((j, n + 1));
                }
            }
        }
        None
    }

    pub fn reservoir(&self, outlet: Cell, capacity: u64) -> io::Result<Reservoir> {
        Ok(Reservoir {
            habitat: self.digest,
            dam: self.drainage.dam(outlet as usize, capacity)?,
        })
    }

    /// A closed joint bypasses the intake. A dam regulates the actual
    /// remainder after upstream withdrawals. Send only unused water onwards.
    pub fn pulse(
        &self,
        sealed: Option<Seam>,
        gate: Option<(&mut Reservoir, u64, bool)>,
    ) -> io::Result<Pulse> {
        if sealed.is_some_and(|s| !self.patches.values().any(|p| p.seam == s)) {
            return Err(invalid("no spring on this joint"));
        }
        let mut gate = if let Some((r, expected, open)) = gate {
            let dam = &r.dam;
            if r.habitat != self.digest
                || dam.graph != self.drainage.hash
                || dam.stored > dam.capacity
                || dam.pulse != expected
                || expected == u64::MAX
            {
                return Err(invalid("stale gate or wrong habitat"));
            }
            self.drainage.dam(dam.outlet, dam.capacity)?;
            Some((r, open))
        } else {
            None
        };
        let mut flow = self
            .survey
            .cells
            .iter()
            .map(|c| u64::from(c.rain))
            .collect::<Vec<_>>();
        let mut p = Pulse {
            rain: self.drainage.rain,
            sea: 0,
            drawn: 0,
            before: 0,
            after: 0,
            inflow: 0,
            discharge: 0,
            stock: BTreeMap::new(),
        };
        for &i in &self.drainage.order {
            let Some(j) = self.drainage.downstream[i] else {
                p.sea += flow[i];
                continue;
            };
            if let Some((r, open)) = gate.as_ref()
                && r.dam.outlet == i
            {
                p.inflow = flow[i];
                p.before = r.dam.stored;
                let (release, spill, after) = r.dam.discharge(p.inflow, *open);
                p.after = after;
                p.discharge = release + spill;
                flow[i] = p.discharge;
            }
            if let Some(bank) = self.patches.get(&Spring(i as Cell)) {
                let wet = if Some(bank.seam) == sealed {
                    0
                } else {
                    (flow[i] / DRINK).min(u64::from(bank.intake)) as u8
                };
                let drawn = u64::from(wet) * DRINK;
                p.drawn += drawn;
                flow[i] -= drawn;
                p.stock.insert(bank.spring, Stock {
                    wet,
                    forage: (bank.edible / 320).min(255) as u8,
                    shelter: (bank.cover / 192).min(255) as u8,
                });
            }
            flow[j] += flow[i];
        }
        if p.rain + p.before != p.sea + p.drawn + p.after {
            return Err(invalid("unbalanced habitat pulse"));
        }
        if let Some((r, _)) = gate.take() {
            r.dam.stored = p.after;
            r.dam.pulse += 1;
        }
        Ok(p)
    }
}
