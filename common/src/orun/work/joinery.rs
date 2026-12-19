//! One paid batch per workstation. Growth and cutting use active world time.
//! The owner of the batch is the stockroom, so another resident can collect.
use super::{
    Bill, Outcome, Tile,
    orders::{Order, Product},
};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use vek::Vec3;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Joinery {
    #[serde(default)]
    pub mined: u64,
    pub ore: Option<i64>,
    pub blanks: Option<i64>,
    /// Fabricated fittings. The starter elbow is implicit.
    pub elbows: Option<i64>,
    pub reeds: Option<i64>,
    pub boards: Option<i64>,
    pub cord: Option<i64>,
    pub clay: Option<i64>,
    pub coal: Option<i64>,
    pub gutters: Option<i64>,
    pub sleeves: Option<i64>,
    #[serde(default)]
    pub reserves: super::orders::Reserves,
    #[serde(default)]
    pub drawing: Option<super::plan::Sheet>,
}

impl Joinery {
    /// Each deployed tank and fixed trough holds exactly one fitting.
    /// Packing releases it without minting a new stock credit.
    pub fn free_elbows(self, portable: bool, fixed: bool) -> i64 {
        self.elbows.unwrap_or(0) + 1 - i64::from(portable) - i64::from(fixed)
    }
}

#[derive(Deserialize)]
pub struct Recipe {
    #[serde(default)]
    pub input: Bill,
    pub output: Bill,
    #[serde(default)]
    duration_ms: i64,
}

#[derive(Deserialize)]
pub(super) struct Recipes {
    pub(super) bricks: Recipe,
    pub(super) tiles: Recipe,
    coppice: Recipe,
    reeds: Recipe,
    split: Recipe,
    twist: Recipe,
    drying: Recipe,
    pub(super) gutter: Recipe,
    pub(super) clay: Recipe,
    charcoal: Recipe,
    sleeves: Recipe,
    copper: Recipe,
    elbow: Recipe,
    warmup_ms: i64,
    residual_ms: i64,
}

pub(super) static RECIPES: LazyLock<Recipes> =
    LazyLock::new(|| ron::from_str(include_str!("recipes.ron")).expect("workshop recipes"));

impl Product {
    pub fn recipe(self) -> &'static Recipe {
        match self {
            Self::Boards => &RECIPES.split,
            Self::Cord => &RECIPES.drying,
            Self::Charcoal => &RECIPES.charcoal,
            Self::Sleeves => &RECIPES.sleeves,
            Self::Copper => &RECIPES.copper,
        }
    }
}

impl Tile {
    pub fn recipe(self) -> Option<(&'static str, &'static Recipe)> {
        Some(match self {
            Self::Coppice => ("coppice.v1", &RECIPES.coppice),
            Self::ReedBed => ("reed.v1", &RECIPES.reeds),
            Self::SplitBlock | Self::Bench => ("split.v1", &RECIPES.split),
            Self::Twister => ("twist.v1", &RECIPES.twist),
            Self::DryingRack => ("drying.v1", &RECIPES.drying),
            _ => return None,
        })
    }

    pub fn processes(self, installed: Option<Self>) -> bool {
        use Tile::*;
        (self.station() && installed == Some(self))
            || matches!(
                (self, installed),
                (Kiln, Some(Press))
                    | (Gutter, Some(Bench))
                    | (Sleeve, Some(Kiln))
                    | (Valve, Some(Kiln | Bench | Sleeve | Valve | ShutValve))
            )
    }

    pub(super) fn process(
        self,
        site: Self,
        cycle: Option<Cycle>,
    ) -> Result<(Outcome, Bill), Outcome> {
        use Tile::*;
        if cycle.is_some_and(|c| c.blocked) {
            return Err(Outcome::NeedVent);
        }
        let recipes = &*RECIPES;
        Ok(match (self, site) {
            (Press, Press) => (Outcome::Pressed, Bill {
                bricks: recipes.bricks.output.bricks,
                ..-recipes.bricks.input
            }),
            (Splitter, Splitter) => (Outcome::SplitTiles, Bill {
                shingles: recipes.tiles.output.shingles,
                ..-recipes.tiles.input
            }),
            (Valve, Sleeve) => (Outcome::FittedValve, Bill {
                blanks: -1,
                ..Bill::default()
            }),
            (Valve, Valve) => (Outcome::ClosedValve, Bill::default()),
            (Valve, ShutValve) => (Outcome::OpenedValve, Bill::default()),
            (Gutter | Valve, Bench) if cycle.is_some() => return Err(Outcome::CollectFirst),
            (Valve, Bench) => (Outcome::BentElbow, Bill {
                elbows: recipes.elbow.output.elbows,
                ..-recipes.elbow.input
            }),
            (Gutter, Bench) => (Outcome::MadeGutters, Bill {
                gutters: recipes.gutter.output.gutters,
                ..-recipes.gutter.input
            }),
            (Kiln, Press) => (Outcome::PressedClay, Bill {
                clay: recipes.clay.output.clay,
                ..-recipes.clay.input
            }),
            (Kiln | Sleeve | Valve, Kiln) => match cycle.and_then(|c| c.fire) {
                Some(Fire::Coal) => (Outcome::Charred, recipes.charcoal.output),
                Some(Fire::Ceramic) => (Outcome::Fired, recipes.sleeves.output),
                Some(Fire::Copper) => (Outcome::Smelted, recipes.copper.output),
                _ if self == Valve => (Outcome::Smelting, -recipes.copper.input),
                _ if self == Sleeve => (Outcome::Firing, -recipes.sleeves.input),
                _ => (Outcome::Charring, -recipes.charcoal.input),
            },
            _ => return Err(Outcome::Stale),
        })
    }

