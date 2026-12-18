//! Survey only the stations whose working space meets the proposed edit.
//! Both the builder's preview and the room use these same contact rules.
use super::{Tile, loft, sheltered};
use crate::orun::tank::{Cell, Plan};
use std::collections::{HashMap, HashSet};

pub type Survey = HashMap<Cell, bool>;

pub fn ready(tile: Tile, p: Cell, at: impl Fn(Cell) -> Option<Tile>) -> bool {
    match tile {
        Tile::Bench => sheltered(p, at),
        Tile::DryingRack => loft::inspect(p, at).ready(),
        _ => false,
    }
}

pub fn survey(
    changed: impl IntoIterator<Item = Cell>,
    installed: impl Fn(Cell) -> Option<Tile>,
    after: impl Fn(Cell) -> Option<Tile>,
) -> Survey {
    let mut stations = Survey::new();
    for cell in changed {
        // A station reads the roof directly overhead and both heights of
        // each lane. Only a saw needs the second cell of a feed lane.
        let mut check = |p, distance| {
            let Some(tile @ (Tile::Bench | Tile::DryingRack)) = installed(p) else {
                return;
            };
            if tile == Tile::Bench || distance <= 1 {
                stations.entry(p).or_insert_with(|| ready(tile, p, &after));
            }
        };
        check(cell - Cell::unit_z() * 2, 0);
        for p in [cell, cell - Cell::unit_z()] {
            check(p, 0);
            for dir in loft::sides(Cell::zero()) {
                check(p + dir, 1);
                check(p + dir * 2, 2);
            }
        }
    }
    stations
}

pub fn cistern(
    plan: Plan,
    placing: bool,
    installed: impl Fn(Cell) -> Option<Tile>,
    at: impl Fn(Cell) -> Option<Tile>,
) -> Survey {
    // The kit is empty on both installation and removal. A wet basin
    // cannot be packed. Test the whole rim before deciding on any rate.
    let rim: HashSet<_> = plan.rim().collect();
    survey(rim.iter().copied(), installed, |p| {
        if rim.contains(&p) {
            placing.then_some(Tile::Fill)
        } else {
            at(p)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orun::{SEA, tank::Tank, world};
    use vek::Vec2;

    #[test]
    fn compare_both_lanes_to_the_complete_rotated_kit() {
        let outlet = world(Vec2::new(127, 384)).with_z(SEA + 25);
        for turn in 0..4 {
            let plan = Plan::new(outlet, turn);
            let tank = Tank::new(crate::uuid::Uuid::new_v4(), plan, false);
            let wall: HashSet<_> = tank
                .blocks()
                .filter_map(|(p, b)| b.is_solid().then_some(p))
                .collect();
            assert_eq!(plan.rim().collect::<HashSet<_>>(), wall);
            let face = plan.face();
            let side = plan.inlet() - outlet;
            let z = Cell::unit_z();
            // Only the far end of the bench lane and the upper half of
            // the rack vent touch the kit. A second rack keeps a free axis.
            let bench = outlet + face * 2;
            let rack = outlet - face - side * 2 - z;
            let spare = outlet - face + side * 3;
            let sites = HashMap::from([
                (bench, Tile::Bench),
                (bench + z * 2, Tile::Roof),
                (bench + face, Tile::Post),
                (bench + side, Tile::Post),
                (bench - side * 2, Tile::Post),
                (rack, Tile::DryingRack),
                (rack + z * 2, Tile::Panel),
                (rack + face, Tile::Post),
                (spare, Tile::DryingRack),
                (spare + z * 2, Tile::Panel),
            ]);
            let at = |p| sites.get(&p).copied();
            let built = |p| {
                if wall.contains(&p) {
                    Some(Tile::Fill)
                } else {
                    at(p)
                }
            };
            let place = cistern(plan, true, at, at);
            let pack = cistern(plan, false, at, built);
            for p in [bench, rack, spare] {
                assert!(ready(sites[&p], p, at));
                assert_eq!(place[&p], ready(sites[&p], p, built));
                assert_eq!(place[&p], p == spare);
                assert!(pack[&p]);
            }
        }
    }
}
