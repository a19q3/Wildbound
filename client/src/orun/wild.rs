//! Resolve one prompt and one target together. Keep an answering animal
//! selected while the keeper crosses the crowded ledge.
use super::{CharacterState, Client, Uuid, jug};
use common_net::msg::orun::{
    pump::{self, Pulse},
    spray::{self, FIRE, Impact, Lane},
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
            if shoal.at_wheel(i as u8, true) {
                continue;
            }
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
            if shoal.at_wheel(slot, false) {
                continue;
            }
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

impl WildCard {
    fn spray(
        campaign: &str,
        actor: Uuid,
        pos: Vec3<f32>,
        p: Pulse,
        shoal: Shoal,
        jug: jug::Jug,
        sneak: bool,
    ) -> Option<Self> {
        let wheel = shoal.wheel;
        let d = pos - spray::mark();
        let title = "orun-boot-title";
        let idle = |hint, slot, seconds| {
            Some(Self {
                hint,
                title,
                slot,
                seconds,
                drops: 0,
                count: 0,
                action: None,
                individual: Uuid::nil(),
            })
        };
        if let Some(r) = wheel.run {
            if d.x.abs() > 2.5 || d.y.abs() > 3. || d.z.abs() > 1.5 {
                return None;
            }
            let lane = Lane::sample(r.caller, std::iter::once((actor, pos)));
            let hint = match r.impact {
                Some(Impact::Boots) => "orun-boot-soaked",
                Some(Impact::Miss) => "orun-boot-miss",
                Some(Impact::Reverse) if !r.owned() => "orun-boot-answer",
                Some(Impact::Reverse) => "orun-boot-reverse",
                Some(Impact::Bed) => "orun-boot-watered",
                Some(Impact::Reserved) => "orun-boot-back",
                None if lane.hit() => "orun-boot-hold",
                None if actor == r.caller => "orun-boot-dodge",
                None if lane.blocked() => "orun-boot-move",
                None => "orun-boot-watch",
            };
            return idle(hint, r.call.slot, FIRE.saturating_sub(r.age).div_ceil(30));
        }
        if d.magnitude() > 0.78 {
            return None;
        }
        let wet = p.plate.tilted();
        let wild = (0..wild::COUNT as u8).rev().find(|&slot| {
            let call = Call {
                slot,
                south: wet,
                gesture: Gesture::Lure,
            };
            p.wild(slot).is_some() && shoal.allows(call, p.colony, p.plate, actor)
        });
        let runner = shoal
            .roost
            .iter()
            .flatten()
            .find(|r| r.keeper == actor && r.ready());
        if sneak || wild.is_none() {
            if let Some(r) = runner {
                let slot = shoal.roost.iter().position(|seat| *seat == Some(*r))? as u8;
                if wheel.learned && jug.watered + jug.carried >= jug::ROWS {
                    return idle("orun-boot-full", slot, 0);
                }
                if !sneak {
                    return idle("orun-boot-own", slot, 0);
                }
                return Some(Self {
                    title,
                    slot,
                    seconds: 0,
                    drops: r.drops,
                    count: 0,
                    individual: r.id,
                    hint: if wheel.learned {
                        "orun-boot-screen"
                    } else {
                        "orun-boot-spend"
                    },
                    action: Some(Call {
                        slot,
                        south: false,
                        gesture: Gesture::Screen,
                    }),
                });
            }
            if wild.is_none() {
                return idle("orun-boot-wait", 0, 0);
            }
        }
        let slot = wild?;
        Some(Self {
            title,
            slot,
            seconds: 0,
            drops: 0,
            count: 0,
            hint: if runner.is_some() {
                "orun-boot-both"
            } else {
                "orun-boot-lure"
            },
            individual: wild::identity(campaign, slot),
            action: Some(Call {
                slot,
                south: wet,
                gesture: Gesture::Lure,
            }),
        })
    }
}

impl Client {
    pub fn wild_card(&self) -> Option<WildCard> {
        let pos = self.position()?;
        let actor = self.player_list.get(&self.uid()?)?.uuid;
        let pulse = self.orun_pulse()?;
        let f = self.dewgullet()?.family?;
        let campaign = &self.server_info.orun.as_ref()?.campaign;
        let jug = self.orun?.jug;
        let sneak = self
            .current::<CharacterState>()
            .is_some_and(|s| s.is_stealthy());
        WildCard::spray(campaign, actor, pos, pulse, f.shoal, jug, sneak)
            .or_else(|| WildCard::preview(campaign, actor, pos, pulse, f.shoal, jug))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_ring_offers_wild_play_before_committing_an_owned_drop() {
        let mut pulse = Pulse::default();
        pulse.colony.banks = [63, 0];
        pulse.colony.live = 63;
        let actor = Uuid::from_u128(7);
        let id = Uuid::from_u128(8);
        let mut shoal = Shoal::default();
        let preview = |s, sneak| {
            WildCard::spray(
                "home",
                actor,
                spray::mark(),
                pulse,
                s,
                jug::Jug::default(),
                sneak,
            )
            .unwrap()
        };
        let lure = preview(shoal, false);
        assert_eq!(lure.individual, wild::identity("home", 5));
        shoal.roost[1] = Some(wild::Runner {
            id,
            keeper: actor,
            origin: 3,
            south: false,
            drops: 0,
            full: true,
            settling: 0,
            trip: 0,
        });
        assert_eq!(preview(shoal, false).action.unwrap().gesture, Gesture::Lure);
        assert_eq!(preview(shoal, true).individual, id);
        shoal.wheel.learned = true;
        assert_eq!(preview(shoal, true).hint, "orun-boot-screen");
        let saved = serde_json::to_value(shoal).unwrap();
        let mut old = saved;
        old.as_object_mut().unwrap().remove("wheel");
        shoal.wheel = Default::default();
        assert_eq!(serde_json::from_value::<Shoal>(old).unwrap(), shoal);
    }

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
