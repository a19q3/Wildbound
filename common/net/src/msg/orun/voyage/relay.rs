//! The sling carrier follows a committed line of supported feet. Store the
//! path on the sailing, never on the immutable passenger manifest.
use super::{Chart, Kit, Port, Seat, delta};
use crate::msg::orun::dew::{Action, Dew};
use common::uuid::Uuid;
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub type Foot = Vec3<i8>;
pub const SOURCE: Foot = Vec3::new(2, 17, 2);
pub const BED: Foot = Vec3::new(22, 17, 2);
pub const STEP_MS: i64 = 1250;
pub const POUR_MS: i64 = 2500;
pub const MAX_FEET: usize = 96;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relay {
    pub started: i64,
    pub opened: i64,
    pub feet: Vec<Foot>,
    /// Active time at which the carrier secured the cutting. A manual
    /// sample can win the race and leaves this field empty.
    pub delivered: Option<i64>,
}

/// Stay on the supported cell but give the ear fans clearance from the
/// bollards on row 16. The south loop also passes the east corner post.
pub fn foothold(p: Foot) -> Vec3<f32> {
    let mut pos = delta(i32::from(p.x), i32::from(p.y));
    pos.z += f32::from(p.z) - 2.;
    if p.y == 17 && (8..=21).contains(&p.x) {
        pos.y += 0.46;
    }
    if p.x == 21 && (14..=16).contains(&p.y) {
        pos.x += 0.46;
    }
    pos
}

impl Relay {
    pub fn arrival(&self) -> i64 {
        self.started
            .saturating_add(self.feet.len().saturating_sub(1) as i64 * STEP_MS)
    }

    pub fn due(&self) -> i64 { self.arrival().max(self.opened).saturating_add(POUR_MS) }

    /// Keep both ends of the current stride while changing a crossing.
    pub fn stride(&self, now: i64) -> (usize, usize, f32) {
        let elapsed = now.saturating_sub(self.started).max(0);
        let last = self.feet.len().saturating_sub(1);
        let i = ((elapsed / STEP_MS) as usize).min(last);
        (
            i,
            (i + 1).min(last),
            (elapsed % STEP_MS) as f32 / STEP_MS as f32,
        )
    }

    pub fn south(&self) -> bool { self.feet.iter().any(|p| p.y < 16) }

    pub fn position(&self, now: i64) -> Vec3<f32> {
        if self.feet.is_empty() {
            return foothold(SOURCE);
        }
        let (i, j, t) = self.stride(now);
        let a = foothold(self.feet[i]);
        let b = foothold(self.feet[j]);
        let mut p = a + (b - a) * t;
        // Step up before crossing a riser, step down after clearing it.
        if a.z != b.z {
            let phase = if b.z > a.z { t * 3. } else { t * 3. - 2. };
            p.z = a.z + (b.z - a.z) * phase.clamp(0., 1.);
        }
        p
    }
}

impl Chart {
    pub fn handler(&self) -> Option<&Seat> {
        if self.port != Port::Pelagos {
            return None;
        }
        let trip = self.passage.as_ref()?;
        trip.crew
            .iter()
            .find(|s| matches!(s.kit, Some(Kit::Sling(_))) && s.cargo.is_some())
    }

    pub fn can_send(&self, actor: Uuid, now: i64) -> bool {
        self.relay.is_none()
            && self.sample.is_none()
            && self.handler().is_some_and(|s| s.keeper == actor)
            && self.passage.as_ref().is_some_and(|t| now < t.closes())
    }

    pub fn pour_due(&self) -> Option<i64> {
        let r = self.relay.as_ref()?;
        let due = r.due();
        (self.sample.is_none()
            && r.delivered.is_none()
            && due < self.latch_until?
            && due < self.passage.as_ref()?.closes())
        .then_some(due)
    }

    /// Derive the visible worker from the same clock and path used for
    /// settlement. Neither a missing sample nor a manual one moves its feet.
    pub fn delta_carrier(&self, d: &mut Dew, now: i64) {
        d.pos = foothold(SOURCE);
        d.sleeping = false;
        d.action = Action::Home;
        d.working = false;
        d.route_blocked = false;
        d.pouch = 0;
        let Some(r) = &self.relay else { return };
        let (i, j, _) = r.stride(now);
        d.pos = r.position(now);
        let dir = if i == j {
            super::Station::Nursery.pos() - d.pos
        } else {
            foothold(r.feet[j]) - foothold(r.feet[i])
        };
        d.yaw = (-dir.x).atan2(dir.y);
        if i != j {
            d.action = Action::Haul;
            d.working = true;
            d.pouch = 1;
        } else if self.sample.is_none() {
            d.pouch = 1;
            if self
                .pour_due()
                .is_some_and(|due| (due - POUR_MS..due).contains(&now))
            {
                d.action = Action::Pour;
                d.working = true;
            } else if !self.flowing(now) {
                d.action = Action::Sulk;
                d.route_blocked = true;
            }
        }
    }
}
