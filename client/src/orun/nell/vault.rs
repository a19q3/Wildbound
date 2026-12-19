//! The tool marks belong to the scenery. A rubbing is private, has no
//! authority over combat or travel, and never changes a shared world.
use super::{Client, Margin, Port, Uuid, Vec3};
use crate::orun::{OrunStatus, PresenceKind};
use common::orun::{
    feet,
    vault::{CREST, GATE, HOLLOW, NURSERY},
};
use std::time::{Duration, Instant};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    Gate,
    Hammer,
    Prints,
    Rim,
}
use Mark::*;

pub const MARKS: [Mark; 4] = [Gate, Hammer, Prints, Rim];

impl Mark {
    pub fn name(self) -> &'static str {
        match self {
            Gate => "gate",
            Hammer => "hammer",
            Prints => "prints",
            Rim => "rim",
        }
    }

    fn at(self) -> Vec3<f32> {
        feet(match self {
            Gate => GATE,
            Hammer => HOLLOW,
            Prints => NURSERY,
            Rim => CREST,
        })
    }

    fn near(pos: Vec3<f32>) -> Option<Self> {
        MARKS.into_iter().find(|m| {
            let d = pos - m.at();
            d.z.abs() <= 3. && d.xy().magnitude_squared() <= 7. * 7.
        })
    }
}

pub(super) struct Visit {
    player: Uuid,
    mark: Mark,
    since: Instant,
    last: Instant,
}

pub struct Reading {
    pub mark: Mark,
    pub count: u32,
    pub next: Option<Mark>,
}

impl Margin {
    fn trace(&mut self, spot: Option<(Uuid, Vec3<f32>)>, now: Instant) -> bool {
        let Some((player, pos)) = spot else {
            self.visit = None;
            return false;
        };
        let Some(mark) = Mark::near(pos) else {
            if self.visit.as_ref().is_some_and(|v| {
                v.player != player || now.duration_since(v.last) >= Duration::from_secs(6)
            }) {
                self.visit = None;
            }
            return false;
        };
        if let Some(v) = &mut self.visit
            && v.player == player
            && v.mark == mark
            && now.duration_since(v.last) <= Duration::from_millis(350)
        {
            v.last = now;
            if now.duration_since(v.since) >= Duration::from_millis(600) {
                let ink = self.vault.entry(player).or_default();
                let before = *ink;
                *ink |= 1 << mark as u8;
                return before != *ink;
            }
        } else {
            self.visit = Some(Visit {
                player,
                mark,
                since: now,
                last: now,
            });
        }
        false
    }

    fn reading(&self) -> Option<Reading> {
        let visit = self.visit.as_ref()?;
        let ink = *self.vault.get(&visit.player)?;
        let has = |m: Mark| ink & (1 << m as u8) != 0;
        if !has(visit.mark) {
            return None;
        }
        let next = MARKS.into_iter().find(|&m| !has(m));
        Some(Reading {
            mark: visit.mark,
            count: ink.count_ones(),
            next,
        })
    }
}

impl Client {
    pub(in crate::orun) fn tick_vault(&mut self, now: Instant) {
        let spot = if self.orun.is_some()
            && self.orun_chart.port == Port::Orun
            && self.orun_status == OrunStatus::Active
            && matches!(self.presence, Some(PresenceKind::Character(_)))
        {
            self.crew_player().zip(self.position())
        } else {
            None
        };
        if let Some(j) = &mut self.orun_journal
            && j.margin.trace(spot, now)
            && let Err(err) = j.margin.save(&j.path)
        {
            tracing::warn!(?err, "Could not save a Sunvault rubbing");
        }
    }

    pub fn vault_rubbings(&self) -> [bool; 4] {
        let ink = self
            .crew_player()
            .and_then(|id| self.orun_journal.as_ref()?.margin.vault.get(&id))
            .copied()
            .unwrap_or_default();
        MARKS.map(|mark| ink & (1 << mark as u8) != 0)
    }

    pub fn vault_reading(&self) -> Option<Reading> { self.orun_journal.as_ref()?.margin.reading() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floors_do_not_bleed_and_a_keeper_can_start_at_the_far_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("private.pending");
        let mut margin = Margin::load(&path);
        let mut now = Instant::now();
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        assert_eq!(Mark::near(Hammer.at() + Vec3::unit_z() * 12.), None);
        assert!(!margin.trace(Some((a, Gate.at())), now));
        now += Duration::from_secs(1);
        assert!(!margin.trace(Some((a, Gate.at())), now));
        assert!(margin.reading().is_none());
        for (i, mark) in [Prints, Rim, Hammer, Gate].into_iter().enumerate() {
            for t in 0..=4 {
                now += Duration::from_millis(200);
                assert_eq!(margin.trace(Some((a, mark.at())), now), t == 3);
            }
            let r = margin.reading().unwrap();
            assert_eq!(r.mark, mark);
            assert_eq!(r.count, 1 + i as u32);
            assert_eq!(r.next.is_none(), i == 3);
            margin.save(&path).unwrap();
            margin = Margin::load(&path);
            assert!(margin.reading().is_none());
        }
        assert!(!margin.trace(Some((b, Rim.at())), now));
        assert!(margin.reading().is_none());
        assert!(!margin.trace(Some((a, Hammer.at())), now));
        assert_eq!(margin.reading().unwrap().count, 4);
        margin.trace(
            Some((a, Hammer.at() + Vec3::unit_x() * 10.)),
            now + Duration::from_secs(7),
        );
        assert!(margin.reading().is_none());
        margin.trace(Some((a, Gate.at())), now + Duration::from_secs(8));
        margin.trace(None, now + Duration::from_secs(8));
        assert!(margin.reading().is_none());
    }
}