    pub fn growing(self) -> bool { matches!(self, Self::Coppice | Self::ReedBed) }

    pub fn saw(self) -> bool { matches!(self, Self::SplitBlock | Self::Bench) }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Fire {
    Coal = 1,
    Ceramic = 2,
    Warm = 3,
    Copper = 4,
}

impl Fire {
    pub fn recipe(self) -> &'static str {
        match self {
            Self::Coal => "charcoal.v1",
            Self::Ceramic => "sleeves.v1",
            Self::Warm => "kiln-warm.v1",
            Self::Copper => "copper.v1",
        }
    }

    fn duration(self) -> i64 {
        match self {
            Self::Coal => RECIPES.charcoal.duration_ms,
            Self::Ceramic => RECIPES.sleeves.duration_ms,
            Self::Warm => RECIPES.residual_ms,
            Self::Copper => RECIPES.copper.duration_ms,
        }
    }
}

// Work per millisecond ranges from one (closed slats) to four (water
// wheel). Whole units keep repeated changes from rounding up.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Cycle {
    pub at: i64,
    pub units: i64,
    pub sheltered: bool,
    /// Orientation of a charged wheel on this cut. Its metering box
    /// belongs to the bench, so packing the tank cannot refund its water.
    #[serde(default)]
    pub mill: Option<u8>,
    pub fire: Option<Fire>,
    pub blocked: bool,
    #[serde(default)]
    pub order: Option<Order>,
}

impl Cycle {
    pub fn start(tile: Tile, at: i64, sheltered: bool) -> Self {
        Self {
            at,
            units: tile.recipe().unwrap().1.duration_ms * 2,
            sheltered,
            mill: None,
            fire: None,
            blocked: false,
            order: None,
        }
    }

    pub fn warm(self) -> bool { self.fire == Some(Fire::Warm) }

    pub fn burning(self) -> bool {
        matches!(self.fire, Some(Fire::Coal | Fire::Ceramic | Fire::Copper))
    }

    pub fn kiln(fire: Fire, now: i64, prior: Option<Self>) -> Self {
        let hot = prior.is_some_and(|c| c.warm() && c.left_ms(now) > 0);
        let delay = if hot || fire == Fire::Warm {
            0
        } else {
            RECIPES.warmup_ms
        };
        // Heat expires from the end of firing, even if collection is late.
        let at = if fire == Fire::Warm {
            prior.map_or(now, |c| c.at.saturating_add(c.left_ms(c.at)).min(now))
        } else {
            now
        };
        Self {
            at,
            units: (fire.duration() + delay) * 2,
            fire: Some(fire),
            blocked: false,
            order: None,
            sheltered: false,
            mill: None,
        }
    }

    pub fn valid(self, tile: Tile) -> bool {
        self.units >= 0
            && self.at >= 0
            && self.mill.is_none_or(|turn| {
                turn < 4 && tile == Tile::Bench && self.units > 0
                    && self.order.is_none_or(|o| o.running)
            })
            && self.order.is_none_or(|order| order.valid(tile, self))
            && match self.fire {
                None if tile == Tile::DryingRack => {
                    self.order.is_some()
                        && !self.sheltered
                        && self.units <= Self::start(tile, 0, false).units
                },
                None => {
                    (tile.growing() || tile.saw())
                        && !self.blocked
                        && (!self.sheltered || tile == Tile::Bench)
                        && self.units <= Self::start(tile, 0, false).units
                },
                Some(f) => {
                    tile == Tile::Kiln
                        && !self.sheltered
                        && (!self.blocked
                            || self.order.is_some()
                            || (self.burning() && self.units > 0))
                        && self.units <= Self::kiln(f, 0, None).units
                },
            }
    }

    pub fn vent(self, now: i64, blocked: bool) -> Self {
        let mut c = self.advance(now, false);
        c.blocked = blocked && (c.units > 0 || c.order.is_some());
        c
    }

