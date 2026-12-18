//! A wild Pleatwing shares one bell with visiting couriers. Only the last
//! completed crossing leaves pollen. The gardener chooses when to spend water.
use super::pollen::{Bloom, FLIGHT, Plot, STATIONS, Seed};
use common::{orun::feet, uuid::Uuid};
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub const UNFOLD: u16 = 45;
pub const TRUST: u16 = 210;

pub fn identity(campaign: &str) -> Uuid {
    super::wild::founder(b"wildbound:orun:pleatwing:1\0", campaign, 0)
}

pub fn root(b: Bloom) -> Vec3<f32> {
    feet(Vec3::new(
        match b {
            Bloom::Sun => 110,
            Bloom::Bell => 116,
            Bloom::Wild => 122,
        },
        405,
        24,
    ))
}

pub fn downwind(b: Bloom) -> Vec3<f32> { root(b) - Vec3::unit_y() * 1.25 }

pub fn at(pos: Vec3<f32>) -> Option<Bloom> {
    STATIONS
        .into_iter()
        .find(|b| downwind(*b).distance(pos) <= 0.87)
}

pub fn donor(kind: Seed) -> Bloom {
    match kind {
        Seed::Honey => Bloom::Sun,
        Seed::Marsh => Bloom::Wild,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Task {
    Invite(Seed),
    Reach(Seed),
    Bond(Seed),
    Send(Seed),
    Collect(Seed),
}

impl Task {
    pub fn station(self) -> Bloom {
        match self {
            Self::Collect(_) => Bloom::Bell,
            Self::Invite(k) | Self::Reach(k) | Self::Bond(k) | Self::Send(k) => donor(k),
        }
    }

    pub fn event(self) -> &'static str {
        match self {
            Self::Invite(_) => "invite",
            Self::Reach(_) => "fold",
            Self::Bond(_) => "wing",
            Self::Send(_) => "forage",
            Self::Collect(_) => "cross",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Courier {
    pub id: Uuid,
    pub keeper: Uuid,
    pub first: Seed,
    pub trips: u32,
    pub pollen: Option<Seed>,
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Phase {
    #[default]
    Perched,
    Out(Seed, u8),
    Visit(Seed, u16),
    Return(Seed, u8),
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Grove {
    /// Issuance belongs to the habitat even when the courier has emigrated.
    pub taken: bool,
    pub courier: Option<Courier>,
    pub phase: Phase,
}

impl Grove {
    pub fn visible(self) -> bool { !self.taken || self.courier.is_some() }

    pub fn active(self) -> bool { self.phase != Phase::Perched }

    pub fn valid(self) -> bool {
        self.courier.is_none_or(|c| {
            !c.id.is_nil()
                && !c.keeper.is_nil()
                && (c.pollen.is_none() || (c.trips > 0 && !self.active()))
        }) && (self.visible() || !self.active())
            && match self.phase {
                Phase::Perched => true,
                Phase::Out(_, t) | Phase::Return(_, t) => (1..=FLIGHT).contains(&t),
                Phase::Visit(_, t) => self.courier.is_none() && (1..=TRUST + UNFOLD).contains(&t),
            }
    }

    pub fn individual(self, campaign: &str) -> Uuid {
        self.courier.map_or_else(|| identity(campaign), |c| c.id)
    }

    /// A call is public. Only the hand that meets fully open wings wins.
    /// A settled courier can be sent again, replacing uncollected pollen.
    pub fn apply(
        &mut self,
        action: Task,
        id: Uuid,
        actor: Uuid,
        gardener: bool,
        plot: &mut Plot,
        rows: &mut i16,
    ) -> Option<()> {
        use Phase::*;
        if actor.is_nil() || id.is_nil() || !self.visible() {
            return None;
        }
        self.phase = match (action, self.phase) {
            (Task::Invite(k), Perched) if self.courier.is_none() => Out(k, FLIGHT),
            (Task::Reach(k), Visit(from, t)) if k == from && t > TRUST => Return(k, FLIGHT),
            (Task::Bond(k), Visit(from, t)) if k == from && t <= TRUST && !self.taken => {
                self.taken = true;
                self.courier = Some(Courier {
                    id,
                    keeper: actor,
                    first: k,
                    trips: 0,
                    pollen: None,
                });
                Return(k, FLIGHT)
            },
            (Task::Send(k), Perched) if self.courier?.keeper == actor => {
                self.courier.as_mut()?.pollen = None;
                Out(k, FLIGHT)
            },
            (Task::Collect(k), Perched)
                if gardener
                    && self.courier?.pollen == Some(k)
                    && plot.seed.is_none()
                    && *rows >= k.rows() =>
            {
                self.courier.as_mut()?.pollen = None;
                plot.seed = Some(k);
                *rows -= 1;
                Perched
            },
            _ => return None,
        };
        Some(())
    }

    /// Return an event at every landing, including missed encounters.
    pub fn tick(&mut self) -> Option<&'static str> {
        use Phase::*;
        let mut event = None;
        self.phase = match self.phase {
            Perched => return None,
            Out(k, t) if t > 1 => Out(k, t - 1),
            Out(k, _) => {
                event = Some("alight");
                if self.courier.is_some() {
                    Return(k, FLIGHT)
                } else {
                    Visit(k, TRUST + UNFOLD)
                }
            },
            Visit(k, t) if t > 1 => Visit(k, t - 1),
            Visit(k, _) => Return(k, FLIGHT),
            Return(k, t) if t > 1 => Return(k, t - 1),
            Return(k, _) => {
                event = Some("flutter");
                if let Some(c) = &mut self.courier {
                    c.pollen = Some(k);
                    c.trips = c.trips.saturating_add(1);
                }
                Perched
            },
        };
        event
    }
}

#[cfg(test)]
mod tests {
    use super::{Phase::*, Seed::*, Task::*, *};

    #[test]
    fn the_invitation_expires_and_each_flight_replaces_only_one_load() {
        let mut g = Grove::default();
        let mut plot = Plot {
            crop: Some((Honey, 2)),
            last: Some(Bloom::Sun),
            ..Plot::default()
        };
        let mut rows = 2;
        let id = identity("first");
        let keeper = Uuid::new_v4();
        let visitor = Uuid::new_v4();
        let act = |g: &mut Grove, task, actor, plot: &mut Plot, rows: &mut i16| {
            g.apply(task, id, actor, actor == visitor, plot, rows)
        };
        act(&mut g, Invite(Marsh), keeper, &mut plot, &mut rows).unwrap();
        for _ in 0..(u16::from(FLIGHT) * 2 + UNFOLD + TRUST) {
            assert!(g.valid());
            g.tick();
        }
        assert_eq!(g, Grove::default());
        assert_eq!(act(&mut g, Bond(Marsh), keeper, &mut plot, &mut rows), None);
        g.phase = Visit(Marsh, 1);
        assert_eq!(act(&mut g, Bond(Honey), keeper, &mut plot, &mut rows), None);
        act(&mut g, Bond(Marsh), keeper, &mut plot, &mut rows).unwrap();
        for _ in 0..FLIGHT {
            g.tick();
        }
        act(&mut g, Send(Honey), keeper, &mut plot, &mut rows).unwrap();
        for _ in 0..FLIGHT * 2 {
            assert!(g.valid());
            assert_eq!(
                act(&mut g, Collect(Marsh), visitor, &mut plot, &mut rows),
                None
            );
            g.tick();
        }
        plot.seed = Some(Marsh);
        assert_eq!(
            act(&mut g, Collect(Honey), visitor, &mut plot, &mut rows),
            None
        );
        plot.seed = None;
        rows = 1;
        assert_eq!(
            act(&mut g, Collect(Honey), visitor, &mut plot, &mut rows),
            None
        );
        rows = 2;
        act(&mut g, Collect(Honey), visitor, &mut plot, &mut rows).unwrap();
        assert_eq!(plot.seed, Some(Honey));
        assert_eq!(plot.crop, Some((Honey, 2)));
        assert_eq!(plot.last, Some(Bloom::Sun));
        assert_eq!(rows, 1);
        assert!(g.courier.unwrap().pollen.is_none());
        assert_eq!(g.courier.unwrap().first, Marsh);
        assert_eq!(g.courier.unwrap().trips, 2);
    }
}
