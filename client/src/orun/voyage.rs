//! The static chart and E both use the same preview. Only a command
//! stamped with the displayed version can change the expedition.
use super::{CharacterState, Client, ClientGeneral, DewAction, Uuid};
use common_net::msg::orun::voyage::{self, Action, Chart, Kit, Port, Request, Station};
use vek::Vec3;

pub struct VoyageCard {
    pub delta: bool,
    pub clock: &'static str,
    pub warning: bool,
    pub seconds: i64,
    pub next: i64,
    pub flow: i64,
    pub packed: usize,
    pub total: usize,
    pub soil: i64,
    pub east: i32,
    pub north: i32,
    pub route: &'static str,
    pub hint: &'static str,
    pub notes: &'static str,
    action: Option<Action>,
    station: Option<Station>,
}

fn seconds(ms: i64) -> i64 { (ms.max(0) + 999) / 1000 }

impl VoyageCard {
    fn preview(
        chart: &Chart,
        now: i64,
        owner: Uuid,
        host: bool,
        captain_away: bool,
        pos: Vec3<f32>,
        soil: i64,
        pet: Option<Uuid>,
        sneak: bool,
    ) -> Option<Self> {
        let station = chart.at(pos);
        let delta = chart.port == Port::Pelagos;
        if !delta && station.is_none() {
            return None;
        }
        let trip = chart.passage.as_ref();
        let opens = trip.map_or_else(|| chart.window(now).1, |t| t.opens);
        let close = opens + voyage::CONTACT;
        let packet = close + voyage::PACKET;
        let (clock, until) = if now < opens {
            ("orun-sail-soon", opens)
        } else if now < close - voyage::WARNING {
            ("orun-sail-open", close)
        } else if now < close {
            ("orun-sail-last", close)
        } else if now < packet {
            ("orun-sail-gap", packet)
        } else {
            ("orun-sail-packet", now)
        };
        let mut card = Self {
            delta,
            clock,
            warning: now >= close - voyage::WARNING && now < packet,
            seconds: seconds(until - now),
            next: seconds(
                if now < close {
                    opens + voyage::INTERVAL
                } else {
                    chart.window(now).1
                } - now,
            ),
            flow: seconds(chart.latch_until.unwrap_or(now) - now),
            packed: trip.map_or(0, |t| t.crew.iter().filter(|s| s.kit.is_some()).count()),
            total: trip.map_or(0, |t| t.crew.len()),
            soil,
            east: 0,
            north: 0,
            route: if trip.is_some() {
                "orun-sail-seats"
            } else {
                "orun-sail-bearing"
            },
            hint: "orun-sail-wait",
            notes: if chart.filter {
                "orun-sail-filter"
            } else {
                "orun-sail-fare"
            },
            action: None,
            station,
        };
        if delta {
            let rescued = chart.sample.is_some();
            let goal = if rescued {
                Station::Ferry
            } else if chart.flowing(now) {
                Station::Nursery
            } else {
                Station::Latch
            };
            let diff = goal.pos() - pos;
            card.east = diff.x.round() as i32;
            card.north = diff.y.round() as i32;
            card.route = match goal {
                Station::Nursery => "orun-sail-flow",
                Station::Ferry => "orun-sail-safe",
                _ => "orun-sail-dry",
            };
            card.notes = "orun-sail-offset";
            (card.hint, card.action) = match station {
                Some(Station::Latch) if goal == Station::Latch => {
                    ("orun-sail-latch", Some(Action::Latch))
                },
                Some(Station::Nursery) if goal == Station::Nursery => {
                    ("orun-sail-sample", Some(Action::Sample))
                },
                Some(Station::Ferry) if !host && !captain_away => ("orun-sail-captain", None),
                Some(Station::Ferry) if (close..packet).contains(&now) => ("orun-sail-hold", None),
                Some(Station::Ferry) if !rescued => {
                    ("orun-sail-early", sneak.then_some(Action::Return))
                },
                Some(Station::Ferry) => ("orun-sail-return", Some(Action::Return)),
                _ => ("orun-sail-walk", None),
            };
        } else if station == Some(Station::Locker) {
            if !host
                && trip
                    .and_then(|t| t.seat(owner))
                    .is_some_and(|s| s.kit.is_none())
            {
                card.hint = "orun-sail-bank";
                card.action = Some(Action::Pack(Kit::Bank));
            } else {
                card.hint = "orun-sail-locker";
            }
        } else if let Some(t) = trip {
            let seat = t.seat(owner)?;
            if seat.kit.is_none() {
                card.hint = if pet.is_some() {
                    "orun-sail-choice"
                } else {
                    "orun-sail-pot"
                };
                card.action = Some(Action::Pack(if sneak {
                    pet.map_or(Kit::Pot, Kit::Sling)
                } else {
                    Kit::Pot
                }));
                card.notes = if host {
                    "orun-sail-fare"
                } else {
                    "orun-sail-stay"
                };
            } else if host {
                card.notes = "orun-sail-cancel";
                let ready = t.ready() && (opens..close).contains(&now);
                card.hint = if soil < 1 {
                    "orun-sail-dig"
                } else if ready {
                    "orun-sail-depart"
                } else {
                    "orun-sail-ready"
                };
                card.action = if sneak {
                    Some(Action::Cancel)
                } else {
                    (ready && soil >= 1).then_some(Action::Depart)
                };
            } else if seat.kit == Some(Kit::Bank) {
                card.hint = "orun-sail-banked";
            }
        } else if host {
            card.action = Some(Action::Open);
            card.hint = "orun-sail-plan";
        }
        Some(card)
    }
}

