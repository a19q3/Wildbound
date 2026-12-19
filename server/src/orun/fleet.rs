//! Listed worlds keep the contact clock and discoveries at home. Only
//! the physical worksite and the people who opted in follow a sailing.
use common::uuid::Uuid;
use common_net::msg::orun::{
    Berth, SailingBoard,
    voyage::{Chart, Kit, Passage, Port, Site},
};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

pub(super) type Dispatch = (Chart, Fleet);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Sailing {
    pub sequence: i64,
    pub trip: Passage,
    pub away: bool,
    latch_until: Option<i64>,
    sample: Option<Uuid>,
    relay: Option<common_net::msg::orun::voyage::relay::Relay>,
    site: Site,
}

impl Sailing {
    fn includes(&self, actor: Uuid) -> bool {
        self.trip
            .seat(actor)
            .is_some_and(|s| s.kit != Some(Kit::Bank))
    }

    fn view(&self, home: &Chart) -> Chart {
        Chart {
            sequence: self.sequence,
            port: if self.away {
                self.trip.destination()
            } else {
                Port::Orun
            },
            passage: Some(self.trip.clone()),
            sample: self.sample,
            relay: self.relay.clone(),
            latch_until: self.latch_until,
            site: self.site,
            ..home.clone()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Fleet {
    pub listed: bool,
    pub boats: Vec<Sailing>,
}

impl Fleet {
    pub fn boat(&self, coast: Port) -> Option<&Sailing> {
        self.boats.iter().find(|b| b.trip.destination() == coast)
    }

    pub fn ticket(&self, actor: Uuid) -> Option<&Sailing> {
        self.boats.iter().find(|b| b.includes(actor))
    }

    // Never put the whole population on the voyage queue. Joining needs
    // the captain's presence even before the caller has a seat.
    pub fn present(
        &self,
        actor: Uuid,
        action: common_net::msg::orun::voyage::Action,
        online: &[Uuid],
    ) -> Vec<Uuid> {
        use common_net::msg::orun::voyage::Action;
        if !self.listed {
            return online.to_vec();
        }
        let boat = match action {
            Action::Open => self.boat(Port::Pelagos),
            Action::OpenMordane => self.boat(Port::Mordane),
            _ => self.ticket(actor),
        };
        online
            .iter()
            .copied()
            .filter(|id| *id == actor || boat.is_some_and(|b| b.includes(*id)))
            .collect()
    }

    pub fn position(&self, home: &Chart, actor: Uuid) -> (Port, usize) {
        if let Some(b) = self.ticket(actor).filter(|b| b.away) {
            return (
                b.trip.destination(),
                b.trip.crew.iter().position(|s| s.keeper == actor).unwrap(),
            );
        }
        (home.port, home.index(actor).unwrap_or(0))
    }

    pub fn live(&self, home: &Chart, port: Port) -> bool {
        home.port == port || self.boat(port).is_some_and(|b| b.away)
    }

    pub fn view<'a>(&self, home: &'a Chart, actor: Uuid) -> Cow<'a, Chart> {
        self.ticket(actor)
            .map_or(Cow::Borrowed(home), |b| Cow::Owned(b.view(home)))
    }

    pub fn coast<'a>(&self, home: &'a Chart, port: Port) -> Cow<'a, Chart> {
        self.boat(port)
            .map_or(Cow::Borrowed(home), |b| Cow::Owned(b.view(home)))
    }

    pub fn carrier_away(&self) -> bool {
        self.boats.iter().any(|b| b.away && b.trip.pet().is_some())
    }

    pub fn board(&self) -> Option<SailingBoard> {
        let berth = |port| match self.boat(port) {
            None => Berth::Open,
            Some(b) if b.away => Berth::Away,
            Some(b) if b.trip.crew.len() >= 4 => Berth::Full,
            Some(_) => Berth::Recruiting,
        };
        self.listed.then(|| SailingBoard {
            pelagos: berth(Port::Pelagos),
            mordane: berth(Port::Mordane),
            carrier_away: self.carrier_away(),
        })
    }

    // Called on a private copy inside the transaction. The home chart
    // never acquires the expedition's position, equipment or deck.
    pub fn split(&mut self, chart: &mut Chart, coast: Port, sequence: i64) {
        self.boats.retain(|b| b.trip.destination() != coast);
        if let Some(trip) = chart.passage.take() {
            self.boats.push(Sailing {
                sequence,
                trip,
                away: chart.port != Port::Orun,
                latch_until: chart.latch_until.take(),
                sample: chart.sample.take(),
                relay: chart.relay.take(),
                site: std::mem::take(&mut chart.site),
            });
        }
        chart.port = Port::Orun;
    }
}
