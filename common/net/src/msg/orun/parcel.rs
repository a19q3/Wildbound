//! A land offer is a survey, never a client-supplied debit or grant.
use common::{
    orun::{
        Outcome,
        work::{
            self, Bill, Tile,
            plan::{Site, Span},
        },
    },
    uuid::Uuid,
};
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub const DISTRICT: i32 = 64;
pub const CAPACITY: i32 = 4000;
pub const HELP: i32 = 4;
pub const EXTEND_COST: i64 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub ground: Vec3<i32>,
    pub radius: i32,
    /// Clear levels above the surface. The lower two layers include the
    /// surface.
    pub height: i32,
}

impl Area {
    pub fn new(ground: Vec3<i32>) -> Self {
        Self {
            ground,
            radius: 2,
            height: 6,
        }
    }

    pub fn valid(self) -> bool {
        matches!(self.radius, 2 | 3)
            && matches!(self.height, 6 | 9)
            && work::in_bounds(self.ground)
            && work::in_bounds(self.ground - Vec3::broadcast(4))
            && work::in_bounds(self.ground + Vec3::broadcast(10))
    }

    pub fn covers(self, p: Vec3<i32>) -> bool {
        self.ground.x.abs_diff(p.x) <= self.radius as u32
            && self.ground.y.abs_diff(p.y) <= self.radius as u32
            && (self.ground.z - 1..=self.ground.z + self.height).contains(&p.z)
    }

    pub fn volume(self) -> i32 { (2 * self.radius + 1).pow(2) * (self.height + 2) }

