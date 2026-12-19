//! A false trail lasts in range beats. Its origin stays put even when the
//! animal leaves, the keeper logs out or the sector changes servers.
use super::*;

const SCENT: u64 = 8;
const RECOVERY: u64 = 32;
const RESCUE: u64 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Chase {
    Sniff { at: Point, prey: u32, until: u64 },
    Repelled { until: u64 },
    Saved { by: Uuid, until: u64 },
}

impl Chase {
    fn until(self) -> u64 {
        match self {
            Self::Sniff { until, .. } | Self::Repelled { until } | Self::Saved { until, .. } => {
                until
            },
        }
    }
}

impl Animal {
    pub fn scent(&self) -> Option<Point> {
        match self.chase {
            Some(Chase::Sniff { at, .. }) => Some(at),
            _ => None,
        }
    }

    pub fn rescuer(&self) -> Option<Uuid> {
        match self.chase {
            Some(Chase::Saved { by, .. }) => Some(by),
            _ => None,
        }
    }

    pub(super) fn fresh_trail(&self, prey_id: u32, beat: u64) -> Option<Point> {
        match self.chase {
            Some(Chase::Sniff { at, prey, until }) if prey == prey_id && until == beat + SCENT => {
                Some(at)
            },
            _ => None,
        }
    }

    pub(super) fn diverted(&self) -> bool { self.guild.hunter && self.chase.is_some() }

    pub(super) fn valid_chase(&self, beat: u64) -> bool {
        let carrier = self.guild.body == Species::Moltbag && !self.guild.hunter;
        (self.molt_ready == 0 || (carrier && self.molt_ready <= beat.saturating_add(RECOVERY)))
            && self.chase.is_none_or(|c| {
                self.keeper.is_none()
                    && c.until() > beat
                    && match c {
                        Chase::Sniff { at, prey, until } => {
                            self.guild.hunter
                                && prey != 0
                                && prey != self.id
                                && at.into_array().into_iter().all(f32::is_finite)
                                && until - beat <= SCENT
                        },
                        Chase::Repelled { until } => self.guild.hunter && until - beat <= RESCUE,
                        Chase::Saved { by, until } => {
                            carrier && !by.is_nil() && until - beat <= RESCUE
                        },
                    }
            })
    }
}

impl Herd {
    /// Select one visible adult per visitor. A rescue takes precedence over a
    /// nearer grazer, and nobody can poach the rescuer's short opportunity.
    pub(super) fn focus(live: &[Animal], survey: &Survey, claimed: &[Uuid]) -> Vec<(u32, Uuid)> {
        survey
            .visitors
            .iter()
            .filter(|v| v.quiet && !claimed.contains(&v.id))
            .filter_map(|v| {
                live.iter()
                    .filter(|a| {
                        !a.young()
                            && a.keeper.is_none()
                            && !a.diverted()
                            && a.health > 0.5
                            && (a.hunger < 90 || a.rescuer().is_some())
                            && a.rescuer().is_none_or(|id| id == v.id)
                            && a.near(v.at, 5.)
                            && !survey.obscured.contains(&(a.id, v.id))
                            && survey.seen.iter().any(|s| s.id == a.id)
                            && !survey.strikes.contains(&(a.id, v.id))
                    })
                    .min_by_key(|a| {
                        (
                            a.rescuer().is_none(),
                            (a.at.distance_squared(v.at) * 100.) as u32,
                            a.id,
                        )
                    })
                    .map(|a| (a.id, v.id))
            })
            .collect()
    }

