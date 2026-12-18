//! A hand pump and a personal rubbing. No Call, Talk, inventory edit or
//! discovery is issued by the bench. Only the public wheel can tame or water.
use super::{Client, Margin, Uuid, Vec3, spray};
use crate::orun::{OrunStatus, PresenceKind};
use common_net::msg::orun::{
    spray::{FIRE, Impact, Lane, Wheel},
    voyage::Port,
};
use serde::{Deserialize, Serialize};
use std::time::Instant;

use spray::by_rinse as near;
pub use spray::rinse_socket as socket;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Print {
    #[default]
    Dry,
    Rinse,
    Runner,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trail {
    Bench,
    Hub,
    Petal,
    Paw,
    Bowl,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rubbing {
    pub print: Print,
    pub long: bool,
    pub pin: Option<Trail>,
    pub folded: bool,
    #[serde(default)]
    pub stops: u8,
}

impl Rubbing {
    pub fn guide(self, learned: bool) -> Option<Trail> {
        self.pin.or_else(|| {
            (learned && !self.folded && self.print == Print::Dry).then_some(Trail::Bench)
        })
    }

    fn wet(&mut self, print: Print) -> bool {
        let before = *self;
        if self.print != Print::Runner {
            self.print = print;
        }
        if self.pin == Some(Trail::Bench) {
            self.pin = None;
        }
        before != *self
    }

    pub(super) fn select(&mut self, pin: Option<Trail>) {
        if self.print != Print::Dry || matches!(pin, Some(Trail::Bench) | None) {
            self.pin = pin;
            self.folded = true;
        }
    }
}

// The spoons move only after the rotor comes to rest. Count a stop only
// if the keeper actually watched the wheel turning in this session.
pub const STOP: u16 = FIRE + 66;
pub const RATTLE: u16 = STOP + 12;

#[derive(Default, Clone, Copy)]
pub struct Bench {
    pub at_socket: bool,
    pub jet: Option<Jet>,
    pub rattle: Option<u16>,
}

// The wind-up can be stretched. The jet and the ringing vane always play
// at the room's usual speed, so the same poses and sound cues line up.
#[derive(Clone, Copy, Debug)]
pub struct Jet {
    pub age: u16,
    pub impact: Option<Impact>,
    pub remaining: u16,
    pub aligned: bool,
}

pub(super) struct Attempt {
    key: Uuid,
    epoch: i64,
    start: Instant,
    delay: u16,
    jet: Jet,
}

impl Attempt {
    fn new(key: Uuid, epoch: i64, now: Instant, long: bool) -> Self {
        let delay = if long { 240 } else { FIRE };
        Self {
            key,
            epoch,
            start: now,
            delay,
            jet: Jet {
                age: 0,
                impact: None,
                remaining: delay,
                aligned: false,
            },
        }
    }

    fn advance(&mut self, now: Instant, pos: Vec3<f32>) -> bool {
        let tick = (now.saturating_duration_since(self.start).as_nanos() * 30 / 1_000_000_000)
            .min(u16::MAX as u128) as u16;
        let distance = pos.distance(spray::mark());
        if tick >= self.delay + 105 || !distance.is_finite() || distance > 6. {
            return false;
        }
        let lane = Lane::sample(self.key, std::iter::once((self.key, pos)));
        self.jet.aligned = lane.hit();
        self.jet.remaining = self.delay.saturating_sub(tick);
        self.jet.age = if tick < self.delay {
            (u32::from(tick) * u32::from(FIRE) / u32::from(self.delay)) as u16
        } else {
            if self.jet.impact.is_none() {
                self.jet.impact = Some(if lane.hit() {
                    Impact::Reverse
                } else if lane.blocked() {
                    Impact::Boots
                } else {
                    Impact::Miss
                });
            }
            FIRE + (tick - self.delay)
        };
        true
    }
}

impl Margin {
    pub(super) fn rubbing(&self, key: Uuid) -> Rubbing {
        self.wax.get(&key).copied().unwrap_or_default()
    }

    fn turning(&mut self, key: Uuid, print: Print, age: u16) -> bool {
        let rubbing = self.wax.entry(key).or_default();
        let mut changed = rubbing.wet(print);
        if age < STOP {
            self.spinning = Some((key, print));
        } else if self.spinning.take() == Some((key, print)) && rubbing.stops < 3 {
            rubbing.stops += 1;
            changed = true;
        }
        changed
    }

    fn update_rinse(
        &mut self,
        actor: Uuid,
        key: Uuid,
        epoch: i64,
        wheel: Wheel,
        pos: Vec3<f32>,
        now: Instant,
    ) -> bool {
        if let Some(run) = wheel.run {
            self.attempt = None;
            if run.caller == actor && run.impact == Some(Impact::Reverse) {
                return self.turning(key, Print::Runner, run.age);
            }
            self.spinning = None;
            return false;
        }
        if let Some(t) = self.attempt.as_mut() {
            if t.key != key || t.epoch != epoch || !t.advance(now, pos) {
                self.attempt = None;
            } else if t.jet.impact == Some(Impact::Reverse) {
                let age = t.jet.age;
                return self.turning(key, Print::Rinse, age);
            }
        }
        self.spinning = None;
        false
    }
}

struct Apron {
    actor: Uuid,
    key: Uuid,
    epoch: i64,
    wheel: Wheel,
    pos: Vec3<f32>,
}

impl Apron {
    fn view(&self, margin: &Margin) -> Bench {
        let run = self.wheel.run;
        let jet = margin
            .attempt
            .as_ref()
            .filter(|t| run.is_none() && t.key == self.key && t.epoch == self.epoch)
            .map(|t| t.jet);
        let rattle = run
            .filter(|r| r.caller == self.actor)
            .map(|r| (r.age, r.impact))
            .or_else(|| jet.map(|j| (j.age, j.impact)))
            .filter(|(_, hit)| *hit == Some(Impact::Reverse) && margin.rubbing(self.key).stops >= 3)
            .and_then(|(age, _)| age.checked_sub(RATTLE));
        Bench {
            at_socket: run.is_none() && near(self.pos),
            jet,
            rattle,
        }
    }
}

impl Client {
    fn apron(&self) -> Option<Apron> {
        if self.orun_chart.port != Port::Orun
            || self.orun_status != OrunStatus::Active
            || !matches!(self.presence, Some(PresenceKind::Character(_)))
        {
            return None;
        }
        let actor = self.crew_player()?;
        let key = self.keeper_stamp().map_or(actor, |s| s.request);
        Some(Apron {
            actor,
            key,
            epoch: self.orun.as_ref()?.epoch,
            wheel: self.orun_dew.as_ref()?.current.family.as_ref()?.shoal.wheel,
            pos: self.position()?,
        })
    }

    pub(in crate::orun) fn tick_rinse(&mut self, now: Instant) {
        let apron = self.apron();
        let Some(j) = &mut self.orun_journal else {
            return;
        };
        let Some(Apron {
            actor,
            key,
            epoch,
            wheel,
            pos,
        }) = apron
        else {
            j.margin.attempt = None;
            j.margin.spinning = None;
            return;
        };
        if j.margin.update_rinse(actor, key, epoch, wheel, pos, now)
            && let Err(e) = j.margin.save(&j.path)
        {
            tracing::warn!(?e, "The rubbing will only last this session");
        }
    }

    pub fn bench(&self) -> Bench {
        match (self.orun_journal.as_ref(), self.apron()) {
            (Some(j), Some(apron)) => apron.view(&j.margin),
            _ => Bench::default(),
        }
    }

    pub(in crate::orun) fn prime_rinse(&mut self) -> bool {
        let (Some(apron), Some(j)) = (self.apron(), &mut self.orun_journal) else {
            return false;
        };
        let view = apron.view(&j.margin);
        if view.jet.is_some_and(|jet| jet.impact.is_none()) {
            // A second press on the ring must not spend a companion's water.
            return view.at_socket || apron.pos.distance(spray::mark()) <= 0.78;
        }
        if !view.at_socket {
            return false;
        }
        let Apron { key, epoch, .. } = apron;
        j.margin.spinning = None;
        j.margin.attempt = Some(Attempt::new(
            key,
            epoch,
            Instant::now(),
            j.margin.rubbing(key).long,
        ));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common_net::msg::orun::{
        spray::Run,
        wild::{self, Call, Gesture},
    };
    use std::time::Duration;

    #[test]
    fn the_same_two_tiles_work_at_both_speeds_and_the_first_sample_sticks() {
        let key = Uuid::new_v4();
        let start = Instant::now();
        assert!(near(socket()));
        assert!(!near(spray::mark()));
        for i in 0..wild::COUNT {
            assert!(socket().distance(wild::perch(i as u8)) > 0.95 + 1.35);
        }
        for (long, ms) in [(false, 4500), (true, 8000)] {
            let side = Vec3::unit_y() * 1.5;
            for (offset, expected) in [
                (side, Impact::Reverse),
                (-side, Impact::Reverse),
                (Vec3::zero(), Impact::Boots),
                (side + Vec3::unit_z(), Impact::Miss),
            ] {
                let mut t = Attempt::new(key, 7, start, long);
                let pos = spray::mark() + offset;
                assert!(t.advance(start + Duration::from_millis(ms - 1), socket()));
                assert_eq!(t.jet.impact, None);
                assert!(t.advance(start + Duration::from_millis(ms), pos));
                assert_eq!(t.jet.age, FIRE);
                assert_eq!(t.jet.impact, Some(expected));
                assert!(t.advance(start + Duration::from_millis(ms + 70), spray::mark()));
                assert_eq!(t.jet.impact, Some(expected));
                assert!(!t.advance(start + Duration::from_millis(ms + 3500), pos));
            }
        }
    }

    #[test]
    fn the_spoons_wait_for_three_distinct_stops() {
        let actor = Uuid::new_v4();
        let key = Uuid::new_v4();
        let now = Instant::now();
        let mut m = Margin::default();
        let mut wheel = Wheel::default();
        let run = Run {
            caller: actor,
            call: Call {
                slot: 0,
                south: false,
                gesture: Gesture::Lure,
            },
            age: STOP,
            impact: Some(Impact::Reverse),
        };
        wheel.run = Some(run);
        let pos = spray::mark() + Vec3::unit_y();
        let live = |m: &mut Margin, wheel| m.update_rinse(actor, key, 2, wheel, pos, now);
        // A reconnect during the last frames reveals the rubbing but cannot
        // count the same stop again.
        assert!(live(&mut m, wheel));
        assert_eq!(m.rubbing(key).stops, 0);
        wheel.run = Some(Run { age: FIRE, ..run });
        assert!(!live(&mut m, wheel));
        wheel.run = Some(run);
        assert!(live(&mut m, wheel));
        assert!(!live(&mut m, wheel));
        assert_eq!(m.rubbing(key).stops, 1);
        wheel.run = None;
        for n in 2..=4 {
            m.attempt = Some(Attempt::new(key, 2, now, false));
            assert!(!m.update_rinse(actor, key, 2, wheel, pos, now + Duration::from_millis(6600)));
            assert_eq!(
                m.update_rinse(actor, key, 2, wheel, pos, now + Duration::from_millis(6700)),
                n <= 3
            );
            assert_eq!(m.rubbing(key).stops, n.min(3));
            assert_eq!(m.rubbing(key).print, Print::Runner);
        }
        let bench = Apron {
            actor,
            key,
            epoch: 2,
            wheel,
            pos,
        };
        assert_eq!(bench.view(&m).rattle, None);
        assert!(!m.update_rinse(actor, key, 2, wheel, pos, now + Duration::from_millis(7100)));
        assert_eq!(bench.view(&m).rattle, Some(0));
        let mut public = Apron {
            pos: socket(),
            ..bench
        };
        public.wheel.run = Some(Run {
            caller: Uuid::new_v4(),
            age: RATTLE,
            ..run
        });
        let view = public.view(&m);
        assert!(!view.at_socket && view.jet.is_none() && view.rattle.is_none());
    }

    #[test]
    fn late_arrival_is_a_hint_never_a_personal_rubbing_or_a_replayed_call() {
        let actor = Uuid::new_v4();
        let key = Uuid::new_v4();
        let other = Uuid::new_v4();
        let now = Instant::now();
        let mut m = Margin::default();
        let mut wheel = Wheel {
            learned: true,
            last: Some(Impact::Reverse),
            run: None,
        };
        let sample = |m: &mut Margin, wheel, time| {
            m.update_rinse(actor, key, 3, wheel, spray::mark() + Vec3::unit_y(), time)
        };
        assert!(!sample(&mut m, wheel, now));
        assert_eq!(m.rubbing(key).guide(true), Some(Trail::Bench));
        let mut r = m.rubbing(key);
        r.select(Some(Trail::Paw));
        assert_eq!(r.pin, None);
        r.select(None);
        assert_eq!(r.guide(true), None);
        for (who, epoch) in [(other, 3), (key, 2)] {
            m.attempt = Some(Attempt::new(who, epoch, now, false));
            assert!(!sample(&mut m, wheel, now + Duration::from_secs(5)));
            assert!(m.attempt.is_none());
        }
        m.attempt = Some(Attempt::new(key, 3, now, false));
        let mut live = wheel;
        live.run = Some(Run {
            caller: other,
            call: Call {
                slot: 0,
                south: false,
                gesture: Gesture::Lure,
            },
            age: FIRE,
            impact: Some(Impact::Reverse),
        });
        assert!(!sample(&mut m, live, now + Duration::from_secs(5)));
        assert!(m.attempt.is_none());
        assert_eq!(m.rubbing(key).print, Print::Dry);
        m.attempt = Some(Attempt::new(key, 3, now, false));
        assert!(sample(&mut m, wheel, now + Duration::from_secs(5)));
        assert_eq!(m.rubbing(key).print, Print::Rinse);
        assert_eq!(m.rubbing(key).guide(true), None);
        assert!(!sample(&mut m, wheel, now + Duration::from_secs(6)));
        wheel.run = Some(Run {
            caller: actor,
            ..live.run.unwrap()
        });
        assert!(sample(&mut m, wheel, now));
        assert!(!sample(&mut m, wheel, now));
        m.wax.get_mut(&key).unwrap().select(Some(Trail::Petal));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.pending");
        m.save(&path).unwrap();
        let m = Margin::load(&path);
        assert_eq!(m.rubbing(key).print, Print::Runner);
        assert_eq!(m.rubbing(key).guide(true), Some(Trail::Petal));
        assert_eq!(m.rubbing(other), Rubbing::default());
        assert!(m.attempt.is_none());
    }
}
