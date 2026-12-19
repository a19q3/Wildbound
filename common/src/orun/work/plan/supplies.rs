//! A shopping list for hand fitting. Work backwards once from the remaining
//! parts, combining all consumers of a product before rounding up its batches.
//! This does not reserve stock, assume a delivery or start a station.
use super::{
    super::{joinery::RECIPES, orders::Product},
    Bill, Tile,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Supplies {
    /// Runs at each station, keyed by its output.
    pub batches: Bill,
    /// Raw inputs still to gather after using loose stores.
    pub gather: Bill,
    /// Newly made pieces left over after the last installation.
    pub spare: Bill,
}

impl Supplies {
    /// The field at each step is bounded by the 32 parts in a drawing.
    /// A shelter cannot assume it already has a working loft, so cord
    /// here always uses the hand peg. Collected loft cord counts as stock.
    pub fn for_parts(mut need: Bill, hand: Bill) -> Self {
        let mut q = Self::default();
        macro_rules! make {
            ($item:ident, $recipe:expr, $($input:ident),+) => {{
                let recipe = $recipe;
                let count = (need.$item - hand.$item.max(0)).max(0);
                let yield_per_run = recipe.output.$item;
                let runs = (count + yield_per_run - 1) / yield_per_run;
                q.batches.$item = runs;
                q.spare.$item = runs * yield_per_run - count;
                $(need.$input += runs * recipe.input.$input;)+
            }};
        }

        make!(gutters, &RECIPES.gutter, boards, cord);
        make!(sleeves, Product::Sleeves.recipe(), clay, can, coal);
        make!(shingles, &RECIPES.tiles, bricks);
        make!(bricks, &RECIPES.bricks, fill);
        make!(clay, &RECIPES.clay, fill);
        make!(coal, Product::Charcoal.recipe(), logs);
        make!(boards, Product::Boards.recipe(), logs);
        make!(cord, Tile::Twister.recipe().unwrap().1, reeds);
        q.gather = Bill {
            fill: (need.fill - hand.fill.max(0)).max(0),
            logs: (need.logs - hand.logs.max(0)).max(0),
            reeds: (need.reeds - hand.reeds.max(0)).max(0),
            can: (need.can - hand.can.max(0)).max(0),
            ..Bill::default()
        };
        q
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::{Landing, Site, bill},
        *,
    };
    use crate::orun::work::Edit;
    use uuid::Uuid;
    use vek::Vec3;

    #[test]
    fn a_two_cell_landing_can_trade_three_logs_and_four_reeds_for_six_soil() {
        let parts = |masonry| {
            let design = Landing {
                masonry,
                ..Landing::default()
            };
            let sheet = design.compile(Uuid::from_u128(1)).unwrap();
            bill(sheet.edits(Site {
                anchor: Vec3::zero(),
                turn: 0,
            }))
        };
        let empty = Bill::default();
        let timber = Supplies::for_parts(parts(false), empty);
        assert_eq!(timber.gather, Bill {
            fill: 4,
            logs: 6,
            reeds: 6,
            ..empty
        });
        assert_eq!(timber.batches, Bill {
            boards: 4,
            cord: 3,
            ..empty
        });
        assert_eq!(timber.spare, empty);
        let stone = Supplies::for_parts(parts(true), empty);
        assert_eq!(stone.gather, Bill {
            fill: 10,
            logs: 3,
            reeds: 2,
            ..empty
        });
        assert_eq!(stone.spare, Bill {
            bricks: 1,
            shingles: 1,
            ..empty
        });
        assert_eq!((stone.batches.bricks, stone.batches.shingles), (1, 1));
        assert_eq!(
            Supplies::for_parts(parts(true), parts(true)),
            Supplies::default()
        );
    }

    #[test]
    fn combined_batches_use_spares_before_asking_for_fuel_and_water() {
        use Tile::*;
        let parts = bill(
            [
                Bench, Post, Gutter, Gutter, Gutter, Kiln, Sleeve, Sleeve, Sleeve,
            ]
            .map(|tile| Edit {
                pos: Vec3::zero(),
                tile,
            }),
        );
        let empty = Bill::default();
        let all = Supplies::for_parts(parts, empty);
        assert_eq!(all.gather, Bill {
            fill: 6,
            logs: 6,
            reeds: 6,
            can: 2,
            ..empty
        });
        assert_eq!(all.spare, Bill {
            boards: 1,
            gutters: 1,
            sleeves: 1,
            ..empty
        });
        let hand = Bill {
            gutters: 1,
            sleeves: 1,
            clay: 3,
            coal: 1,
            boards: 3,
            cord: 1,
            fill: 1,
            logs: 1,
            reeds: 2,
            ..empty
        };
        let q = Supplies::for_parts(parts, hand);
        assert_eq!(q.batches, Bill {
            boards: 1,
            cord: 1,
            gutters: 1,
            sleeves: 1,
            clay: 1,
            ..empty
        });
        assert_eq!(q.gather, Bill {
            logs: 1,
            fill: 1,
            can: 1,
            ..empty
        });
        assert_eq!(q.spare, Bill { clay: 1, ..empty });
    }
}