impl Client {
    fn passage_preview(&self, sneak: bool) -> Option<VoyageCard> {
        let actor = self.player_list.get(&self.uid()?)?.uuid;
        let pet = self
            .dewgullet()
            .filter(|d| {
                d.owner == Some(actor)
                    && d.action == DewAction::Home
                    && d.pouch == 0
                    && !d.working
                    && d.family.is_none_or(|f| f.egg.is_none())
            })
            .map(|d| d.individual);
        let captain_away = self
            .orun_chart
            .passage
            .as_ref()
            .and_then(|t| t.crew.first())
            .is_some_and(|c| {
                !self
                    .player_list
                    .values()
                    .any(|p| p.uuid == c.keeper && p.is_online && p.character.is_some())
            });
        VoyageCard::preview(
            &self.orun_chart,
            self.orun_pulse()?.ms,
            actor,
            self.orun_is_host,
            captain_away,
            self.position()?,
            self.orun?.fill,
            pet,
            sneak,
        )
    }

    pub fn voyage_card(&self) -> Option<VoyageCard> {
        self.passage_preview(
            self.current::<CharacterState>()
                .is_some_and(|s| s.is_stealthy()),
        )
    }

    pub(super) fn sail_if_near(&mut self, sneak: bool) -> bool {
        let Some(card) = self.passage_preview(sneak) else {
            return false;
        };
        if let Some(action) = card.action
            && let Some(s) = self.orun
        {
            let _ = self.send_msg_err(ClientGeneral::OrunVoyage(Request {
                sequence: self.orun_chart.sequence,
                epoch: s.epoch,
                action,
                package: voyage::package(),
            }));
        }
        card.station.is_some() || card.delta
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use voyage::{Passage, Seat};
    #[test]
    fn consent_and_last_ferry_follow_the_displayed_clock() {
        let who = Uuid::new_v4();
        let pet = Uuid::new_v4();
        let card = |c: &Chart, at, where_: Station, sneak| {
            VoyageCard::preview(c, at, who, true, false, where_.pos(), 1, Some(pet), sneak).unwrap()
        };
        let mut c = Chart::default();
        assert_eq!(
            card(&c, 0, Station::Board, false).action,
            Some(Action::Open)
        );
        c.passage = Some(Passage {
            id: Uuid::new_v4(),
            encounter: 1,
            opens: 1000,
            packages: [[0; 32]; 2],
            crew: vec![Seat {
                keeper: who,
                kit: None,
                cargo: None,
            }],
        });
        assert_eq!(
            card(&c, 0, Station::Board, true).action,
            Some(Action::Pack(Kit::Sling(pet)))
        );
        c.passage.as_mut().unwrap().crew[0].kit = Some(Kit::Pot);
        assert_eq!(card(&c, 999, Station::Board, false).action, None);
        assert_eq!(
            card(&c, 1000, Station::Board, false).action,
            Some(Action::Depart)
        );
        c.port = Port::Pelagos;
        let end = 1000 + voyage::CONTACT;
        assert!(card(&c, end - 1, Station::Ferry, false).warning);
        assert_eq!(card(&c, end - 1, Station::Ferry, false).action, None);
        assert_eq!(card(&c, end, Station::Ferry, true).action, None);
        assert_eq!(
            card(&c, end + voyage::PACKET, Station::Ferry, true).action,
            Some(Action::Return)
        );
    }
}