    fn rate(self) -> i64 {
        if self.sheltered && self.mill.is_some() {
            4
        } else if self.sheltered {
            3
        } else if self.order.is_some_and(|o| o.shuttered) {
            1
        } else {
            2
        }
    }

    pub fn advance(self, now: i64, sheltered: bool) -> Self {
        let at = now.max(self.at);
        // Stored kiln heat cools even when the vent is plugged.
        let elapsed = if (self.blocked && !self.warm()) || self.order.is_some_and(Order::exposed) {
            0
        } else {
            at.saturating_sub(self.at).saturating_mul(self.rate())
        };
        let units = self.units.saturating_sub(elapsed).max(0);
        Self {
            at,
            units,
            mill: self.mill.filter(|_| units > 0),
            sheltered,
            ..self
        }
    }

    pub fn left_ms(self, now: i64) -> i64 {
        (self.advance(now, self.sheltered).units + self.rate() - 1) / self.rate()
    }
}

/// Return two feed cells in order from the bench, then the turning bay.
/// The preview and the paid work clock must agree on alternate lanes.
pub fn feed_lane(
    p: Vec3<i32>,
    tile: impl Fn(Vec3<i32>) -> Option<Tile>,
) -> Option<[Vec3<i32>; 3]> {
    let z = Vec3::unit_z();
    let free = |q| matches!(tile(q), None | Some(Tile::Cut));
    if !free(p + z) || !matches!(tile(p + z * 2), Some(Tile::Panel | Tile::Roof)) {
        return None;
    }
    let clear = |q| free(q) && free(q + z);
    let x = Vec3::unit_x();
    let y = Vec3::unit_y();
    for (feed, turn) in [(x, y), (y, x)] {
        let Some(bay) = [p + turn, p - turn].into_iter().find(|&q| clear(q)) else {
            continue;
        };
        for dir in [feed, -feed] {
            if clear(p + dir) && clear(p + dir * 2) {
                return Some([p + dir, p + dir * 2, bay]);
            }
        }
    }
    None
}

pub fn sheltered(p: Vec3<i32>, tile: impl Fn(Vec3<i32>) -> Option<Tile>) -> bool {
    feed_lane(p, tile).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orun::{Outcome, work::Edit};
    use Tile::*;

    #[test]
    fn a_paid_split_keeps_fractional_work_when_cover_changes() {
        let order = Cycle::start(Bench, 1_000, true);
        assert_eq!(order.left_ms(1_000), 20_000);
        let wet = order.advance(11_001, false);
        assert_eq!(wet.left_ms(11_001), 14_999);
        assert_eq!(wet.advance(9_000, false), wet);
        assert_eq!(wet.advance(20_000, true).left_ms(20_000), 4_000);
        assert_eq!(wet.left_ms(26_000), 0);
        assert_eq!(Cycle::start(SplitBlock, 0, false).left_ms(0), 30_000);
    }

    #[test]
    fn removing_a_tread_or_post_requires_support_for_the_next_storey() {
        let origin = Vec3::zero();
        let x = Vec3::unit_x();
        let z = Vec3::unit_z();
        let mut built = std::collections::HashMap::from([(origin, Footing)]);
        let stock = Bill {
            boards: 5,
            ..Bill::default()
        };
        for (pos, tile) in [
            (x + z, Stair),
            (2 * x + 2 * z, Stair),
            (3 * x + 2 * z, Floor),
        ] {
            Edit { pos, tile }
                .quote(stock, None, |p| built.get(&p).copied())
                .unwrap();
            built.insert(pos, tile);
        }
        for pos in [origin, x + z, 2 * x + 2 * z] {
            assert_eq!(
                Edit { pos, tile: Cut }.quote(stock, None, |p| built.get(&p).copied()),
                Err(Outcome::Bearing)
            );
        }
        assert_eq!(
            Edit {
                pos: 4 * x + 2 * z,
                tile: Floor
            }
            .quote(stock, None, |p| built.get(&p).copied()),
            Err(Outcome::NeedPost)
        );
    }
}

#[cfg(test)]
mod fire_tests {
    use super::*;

    #[test]
    fn heat_expires_from_completion_and_a_blocked_flue_preserves_paid_work() {
        let c = Cycle::kiln(Fire::Coal, 10_000, None);
        assert_eq!(c.left_ms(c.at), 25_000);
        let blocked = c.vent(20_000, true);
        assert_eq!(blocked.left_ms(80_000), 15_000);
        let open = blocked.vent(90_000, false);
        assert_eq!(open.left_ms(105_000), 0);
        let idle = Cycle::kiln(Fire::Warm, 158_000, Some(open));
        assert_eq!(idle.left_ms(158_000), 7_000);
        assert_eq!(
            Cycle::kiln(Fire::Ceramic, 164_999, Some(idle)).units,
            40_000
        );
        assert_eq!(
            Cycle::kiln(Fire::Ceramic, 165_000, Some(idle)).units,
            60_000
        );
    }
}