    pub(super) fn resolve_chases(&mut self, survey: &Survey) {
        let seen = |id| survey.seen.iter().find(|s| s.id == id);
        for a in &mut self.animals {
            if a.chase.is_some_and(|c| c.until() <= self.beat)
                || (a.rescuer().is_some() && seen(a.id).is_some_and(|s| s.health < a.health))
            {
                a.chase = None;
                a.approach = None;
            }
        }
        for i in 0..self.animals.len() {
            let hunter = &self.animals[i];
            if !hunter.guild.hunter || hunter.keeper.is_some() {
                continue;
            }
            let prey = match (hunter.goal, hunter.chase) {
                (Goal::Stalk(id), None) | (_, Some(Chase::Sniff { prey: id, .. })) => id,
                _ => continue,
            };
            let (Some(h), Some(p)) = (seen(hunter.id), seen(prey)) else {
                continue;
            };
            let Some(target) = self.animals.iter().position(|a| a.id == prey) else {
                continue;
            };
            let victim = &self.animals[target];
            if p.health <= 0. || victim.keeper.is_some() || h.at.distance(p.at) > 22. {
                continue;
            }
            // Only a fresh, attributed hit during a real pursuit counts. A
            // stale last_change or a spectator standing nearby earns nothing.
            if victim.guild.body == Species::Moltbag
                && !victim.young()
                && p.health >= victim.health
                && h.health < hunter.health
                && let Some(&(_, by)) = survey.strikes.iter().find(|(id, _)| *id == hunter.id)
                && survey
                    .visitors
                    .iter()
                    .any(|v| v.id == by && v.at.distance(h.at) <= 16.)
                && !survey.strikes.contains(&(prey, by))
            {
                let until = self.beat + RESCUE;
                self.animals[i].chase = Some(Chase::Repelled { until });
                if !self.animals.iter().any(|a| a.keeper == Some(by)) {
                    self.animals[target].chase = Some(Chase::Saved { by, until });
                    self.animals[target].approach = None;
                }
                continue;
            }
            if h.health <= 0. || hunter.diverted() {
                continue;
            }
            // A wild animal sheds for itself. A bonded one covers other prey
            // only while its keeper is present. Both need a real fork.
            let Some((carrier, at)) = self.animals.iter().enumerate().find_map(|(j, a)| {
                if a.guild.body != Species::Moltbag || a.young() || a.molt_ready > self.beat {
                    return None;
                }
                let s = seen(a.id)?;
                if s.health <= 0. || s.at.distance(h.at) > 13. || s.at.distance(p.at) > 9. {
                    return None;
                }
                if a.id != prey
                    && !a.keeper.is_some_and(|id| {
                        survey
                            .visitors
                            .iter()
                            .any(|v| v.id == id && v.at.distance(s.at) <= 12.)
                    })
                {
                    return None;
                }
                let exits = || {
                    self.beds
                        .iter()
                        .filter(|b| survey.steps(a.id, b.at).is_some())
                };
                if exits().nth(1).is_none()
                    || !exits().any(|b| survey.steps(hunter.id, b.at).is_some())
                    || !exits().any(|b| b.at.distance(s.at) > 3.)
                {
                    return None;
                }
                Some((j, s.at))
            }) else {
                continue;
            };
            self.animals[carrier].molt_ready = self.beat + RECOVERY;
            self.animals[i].chase = Some(Chase::Sniff {
                at,
                prey,
                until: self.beat + SCENT,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pursuit() -> (Herd, Survey) {
        let (mut herd, mut survey) = super::super::tests::start();
        herd.animals[0].guild.body = Species::Moltbag;
        herd.animals[3].hunger = 70;
        survey.seen[3].at = -Point::unit_x() * 4.;
        survey.trace(|a, b| Some(a.distance(b).ceil() as u16));
        herd.advance(&survey);
        assert_eq!(herd.animals[3].goal, Goal::Stalk(1));
        (herd, survey)
    }

    #[test]
    fn only_a_connected_fork_diverts_a_pursuit_and_the_skin_stays_behind() {
        let (mut herd, mut f) = pursuit();
        let mut trapped = herd.clone();
        let mut closed = f.clone();
        closed
            .walks
            .retain(|&(id, at, _)| id != 1 || at == Point::zero());
        trapped.advance(&closed);
        assert_eq!(trapped.animals[3].goal, Goal::Stalk(1));
        assert_eq!(trapped.animals[0].molt_ready, 0);
        herd.advance(&f);
        let at = f.seen[0].at;
        assert_eq!(herd.animals[3].scent(), Some(at));
        assert!(matches!(herd.animals[0].goal, Goal::Flee(to) if to != at));
        let encoded = rmp_serde::to_vec_named(&herd).unwrap();
        let mut herd: Herd = rmp_serde::from_slice(&encoded).unwrap();
        f.seen[0].at.x -= 1.;
        for _ in 1..SCENT {
            herd.advance(&f);
            assert_eq!(herd.animals[3].goal, Goal::Migrate(at));
            assert!(herd.valid());
        }
        for _ in 0..3 {
            herd.advance(&f);
            assert_eq!(herd.animals[3].goal, Goal::Stalk(1));
            assert_eq!(herd.animals[3].scent(), None);
        }
        assert_eq!((herd.hunts, herd.losses), (0, 0));
    }

    #[test]
    fn an_intervention_survives_a_rival_and_the_bonded_animal_can_cover_another() {
        let (mut herd, mut f) = pursuit();
        herd.advance(&f);
        let by = f.visitors[0].id;
        let mut rival = f.visitors[0];
        rival.id = Uuid::from_u128(1);
        rival.at = f.seen[0].at;
        rival.quiet = true;
        f.visitors[0].at = -Point::unit_x() * 4.;
        f.visitors.push(rival);
        f.strikes.push((4, by));
        f.seen[3].health = 0.75;
        herd.advance(&f);
        assert_eq!(herd.animals[0].rescuer(), Some(by));
        assert!(herd.animals[0].approach.is_none());
        assert_eq!(herd.animals[3].scent(), None);
        f.visitors[0].quiet = true;
        f.obscured.push((1, by));
        herd.advance(&f);
        assert!(herd.animals[0].approach.is_none());
        f.obscured.clear();
        for _ in 0..2 {
            herd.advance(&f);
        }
        assert_eq!(herd.animals[0].keeper, Some(by));
        assert_eq!(herd.animals[0].goal, Goal::Follow(by));
        assert!(herd.valid());
        f.strikes.clear();
        f.visitors.truncate(1);
        f.visitors[0].at.x = 50.;
        while herd.beat < herd.animals[0].molt_ready {
            herd.advance(&f);
        }
        assert!(matches!(herd.animals[3].goal, Goal::Stalk(2 | 3)));
        f.visitors[0].at = f.seen[0].at;
        herd.advance(&f);
        assert_eq!(herd.animals[3].scent(), Some(f.seen[0].at));
        assert_eq!(herd.animals[0].keeper, Some(by));
        assert!(herd.valid());
    }

    #[test]
    fn collateral_damage_stale_hits_and_faraway_attackers_do_not_buy_trust() {
        for mode in 0..5 {
            let (mut herd, mut f) = pursuit();
            let by = f.visitors[0].id;
            f.visitors[0].at = -Point::unit_x() * 6.;
            f.strikes.push((4, by));
            f.seen[3].health = 0.75;
            match mode {
                0 => f.seen[0].health = 0.9,
                1 => f.seen[3].health = 1.,
                2 => f.visitors[0].at.x = 40.,
                3 => f.strikes.clear(),
                _ => herd.animals[3].goal = Goal::Linger,
            }
            herd.advance(&f);
            assert!(herd.animals[0].rescuer().is_none());
        }
    }
}
