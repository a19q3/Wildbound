//! One tracked group on a generated juvenile. Keep its mutable record out
//! of the birth archive. The room's existing six slots and three-beat rule
//! are shared with the Pump House exercise.
use super::{Colony, FOUNDERS, Supply};
use serde::{Deserialize, Serialize};
use std::io;
use world::sim::ancient::drainage::habitat::{Cell, Habitat, Link, Pulse, Seam, Spring, Stock};

fn invalid(s: &'static str) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, s) }

/// Committed conditions during the following interval of active time.
/// A cut is a closed 32 m crossing. It can sometimes be bypassed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conditions {
    pub sealed: Option<Seam>,
    pub cut: Option<Cell>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Migration {
    survey: [u8; 32],
    corridor: Link,
    conditions: Conditions,
    colony: Colony,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Observation {
    pub conditions: Conditions,
    pub colony: Colony,
    pub supply: [Stock; 2],
    pub capacity: [u8; 2],
    pub path: Option<Vec<Cell>>,
    // A single steady rain pulse, not cumulative production.
    pub rain: u64,
    pub drawn: u64,
    pub sea: u64,
}

fn limits(stock: [Stock; 2], route: bool) -> Supply {
    Supply {
        wet: stock.map(|s| s.wet),
        forage: stock.map(|s| s.forage),
        shelter: stock.map(|s| s.shelter),
        route,
    }
}

/// Habitat measurements use the same limiting resource as live RTSim.
pub fn capacity(pulse: &Pulse, bank: Spring) -> Option<u8> {
    let stock = *pulse.stock.get(&bank)?;
    Some(limits([stock; 2], true).capacity(0))
}

impl Migration {
    /// Select a wet, connected pair with independent joints. Prefer a
    /// passage between catchments and break ties by ordered spring ids.
    pub fn choose(h: &Habitat) -> io::Result<Option<Self>> {
        let rain = h.pulse(None, None)?;
        let mut choices = h
            .corridors()
            .values()
            .filter(|link| {
                let [a, b] = link.id.0;
                h.patches()[&a].seam != h.patches()[&b].seam
                    && [a, b]
                        .into_iter()
                        .all(|p| capacity(&rain, p) == Some(FOUNDERS.count_ones() as u8))
            })
            .collect::<Vec<_>>();
        choices.sort_by_key(|edge| {
            let [a, b] = edge.id.0;
            (
                h.patches()[&a].basin == h.patches()[&b].basin,
                std::cmp::Reverse(edge.path.len()),
                edge.id,
            )
        });
        let Some(link) = choices.first() else {
            return Ok(None);
        };
        Ok(Some(Self {
            survey: h.digest(),
            corridor: link.id,
            conditions: Conditions::default(),
            colony: Colony::new(0),
        }))
    }

    pub fn link(&self) -> Link { self.corridor }

    pub fn observe(&self, h: &Habitat) -> io::Result<Observation> {
        if self.survey != h.digest()
            || !self.colony.valid()
            || self.colony.cursor > self.colony.beat / 3
            || self
                .colony
                .flight
                .is_some_and(|f| f.due > self.colony.beat.saturating_add(super::TRAVEL))
            || !h.corridors().contains_key(&self.corridor)
            || self
                .conditions
                .cut
                .is_some_and(|i| !h.corridors()[&self.corridor].path.contains(&i))
        {
            return Err(invalid("different migration record or invalid cut"));
        }
        let path = h.path(self.corridor, self.conditions.cut);
        let pulse = h.pulse(self.conditions.sealed, None)?;
        let supply = self.corridor.0.map(|key| pulse.stock[&key]);
        let s = limits(supply, path.is_some());
        Ok(Observation {
            conditions: self.conditions,
            colony: self.colony,
            supply,
            capacity: [s.capacity(0), s.capacity(1)],
            path,
            rain: pulse.rain,
            drawn: pulse.drawn,
            sea: pulse.sea,
        })
    }

    /// Advance only between successive committed changes. A resumed
    /// in-flight group holds its original destination reservation.
    pub fn advance(
        &mut self,
        h: &Habitat,
        expected: i64,
        until: i64,
        conditions: Conditions,
    ) -> io::Result<Observation> {
        if expected != self.colony.beat || until <= expected || until > i64::MAX - 6 {
            return Err(invalid("stale or invalid migration interval"));
        }
        let mut next = *self;
        next.conditions = conditions;
        let mut report = next.observe(h)?;
        next.colony
            .advance(until, limits(report.supply, report.path.is_some()));
        if !next.colony.valid() {
            return Err(invalid("invalid migration balance"));
        }
        *self = next;
        report.colony = next.colony;
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::sim::ancient::family::Specimen;

    #[test]
    fn due_group_belongs_to_one_birth() {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(8)
            .build()
            .unwrap();
        let birth = |n| {
            let dir = std::env::temp_dir()
                .join(format!("wildbound-passage-{:016x}", rand::random::<u64>()));
            let body = Specimen::Orun.cross(Specimen::Iria, n).unwrap();
            let (h, _) = Habitat::birth(body, &pool, &dir).unwrap();
            std::fs::remove_dir_all(dir).unwrap();
            h
        };
        let h = birth(0);
        let sibling = birth(1);
        let mut m = Migration::choose(&h).unwrap().unwrap();
        let [a, b] = m.link().0.map(|k| &h.patches()[&k]);
        let mut condition = Conditions {
            sealed: Some(a.seam),
            cut: None,
        };
        let departure = m.advance(&h, 0, 9, condition).unwrap();
        let held = departure.colony.flight.unwrap();
        assert_eq!(
            (held.slots.count_ones(), held.destination, held.due),
            (2, 1, 12)
        );
        condition.cut = Some(b.bank);
        let closure = m.advance(&h, 9, 12, condition).unwrap();
        assert_eq!(closure.colony.flight, Some(held));
        assert!(closure.path.is_none());
        let mut loaded: Migration =
            rmp_serde::from_slice(&rmp_serde::to_vec_named(&m).unwrap()).unwrap();
        assert_eq!(loaded.observe(&h).unwrap(), closure);
        condition.cut = None;
        assert!(loaded.advance(&sibling, 12, 15, condition).is_err());
        assert!(loaded.advance(&h, 9, 15, condition).is_err());
        assert!(
            loaded
                .advance(&h, 12, 15, Conditions {
                    cut: Some(0),
                    ..condition
                })
                .is_err()
        );
        assert_eq!(loaded, m);
        let arrival = loaded.advance(&h, 12, 15, condition).unwrap();
        assert_eq!(arrival.colony.residents[1], held.slots);
        assert_eq!(arrival.colony.cursor, held.event + 1);
        let refuge = loaded.advance(&h, 15, 39, condition).unwrap();
        assert_eq!(refuge.colony.residents, [0, FOUNDERS]);
        condition.sealed = Some(b.seam);
        let delay = loaded.advance(&h, 39, 56, condition).unwrap();
        assert_eq!(delay.colony.residents, [0, FOUNDERS]);
        let returned = loaded.advance(&h, 56, 102, condition).unwrap();
        assert_eq!(returned.colony.residents, [FOUNDERS, 0]);
        assert_eq!(returned.colony.cursor, 12);
        assert!(returned.colony.flight.is_none());
    }
}
