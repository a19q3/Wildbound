//! One paid batch per workstation. Growth and cutting use active world time.
//! The owner of the batch is the stockroom, so another resident can collect.
use super::{Bill, Tile};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use vek::Vec3;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Joinery {
    pub reeds: Option<i64>,
    pub boards: Option<i64>,
    pub cord: Option<i64>,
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
struct Recipes {
    coppice: Recipe,
    reeds: Recipe,
    split: Recipe,
    twist: Recipe,
}

static RECIPES: LazyLock<Recipes> =
    LazyLock::new(|| ron::from_str(include_str!("recipes.ron")).expect("workshop recipes"));

impl Tile {
    pub fn recipe(self) -> Option<(&'static str, &'static Recipe)> {
        Some(match self {
            Self::Coppice => ("coppice.v1", &RECIPES.coppice),
            Self::ReedBed => ("reed.v1", &RECIPES.reeds),
            Self::SplitBlock | Self::Bench => ("split.v1", &RECIPES.split),
            Self::Twister => ("twist.v1", &RECIPES.twist),
            _ => return None,
        })
    }

    pub fn growing(self) -> bool { matches!(self, Self::Coppice | Self::ReedBed) }

    pub fn saw(self) -> bool { matches!(self, Self::SplitBlock | Self::Bench) }
}

// A dry bench advances three units per millisecond. All other jobs
// advance two. Store whole units so repeated changes never round up.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Cycle {
    pub at: i64,
    pub units: i64,
    pub sheltered: bool,
}

impl Cycle {
    pub fn start(tile: Tile, at: i64, sheltered: bool) -> Self {
        Self {
            at,
            units: tile.recipe().unwrap().1.duration_ms * 2,
            sheltered,
        }
    }

    fn rate(self) -> i64 { if self.sheltered { 3 } else { 2 } }

    pub fn advance(self, now: i64, sheltered: bool) -> Self {
        let at = now.max(self.at);
        let elapsed = at.saturating_sub(self.at).saturating_mul(self.rate());
        Self {
            at,
            units: self.units.saturating_sub(elapsed).max(0),
            sheltered,
        }
    }

    pub fn left_ms(self, now: i64) -> i64 {
        (self.advance(now, self.sheltered).units + self.rate() - 1) / self.rate()
    }
}

/// A straight two-cell feed lane plus room to turn on either side.
/// The work surface may sit under a reed panel or a masonry roof.
pub fn sheltered(p: Vec3<i32>, tile: impl Fn(Vec3<i32>) -> Option<Tile>) -> bool {
    let z = Vec3::unit_z();
    let free = |q| matches!(tile(q), None | Some(Tile::Cut));
    let clear = |q| free(q) && free(q + z);
    let x = Vec3::unit_x();
    let y = Vec3::unit_y();
    free(p + z)
        && matches!(tile(p + z * 2), Some(Tile::Panel | Tile::Roof))
        && [(x, y), (y, x)].into_iter().any(|(feed, turn)| {
            (clear(p + turn) || clear(p - turn))
                && [feed, -feed]
                    .into_iter()
                    .any(|dir| clear(p + dir) && clear(p + dir * 2))
        })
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
