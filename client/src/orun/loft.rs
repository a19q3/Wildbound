//! Inspect the local workshop and gather nearby racks and saw wheels.
use super::{Client, drawing::Ink};
use common::{
    orun::work::{
        Cycle, Tile,
        loft::{self, Air},
    },
    terrain::CoordinateConversions,
};
use vek::Vec3;

type Cell = Vec3<i32>;

#[derive(Clone, Copy)]
pub struct Rack {
    pub pos: Cell,
    pub air: Air,
    pub cycle: Option<Cycle>,
}

#[derive(Clone, Copy, Debug)]
pub struct RiverDrive {
    pub phase: f32,
    pub flow: u8,
    pub billet: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Mill {
    pub pos: Cell,
    pub turn: u8,
    pub running: bool,
    pub charged: bool,
    pub river: Option<RiverDrive>,
    pub dry: bool,
}

impl Mill {
    pub fn on_river(p: common_net::msg::orun::pump::Pulse) -> Option<Self> {
        use common::orun::sill::CYCLE_MS;
        let saw = p.river_saw?;
        let flow = saw.speed(p.joint);
        let end = saw.end.unwrap_or(0);
        let measured = p.joint.rinsed_units.min(end);
        let remaining = end - measured;
        // One turn per four units. A throttle changes the speed, not
        // the position of the crank. Never coast past a paid stop.
        let fraction = p.ms.rem_euclid(CYCLE_MS) as f32 / CYCLE_MS as f32;
        let turn = saw.hand.map_or_else(
            || (measured % 4) as f32 + (f32::from(flow) * fraction).min(remaining as f32),
            |h| f32::from(h.quarter),
        );
        let by_hand = saw.hand.is_some_and(|h| h.seconds > 0);
        Some(Self {
            pos: saw.pos,
            turn: 1,
            running: flow > 0 || by_hand,
            charged: flow > 0,
            dry: saw.hand.is_none_or(|h| h.sheltered),
            river: Some(RiverDrive {
                flow,
                phase: turn * std::f32::consts::FRAC_PI_2,
                billet: remaining > 0 || by_hand,
            }),
        })
    }

    pub fn at(pos: Cell, plan: Option<common::orun::tank::Plan>, cycle: Option<Cycle>, now: i64) -> Option<Self> {
        let charge = cycle.and_then(|c| c.mill);
        let turn = charge.or_else(|| plan.filter(|p| p.saw() == pos).map(|p| p.turn))?;
        let running = cycle.is_some_and(|c| c.left_ms(now) > 0);
        Some(Self {
            pos, turn, running,
            charged: running && charge.is_some(),
            river: None,
            dry: cycle.is_some_and(|c| c.sheltered),
        })
    }
}

pub fn mill_marks(tank: common::orun::tank::Tank, site: Option<Tile>, dry: bool) -> [(Cell, Ink); 2] {
    let p = tank.plan.saw();
    let target = match site {
        Some(Tile::Bench) if dry && tank.water > 0 => Ink::Ready,
        None | Some(Tile::Cut | Tile::Bench) => Ink::Waiting,
        _ => Ink::Blocked,
    };
    [(p - tank.plan.face() + Cell::unit_z(), Ink::Source), (p, target)]
}

pub fn marks(p: Cell, air: Air) -> Vec<(Cell, Ink)> {
    let z = Cell::unit_z();
    let mut lines = Vec::new();
    if !air.covered {
        lines.push((p + z * 2, Ink::Waiting));
    }
    if !air.overhead {
        lines.push((p + z, Ink::Blocked));
    }
    let crosswind = air.faces.chunks_exact(2).any(|pair| pair[0] && pair[1]);
    for (i, side) in loft::sides(p).into_iter().enumerate() {
        if air.faces[i] && air.faces[i ^ 1] {
            lines.push((side, Ink::Source));
        } else if !air.faces[i] && !crosswind {
            lines.push((side, Ink::Blocked));
        }
    }
    lines
}

impl Client {
    pub fn loft_air(&self, pos: Cell) -> Air {
        let grid = self.state().terrain();
        loft::inspect(pos, |q| loft::contact(&grid, q, self.installed_work(q)))
    }