    pub fn extended(self, up: bool) -> Option<Self> {
        let mut next = self;
        if up {
            next.height = 9;
        } else {
            next.radius = 3;
        }
        (next != self && next.valid()).then_some(next)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Look,
    Claim,
    Helpers,
    Extend(Area, bool),
    Work(Tile),
    Shop(Command),
    Fund(Span, u8),
    Bridge(Job),
    Fit(Tile, Uuid),
    Roof(Roof, Exchange),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Available,
    Claimed,
    Own,
    Guest,
    Shared,
    Closed,
    Protected,
    Water,
    Terrain,
    Overlap,
    AlreadyHeld,
    Full,
    Outside,
    Changed,
    Enlarged,
    Limit,
    NeedBoards,
    Station,
    Applied(Outcome),
    Refused(Outcome),
    Requested,
    Stocking,
    Stopped,
    Collected,
    Carrying,
    Donated,
    Returned,
    Granted,
    Revoked,
    Busy,
    NoLog,
    Waiting,
    HeldBack,
    Released,
    Funded,
    Volunteer,
    Lifted,
    Restowed,
    Cleared,
    Depot,
    Pinned,
    Copied,
    Asked,
    Earmarked,
    TwistedToOrder,
    Loading,
    Unloaded,
    Refunded,
    Dropped,
    NoHolding,
    DepotFull,
    ReservedLog,
    DepotInUse,
    Posted,
    Withdrawn,
    Bound,
    Unbound,
    Paid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct View {
    pub stamp: super::mill::Stamp,
    pub area: Area,
    pub town: i32,
    pub owner: bool,
    pub helpers: i32,
    pub stock: Bill,
    pub capacity: i32,
    pub common: Option<Vec3<i32>>,
    pub status: Status,
    pub desk: Option<Desk>,
    /// Token identifying this resident's single in-transit log.
    pub cargo: Option<Uuid>,
    /// Visible to the requesting resident even when away from either workshop.
    pub route: Option<Route>,
    /// Oldest unfunded request, shown only on the supplier's own plot.
    pub demand: Option<Demand>,
    pub bridge: Option<Bridge>,
    pub roof: Option<Notice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Roof {
    pub job: Uuid,
    pub bit: u32,
    pub flag: Vec3<i32>,
    pub panel: Vec3<i32>,
}

impl Roof {
    // Surveying may select the floor under a flag or its empty socket.
    pub fn at_flag(self, p: Vec3<i32>) -> bool {
        p.xy() == self.flag.xy() && (p.z == self.flag.z || p.z.checked_add(1) == Some(self.flag.z))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Exchange {
    Post(Uuid),
    Sell { ticket: Uuid, pickup: Uuid },
}

/// Only the carrier receives their parcel pickup receipt. A notice may
/// outlive its worksite so either party can recover their goods locally.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub roof: Roof,
    pub ticket: Option<Uuid>,
    pub mine: bool,
    pub live: bool,
    pub pickup: Option<Uuid>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Job {
    Offer,
    Assign,
    Dismiss,
    Lift,
    Return(Uuid),
    Recall,
    Clear,
}

/// Geometry is public. The pickup receipt is visible only to its carrier.
/// Bits correspond to the canonical span compiler's installation order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bridge {
    pub site: Site,
    pub span: Span,
    pub installed: u32,
    pub candidate: Option<u32>,
    pub builder: Option<u32>,
    pub carrier: Option<u32>,
    pub load: Option<Uuid>,
    pub authorised: bool,
}

impl Bridge {
    pub fn remaining(self) -> Vec<work::Edit> {
        let Ok(sheet) = self.span.compile(Uuid::nil()) else {
            return Vec::new();
        };
        sheet
            .edits(self.site)
            .enumerate()
            .filter_map(|(i, e)| (self.installed & (1 << i) == 0).then_some(e))
            .collect()
    }

    pub fn at_depot(self, p: Vec3<i32>) -> bool {
        self.site.anchor.x.abs_diff(p.x) <= 1
            && self.site.anchor.y.abs_diff(p.y) <= 1
            && self.site.anchor.z.abs_diff(p.z) <= 1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Command {
    MakeTwo,
    KeepFour,
    Stop,
    Collect,
    Take,
    Deliver(Uuid),
    Grant,
    Revoke,
    Reserve,
    Supply(Transfer),
    Withdraw(Uuid),
    PackCord { ticket: Uuid, twist: bool },
    UnpackCord(Uuid),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Timber {
    Log,
    Pair,
}

impl Timber {
    pub fn asset(self) -> &'static str {
        match self {
            Self::Log => "common.items.log.wood",
            Self::Pair => "common.items.wood.board_pair",
        }
    }

    pub fn matches(self, item: &common::comp::Item) -> bool {
        item.item_definition_id().itemdef_id() == Some(self.asset())
    }
}

/// A plot delivery occupies a single carrying slot. Bag timber keeps its
/// separate item identity and cannot be used to create a parcel delivery.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SupplyItem {
    Log,
    Pair,
    Reeds,
    Cord,
}

impl SupplyItem {
    pub fn offered_at(tile: Tile) -> &'static [Self] {
        match tile {
            Tile::Twister => &[Self::Cord, Self::Reeds],
            t if t.saw() => &[Self::Log, Self::Pair],
            _ => &[],
        }
    }

    pub fn bill(self) -> Bill {
        match self {
            Self::Reeds => Tile::Twister.recipe().unwrap().1.input,
            Self::Cord => Tile::Twister.recipe().unwrap().1.output,
            Self::Log => Bill {
                logs: 1,
                ..Bill::default()
            },
            Self::Pair => Bill {
                boards: 2,
                ..Bill::default()
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Transfer {
    Ask(SupplyItem),
    Twist(Uuid),
    Fund(Uuid),
    PickUp(Uuid),
    Unload(Uuid),
    Cancel(Uuid),
    Recall(Uuid),
}

impl Transfer {
    pub fn ticket(self) -> Option<Uuid> {
        use Transfer::*;
        match self {
            Ask(_) => None,
            PickUp(k) | Fund(k) | Twist(k) | Cancel(k) | Unload(k) | Recall(k) => Some(k),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Stage {
    Requested,
    Ready,
    InTransit,
}

pub const SLOTS: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Demand {
    pub station: Vec3<i32>,
    pub item: SupplyItem,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub ticket: Uuid,
    pub town: i32,
    pub keeper: u32,
    pub item: SupplyItem,
    pub stage: Stage,
    pub current: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Route {
    pub order: Order,
    pub from: Vec3<i32>,
    pub home: Vec3<i32>,
}

/// Only public keeper labels leave the ledger. They never confer authority.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Desk {
    /// Only the source holder sees the request list.
    pub orders: [Option<Order>; SLOTS],
    pub may_ask: bool,
    pub donor: Option<u32>,
    pub operator: Option<u32>,
    pub requester: Option<u32>,
    pub may_order: bool,
    pub may_collect: bool,
    pub ready: u8,
    pub left_ms: Option<i64>,
    pub repeating: bool,
    pub waiting: bool,
    pub reserve: bool,
    pub sheltered: bool,
    pub manual: bool,
}

impl Desk {
    pub fn occupied(self) -> bool {
        self.ready > 0 || self.left_ms.is_some() || self.waiting || self.repeating
    }
}

pub fn allowed(tile: Tile) -> bool {
    use Tile::*;
    matches!(
        tile,
        Cut | Fill
            | Footing
            | Deck
            | Coppice
            | ReedBed
            | SplitBlock
            | Twister
            | Post
            | Beam
            | Panel
            | Stair
            | Floor
            | Bench
    )
}
pub fn helper(tile: Tile) -> bool {
    use Tile::*;
    matches!(tile, Footing | Deck | Post | Beam | Panel | Stair | Floor)
}

/// Check an empty socket before spending stock. A planned lower support
/// can carry its own upper post. Reach and occupancy are live fit checks.
pub fn check_socket(
    e: work::Edit,
    terrain: &common::terrain::TerrainGrid,
    support: Option<Tile>,
    protected: bool,
) -> Result<(), Outcome> {
    use common::{
        terrain::{Block, CoordinateConversions},
        vol::ReadVol,
    };
    if !terrain.contains_key_real(e.pos.xy().wpos_to_cpos())
        || !terrain.get(e.pos).is_ok_and(|b| *b == Block::empty())
    {
        return Err(Outcome::Obstructed);
    }
    e.check_ground(terrain, support, protected)
}
