//! One hand-work unit occupies [p, p + 1). The palette is shared by the
//! chalk preview, the authoritative room and the native chunk projection.
pub mod clearance;
pub mod eaves;
mod joinery;
pub mod loft;
mod refit;
pub mod salvage;
pub use refit::Refit;
pub mod orders;
pub mod plan;
use super::{Outcome, REACH, SITES, local};
use crate::{
    terrain::{Block, BlockKind as K, CoordinateConversions, TerrainGrid, exploration},
    vol::ReadVol,
};
pub use joinery::{Cycle, Fire, Joinery, feed_lane, sheltered};
use serde::{Deserialize, Serialize};
use vek::{Rgb, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Tile {
    Cut = 0,
    Fill = 1,
    Footing = 2,
    Deck = 3,
    Press = 4,
    Pier = 5,
    Lintel = 6,
    Splitter = 7,
    Roof = 8,
    Coppice = 9,
    ReedBed = 10,
    SplitBlock = 11,
    Twister = 12,
    Post = 13,
    Panel = 14,
    Bench = 15,
    Stair = 16,
    Floor = 17,
    Kiln = 18,
    Gutter = 19,
    Sleeve = 20,
    Valve = 21,
    ShutValve = 22,
    Beam = 23,
    DryingRack = 24,
}

impl Tile {
    /// Discovery affects browsing only. Cost, support and grants determine
    /// whether a placement can actually commit.
    pub fn next(self, stores: &super::Snapshot) -> Self {
        match self {
            Self::Cut => Self::Fill,
            Self::Fill => Self::Footing,
            Self::Footing => Self::Deck,
            Self::Deck => Self::Press,
            Self::Press if stores.bricks.is_none() => Self::Coppice,
            Self::Press => Self::Pier,
            Self::Pier => Self::Lintel,
            Self::Lintel => Self::Splitter,
            Self::Splitter if stores.shingles.is_none() => Self::Coppice,
            Self::Splitter => Self::Roof,
            Self::Roof => Self::Coppice,
            Self::Coppice => Self::ReedBed,
            Self::ReedBed => Self::SplitBlock,
            Self::SplitBlock if stores.joinery.reeds.is_some() => Self::Twister,
            Self::SplitBlock | Self::Twister if stores.joinery.boards.is_some() => Self::Post,
            Self::Post => Self::Beam,
            Self::Beam => Self::Stair,
            Self::Stair => Self::Floor,
            Self::Floor if stores.joinery.cord.is_some() => Self::Panel,
            Self::Panel => Self::Bench,
            Self::Bench if stores.joinery.cord.is_some() => Self::DryingRack,
            Self::Bench | Self::DryingRack => Self::Gutter,
            Self::Gutter | Self::Floor | Self::SplitBlock | Self::Twister => Self::Kiln,
            Self::Kiln if stores.joinery.coal.is_some() => Self::Sleeve,
            Self::Kiln | Self::Sleeve if stores.joinery.ore.is_some() => Self::Valve,
            Self::Kiln | Self::Sleeve | Self::Valve | Self::ShutValve => Self::Cut,
        }
    }

    pub fn block(self) -> Block {
        match self {
            Self::Cut => Block::empty(),
            Self::DryingRack => Block::new(K::Wood, Rgb::new(173, 147, 52)),
            Self::Kiln => Block::new(K::Rock, Rgb::new(123, 58, 39)),
            Self::Gutter => Block::new(K::Wood, Rgb::new(53, 148, 146)),
            Self::Valve => Block::new(K::Rock, Rgb::new(43, 182, 138)),
            Self::ShutValve => Block::new(K::Rock, Rgb::new(181, 58, 42)),
            Self::Sleeve => Block::new(K::Rock, Rgb::new(233, 146, 85)),
            Self::Coppice => Block::new(K::Wood, Rgb::new(81, 119, 59)),
            Self::ReedBed => Block::new(K::Wood, Rgb::new(159, 170, 70)),
            Self::SplitBlock => Block::new(K::Wood, Rgb::new(112, 69, 39)),
            Self::Twister => Block::new(K::Wood, Rgb::new(191, 154, 94)),
            Self::Beam => Block::new(K::Wood, Rgb::new(105, 54, 27)),
            Self::Post => Block::new(K::Wood, Rgb::new(134, 80, 40)),
            Self::Panel => Block::new(K::Wood, Rgb::new(204, 162, 80)),
            Self::Bench => Block::new(K::Wood, Rgb::new(145, 84, 50)),
            Self::Stair => Block::new(K::Wood, Rgb::new(218, 155, 89)),
            Self::Floor => Block::new(K::Wood, Rgb::new(179, 132, 76)),
            Self::Fill => Block::new(K::Earth, Rgb::new(155, 100, 60)),
            Self::Footing => Block::new(K::Rock, Rgb::new(116, 143, 149)),
            Self::Deck => Block::new(K::Wood, Rgb::new(188, 121, 58)),
            Self::Press => Block::new(K::Rock, Rgb::new(94, 119, 109)),
            Self::Pier => Block::new(K::Rock, Rgb::new(190, 117, 80)),
            Self::Lintel => Block::new(K::Rock, Rgb::new(225, 171, 105)),
            Self::Splitter => Block::new(K::Rock, Rgb::new(126, 75, 55)),
            Self::Roof => Block::new(K::Rock, Rgb::new(52, 106, 120)),
        }
    }

    fn needs_ground(self) -> bool {
        use Tile::*;
        matches!(self, Coppice | Gutter | Sleeve | Valve | ShutValve | ReedBed | Twister | SplitBlock | Post | Bench | DryingRack)
    }

    fn can_rest_on(self, support: Tile) -> bool {
        use Tile::*;
        if self == DryingRack { return support == Floor; }
        !self.needs_ground() || match support {
            Fill | Footing => true,
            Deck | Floor => !self.growing(),
            Post | Pier => self == Post,
            _ => false,
        }
    }

    pub fn station(self) -> bool {
        matches!(self, Self::Press | Self::Splitter | Self::Kiln) || self.recipe().is_some()
    }

    // Salvage returns the installed component. Processing inputs are spent.
    pub fn cost(self) -> Bill {
        match self {
            Self::Cut => Bill::default(),
            Self::Kiln => Bill {
                logs: 1,
                clay: 2,
                ..Bill::default()
            },
            Self::Gutter => Bill {
                gutters: 1,
                ..Bill::default()
            },
            Self::Valve | Self::ShutValve => Bill {
                blanks: 1,
                sleeves: 1,
                ..Bill::default()
            },
            Self::Sleeve => Bill {
                sleeves: 1,
                ..Bill::default()
            },
            Self::Coppice | Self::ReedBed | Self::SplitBlock | Self::Twister | Self::Fill => {
                Bill::new(1, 0, 0, 0)
            },
            Self::Footing | Self::Press => Bill::new(2, 0, 0, 0),
            Self::Beam => Bill {
                boards: 2,
                ..Bill::default()
            },
            Self::Post | Self::Stair | Self::Floor => Bill {
                boards: 1,
                ..Bill::default()
            },
            Self::Panel | Self::DryingRack => Bill {
                boards: 1,
                cord: 1,
                ..Bill::default()
            },
            Self::Bench => Bill {
                boards: 2,
                cord: 1,
                ..Bill::default()
            },
            Self::Deck => Bill::new(0, 1, 0, 0),
            Self::Pier | Self::Lintel => Bill::new(0, 0, 1, 0),
            Self::Splitter => Bill::new(0, 0, 3, 0),
            Self::Roof => Bill::new(0, 0, 0, 1),
        }
    }
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bill {
    pub ore: i64,
    pub blanks: i64,
    pub elbows: i64,
    pub clay: i64,
    pub coal: i64,
    pub gutters: i64,
    pub sleeves: i64,
    pub can: i64,
    pub boards: i64,
    pub cord: i64,
    pub reeds: i64,
    pub fill: i64,
    pub logs: i64,
    pub bricks: i64,
    pub shingles: i64,
}

impl Bill {
    fn covers(self, delta: Bill) -> Result<(), Outcome> {
        if self.fill < -delta.fill {
            return Err(Outcome::NeedFill);
        }
        if delta.logs < 0 && self.logs < -delta.logs {
            return Err(Outcome::NeedTimber);
        }
        if self.bricks < -delta.bricks {
            return Err(Outcome::NeedBrick);
        }
        if self.shingles < -delta.shingles {
            return Err(Outcome::NeedShingle);
        }
        if self.ore < -delta.ore {
            return Err(Outcome::NeedOre);
        }
        if self.blanks < -delta.blanks {
            return Err(Outcome::NeedBlank);
        }
        if self.clay < -delta.clay {
            return Err(Outcome::NeedClay);
        }
        if self.coal < -delta.coal {
            return Err(Outcome::NeedCoal);
        }
        if self.gutters < -delta.gutters {
            return Err(Outcome::NeedGutter);
        }
        if self.sleeves < -delta.sleeves {
            return Err(Outcome::NeedSleeve);
        }
        if self.can < -delta.can {
            return Err(Outcome::NeedCan);
        }
        if self.boards < -delta.boards {
            return Err(Outcome::NeedBoards);
        }
        if self.cord < -delta.cord {
            return Err(Outcome::NeedCord);
        }
        if self.reeds < -delta.reeds {
            return Err(Outcome::NeedReeds);
        }
        Ok(())
    }

    pub fn new(fill: i64, logs: i64, bricks: i64, shingles: i64) -> Self {
        Self {
            fill,
            logs,
            bricks,
            shingles,
            ..Self::default()
        }
    }

    pub fn available(s: super::Snapshot, held: bool) -> Self {
        Self {
            ore: s.joinery.ore.unwrap_or_default(),
            blanks: s.joinery.blanks.unwrap_or_default(),
            elbows: s.joinery.elbows.unwrap_or_default(),
            clay: s.joinery.clay.unwrap_or_default(),
            coal: s.joinery.coal.unwrap_or_default(),
            gutters: s.joinery.gutters.unwrap_or_default(),
            sleeves: s.joinery.sleeves.unwrap_or_default(),
            can: s.tank.map_or(0, |t| i64::from(t.can)),
            boards: s.joinery.boards.unwrap_or_default(),
            reeds: s.joinery.reeds.unwrap_or_default(),
            cord: s.joinery.cord.unwrap_or_default(),
            ..Self::new(
                s.fill,
                s.logs - i64::from(held),
                s.bricks.unwrap_or_default(),
                s.shingles.unwrap_or_default(),
            )
        }
    }

    pub fn lines(self) -> impl Iterator<Item = (&'static str, i64)> {
        [
            ("fill", self.fill),
            ("log", self.logs),
            ("brick", self.bricks),
            ("shingle", self.shingles),
            ("board", self.boards),
            ("reed", self.reeds),
            ("cord", self.cord),
            ("ore", self.ore),
            ("blank", self.blanks),
            ("elbow", self.elbows),
            ("clay", self.clay),
            ("charcoal", self.coal),
            ("gutter", self.gutters),
            ("sleeve", self.sleeves),
            ("can_water", self.can),
        ]
        .into_iter()
        .filter(|(_, qty)| *qty != 0)
    }
}

impl std::ops::Neg for Bill {
    type Output = Self;

    fn neg(self) -> Self {
        Self {
            ore: -self.ore,
            blanks: -self.blanks,
            elbows: -self.elbows,
            clay: -self.clay,
            coal: -self.coal,
            gutters: -self.gutters,
            sleeves: -self.sleeves,
            can: -self.can,
            boards: -self.boards,
            cord: -self.cord,
            reeds: -self.reeds,
            ..Self::new(-self.fill, -self.logs, -self.bricks, -self.shingles)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    pub pos: Vec3<i32>,
    pub tile: Tile,
}

/// A shared earthworks grant. Coordinates use the survey marks on the
/// chalk card. Raw timber and complete cistern sites require a timber grant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workshop {
    pub east: i32,
    pub south: i32,
    pub level: i32,
    pub timber: bool,
}

impl Workshop {
    pub fn same_plot(self, other: Self) -> bool {
        (self.east, self.south, self.level) == (other.east, other.south, other.level)
    }

    /// The survey covers production on the marked surface. Running the wheel,
    /// drawing water and changing world-wide reserves require separate rights.
    pub fn permits_station(self, pos: Vec3<i32>, product: orders::Product) -> bool {
        product.recipe().input.can == 0 && self.permits(Edit {pos, tile: product.station()})
    }

    pub fn permits(self, edit: Edit) -> bool {
        if (!self.timber && (matches!(edit.tile, Tile::Deck | Tile::Kiln) || edit.tile.saw()))
            || reserved(edit.pos)
        {
            return false;
        }
        self.covers(edit.pos)
    }

    /// Dismantling timber must use the same grant as the cut.
    pub fn permits_change(self, edit: Edit, installed: Option<Tile>) -> bool {
        self.permits(edit)
            && !(edit.tile == Tile::Sleeve && installed == Some(Tile::Kiln))
            && !(edit.tile == Tile::Cut && !self.timber
                && matches!(installed, Some(Tile::Deck | Tile::Kiln)))
    }

    /// Survey geometry alone. A protected path can be used for access,
    /// while building on that same path still requires permits().
    pub fn covers(self, pos: Vec3<i32>) -> bool {
        let p = local(pos.xy());
        in_bounds(pos) && p.x.abs_diff(self.east) <= 5
            && p.y.abs_diff(self.south) <= 5
            && (-3..=8).contains(&(pos.z - super::SEA - self.level))
    }
}

pub fn in_bounds(pos: Vec3<i32>) -> bool {
    // The outer envelope accepted by this reader. The active publication
    // is checked separately at the simulation boundary.
    exploration::Coverage::EastRibs.includes(pos)
}

pub fn reserved(p: Vec3<i32>) -> bool {
    if !in_bounds(p) {
        return true;
    }
    let q = local(p.xy());
    let at = |x: i32, y: i32, r: i32| (q.x - x).abs() <= r && (q.y - y).abs() <= r;
    // Spawn, the pump and its bearing plates, gallery roof and service
    // pocket, and the two landings of the shared tread. Dynamic verification
    // sets (including the channels) are checked separately by the caller.
    super::vault::passage(q)
        || SITES.iter().any(|(_, s)| at(s.x, s.y, 2))
        || ((96..=123).contains(&q.x) && (388..=410).contains(&q.y))
        // Keep the start-to-fork route available during recovery.
        || ((107..=117).contains(&q.x) && (369..=387).contains(&q.y))
        || ((340..=347).contains(&q.x) && (242..=249).contains(&q.y))
        || at(super::PLANK.x, super::PLANK.y, 2)
}

pub fn occupied(p: Vec3<i32>, feet: Vec3<f32>) -> bool {
    let d = feet - p.as_::<f32>();
    (-0.45..1.45).contains(&d.x) && (-0.45..1.45).contains(&d.y) && (-1.95..1.15).contains(&d.z)
}

fn soil(b: Block) -> bool {
    matches!(
        b.kind(),
        K::Grass | K::Earth | K::Rock | K::WeakRock | K::Sand | K::Snow
    )
}

enum Action {
    Hand(Bill),
    Order,
    Refit(Tile, Bill),
}

impl Edit {
    pub fn target(self) -> Vec3<f32> { self.pos.as_::<f32>() + Vec3::broadcast(0.5) }

    /// Recipe selection can target an existing machine. Store the actual
    /// physical tile in the terrain journal for every process revision.
    pub fn site(self, result: Outcome) -> Self {
        Self {
            tile: match result {
                Outcome::PressedClay => Tile::Press,
                Outcome::MadeGutters | Outcome::BentElbow => Tile::Bench,
                Outcome::ClosedValve => Tile::ShutValve,
                Outcome::Smelting | Outcome::Smelted => Tile::Kiln,
                Outcome::Firing | Outcome::Fired | Outcome::Charring | Outcome::Charred => {
                    Tile::Kiln
                },
                _ => self.tile,
            },
            ..self
        }
    }

    // The same contacts decide new placements, preserved parts in a
    // refit and the order in which an existing frame can come down.
    fn placement(self, installed: impl Fn(Vec3<i32>) -> Option<Tile>) -> Result<Outcome, Outcome> {
        use Tile::*;
        let p = self.pos;
        let up = Vec3::unit_z();
        let below = installed(p - up);
        let axes = [Vec3::unit_x(), Vec3::unit_y()];
        let neighbours = |q: Vec3<i32>| axes.into_iter().flat_map(move |d| [q + d, q - d]);
        let seat = |q: Vec3<i32>| matches!(installed(q - up), Some(Pier | Lintel));
        let spans = |q: Vec3<i32>| {
            axes.into_iter().any(|d| {
                [q + d, q - d]
                    .into_iter()
                    .all(|v| installed(v) == Some(Pier))
            })
        };
        let supported = |q, tile| {
            let has = |v, choices: &[Tile]| {
                installed(v).is_some_and(|t| choices.contains(&t))
            };
            match tile {
                // Only columns carry beams. Two unsupported beams can
                // never validate one another when a column is removed.
                Beam => has(q - up, &[Post, Pier]) || neighbours(q).any(|v| has(v, &[Post, Pier])),
                Panel => has(q - up, &[Post, Pier, Beam])
                    || neighbours(q - up).any(|v| has(v, &[Post, Pier, Beam])),
                Stair => {
                    has(q - up, &[Footing, Deck, Post, Pier])
                        || neighbours(q - up).any(|v| has(v, &[Stair, Deck, Footing]))
                },
                Floor => has(q - up, &[Post, Pier, Beam])
                    || neighbours(q).any(|v| has(v, &[Post, Pier, Beam, Stair])),
                _ => true,
            }
        };
        Ok(match self.tile {
            Fill | Footing
                if below.is_some_and(|t| {
                    !matches!(t, Fill | Footing | Sleeve | Valve | ShutValve)
                }) =>
            {
                return Err(Outcome::Bearing);
            },
            Fill => Outcome::Packed,
            Footing => Outcome::Founded,
            Deck if below != Some(Footing) => return Err(Outcome::Bearing),
            Deck => Outcome::Decked,
            _ if below == Some(Gutter) => return Err(Outcome::OpenTop),
            Gutter if installed(p + up).is_some_and(|t| t != Cut) => {
                return Err(Outcome::OpenTop);
            },
            DryingRack if below != Some(Floor) => return Err(Outcome::NeedLoft),
            Press | Splitter | Kiln if below != Some(Footing) => return Err(Outcome::NeedBase),
            Pier if !matches!(below, Some(Footing | Pier)) => return Err(Outcome::NeedPier),
            Lintel if !spans(p) => return Err(Outcome::NeedSpan),
            Roof if !seat(p)
                && !neighbours(p).any(|q| installed(q) == Some(Roof) && seat(q)) =>
            {
                return Err(Outcome::NeedRoofSeat);
            },
            Post if below
                .is_some_and(|t| !matches!(t, Fill | Footing | Deck | Post | Pier | Floor)) =>
            {
                return Err(Outcome::NeedPost);
            },
            Beam | Panel | Floor if !supported(p, self.tile) => return Err(Outcome::NeedPost),
            Stair if !supported(p, Stair) => return Err(Outcome::NeedStair),
            Cut => unreachable!(),
            _ => Outcome::Built,
        })
    }

    /// The preview and the locked ledger quote the same operation. Only a
    /// repeated use of the matching station tool processes a batch.
    pub fn quote(
        self,
        stock: Bill,
        cycle: Option<Cycle>,
        installed: impl Fn(Vec3<i32>) -> Option<Tile>,
    ) -> Result<(Outcome, Bill), Outcome> {
        use Tile::*;
        let p = self.pos;
        let old = installed(p);
        if cycle.is_some_and(|c| c.order.is_some()) {
            return Err(Outcome::OrderActive);
        }
        if self.tile == ShutValve {
            return Err(Outcome::Stale);
        }
        if self.tile == Cut {
            if cycle.is_some_and(|c| !c.warm()) && old.is_some_and(|t| t.saw() || t == Kiln) {
                return Err(Outcome::CollectFirst);
            }
            if salvage::dependant(p, None, &installed).is_some() {
                return Err(Outcome::Bearing);
            }
            return match old {
                None => Ok((Outcome::Excavated, Fill.cost())),
                Some(Cut) => Err(Outcome::Stale),
                Some(t) => Ok((Outcome::Reclaimed, t.cost())),
            };
        }
        let (outcome, delta) = if self.tile.processes(old) {
            match self.tile {
                Coppice => (Outcome::HarvestLogs, self.tile.recipe().unwrap().1.output),
                ReedBed => (Outcome::HarvestReeds, self.tile.recipe().unwrap().1.output),
                SplitBlock | Bench => {
                    let r = self.tile.recipe().unwrap().1;
                    if cycle.is_some() {
                        (Outcome::BoardsReady, r.output)
                    } else {
                        (Outcome::Sawing, -r.input)
                    }
                },
                // A loaded rack always uses the shared pair order and its collection receipt.
                DryingRack => return Err(Outcome::OrderActive),
                Twister => {
                    let r = self.tile.recipe().unwrap().1;
                    (Outcome::Twisted, Bill {
                        reeds: -r.input.reeds,
                        ..r.output
                    })
                },
                Press | Splitter | Kiln | Sleeve | Gutter | Valve => self.tile.process(old.unwrap(), cycle)?,
                _ => unreachable!(),
            }
        } else {
            if old.is_some_and(|t| t != Cut) {
                return Err(Outcome::Stale);
            }
            let outcome = self.placement(&installed)?;
            let c = self.tile.cost();
            (outcome, -c)
        };
        stock.covers(delta)?;
        Ok((outcome, delta))
    }

    /// Check the bed independently of reach and stock. A keeper can spot
    /// an unsupported leg at the far bank before committing materials.
    pub fn check_ground(
        self,
        terrain: &TerrainGrid,
        support: Option<Tile>,
        protected: bool,
    ) -> Result<(), Outcome> {
        let base = self.pos - Vec3::unit_z();
        let read = || {
            if !terrain.contains_key_real(base.xy().wpos_to_cpos()) {
                return Err(Outcome::Obstructed);
            }
            terrain.get(base).copied().map_err(|_| Outcome::Obstructed)
        };
        if self.tile.needs_ground() {
            let foundation = match support {
                None => soil(read()?),
                Some(t) => self.tile.can_rest_on(t),
            };
            if !foundation || protected {
                return Err(Outcome::Bearing);
            }
        }
        if matches!(self.tile, Tile::Fill | Tile::Footing)
            && (!(soil(read()?)
                && matches!(
                    support,
                    None | Some(Tile::Fill | Tile::Footing | Tile::Sleeve | Tile::Valve | Tile::ShutValve)
                ))
                || protected)
        {
            return Err(Outcome::Bearing);
        }
        Ok(())
    }

    pub fn check(
        self,
        terrain: &TerrainGrid,
        feet: Vec3<f32>,
        stock: Bill,
        cycle: Option<Cycle>,
        installed: impl Fn(Vec3<i32>) -> Option<Tile>,
        protected: impl Fn(Vec3<i32>) -> bool,
    ) -> Result<(), Outcome> {
        self.inspect(terrain, feet, Action::Hand(stock), cycle, installed, protected)
    }

    pub fn check_station(
        self,
        terrain: &TerrainGrid,
        feet: Vec3<f32>,
        cycle: Option<Cycle>,
        installed: impl Fn(Vec3<i32>) -> Option<Tile>,
        protected: impl Fn(Vec3<i32>) -> bool,
    ) -> Result<(), Outcome> {
        if installed(self.pos) != Some(self.tile) {
            return Err(Outcome::Stale);
        }
        self.inspect(terrain, feet, Action::Order, cycle, installed, protected)
    }

    // An order only needs access to an existing surface. Its next bill
    // is checked under the stock lock when the machine actually starts.
    fn inspect(
        self,
        terrain: &TerrainGrid,
        feet: Vec3<f32>,
        action: Action,
        cycle: Option<Cycle>,
        installed: impl Fn(Vec3<i32>) -> Option<Tile>,
        protected: impl Fn(Vec3<i32>) -> bool,
    ) -> Result<(), Outcome> {
        let p = self.pos;
        if reserved(p) || protected(p) {
            return Err(Outcome::Protected);
        }
        let eye = feet + Vec3::unit_z();
        let range = self.target().distance(eye);
        if !range.is_finite() || range > REACH {
            return Err(Outcome::OutOfReach);
        }
        let read = |q: Vec3<i32>| {
            if !terrain.contains_key_real(q.xy().wpos_to_cpos()) {
                return Err(Outcome::Obstructed);
            }
            terrain.get(q).copied().map_err(|_| Outcome::Obstructed)
        };
        let old = read(p)?;
        let previous = installed(p);
        if previous.is_some_and(|tile| tile.block() != old) {
            return Err(Outcome::Stale);
        }
        if occupied(p, feet) {
            return Err(Outcome::WorkOccupied);
        }
        let up = Vec3::unit_z();
        // Centre rays can hit the bank in front of a visible floor.
        // Test the centres of the faces that actually face the keeper.
        let processing = self.tile.processes(previous);
        let surface = self.tile == Tile::Cut || processing || matches!(action, Action::Refit(..));
        let stock = match action {
            Action::Order => None,
            Action::Hand(s) | Action::Refit(_, s) => Some(s),
        };
        if stock.is_none() && !processing {
            return Err(Outcome::Stale);
        }
        let visible = |point| {
            let mut first = None;
            let mut loaded = true;
            let (_, hit) = terrain
                .ray(eye, point)
                .for_each(|b, q| {
                    loaded &= terrain.contains_key_real(q.xy().wpos_to_cpos());
                    if b.is_solid() {
                        first = Some(q);
                    }
                })
                .until(Block::is_solid)
                .cast();
            loaded
                && if surface {
                    first == Some(p) && matches!(hit, Ok(Some(_)))
                } else {
                    matches!(hit, Ok(None))
                }
        };
        let center = self.target();
        let face_visible = || {
            [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()]
                .into_iter()
                .any(|axis: Vec3<f32>| {
                    let distance = (eye - center).dot(axis);
                    distance.abs() >= 0.5 && visible(center + axis * (distance.signum() * 0.49))
                })
        };
        if surface {
            if !face_visible() || !(soil(old) || previous.is_some()) {
                return Err(Outcome::Obstructed);
            }
            if let Action::Refit(from, stock) = action {
                Refit { from, edit: self }.quote(stock, cycle, &installed)?;
                if self.tile == Tile::Gutter && read(p + up)? != Block::empty() {
                    return Err(Outcome::OpenTop);
                }
                let base = p - up;
                return self.check_ground(terrain, installed(base), protected(base));
            }
            if processing {
                if previous == Some(Tile::Kiln)
                    && !cycle.is_some_and(|c| c.burning() || c.order.is_some())
                {
                    for dz in [1, 2] {
                        let b = read(p + up * dz)?;
                        if b.is_solid() || b.kind().is_liquid() {
                            return Err(Outcome::NeedVent);
                        }
                    }
                }
                return stock.map_or(Ok(()), |stock| {
                    self.quote(stock, cycle, installed).map(|_| ())
                });
            }
            self.quote(stock.ok_or(Outcome::Stale)?, cycle, &installed)?;
            // Do not undermine a built-in instrument or open a hole under
            // a liquid without a measured hydraulic edge.
            let above = read(p + up)?;
            // A separately supported span may cross over the gap. Never
            // treat an unrelated solid as the span in our work records.
            let bridge = installed(p + up).filter(|t| *t != Tile::Cut);
            if protected(p + up) || above.kind().is_liquid()
                || bridge.is_some_and(|t| t.block() != above)
                || (bridge.is_none() && above.is_solid() && !soil(above))
            {
                return Err(Outcome::Protected);
            }
        } else {
            // Standing beside a pier, its top edge can hide the centre
            // of the empty roof cell. Accept a clear ray just inside a
            // facing side, using the same loaded-cell check as removal.
            if old != Block::empty() || !(visible(center) || face_visible()) {
                return Err(Outcome::Obstructed);
            }
            let base = p - up;
            if self.tile == Tile::Gutter && read(p + up)? != Block::empty() {
                return Err(Outcome::OpenTop);
            }
            self.quote(stock.ok_or(Outcome::Stale)?, cycle, &installed)?;
            self.check_ground(terrain, installed(base), protected(base))?;
        }
        Ok(())
    }
}

pub const EXIT_RADIUS: i32 = 12;

// Compare walkable escapes before and after a change. Limit the search to
// the work site. Missing chunks, liquids and head-high ledges are not exits.
pub fn blocks_exit(
    grid: &TerrainGrid,
    feet: Vec3<f32>,
    origin: Vec3<i32>,
    replace: impl Fn(Vec3<i32>) -> Option<Block>,
) -> bool {
    use std::collections::{HashSet, VecDeque};
    let target = origin.as_::<f32>() + Vec3::broadcast(0.5);
    if !feet.distance(target).is_finite() || feet.distance(target) >= EXIT_RADIUS as f32 {
        return false;
    }
    let start = (feet + Vec3::unit_z() * 0.05).map(|v| v.floor() as i32);
    let pass = |changed: bool| {
        let read = |p: Vec3<i32>| {
            if changed && let Some(b) = replace(p) {
                return Some(b);
            }
            if !grid.contains_key_real(p.xy().wpos_to_cpos()) {
                return None;
            }
            grid.get(p).ok().copied()
        };
        let up = Vec3::unit_z();
        let free = |p| read(p).is_some_and(|b| !b.is_solid() && !b.kind().is_liquid());
        let stands = |p| free(p) && free(p + up) && read(p - up).is_some_and(|b| b.is_solid());
        if !stands(start) {
            return false;
        }
        let mut queue = VecDeque::from([start]);
        let mut seen = HashSet::from([start]);
        while let Some(p) = queue.pop_front() {
            let delta = (p - origin).map(i32::abs);
            if delta.x.max(delta.y).max(delta.z) >= EXIT_RADIUS {
                return true;
            }
            for d in [
                Vec3::unit_x(),
                -Vec3::unit_x(),
                Vec3::unit_y(),
                -Vec3::unit_y(),
            ] {
                for rise in [0, 1, -1] {
                    let q = p + d + up * rise;
                    if !seen.contains(&q)
                        && stands(q)
                        && (rise == 0 || free(if rise > 0 { p } else { q } + up * 2))
                    {
                        seen.insert(q);
                        queue.push_back(q);
                    }
                }
            }
        }
        false
    };
    !pass(true) && pass(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Tile::*;
    use std::collections::HashMap;

    #[test]
    fn a_beam_extends_a_floor_by_one_cell_but_cannot_support_another_beam() {
        let post = Vec3::<i32>::zero();
        let beam = post + Vec3::unit_x();
        let edge = beam + Vec3::unit_x();
        let mut built = HashMap::from([(post, Post)]);
        let quote = |built: &HashMap<_, _>, pos, tile| {
            Edit { pos, tile }.quote(Beam.cost(), None, |q| built.get(&q).copied())
        };
        assert_eq!(quote(&built, edge, Floor), Err(Outcome::NeedPost));
        assert_eq!(quote(&built, beam, Beam).unwrap().1, -orders::Product::Boards.pair());
        built.insert(beam, Beam);
        assert_eq!(quote(&built, edge, Beam), Err(Outcome::NeedPost));
        assert_eq!(quote(&built, post, Cut), Err(Outcome::Bearing));
        assert!(quote(&built, edge, Floor).is_ok());
        built.insert(edge, Floor);
        assert_eq!(quote(&built, beam, Cut), Err(Outcome::Bearing));
        built.remove(&edge);
        assert_eq!(quote(&built, beam, Cut).unwrap().1, Beam.cost());
    }

    #[test]
    fn a_lintel_needs_two_piers_and_eaves_stop_after_one_cell() {
        let p = Vec3::<i32>::zero();
        let x = Vec3::unit_x();
        let up = Vec3::unit_z();
        let mut built = HashMap::new();
        let quote = |built: &HashMap<_, _>, pos, tile| {
            Edit { pos, tile }.quote(Bill::new(0, 0, 8, 4), None, |q| built.get(&q).copied())
        };
        built.insert(p - x, Pier);
        assert_eq!(quote(&built, p, Lintel), Err(Outcome::NeedSpan));
        built.insert(p + x, Pier);
        assert!(quote(&built, p, Lintel).is_ok());
        built.insert(p, Lintel);
        assert_eq!(quote(&built, p - x, Cut), Err(Outcome::Bearing));
        let ridge = p + up;
        assert!(quote(&built, ridge, Roof).is_ok());
        built.insert(ridge, Roof);
        let edge = ridge + Vec3::unit_y();
        assert!(quote(&built, edge, Roof).is_ok());
        built.insert(edge, Roof);
        assert_eq!(
            quote(&built, edge + Vec3::unit_y(), Roof),
            Err(Outcome::NeedRoofSeat)
        );
        assert_eq!(quote(&built, ridge, Cut), Err(Outcome::Bearing));
        assert_eq!(quote(&built, edge, Cut).unwrap().1.shingles, 1);
        built.remove(&edge);
        assert!(quote(&built, ridge, Cut).is_ok());
    }

    #[test]
    fn a_recipe_needs_its_actual_machine_and_salvage_returns_only_components() {
        let p = Vec3::zero();
        let at = |tile, current, stock| {
            Edit { pos: p, tile }.quote(stock, None, |q| {
                if q == p {
                    current
                } else if q == p - Vec3::unit_z() {
                    Some(Footing)
                } else {
                    None
                }
            })
        };
        let soil = Bill::new(2, 0, 0, 0);
        assert_eq!(at(Press, None, soil).unwrap().1, Bill::new(-2, 0, 0, 0));
        assert_eq!(
            at(Press, Some(Press), soil).unwrap().1,
            Bill::new(-2, 0, 4, 0)
        );
        assert_eq!(at(Splitter, None, soil), Err(Outcome::NeedBrick));
        assert_eq!(at(Press, Some(Splitter), soil), Err(Outcome::Stale));
        assert_eq!(
            at(Splitter, Some(Splitter), Bill::new(0, 0, 1, 0))
                .unwrap()
                .1,
            Bill::new(0, 0, -1, 3)
        );
        assert_eq!(
            at(Cut, Some(Splitter), soil).unwrap().1,
            Bill::new(0, 0, 3, 0)
        );
    }
}
