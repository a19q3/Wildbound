//! A mill quotes its own station, policy and bin. The server resolves
//! the selected locker against the authenticated keeper.
use super::parcel::Timber;
use common::{orun::crew::caravan::Price, uuid::Uuid};
use serde::{Deserialize, Serialize};
use vek::Vec3;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Inspect,
    Stock,
    Cut,
    Power,
    Collect,
    Contribute,
    Register,
    Harvest,
    ToggleShare,
    SignRiver(RiverChange),
    Land(super::parcel::Action),
    Fulfil(Commission),
    Repair(ArchOffer),
    RecallArch(Uuid),
    RiverCut,
    FinishByHand(HandCut),
    Charter(Offer),
    TurnBack(Uuid),
    /// One log or one indivisible pair of boards from this character, or back into its bag.
    Stow(i64, Timber, Option<Uuid>),
    Pack(i64, Timber),
}

/// Both sellers must quote the same cause. Refitting a salvaged pair changes
/// the installation revision but cannot earn a second sale for that purchase.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Demand {
    Cut(Uuid),
    Arch { purchase: Uuid, revision: i64 },
}

impl Demand {
    pub fn receipt(self) -> Uuid {
        match self {
            Self::Cut(id) | Self::Arch { purchase: id, .. } => id,
        }
    }
}

/// The accepting farm and its bin are pinned by the normal saw stamp.
/// The price cannot change between acceptance and either handoff.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub price: Price,
    pub demand: Demand,
    pub source: Uuid,
    pub boards: Uuid,
    pub source_revision: i64,
    pub bin: i64,
}

/// Re-enrolment, a new builder or a replaced step invalidates an old offer.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ArchOffer {
    pub grant: Uuid,
    pub enrollment: i64,
    pub worker: Uuid,
    pub generation: i64,
    pub crossing: i64,
}

/// A log and a finished pair are indivisible lots. A river purchase
/// quotes the same payment to local suppliers and the pack dispatcher.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Need {
    /// One log for two boards.
    Log,
    /// Two boards for two logs.
    Boards,
    /// A real missing step permits spending the last two logs.
    ArchBoards {
        crossing: i64,
    },
    RiverBoards {
        demand: Demand,
        price: Price,
    },
}

impl Need {
    pub fn boards(self) -> bool { !matches!(self, Self::Log) }

