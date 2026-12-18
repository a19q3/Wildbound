//! Personal chart overlays on public observations. An overlay is never a
//! voyage invitation and is deliberately outside the expedition writer.
use super::{
    Client,
    pump::{Pulse, survey::WATCH},
};
use common_net::msg::orun::voyage::{self, Chart, Port};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trace {
    #[default]
    Nell,
    Ring,
    Wake,
    LastWatch,
    Stair,
}

impl Trace {
    pub fn time(self, p: Pulse) -> Option<i64> {
        match self {
            Self::Nell => None,
            Self::Ring => p.survey.sight_ms,
            Self::Stair => p
                .joint
                .step
                .last
                .filter(|w| w.crest <= p.beat())
                .map(|w| w.crest * super::pump::BEAT_MS),
            Self::Wake => p.survey.wake.map(|w| w.ms),
            Self::LastWatch => (p.ms >= WATCH).then(|| p.ms - WATCH),
        }
    }

    pub fn next(self, p: Pulse) -> Self {
        use Trace::*;
        [Nell, Ring, Wake, LastWatch, Stair]
            .into_iter()
            .skip_while(|&tr| tr != self)
            .skip(1)
            .find(|&tr| tr.time(p).is_some())
            .unwrap_or(Nell)
    }
}

/// Keep live and historical times separate. A late packet refers to the
/// old manifest even when the next direct crossing is already open.
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub number: i64,
    pub opens: i64,
    pub closes: i64,
    pub packet: i64,
    pub label: &'static str,
    pub warning: bool,
    pub seconds: i64,
    pub next: i64,
}

impl Contact {
    pub fn from_chart(chart: &Chart, now: i64) -> Self {
        let (number, opens) = chart
            .passage
            .as_ref()
            .map_or_else(|| chart.window(now), |t| (t.encounter, t.opens));
        let closes = opens + voyage::CONTACT;
        let packet = closes + voyage::PACKET;
        let (label, until) = if now < opens {
            ("orun-sail-soon", opens)
        } else if now < closes - voyage::WARNING {
            ("orun-sail-open", closes)
        } else if now < closes {
            ("orun-sail-last", closes)
        } else if now < packet {
            ("orun-sail-gap", packet)
        } else {
            ("orun-sail-packet", now)
        };
        let next = if now < closes {
            opens + voyage::INTERVAL
        } else {
            chart.window(now).1
        };
        let seconds = |at: i64| ((at - now).max(0) + 999) / 1000;
        Self {
            number,
            opens,
            closes,
            packet,
            label,
            warning: now >= closes - voyage::WARNING && now < packet,
            seconds: seconds(until),
            next: seconds(next),
        }
    }

    /// This is a direction only. Never infer a new permission or reserve
    /// cargo from a local pin. Leave enough time to walk back to the boat.
    pub fn target(&self, chart: &Chart, now: i64, fitted: bool) -> (&'static str, voyage::Station) {
        use voyage::{Jaw, Station::*, furnace::Face};
        let working = fitted && (self.opens..self.closes - voyage::WARNING).contains(&now);
        match chart.port {
            Port::Orun => ("orun-vane-rail", Board),
            Port::Mordane if working => match chart.face() {
                Face::Crust => ("orun-vane-whistle", Whistle),
                Face::Split => ("orun-vane-vent", Vent),
                Face::Cut(_) => ("orun-vane-pier", Jetty),
            },
            Port::Pelagos if working && chart.sample.is_none() => match chart.jaw(now) {
                Some(Jaw::Filtering) => ("orun-vane-flats", Salt),
                _ if chart.flowing(now) => ("orun-vane-beds", Nursery),
                _ => ("orun-vane-latch", Latch),
            },
            Port::Pelagos => ("orun-vane-pier", Ferry),
            Port::Mordane => ("orun-vane-pier", Jetty),
        }
    }

    pub fn tide(&self, chart: &Chart) -> &'static str {
        if chart.high_tide(self.number) {
            if chart.fish_run(self.number) {
                "orun-vane-shoal"
            } else {
                "orun-vane-flood"
            }
        } else if chart.ebb(self.number) {
            "orun-vane-ebb"
        } else {
            "orun-vane-dry"
        }
    }

    pub fn clock(&self, chart: &Chart, now: i64) -> &'static str {
        if chart.first.is_none() && chart.passage.is_none() {
            "orun-vane-idle"
        } else if chart.port == Port::Orun && chart.passage.is_some() && now >= self.closes {
            "orun-vane-expired"
        } else {
            self.label
        }
    }
}