    /// This is a location hint. Do not require the keeper to be within
    /// reach of a second site while rotating the cistern.
    pub fn mill_seat(&self, plan: common::orun::tank::Plan) -> Ink {
        use common::orun::work::{self, Edit};
        let pos = plan.saw();
        if work::reserved(pos) || self.orun_sync.protected(pos) {
            return Ink::Blocked;
        }
        let grid = self.state().terrain();
        let at = |q| loft::contact(&grid, q, self.installed_work(q));
        match self.installed_work(pos) {
            Some(Tile::Bench) => {
                let after = |q| if plan.contains(q) { Some(Tile::Fill) } else { at(q) };
                if work::sheltered(pos, after) { Ink::Ready } else { Ink::Waiting }
            },
            None | Some(Tile::Cut) if at(pos).is_none() => {
                let bench = Edit { pos, tile: Tile::Bench };
                let base = pos - Cell::unit_z();
                if bench.check_ground(&grid, self.installed_work(base), self.orun_sync.protected(base)).is_ok() {
                    Ink::Waiting
                } else {
                    Ink::Blocked
                }
            },
            _ => Ink::Blocked,
        }
    }

    pub fn bench_dry(&self, pos: Cell) -> bool {
        let grid = self.state().terrain();
        common::orun::work::sheltered(pos, |q| loft::contact(&grid, q, self.installed_work(q)))
    }