    pub fn price(self) -> Price {
        match self {
            Self::Log => Price::One,
            Self::Boards | Self::ArchBoards { .. } => Price::Two,
            Self::RiverBoards { price, .. } => price,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Commission {
    pub need: Need,
    pub revision: i64,
}

impl Action {
    pub fn inspect(self) -> bool {
        matches!(
            self,
            Self::Inspect | Self::Land(super::parcel::Action::Look)
        )
    }

    pub fn character(self) -> Option<i64> {
        match self {
            Self::Stow(id, _, _) | Self::Pack(id, _) => Some(id),
            _ => None,
        }
    }

    pub fn caravan(self) -> bool { matches!(self, Self::Charter(_) | Self::TurnBack(_)) }

    pub fn changes_river_order(self) -> bool {
        self.caravan() || matches!(self, Self::FinishByHand(_) | Self::SignRiver(_))
            || matches!(
                self,
                Self::Fulfil(Commission {
                    need: Need::RiverBoards { .. },
                    ..
                })
            )
    }

    pub fn arch(self) -> bool { matches!(self, Self::Repair(_) | Self::RecallArch(_)) }

    pub fn uses_common_store(self) -> bool {
        matches!(
            self,
            Self::Stock
                | Self::Power
                | Self::Contribute
                | Self::Land(super::parcel::Action::Roof(..))
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Survey {
    pub bench: Vec3<i32>,
    pub bench_revision: i64,
    pub tree_revision: i64,
    pub workshop: Vec3<i32>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Bank {
    Intake,
    Wheel,
    Farm,
}

impl Bank {
    pub const ALL: [Self; 3] = [Self::Intake, Self::Wheel, Self::Farm];
}

/// A signature names a town and its public consent, never its player's identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Signature {
    pub town: i32,
    pub bench: Vec3<i32>,
    pub receipt: Uuid,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct RiverBoard {
    pub banks: [Option<Signature>; 3],
    pub live: bool,
    pub pinned: bool,
}

/// Pin all three signatures, so withdrawing and signing again cannot revive a preview.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RiverChange {
    pub before: [Option<Uuid>; 3],
    pub sign: Option<Bank>,
}

impl RiverBoard {
    pub fn change(self, town: i32, sign: Option<Bank>) -> Option<RiverChange> {
        let signed = self.banks.iter().flatten().any(|s| s.town == town);
        match sign {
            Some(bank) if !self.live && !signed && self.banks[bank as usize].is_none() => {},
            None if signed && !self.pinned => {},
            _ => return None,
        }
        Some(RiverChange {
            before: self.banks.map(|s| s.map(|s| s.receipt)),
            sign,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Grove {
    pub bench: Vec3<i32>,
    pub steward: bool,
    pub private_once: bool,
    pub river: Option<RiverBoard>,
    pub left_ms: i64,
    pub logs: i16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Stamp {
    pub site: Uuid,
    pub revision: i64,
    pub bin: i64,
    pub outlet: Option<Uuid>,
    pub sheltered: bool,
    pub survey: Option<Survey>,
    pub grant: Option<Uuid>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: Uuid,
    pub pos: Vec3<i32>,
    pub private: bool,
    pub action: Action,
    pub accepted: Option<Stamp>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Rack {
    Empty,
    Cutting(i64),
    River { cut: Uuid, left: u8 },
    Finishing(i64),
    Ready,
    Reserved,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    pub stamp: Stamp,
    pub town: i32,
    pub logs: i64,
    pub boards: i64,
    pub allowance: i32,
    pub water: i32,
    pub floor: i32,
    pub rack: Rack,
    pub open: bool,
    pub collect: bool,
    pub contribute: bool,
    pub grove: Option<Grove>,
    pub commission: Option<Commission>,
    pub arch: Option<ArchOffer>,
    pub reach: Option<Reach>,
}

/// One stream drives one wheel. Its output passes on to the farms. The
/// quantity on a paid cut is measured in water passed, never in wall time.
pub const WHEEL_UNITS: u8 = 12;

/// A choice to uncouple one stopped wheel. A different cut or a changed
/// head, shelter or remaining fraction requires a new decision.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HandCut {
    pub cut: Uuid,
    pub left: u8,
    pub sheltered: bool,
}

impl HandCut {
    pub fn cycle(self, now: i64) -> common::orun::work::Cycle {
        use common::orun::work::{Cycle, Tile};
        let mut cycle = Cycle::start(Tile::Bench, now, self.sheltered);
        let scale = i64::from(WHEEL_UNITS);
        cycle.units = (cycle.units * i64::from(self.left) + scale - 1) / scale;
        cycle
    }
}

impl Quote {
    pub fn hand_cut(self) -> Option<HandCut> {
        let Rack::River { cut, left: left @ 1..=WHEEL_UNITS } = self.rack else {
            return None;
        };
        (self.open && self.collect && self.reach.is_some_and(|r| {
            r.wheel && r.through == 0 && r.remaining == left
        })).then_some(HandCut { cut, left, sheltered: self.stamp.sheltered })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ArchStock {
    /// A crew has the farm's last pair. A recall can still return it.
    Hauling,
    /// The purchased pair at the sockets has left the farm short.
    Refill(Uuid),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Market {
    pub arch: Option<ArchStock>,
    /// Free public stock. Reserved and travelling units are excluded.
    pub intake_pairs: i64,
    pub farm_logs: i64,
    pub farm_pairs: i64,
    pub recent_use: bool,
    pub last: Option<Price>,
    /// A collected public river pair can supply the same farm after flow resumes.
    /// The farm keeps one log in reserve on these routine runs.
    pub mill_pair: Option<Uuid>,
    pub bid: Option<Price>,
}

impl Market {
    pub fn reserve(self) -> i64 {
        i64::from(self.mill_pair.is_some() || matches!(self.arch, Some(ArchStock::Refill(_))))
    }

    pub fn shortfall(self) -> i64 {
        self.bid.map_or(0, |p| {
            (i64::from(p.logs()) + self.reserve() - self.farm_logs).max(0)
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Reach {
    pub market: Market,
    pub intake: i32,
    pub mill: i32,
    pub farms: i32,
    pub wheel: bool,
    pub through: u8,
    pub mineral: u8,
    pub remaining: u8,
    pub bounty: bool,
    pub offer: Option<Offer>,
    pub caravan: Option<common::orun::crew::caravan::Run>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Reward {
    Boards(Uuid),
    Logs {
        first: Uuid,
        second: Option<Uuid>,
        third: Option<Uuid>,
    },
}

impl Reward {
    pub fn logs(self) -> u8 {
        match self {
            Self::Boards(_) => 0,
            Self::Logs { second, third, .. } => {
                1 + u8::from(second.is_some()) + u8::from(third.is_some())
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Result {
    Quoted,
    Unlisted,
    Unavailable,
    OutOfReach,
    Changed,
    Closed,
    NoAllowance,
    NeedLog,
    NeedBoards,
    NoHead,
    Reserved,
    Working,
    Stocked,
    Started,
    Powered,
    Delivered,
    Contributed,
    Conflict,
    Busy,
    Registered,
    Harvested,
    Regrowing,
    NoShare,
    ShareOpened,
    ShareClosed,
    RiverSigned,
    RiverOpened,
    RiverWithdrew,
    RiverClosed,
    RiverPinned,
    RiverTooFar,
    SurveyChanged,
    Land(super::parcel::Status),
    Supplied(Reward),
    Dispatched,
    Recalled,
    Flowing,
    Uncoupled,
    Stowed(Timber),
    Packed(Timber),
    EmptyBag(Timber),
    FullBag,
    Chartered,
    Returning,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub id: Uuid,
    pub pos: Vec3<i32>,
    pub private: bool,
    pub quote: Option<Quote>,
    pub land: Option<super::parcel::View>,
    pub result: Result,
    pub replay: bool,
}

impl Request {
    pub fn reply(self, result: Result) -> Reply {
        Reply {
            id: self.id,
            pos: self.pos,
            private: self.private,
            quote: None,
            land: None,
            result,
            replay: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_finish_charges_only_the_unmetered_fraction() {
        use common::orun::work::Tile;
        for left in 1..=WHEEL_UNITS {
            for (sheltered, duration) in [(false, 30_000_i64), (true, 20_000)] {
                let hand = HandCut { cut: Uuid::nil(), left, sheltered };
                let cycle = hand.cycle(7);
                let ms = (duration * i64::from(left) + 11) / 12;
                assert!(cycle.valid(Tile::Bench) && cycle.mill.is_none());
                assert_eq!(cycle.left_ms(7), ms);
                assert_eq!(cycle.left_ms(7 + ms - 1), 1);
                assert_eq!(cycle.left_ms(7 + ms), 0);
            }
        }
    }
}