impl Client {
    pub fn sighting_vane(&self) -> bool {
        self.keeper_stamp()
            .map(|s| s.request)
            .or_else(|| self.crew_player())
            .is_some_and(|key| {
                self.orun_journal
                    .as_ref()
                    .is_some_and(|j| j.margin.vanes.contains(&key))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common_net::msg::orun::pump::survey::Wake as ReturnWake;

    #[test]
    fn the_viewer_cycles_only_through_dated_evidence() {
        let mut p = Pulse {
            sight: Some(22),
            ..Default::default()
        };
        use Trace::*;
        assert_eq!(Nell.next(p), Nell);
        p.survey.wake = Some(ReturnWake {
            ms: 3000,
            revision: 35,
            from: Port::Mordane,
            encounter: 1,
        });
        assert_eq!(Nell.next(p), Wake);
        assert_eq!(Wake.next(p), Nell);
        p.survey.sight_ms = Some(0);
        p.ms = WATCH + 250;
        assert_eq!(Nell.next(p), Ring);
        assert_eq!(Ring.next(p), Wake);
        assert_eq!(Wake.next(p), LastWatch);
        assert_eq!(LastWatch.time(p), Some(250));
        assert_eq!(LastWatch.next(p), Nell);
        let crest = p.beat() / 3 * 3 + 5;
        p.joint.step.last = Some(common::orun::step::Wait {
            crest,
            direction: common::orun::step::Direction::East,
            early: true,
            crossed: false,
        });
        // An expected wait has no footprint until the actual missing splash.
        assert_eq!(LastWatch.next(p), Nell);
        p.ms = crest * common::orun::BEAT_MS + 1500;
        assert_eq!(LastWatch.next(p), Stair);
        assert_eq!(Stair.time(p), Some(p.ms - 1500));
        assert_eq!(Stair.next(p), Nell);
    }

    #[test]
    fn the_pin_follows_the_work_and_points_home_before_the_last_boat() {
        use voyage::{
            Passage,
            Station::*,
            furnace::{self, Strike},
        };
        let id = common::uuid::Uuid::new_v4();
        let mut chart = Chart::default();
        let at = |c: &Chart, ms| Contact::from_chart(c, ms).target(c, ms, true).1;
        assert_eq!(at(&chart, 0), Board);
        chart.port = Port::Pelagos;
        chart.passage = Some(Passage {
            id,
            encounter: 1,
            opens: 0,
            packages: [[0; 32], voyage::package()],
            crew: vec![],
            flooded: false,
            deck: None,
        });
        assert_eq!(at(&chart, 0), Latch);
        chart.latch_until = Some(45_000);
        assert_eq!(at(&chart, 1), Salt);
        chart.sample = Some(id);
        assert_eq!(at(&chart, 2), Ferry);
        chart.sample = None;
        chart.latch_until = None;
        chart.port = Port::Mordane;
        chart.passage.as_mut().unwrap().packages[1] = furnace::package();
        assert_eq!(at(&chart, 3), Whistle);
        chart.strike = Some(Strike {
            voyage: id,
            encounter: 1,
            keeper: id,
            active_ms: 3,
            revision: 5,
            finish: None,
        });
        assert_eq!(at(&chart, 4), Vent);
        assert_eq!(at(&chart, voyage::CONTACT - voyage::WARNING), Jetty);
        assert_eq!(at(&chart, voyage::INTERVAL + 1), Jetty);
    }

    #[test]
    fn reading_a_flood_forecast_never_starts_or_rebooks_a_boat() {
        let mut chart = Chart::default();
        let contact = Contact::from_chart(&chart, 9000);
        assert_eq!(contact.clock(&chart, 9000), "orun-vane-idle");
        assert_eq!(chart, Chart::default());
        chart.first = Some(1000);
        chart.first_landing = Some(1);
        let second = 1000 + voyage::INTERVAL;
        let future = Contact::from_chart(&chart, second - 1);
        assert_eq!(
            (future.number, future.seconds, future.tide(&chart)),
            (2, 1, "orun-vane-flood")
        );
        let live = Contact::from_chart(&chart, second + voyage::CONTACT - 1);
        assert_eq!((live.warning, live.seconds), (true, 1));
        let third = Contact::from_chart(&chart, second + voyage::CONTACT);
        assert_eq!((third.number, third.tide(&chart)), (3, "orun-vane-ebb"));
    }
}
