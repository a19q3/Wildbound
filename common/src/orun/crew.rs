//! The flag bounds a single work crew. Footings reserve soil up front.
//! Freight stays on the rack until pickup and in transit until handoff.
mod ground;
pub mod caravan;
use super::work::{self, Edit, Tile, orders::Product};
use crate::uuid::Uuid;
pub use ground::{Ground, Trail, at_rack};
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub const RADIUS: i32 = 8;
pub const HEIGHT: i32 = 3;
pub const STEP_MS: u64 = 360;
pub const TAPS: u8 = 3;

/// One public trip between the registered mill, Broken Arch and the flag.
/// Its cargo remains the town's property even when the dispatcher leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArchLeg {
    Fetch,
    Loaded,
    Home,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchRun {
    pub order: Uuid,
    pub actor: Uuid,
    pub worker: Uuid,
    pub bench: Vec3<i32>,
    pub feet: Vec3<i32>,
    pub leg: ArchLeg,
    pub cursor: u32,
    pub taps: u8,
    pub pause: Option<Pause>,
    pub axis: LoadAxis,
}

impl ArchRun {
    pub fn mark(self) -> Vec3<i32> {
        match self.pause {
            Some(Pause::Turn(p)) => p,
            _ => self.feet,
        }
    }

    pub fn hint(self) -> &'static str {
        match self.leg {
            _ if matches!(self.pause, Some(Pause::Turn(_))) => "orun-nell-freight-turn",
            _ if self.pause.is_some() => "orun-nell-freight-held",
            ArchLeg::Fetch => "orun-nell-freight-fetch",
            ArchLeg::Loaded => "orun-nell-freight-loaded",
            ArchLeg::Home => "orun-nell-freight-home",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    Pitch(Vec3<i32>),
    Grant(Option<Uuid>),
    Brace(Vec3<i32>),
    Cancel,
    Adopt,
    Pack,
    Supply { rack: Vec3<i32>, product: Product },
    Receive { job: Uuid, cursor: u32 },
    Frame { rack: Vec3<i32>, beam: Vec3<i32> },
    Assemble,
    AssembleFromRacks,
}

impl Order {
    pub fn digest(self, hash: &mut sha2::Sha256) {
        use sha2::Digest;
        hash.update([match self {
            Self::Pitch(_) => 0,
            Self::Grant(None) => 1,
            Self::Grant(Some(_)) => 2,
            Self::Brace(_) => 3,
            Self::Cancel => 4,
            Self::Adopt => 5,
            Self::Pack => 6,
            Self::Supply { .. } => 7,
            Self::Receive { .. } => 8,
            Self::Frame { .. } => 9,
            Self::Assemble => 10,
            Self::AssembleFromRacks => 11,
        }]);
        match self {
            Self::Frame { rack, beam } => {
                for v in rack.into_array().into_iter().chain(beam.into_array()) {
                    hash.update(v.to_le_bytes());
                }
            },
            Self::Receive { job, cursor } => {
                hash.update(job.as_bytes());
                hash.update(cursor.to_le_bytes());
            },
            Self::Supply { rack, product } => {
                hash.update([product as u8]);
                for v in rack.into_array() {
                    hash.update(v.to_le_bytes());
                }
            },
            Self::Pitch(p) | Self::Brace(p) => {
                for v in p.into_array() {
                    hash.update(v.to_le_bytes());
                }
            },
            Self::Grant(Some(id)) => hash.update(id.as_bytes()),
            _ => {},
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub builder: Uuid,
    pub footing: bool,
    pub deck: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pause {
    /// A loaded animal hesitates for one beat at an unavoidable drip.
    Drip(Vec3<i32>),
    /// A board pair cannot be tipped upright at this ceiling block.
    Turn(Vec3<i32>),
    Permission,
    Unloaded,
    Obstacle,
    Occupied,
    Bearing,
    NoExit,
    /// The order was cancelled. The named unit can only be returned.
    StoreFull,
    Rack,
    Supplies,
}

/// One bit per selected structural part of the pinned plan. A cleared
/// bit cannot become a new order if somebody later dismantles the part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assembly {
    pub remaining: u32,
    /// One paid kit at most. A cancelled kit travels back to the flag.
    pub load: Option<Tile>,
    /// Opt in to finished pairs only. Each run has a separate freight receipt
    /// while the drawing keeps the same job ID from assignment to return.
    pub supply: Option<Uuid>,
}

impl Assembly {
    pub fn structural(tile: Tile) -> bool {
        use Tile::*;
        matches!(
            tile,
            Footing | Deck | Pier | Lintel | Roof | Post | Panel | Beam | Stair | Floor
        )
    }

    pub fn needs(self, sheet: &work::plan::Sheet, stock: work::Bill, product: Product) -> bool {
        self.supply.is_some()
            && self.load.is_none()
            && self.parts(sheet).any(|(_, e)| {
                let cost = e.tile.cost();
                match product {
                    Product::Boards => cost.boards > stock.boards,
                    Product::Cord => cost.cord > stock.cord,
                    _ => false,
                }
            })
    }

    pub fn parts(self, sheet: &work::plan::Sheet) -> impl Iterator<Item = (u32, Edit)> {
        // The indices are stable under rotation and across restarts.
        sheet
            .pin
            .into_iter()
            .flat_map(|site| sheet.edits(site))
            .enumerate()
            .filter_map(move |(i, e)| {
                let bit = 1u32 << i;
                (bit & self.remaining != 0 && Self::structural(e.tile)).then_some((bit, e))
            })
    }
}

/// The last straight run of a strapped pair. Reversing along the same
/// line does not swing the ends. Loose loads can change axis anywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LoadAxis {
    Free,
    X,
    Y,
}

impl LoadAxis {
    pub fn along(from: Vec3<i32>, to: Vec3<i32>) -> Self {
        if from.x == to.x { Self::Y } else { Self::X }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Freight {
    pub axis: LoadAxis,
    pub product: Product,
    /// Includes the current trip. Each trip carries one pair.
    pub trips: u8,
    /// A single pair goes straight into this beam. Zero trips means walking
    /// home.
    pub beam: Option<Vec3<i32>>,
}

impl Freight {
    pub fn pair(product: Product, beam: Option<Vec3<i32>>) -> Self {
        Self { axis: LoadAxis::Free, product, trips: 1, beam }
    }

    pub fn pickup_axis(self, rack: Vec3<i32>, feet: Vec3<i32>) -> LoadAxis {
        if self.product == Product::Boards {
            LoadAxis::along(rack, feet)
        } else {
            LoadAxis::Free
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Haul {
    pub id: Uuid,
    pub actor: Uuid,
    /// Resident jobs stay inside the survey where the worker was dispatched.
    pub workshop: Option<work::Workshop>,
    pub target: Vec3<i32>,
    pub epoch: i64,
    pub route_revision: i64,
    pub cursor: u32,
    pub carrying: bool,
    pub taps: u8,
    pub pause: Option<Pause>,
    pub freight: Option<Freight>,
    pub assembly: Option<Assembly>,
}

impl Haul {
    pub fn freight_id(self) -> Uuid { self.assembly.and_then(|a| a.supply).unwrap_or(self.id) }

    // Walking advances the cursor without advancing the room revision.
    // A receipt belongs to the exact step the keeper could reach.
    pub fn recall(self) -> Order {
        if self.carrying
            && (self.freight.is_some() || self.assembly.is_some_and(|a| a.remaining == 0))
        {
            Order::Receive {
                job: self.id,
                cursor: self.cursor,
            }
        } else {
            Order::Cancel
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Yard {
    pub source: Vec3<i32>,
    pub worker: Uuid,
    pub feet: Vec3<i32>,
    pub grant: Option<Grant>,
    pub job: Option<Haul>,
}

/// The first public route joins a workshop in the authored district to
/// the lower bank. Keep its collision survey inside the recoverable map.
pub fn arch_service(source: Vec3<i32>, bench: Vec3<i32>) -> bool {
    let arch = super::plank_cells()[1];
    [source, bench].into_iter().all(|p| {
        p.x.abs_diff(arch.x) <= 96 && p.y.abs_diff(arch.y) <= 96
            && p.z.abs_diff(arch.z) <= 16
    })
}

pub fn at_arch(p: Vec3<i32>) -> bool {
    super::plank_cells().contains(&(p - Vec3::unit_x()))
}

pub fn centre(p: Vec3<i32>) -> Vec3<f32> { p.as_::<f32>() + Vec3::new(0.5, 0.5, 0.) }

impl Yard {
    pub fn contains(self, p: Vec3<i32>) -> bool {
        self.source.x.abs_diff(p.x) <= RADIUS as u32
            && self.source.y.abs_diff(p.y) <= RADIUS as u32
            && self.source.z.abs_diff(p.z) <= HEIGHT as u32
    }

    pub fn permits(self, actor: Uuid, edit: Edit) -> bool {
        self.contains(edit.pos)
            && self.grant.is_some_and(|g| {
                g.builder == actor
                    && match edit.tile {
                        Tile::Footing => g.footing,
                        Tile::Deck => g.deck,
                        _ => false,
                    }
            })
    }

    pub fn held(self, p: Vec3<i32>) -> bool {
        work::occupied(p, centre(self.feet))
            || work::occupied(p, centre(self.source))
            || self.job.is_some_and(|j| {
                if j.pause == Some(Pause::StoreFull) || j.freight.is_some_and(|f| f.trips == 0) {
                    return false;
                }
                if let Some(a) = j.assembly.filter(|_| j.freight.is_none()) {
                    return j.carrying && a.remaining != 0 && p == j.target;
                }
                p == j.target
                    || p == j.target - Vec3::unit_z()
                    || j.freight.and_then(|f| f.beam) == Some(p)
            })
    }

    pub fn valid(self) -> bool {
        !self.worker.is_nil()
            && !work::reserved(self.source)
            && self.contains(self.feet)
            && self.grant.is_none_or(|g| !g.builder.is_nil())
            && self.job.is_none_or(|j| {
                !j.id.is_nil()
                    && !j.actor.is_nil()
                    && self.contains(j.target)
                    && !work::reserved(j.target)
                    && j.epoch > 0
                    && j.route_revision >= 0
                    && j.taps <= TAPS
                    && (j.carrying || j.taps == 0)
                    && !matches!(j.pause, Some(Pause::Drip(p)) if !j.carrying || !self.contains(p)
                        || self.feet.z.abs_diff(p.z) > 1
                        || self.feet.x.abs_diff(p.x) + self.feet.y.abs_diff(p.y) != 1)
                    && !matches!(j.pause, Some(Pause::Turn(p))
                        if !j.freight.is_some_and(|f| f.product == Product::Boards && f.trips > 0)
                        || p.z.checked_sub(2).is_none_or(|z| !self.contains(p.with_z(z))))
                    && j.assembly.is_none_or(|a| {
                        if a.supply.is_some_and(|id| id.is_nil() || id == j.id) {
                            return false;
                        }
                        if let Some(f) = j.freight {
                            return a.supply.is_some()
                                && a.load.is_none()
                                && j.target != self.source
                                && f.beam.is_none()
                                && f.trips == 1
                                && matches!(f.product, Product::Boards | Product::Cord)
                                && j.pause != Some(Pause::Supplies);
                        }
                        a.load.is_some() == j.carrying
                            && a.load.is_none_or(Assembly::structural)
                            && (j.carrying || j.target == self.source)
                            && (a.remaining != 0 || j.taps == 0)
                            && (j.pause != Some(Pause::StoreFull)
                                || (a.remaining == 0 && j.carrying))
                    })
                    && (j.pause != Some(Pause::Supplies) || j.assembly.is_some() && !j.carrying)
                    && match j.freight {
                        None => j.pause != Some(Pause::Rack),
                        Some(f) => {
                            (f.axis != LoadAxis::Free) == (j.carrying && f.product == Product::Boards)
                                && j.pause != Some(Pause::StoreFull)
                                && !(j.carrying && j.pause == Some(Pause::Rack))
                                && match f.beam {
                                    None => j.taps == 0 && (1..=2).contains(&f.trips),
                                    Some(p) => {
                                        self.contains(p)
                                            && !work::reserved(p)
                                            && p != j.target
                                            && p != self.source
                                            && f.product == Product::Boards
                                            && (f.trips == 1
                                                || (f.trips == 0
                                                    && !j.carrying
                                                    && j.pause != Some(Pause::Rack)))
                                    },
                                }
                        },
                    }
            })
    }
}

impl work::Workshop {
    pub fn permits_flag(self, pos: Vec3<i32>) -> bool {
        self.permits(Edit {
            pos,
            tile: Tile::Footing,
        })
    }

    /// A yard extends past the survey marks. Check each endpoint, including
    /// the far supports of a drawing and any rack chosen after dispatch.
    pub fn permits_crew(self, s: &super::Snapshot, actor: Uuid, order: Order) -> bool {
        if let Order::Pitch(p) = order {
            return s.yard.is_none() && self.permits_flag(p);
        }
        let Some(y) = s
            .yard
            .filter(|y| y.grant.is_none() && self.permits_flag(y.source))
        else {
            return false;
        };
        match order {
            Order::Grant(_) | Order::Adopt | Order::Pitch(_) => false,
            Order::Pack => y.job.is_none(),
            Order::Cancel | Order::Receive { .. } => y.job.is_some_and(|j| {
                j.actor == actor && self.permits_job(j, s.joinery.drawing.as_ref())
            }),
            Order::Brace(p) => self.permits_flag(p),
            Order::Supply { rack, product } => self.permits_station(rack, product),
            Order::Frame { rack, beam } => {
                self.permits_station(rack, Product::Boards)
                    && self.permits(Edit {
                        pos: beam,
                        tile: Tile::Beam,
                    })
            },
            Order::Assemble | Order::AssembleFromRacks => s
                .joinery
                .drawing
                .filter(|d| d.pin.is_some())
                .is_some_and(|d| d.edits(d.pin.unwrap()).all(|e| self.permits(e))),
        }
    }

    pub fn permits_job(self, j: Haul, sheet: Option<&work::plan::Sheet>) -> bool {
        if !j.workshop.is_some_and(|site| site.same_plot(self)) {
            return false;
        }
        if let Some(f) = j.freight {
            if !self.permits_station(j.target, f.product)
                || f.beam.is_some_and(|pos| {
                    !self.permits(Edit {
                        pos,
                        tile: Tile::Beam,
                    })
                })
            {
                return false;
            }
        } else if j.assembly.is_none() {
            return self.permits_flag(j.target);
        }
        j.assembly.is_none_or(|a| {
            a.load.is_none_or(|tile| {
                self.permits(Edit {
                    pos: j.target,
                    tile,
                })
            }) && sheet.is_some_and(|d| d.pin.is_some() && a.parts(d).all(|(_, e)| self.permits(e)))
        })
    }
}
