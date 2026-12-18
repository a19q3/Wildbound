//! A rested night juvenile can carry one intact bead a short way across
//! the protected nursery apron. The long night route and its cargo stay
//! separate.
use super::{dew::Action, terrace::PER_ROW};
use common::orun::{
    self,
    jug::{Jug, ROWS},
};
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub const BANK: u16 = 110;
pub const LIFT: u16 = BANK + 30;
pub const BED: u16 = LIFT + 56;
pub const TIP: u16 = BED + 30;
pub const HOME: u16 = TIP + 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    pub beads: u8,
    pub watered: i16,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fatigue {
    #[default]
    Fresh,
    MorningRun,
    NightHaul,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Relay {
    pub leg: u16,
    pub fatigue: Fatigue,
    pub rows: u32,
}

impl Relay {
    pub fn active(self) -> bool { self.leg != 0 }

    pub fn valid(self, night: bool, assigned: bool, action: Action, pouch: u8, beads: u8) -> bool {
        !self.active()
            || (!night
                && !assigned
                && action == Action::Home
                && pouch == 0
                && self.fatigue == Fatigue::MorningRun
                && self.leg < HOME
                && (self.leg > TIP || beads > 0))
    }

    pub fn order(
        self,
        night: bool,
        assigned: bool,
        action: Action,
        pouch: u8,
        beads: u8,
        jug: Jug,
    ) -> Option<Order> {
        (!night
            && !assigned
            && action == Action::Home
            && pouch == 0
            && !self.active()
            && self.fatigue == Fatigue::Fresh
            && beads > 0
            && dry(jug))
        .then_some(Order {
            beads,
            watered: jug.watered,
        })
    }

    // A bead stays in the basin ledger until the pour. The keeper may
    // still decant or store any pair beyond the one set aside.
    pub fn holds_last_pair(self, beads: u8) -> bool {
        (1..=TIP).contains(&self.leg) && beads == PER_ROW
    }

    pub fn start(&mut self) {
        self.fatigue = Fatigue::MorningRun;
        self.leg = 1;
    }

    pub fn dusk(&mut self, travelling: bool) {
        self.leg = 0;
        self.fatigue = if travelling {
            Fatigue::NightHaul
        } else {
            Fatigue::Fresh
        };
    }

    pub fn carried(self) -> bool { (LIFT..=TIP).contains(&self.leg) }

    // The home offset matches the resting child beside the west bed.
    // Round the raised beds on the west, then approach the bead from the south.
    pub fn pose(self) -> (Vec3<f32>, f32, Action) {
        let foot = |x, y| orun::feet(Vec3::new(x, y, 24));
        let bed = foot(114, 398);
        let rest = bed + Vec3::new(-0.65, -1.35, 0.);
        let west = foot(112, 398) + Vec3::new(0.5, -0.6, 0.);
        let bend = foot(113, 396);
        let bank = foot(118, 394);
        // Leave room for the lowered head and the full pouch at the raised lip.
        let lip = foot(115, 396) + Vec3::unit_y() * 0.29;
        let k = self.leg;
        let stride = |a, b, start: u16, end: u16, action| {
            (a, b, f32::from(k - start) / f32::from(end - start), action)
        };
        // The parent sleeps at the west end of the trough. Stay clear of
        // its tail and tip the pouch into the north edge of the raised bed.
        let (a, b, t, action) = match k {
            0..=15 => stride(rest, west, 0, 15, Action::Return),
            16..=46 => stride(west, bend, 15, 46, Action::Return),
            47..BANK => stride(bend, bank, 46, BANK, Action::Return),
            BANK..LIFT => (bank, foot(119, 394), 0., Action::Drink),
            LIFT..BED => stride(bank, lip, LIFT, BED, Action::Haul),
            BED..=TIP => (lip, foot(115, 397), 0., Action::Pour),
            k if k <= TIP + 32 => stride(lip, bend, TIP, TIP + 32, Action::Return),
            k if k <= HOME - 15 => stride(bend, west, TIP + 32, HOME - 15, Action::Return),
            _ => stride(west, rest, HOME - 15, HOME, Action::Return),
        };
        let d = b - a;
        (a + d * t, (-d.x).atan2(d.y), action)
    }
}

pub fn dry(jug: Jug) -> bool { jug.watered + jug.carried < ROWS && jug.remaining() > 0 }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_run_starts_rested_and_releases_the_bead_only_after_tipping() {
        let mut r = Relay::default();
        let order = |r: Relay| r.order(false, false, Action::Home, 0, 2, Jug::default());
        assert!(order(r).is_some());
        r.start();
        let mut prev = r.pose().0;
        for i in 1..HOME {
            r.leg = i;
            let (pos, yaw, _) = r.pose();
            assert!(yaw.is_finite() && pos.distance(prev) < 0.09);
            let parent = orun::feet(Vec3::new(114, 398, 24));
            assert!(pos.distance(parent) >= 1.25, "parent overlap on tick {i}");
            assert!(orun::work::reserved(pos.floor().as_()));
            assert_eq!(r.holds_last_pair(2), i <= TIP);
            assert!(!r.holds_last_pair(3));
            assert!(order(r).is_none());
            prev = pos;
        }
        r.leg = 0;
        assert!(order(r).is_none());
        r.dusk(true);
        assert!(order(r).is_none());
        r.dusk(false);
        assert!(order(r).is_some());
        let jug = Jug {
            carried: 2,
            ..Default::default()
        };
        assert!(r.order(false, false, Action::Home, 0, 2, jug).is_none());
    }
}
