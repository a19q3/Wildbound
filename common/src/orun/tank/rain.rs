//! Short, open eaves only. One gauge per deployed kit, never per voxel.
use super::{CAPACITY, Cell, Plan, Tank, work::Tile};
use serde::{Deserialize, Serialize};

// A reed panel supplies a measure in a minute of light rain.
const MEASURE: u32 = 60_000;
// 4 x 4 basin and rim, one gutter and one roof beyond on each side.
// Even at four points per column the central four never contribute.
const MAX_COLUMNS: u16 = 8 * 8 - 4;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catchment {
    pub tiles: u8,
    pub panels: u8,
    pub rate: u8,
    pub lip: Option<Cell>,
}

impl Plan {
    /// Two central outlets on each side. A gutter drops over the rim
    /// into the basin, with no pressure or upstream transfer.
    fn lips(self) -> impl Iterator<Item = (Cell, Cell)> {
        self.cells().filter_map(move |(p, x, d)| {
            let outward = match (x, d) {
                (-1, 1 | 2) => -self.right(),
                (2, 1 | 2) => self.right(),
                (0 | 1, 0) => self.face(),
                (0 | 1, 3) => -self.face(),
                _ => return None,
            };
            Some((p, outward))
        })
    }

    /// Work patches take precedence over terrain. Private roofs can
    /// shelter public work but cannot donate water to the common kit.
    pub fn survey_eaves<'a>(
        self,
        chunk: impl Fn(vek::Vec2<i32>) -> Option<&'a crate::terrain::TerrainChunk>,
        installed: impl Fn(Cell) -> Option<Tile>,
        public: impl Fn(Cell) -> bool,
        rain: impl Fn(Cell) -> f32,
    ) -> Catchment {
        use crate::{terrain::CoordinateConversions, vol::ReadVol};
        let clear = |p: Cell| {
            if let Some(tile) = installed(p) {
                return tile == Tile::Cut;
            }
            let key = p.xy().wpos_to_cpos();
            let local = p - key.cpos_to_wpos().with_z(0);
            chunk(key).is_some_and(|c| c.get(local).is_ok_and(|b| !b.is_solid()))
        };
        self.catchment(
            |p| installed(p).filter(|_| public(p)),
            clear,
            |p| {
                chunk(p.xy().wpos_to_cpos())
                    .is_some_and(|c| (p.z + 1..c.get_max_z()).all(|z| clear(p.with_z(z))))
            },
            rain,
        )
    }

    fn catchment(
        self,
        tile: impl Fn(Cell) -> Option<Tile>,
        clear: impl Fn(Cell) -> bool,
        exposed: impl Fn(Cell) -> bool,
        rain: impl Fn(Cell) -> f32,
    ) -> Catchment {
        let mut result = Catchment::default();
        let mut columns = Vec::new();
        let up = Cell::unit_z();
        for (rim, out) in self.lips() {
            for height in 1..=3 {
                let lip = rim + out + up * height;
                if tile(lip) != Some(Tile::Gutter)
                    || !clear(lip + up)
                    || !(1..=height).all(|h| clear(rim + up * h))
                {
                    continue;
                }
                for side in [
                    Cell::unit_x(),
                    -Cell::unit_x(),
                    Cell::unit_y(),
                    -Cell::unit_y(),
                ] {
                    let roof = lip + up + side;
                    let material = tile(roof);
                    if !matches!(material, Some(Tile::Roof | Tile::Panel))
                        || columns.contains(&roof.xy())
                        || !exposed(roof)
                    {
                        continue;
                    }
                    columns.push(roof.xy());
                    let weight = if material == Some(Tile::Roof) {
                        result.tiles += 1;
                        2
                    } else {
                        result.panels += 1;
                        1
                    };
                    let wet = rain(roof);
                    if wet >= 0.1 {
                        result.rate += weight * if wet >= 0.6 { 2 } else { 1 };
                        result.lip.get_or_insert(lip);
                    }
                }
            }
        }
        result
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rain {
    pub surface: Catchment,
    pub caught: u64,
    since: i64,
    partial: u32,
}

impl Rain {
    pub(super) fn valid(self, plan: Plan) -> bool {
        let c = self.surface;
        let legal_lip = c.lip.is_some_and(|p| {
            plan.lips()
                .any(|(rim, out)| (1..=3).any(|h| p == rim + out + Cell::unit_z() * h))
        });
        self.since >= 0
            && self.partial < MEASURE
            && u16::from(c.tiles) + u16::from(c.panels) <= MAX_COLUMNS
            && u16::from(c.rate) <= 4 * u16::from(c.tiles) + 2 * u16::from(c.panels)
            && if c.rate == 0 {
                c.lip.is_none()
            } else {
                legal_lip
            }
    }

    fn points(self, now: i64) -> u128 {
        let elapsed = now.saturating_sub(self.since).max(0) as u128;
        elapsed * u128::from(self.surface.rate) + u128::from(self.partial)
    }

    pub fn seconds_left(self, now: i64) -> Option<u32> {
        let rate = u32::from(self.surface.rate);
        (rate > 0).then(|| {
            let left = u128::from(MEASURE).saturating_sub(self.points(now));
            (left as u32).div_ceil(rate * 1000)
        })
    }
}

impl Tank {
    /// Integrate the last observed rate against the active pump clock.
    /// Unchanged partial measures need no database write. Never borrow
    /// space reserved for the service can or create a new pool on overflow.
    pub fn collect(
        &mut self,
        previous: i64,
        now: i64,
        next: Catchment,
    ) -> Result<bool, &'static str> {
        if previous < self.rain.since || now < previous {
            return Err("cistern clock regressed");
        }
        // A changed roof may have disappeared immediately after the last
        // survey. Do not charge the old roof for the unobserved interval.
        let old = self.rain.surface;
        let same_roof = (old.tiles, old.panels) == (next.tiles, next.panels);
        let points = self.rain.points(if same_roof { now } else { previous });
        let whole = u64::try_from(points / u128::from(MEASURE)).map_err(|_| "rain volume")?;
        if whole == 0 && next == self.rain.surface {
            return Ok(false);
        }
        let free = self.limit().min(CAPACITY - self.can) - self.water;
        let kept = whole.min(u64::from(free));
        let caught = self.rain.caught.checked_add(whole).ok_or("rain volume")?;
        self.spill = self.spill.checked_add(whole - kept).ok_or("rain spill")?;
        self.water += kept as u8;
        self.rain = Rain {
            surface: next,
            caught,
            since: now,
            partial: (points % u128::from(MEASURE)) as u32,
        };
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        orun::{jug, tank::header},
        uuid::Uuid,
    };

    fn kit(braced: bool) -> Tank {
        Tank::new(
            Uuid::new_v4(),
            Plan::new(header() + Cell::unit_y() + Cell::unit_z(), 0),
            braced,
        )
    }

    fn sample(plan: Plan, tile: Tile, rain: f32) -> Catchment {
        let lip = plan.outlet + plan.right() * 3 - plan.face() + Cell::unit_z();
        let roof = lip + plan.right() + Cell::unit_z();
        plan.catchment(
            |p| {
                if p == lip {
                    Some(Tile::Gutter)
                } else {
                    (p == roof).then_some(tile)
                }
            },
            |_| true,
            |_| true,
            |_| rain,
        )
    }

    #[test]
    fn rotated_roofs_require_both_sky_and_a_clear_drop() {
        for turn in 0..4 {
            let plan = Plan::new(kit(false).plan.outlet, turn);
            let up = Cell::unit_z();
            let right = plan.right();
            let back = -plan.face();
            // Independent openings at two different heights.
            let low = plan.outlet + right * 3 + back + up;
            let high = low + back + up;
            let roof = low + right + up;
            let upper = roof + back + up;
            let survey = |shade: bool, jam: bool| {
                plan.catchment(
                    |p| {
                        if p == low || p == high {
                            Some(Tile::Gutter)
                        } else if p == roof {
                            Some(Tile::Roof)
                        } else {
                            (p == upper).then_some(Tile::Panel)
                        }
                    },
                    |p| !jam || p != low - right,
                    |p| !shade || p != upper,
                    |p| if p == upper { 0.4 } else { 0.8 },
                )
            };
            let wet = survey(false, false);
            assert_eq!((wet.tiles, wet.panels, wet.rate), (1, 1, 5));
            assert_eq!(survey(true, false).rate, 4);
            assert_eq!(survey(false, true).rate, 1);
            assert_eq!(survey(true, true), Catchment::default());
            assert_eq!(sample(plan, Tile::Panel, 0.09).rate, 0);
            assert_eq!(sample(plan, Tile::Roof, 0.1).rate, 2);
            assert_eq!(sample(plan, Tile::Floor, 1.0), Catchment::default());
        }
    }

    #[test]
    fn shared_gutters_never_multiply_the_rainfall_budget() {
        let plan = kit(false).plan;
        let up = Cell::unit_z();
        let a = plan.outlet + plan.right() * 3 - plan.face() + up;
        let roof = a + plan.right() + up;
        let top = roof + up * 2;
        // Two vertically stacked outlets view the same column. Only the
        // top surface is exposed, and even a duplicate survey counts once.
        let survey = |visible: bool| {
            plan.catchment(
                |p| {
                    if p == a || p == a + up * 2 {
                        Some(Tile::Gutter)
                    } else if p == roof || p == top {
                        Some(Tile::Roof)
                    } else {
                        None
                    }
                },
                |_| true,
                |p| visible || p == top,
                |_| 1.0,
            )
        };
        assert_eq!(survey(false).rate, 4);
        assert_eq!(survey(true).rate, 4);
    }

    #[test]
    fn a_real_ceiling_shades_the_roof_until_the_cut_is_published() {
        use crate::{
            terrain::{CoordinateConversions, TerrainChunk},
            vol::WriteVol,
        };
        let plan = kit(false).plan;
        let up = Cell::unit_z();
        let lip = plan.outlet + plan.right() * 3 - plan.face() + up;
        let roof = lip + plan.right() + up;
        let cover = roof + up * 4;
        let key = cover.xy().wpos_to_cpos();
        let mut terrain = TerrainChunk::water(lip.z - 1);
        terrain
            .set(cover - key.cpos_to_wpos().with_z(0), Tile::Floor.block())
            .unwrap();
        let see = |cut: bool, public: bool, loaded: bool| {
            plan.survey_eaves(
                |k| (loaded && k == key).then_some(&terrain),
                |p| {
                    if p == lip {
                        Some(Tile::Gutter)
                    } else if p == roof {
                        Some(Tile::Roof)
                    } else {
                        (cut && p == cover).then_some(Tile::Cut)
                    }
                },
                |p| public || p != roof,
                |_| 0.2,
            )
        };
        assert_eq!(see(false, true, true).rate, 0);
        assert_eq!(see(true, true, true).rate, 2);
        assert_eq!(see(true, false, true).rate, 0);
        assert_eq!(see(true, true, false).rate, 0);
    }

    #[test]
    fn measured_rain_matches_a_slow_gauge_through_a_storm() {
        for braced in [false, true] {
            for can in 0..=2 {
                let mut t = kit(braced);
                t.can = can;
                t.lifted = can.into();
                let mut slow = t;
                let mut now = 0;
                let mut points = 0;
                for (duration, intensity, rate) in [
                    (10_000, 0.4, 2),
                    (15_000, 0., 0),
                    (10_000, 0.7, 4),
                    (135_000, 0.2, 2),
                ] {
                    let c = sample(t.plan, Tile::Roof, intensity);
                    for unit in [&mut t, &mut slow] {
                        unit.collect(now, now, c).unwrap();
                    }
                    let end = now + duration;
                    t.collect(now, end, c).unwrap();
                    while now < end {
                        slow.collect(now, now + 1, c).unwrap();
                        now += 1;
                        points += rate;
                    }
                    assert_eq!(t.rain.caught, points / 60_000);
                    assert_eq!((t.water, t.spill), (slow.water, slow.spill));
                    assert_eq!(t.rain.seconds_left(now), slow.rain.seconds_left(now));
                    assert!(!t.collect(now, now, c).unwrap());
                    assert!(t.valid() && slow.valid());
                }
                assert_eq!(t.can, can);
                assert_eq!(t.water, t.limit().min(CAPACITY - can));
                assert_eq!(t.spill, 5 - u64::from(t.water));
                assert_eq!(t.release(&mut jug::Jug::default()), 1);
                assert!(t.valid());
                t.rain.caught += 1;
                assert!(!t.valid());
            }
        }
    }

    #[test]
    fn edits_and_replays_do_not_credit_an_unsurveyed_interval() {
        let mut t = kit(false);
        let wet = sample(t.plan, Tile::Panel, 0.6);
        assert!(t.collect(0, 90_000, wet).unwrap());
        assert!(!t.collect(90_000, 100_000, wet).unwrap());
        assert!(t.collect(100_000, 200_000, Catchment::default()).unwrap());
        assert_eq!(t.water, 0);
        assert!(t.collect(200_000, 300_000, wet).unwrap());
        assert_eq!(t.rain.seconds_left(300_000), Some(20));
        assert!(t.collect(300_000, 320_000, wet).unwrap());
        assert!(t.collect(320_000, 310_000, wet).is_err());
        assert_eq!(t.water, 1);
        assert!(t.valid());
    }
}
