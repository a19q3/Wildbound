//! The west loft is public ground even before it appears on the chart.
//! The two rails share a manifest. Never move a seat or a keeper on a
//! change of pressure.
use super::{Chart, Port, Station};
use crate::msg::orun::pump::Pulse;
use common::{
    orun::{self, sill},
    terrain::{Block, BlockKind as K},
};
use vek::{Rgb, Vec3};

pub const LOFT: Vec3<i32> = Vec3::new(99, 406, 27);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    High,
    Low,
}

pub fn landing() -> Vec3<f32> { orun::feet(LOFT) }

pub fn lamps() -> [Vec3<i32>; 2] {
    [-1, 2].map(|y| landing().floor().as_::<i32>() + Vec3::new(2, y, 2))
}

impl Pulse {
    /// The shared hydraulic feed is physical, even before the crew has
    /// learned enough to operate the loft's second boarding rail.
    pub fn lift_ready(&self) -> bool {
        let j = &self.joint;
        !self.plate.tilted()
            && j.restoration.open.is_none()
            && j.load <= sill::LIMIT
            && !j.flex
            && j.wash().through == sill::FEED
    }

    pub fn refuge(&self) -> Option<Signal> {
        (self.joint.restoration.lessons.count() == 3).then(|| {
            if self.lift_ready() { Signal::High } else { Signal::Low }
        })
    }
}

impl Chart {
    /// Return both the operation and the *local* sight-line target.
    pub fn rail(&self, pos: Vec3<f32>, signal: Option<Signal>) -> Option<(Station, Vec3<f32>)> {
        let high = landing();
        if self.port == Port::Orun
            && signal == Some(Signal::High)
            && (pos.z - high.z).abs() <= 0.65
            && pos.distance(high) <= 1.6
        {
            return Some((Station::Board, high));
        }
        self.at(pos).map(|s| (s, s.pos()))
    }
}

/// Two stairways, two clear lanes, a tiled rain canopy and a pair of
/// copper lanterns. Only the lights change, never the ground under a keeper.
pub fn build(mut put: impl FnMut(Vec3<i32>, Block)) {
    let base = landing().floor().as_::<i32>();
    let timber = Block::new(K::Wood, Rgb::new(124, 79, 51));
    let brass = Block::new(K::Misc, Rgb::new(215, 146, 68));
    let stone = Block::new(K::Rock, Rgb::new(82, 103, 114));
    let tile = Block::new(K::Misc, Rgb::new(55, 131, 131));
    for y in -3i32..=4 {
        let step = (-1 - y).max(y - 2).max(0);
        for x in -1i32..=2 {
            let at = |z| base + Vec3::new(x, y, z);
            for z in -3..-step {
                put(
                    at(z),
                    if z < -step - 1 {
                        stone
                    } else if y == 0 && x == 0 {
                        brass
                    } else {
                        timber
                    },
                );
            }
            if step == 0 {
                if matches!(y, -1 | 2) && matches!(x, -1 | 2) {
                    for z in 0..4 {
                        put(at(z), if x == 2 && z == 2 { brass } else { timber });
                    }
                }
                put(at(4 + i32::from(matches!(x, 0 | 1))), tile);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_approaches_keep_their_footing_and_an_open_headway() {
        let mut deck = std::collections::HashMap::new();
        build(|p, block| {
            assert!(orun::work::reserved(p));
            assert!(deck.insert(p, block).is_none());
        });
        let centre = landing().floor().as_::<i32>();
        use crate::msg::orun::{dew, pollen::STATIONS, wing};
        for site in STATIONS
            .into_iter()
            .flat_map(|b| [wing::root(b), wing::downwind(b)])
            .chain([dew::tap(), Port::Orun.berth(), Station::Locker.pos()])
        {
            let feet = site.floor().as_::<i32>();
            for z in 0..3 {
                assert!(!deck.contains_key(&(feet + Vec3::unit_z() * z)));
            }
        }
        for x in 116..=119 {
            for y in 402..=405 {
                // The full cistern footprint, including the open water.
                let site = orun::feet(Vec3::new(x, y, 24)).floor().as_::<i32>();
                assert!(!deck.contains_key(&site));
            }
        }
        for lamp in lamps() {
            assert_eq!(deck[&lamp].kind(), K::Misc);
        }
        for lane in 0..=1 {
            let mut previous = -3i32;
            for x in -3..=4 {
                let offset = |z| centre + Vec3::new(lane, x, z);
                let z = (-3..=0).find(|z| !deck.contains_key(&offset(*z))).unwrap();
                assert!(deck[&offset(z - 1)].is_solid());
                assert!((0..3).all(|h| !deck.contains_key(&offset(z + h))));
                assert!(z.abs_diff(previous) <= 1);
                if x == 0 {
                    assert_eq!(z, 0);
                }
                previous = z;
            }
            assert_eq!(previous, -2);
        }
    }

    #[test]
    fn public_survey_survives_a_relapse_but_the_high_rail_does_not() {
        let mut p = Pulse::default();
        p.joint.rinsed = true;
        p.joint.restoration.lessons.support = 11;
        p.joint.restoration.lessons.siphon = 17;
        assert_eq!(p.refuge(), None);
        let mut chart = Chart::default();
        assert_eq!(chart.rail(landing(), p.refuge()), None);
        p.joint.restoration.lessons.dredge = 19;
        assert_eq!(p.refuge(), Some(Signal::High));
        assert_eq!(
            chart.rail(landing(), p.refuge()),
            Some((Station::Board, landing()))
        );
        assert_eq!(chart.rail(landing() - Vec3::unit_z(), p.refuge()), None);
        p.plate.full = true;
        assert_eq!(p.refuge(), Some(Signal::Low));
        assert_eq!(chart.rail(landing(), p.refuge()), None);
        assert_eq!(
            chart.rail(Port::Orun.berth(), p.refuge()).unwrap().0,
            Station::Board
        );
        p.plate.braced = true;
        assert_eq!(p.refuge(), Some(Signal::High));
        p.joint.mineral = 4;
        assert_eq!(p.refuge(), Some(Signal::Low));
        p.joint.rinsed = false;
        p.joint.mineral = 0;
        assert_eq!(p.refuge(), Some(Signal::Low));
        chart.port = Port::Pelagos;
        assert_eq!(chart.rail(landing(), Some(Signal::High)), None);
    }
}
