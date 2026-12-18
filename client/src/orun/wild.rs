//! Resolve one prompt and one target together. Keep an answering animal
//! selected while the keeper crosses the crowded ledge.
use super::{Client, Uuid, jug};
use common_net::msg::orun::{
    pump::{self, Pulse},
    wild::{self, Call, Gesture, Shoal, Signal},
};
use vek::Vec3;

pub struct WildCard {
    pub hint: &'static str,
    pub title: &'static str,
    pub slot: u8,
    pub seconds: u16,
    pub drops: u32,
    pub count: u32,
    pub action: Option<Call>,
    pub(super) individual: Uuid,
}

impl WildCard {
    fn preview(
        campaign: &str,
        actor: Uuid,
        pos: Vec3<f32>,
        pulse: Pulse,
        shoal: Shoal,
        jug: jug::Jug,
    ) -> Option<Self> {
        let c = pulse.colony;
        let water = jug.carried + jug.watered < jug::ROWS;
        let valve = [pump::plate(), pump::trough()].map(|p| p.distance(pos + Vec3::unit_z()));
        let mut best = valve[0].min(valve[1]);
        let mut card = None;
        let count = (c.banks[0] | c.banks[1] | c.moving).count_ones();
        for (i, seat) in shoal.roost.iter().enumerate() {
            let Some(r) = seat else {
                continue;
            };
            let call = Call {
                slot: i as u8,
                south: false,
                gesture: Gesture::Send,
            };
            let follow = r.keeper == actor
                && r.settling > 0
                && pump::bank(r.origin, r.south).distance(pos) < 2.;
            let distance = if follow {
                -3.
            } else {
                call.target().distance(pos)
            };
            if (!follow && !call.near(pos)) || distance >= best {
                continue;
            }
            best = distance;
            let hint = if r.keeper != actor {
                "orun-wild-other"
            } else if r.settling > 0 {
                "orun-wild-follow"
            } else if r.trip > 0 {
                "orun-wild-run"
            } else if !r.full {
                "orun-wild-dusk"
            } else if !water {
                "orun-wild-wet"
            } else {
                "orun-wild-send"
            };
            card = Some(Self {
                hint,
                title: "orun-wild-roost",
                slot: call.slot,
                seconds: 0,
                drops: r.drops,
                count,
                action: (r.ready() && water && r.keeper == actor).then_some(call),
                individual: r.id,
            });
        }
        for slot in 0..wild::COUNT as u8 {
            let Some((p, _, false)) = pulse.wild(slot) else {
                continue;
            };
            let south = c.banks[1] & (1 << slot) != 0;
            let signal = shoal.signals[slot as usize];
            let distance = p.distance(pos);
            let close = distance <= 0.96;
            let open = signal.open(south);
            let score = if matches!(signal, Signal::Listening { .. }) {
                distance - 2.
            } else {
                distance
            };
            if distance > 1.9 || score >= best {
                continue;
            }
            best = score;
            let gesture = if close {
                if open { Gesture::Bond } else { Gesture::Flinch }
            } else {
                Gesture::Whistle
            };
            let call = Call {
                slot,
                south,
                gesture,
            };
            let hint = match signal {
                _ if pulse.plate.tilted() != south => "orun-wild-dry",
                _ if shoal.roost.iter().all(Option::is_some) => "orun-wild-full",
                Signal::Hidden(_) => "orun-wild-hide",
                Signal::Listening { .. } if !open => "orun-wild-listen",
                _ if open && close => "orun-wild-hand",
                _ if open => "orun-wild-approach",
                _ if close => "orun-wild-back",
                _ => "orun-wild-call",
            };
            let ticks = match signal {
                Signal::Listening { left, .. } if left > wild::OPEN => left - wild::OPEN,
                _ => signal.remaining(),
            };
            card = Some(Self {
                hint,
                title: "orun-wild-bank",
                slot,
                seconds: ticks.div_ceil(30),
                count,
                drops: 0,
                action: shoal.allows(call, c, pulse.plate, actor).then_some(call),
                individual: wild::identity(campaign, slot),
            });
        }
        card
    }
}

impl Client {
    pub fn wild_card(&self) -> Option<WildCard> {
        let pos = self.position()?;
        let actor = self.player_list.get(&self.uid()?)?.uuid;
        let pulse = self.orun_pulse()?;
        let f = self.dewgullet()?.family?;
        let campaign = &self.server_info.orun.as_ref()?.campaign;
        WildCard::preview(campaign, actor, pos, pulse, f.shoal, self.orun?.jug)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follow_a_single_answer_through_the_crowd_and_leave_the_valves_free() {
        let mut pulse = Pulse::default();
        pulse.colony.banks = [63, 0];
        pulse.colony.live = 63;
        let actor = Uuid::new_v4();
        let preview = |p, s| WildCard::preview("home", actor, p, pulse, s, jug::Jug::default());
        let mut shoal = Shoal::default();
        assert!(preview(pump::plate() - Vec3::unit_z() * 0.85, shoal).is_none());
        let p = pump::bank(5, false);
        let wait = p - Vec3::unit_y() * 1.5;
        let first = preview(wait, shoal).unwrap();
        assert_eq!(first.action.unwrap().gesture, Gesture::Whistle);
        assert_eq!(first.slot, 5);
        assert_eq!(
            preview(p, shoal).unwrap().action.unwrap().gesture,
            Gesture::Flinch
        );
        shoal.signals[5] = Signal::Listening {
            south: false,
            left: 90,
        };
        let cross = preview(pump::bank(4, false), shoal).unwrap();
        assert_eq!(cross.slot, 5);
        assert_eq!(cross.hint, "orun-wild-approach");
        let accept = preview(p, shoal).unwrap();
        assert_eq!(first.individual, accept.individual);
        assert_eq!(accept.action.unwrap().gesture, Gesture::Bond);
    }
}