    pub fn visible_workshop(&self, focus: Vec3<f32>) -> (Vec<Rack>, Vec<Mill>) {
        let Some(room) = self.orun else { return Default::default() };
        let plan = room.tank.map(|t| t.plan);
        let river = self.orun_pulse().and_then(Mill::on_river);
        let now = self.orun_pulse().map_or(0, |p| p.ms);
        const RANGE: f32 = 48.;
        let [lo, hi] = [-RANGE, RANGE].map(|r| {
            let p: Cell = (focus + Vec3::broadcast(r)).floor().as_();
            (p.xy().wpos_to_cpos(), p.z.div_euclid(4))
        });
        let mut near = self
            .orun_sync
            .work_patches()
            .filter(|p| {
                (lo.0.x..=hi.0.x).contains(&p.key.x)
                    && (lo.0.y..=hi.0.y).contains(&p.key.y)
                    && (lo.1..=hi.1).contains(&p.band)
            })
            .flat_map(|p| p.edits())
            .filter_map(|edit| {
                let p = edit.pos;
                (matches!(edit.tile, Tile::DryingRack | Tile::Bench)
                    && focus.distance_squared(p.as_()) < RANGE * RANGE
                    && self.state().get_block(p) == Some(edit.tile.block()))
                .then_some(p)
            })
            .collect::<Vec<_>>();
        near.sort_by(|a, b| {
            focus
                .distance_squared(a.as_())
                .total_cmp(&focus.distance_squared(b.as_()))
        });
        let mut racks = Vec::new();
        let mut mills = Vec::new();
        for pos in near {
            let cycle = self.orun_sync.patch(pos).and_then(|p| p.cycle(pos));
            match self.installed_work(pos) {
                Some(Tile::DryingRack) if racks.len() < 12 => racks.push(Rack {
                    pos, air: self.loft_air(pos), cycle,
                }),
                Some(Tile::Bench) if mills.len() < 12 => {
                    let waterwheel = river.filter(|s| s.pos == pos);
                    if let Some(mill) = waterwheel.or_else(|| Mill::at(pos, plan, cycle, now))
                        && self.state().get_block(pos + Cell::unit_z())
                            .is_some_and(|b| !b.is_solid() && !b.kind().is_liquid())
                    {
                        mills.push(mill);
                    }
                },
                _ => {},
            }
        }
        (racks, mills)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopped_wheel_keeps_the_paid_log_and_freezes_the_crank() {
        use common_net::msg::orun::pump::{FarmNotice, Pulse, RiverSaw};
        let mut p = Pulse {
            river_saw: Some(RiverSaw {
                hand: None,
                outfall: Cell::unit_x(),
                pos: Cell::zero(),
                end: Some(12),
                caravan: None,
                road: None,
                notice: Some(FarmNotice::Purchase {
                    price: common::orun::crew::caravan::Price::Two,
                    missing: 1,
                    mill_pair: None,
                }),
            }),
            ..Pulse::default()
        };
        let drive = |pulse| Mill::on_river(pulse).unwrap().river.unwrap();
        p.joint.rinsed_units = 5;
        let stopped = drive(p);
        assert!(stopped.billet && stopped.flow == 0);
        p.ms += 1_200;
        p.river_saw.as_mut().unwrap().notice = None;
        assert_eq!(drive(p).phase, stopped.phase);
        p.joint.rinsed = true;
        p.joint.flex = true;
        let trickle = drive(p);
        p.joint.flex = false;
        let flood = drive(p);
        assert_eq!((trickle.flow, flood.flow), (1, 3));
        assert!(stopped.phase < trickle.phase && trickle.phase < flood.phase);
        p.joint.rinsed_units = 12;
        let complete = drive(p);
        assert!(!complete.billet && complete.flow == 0);
        p.joint.rinsed_units = 48_013;
        assert_eq!(drive(p).phase, complete.phase);

        // Restored flow cannot take a hand cut back from the crew.
        let saw = p.river_saw.as_mut().unwrap();
        saw.end = None;
        saw.hand = Some(common_net::msg::orun::pump::HandDrive {
            quarter: 1, seconds: 12, sheltered: false,
        });
        let manual = Mill::on_river(p).unwrap();
        assert!(manual.running && !manual.charged && !manual.dry);
        assert_eq!(drive(p).phase, stopped.phase);
        assert!(drive(p).billet);
        p.ms += 12_000;
        p.joint.rinsed_units += 9;
        p.river_saw.as_mut().unwrap().hand.as_mut().unwrap().seconds = 0;
        assert_eq!(drive(p).phase, stopped.phase);
        assert!(!drive(p).billet && !Mill::on_river(p).unwrap().running);
    }

    #[test]
    fn only_a_low_bench_gets_a_wheel_and_a_paid_charge_outlives_the_tank() {
        use common::{orun::tank::{Plan, Tank}, uuid::Uuid};
        for turn in 0..4 {
            let plan = Plan::new(Cell::new(1147, 1149, 165), turn);
            let p = plan.saw();
            let mut tank = Tank::new(Uuid::new_v4(), plan, false);
            assert_eq!(mill_marks(tank, Some(Tile::Bench), true)[1], (p, Ink::Waiting));
            tank.water = 1;
            assert_eq!(mill_marks(tank, Some(Tile::Bench), true)[1], (p, Ink::Ready));
            assert_eq!(mill_marks(tank, Some(Tile::Post), true)[1], (p, Ink::Blocked));
            assert!(Mill::at(plan.approach(), Some(plan), None, 0).is_none());
            assert!(!Mill::at(p, Some(plan), None, 0).unwrap().running);
            let mut c = Cycle::start(Tile::Bench, 0, true);
            c.mill = Some(turn);
            let mill = Mill::at(p, None, Some(c), 14_999).unwrap();
            assert!(mill.charged && mill.dry && mill.running);
            assert!(!Mill::at(p, Some(plan), Some(c), 15_000).unwrap().charged);
        }
    }

    #[test]
    fn missing_shade_does_not_mark_a_useful_support_for_removal() {
        let p = Cell::zero();
        let air = loft::inspect(p, |q| (q == Cell::unit_y()).then_some(Tile::Post));
        assert_eq!(marks(p, air), vec![
            (Cell::unit_z() * 2, Ink::Waiting),
            (-Cell::unit_x(), Ink::Source),
            (Cell::unit_x(), Ink::Source),
        ]);
        let closed = Air {
            faces: [true, false, true, false],
            covered: true,
            ..air
        };
        assert_eq!(marks(p, closed), vec![
            (Cell::unit_x(), Ink::Blocked),
            (Cell::unit_y(), Ink::Blocked)
        ]);
    }
}
