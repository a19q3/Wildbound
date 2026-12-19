//! The static chart and E both use the same preview. Only a command
//! stamped with the displayed version can change the expedition.
use super::{CharacterState, Client, ClientGeneral, DewAction, Uuid};
use common::orun::work::{Edit, Tile};
use common_net::msg::orun::voyage::{
    self, Action, Branch, Chart, Crossing, Intake, Jaw, Kit, Port, Request, SaltUse, Shore, Site, Station, TreadPlan, Walk, Yield,
};
use vek::Vec3;
use voyage::furnace::{self, Choice, Face};

mod span;
pub(crate) use span::CutList;
use span::{Dock, SpanCard};

pub struct VoyageCard {
    pub span: SpanCard,
    pub title: &'static str,
    pub beat: i64,
    away: bool,
    pub clock: &'static str,
    pub warning: bool,
    pub seconds: i64,
    pub next: i64,
    pub flow: i64,
    pub trail: i64,
    pub relay: i64,
    pub packed: usize,
    pub total: usize,
    pub soil: i64,
    pub east: i32,
    pub north: i32,
    pub route: &'static str,
    pub hint: &'static str,
    pub notes: &'static str,
    pub target: Option<(Edit, bool)>,
    pub stamp: String,
    action: Option<Action>,
    station: Option<Station>,
}

fn seconds(ms: i64) -> i64 { (ms.max(0) + 999) / 1000 }

fn stamp(chart: &Chart) -> Option<String> {
    let s = chart.screen?;
    Some(format!(
        "P{} · {}s · #{:08x}",
        s.encounter,
        s.landed_ms / 1000,
        s.case.as_fields().0
    ))
}

impl VoyageCard {
    // The server validates the whole new route. Show the two supported
    // feet of the current step as occupied in the build preview as well.
    fn under_carrier(chart: &Chart, now: i64, cell: Vec3<i32>) -> bool {
        let Some(run) = &chart.relay else { return false };
        let (a, b, _) = run.stride(now);
        [a, b].into_iter().any(|i| run.feet.get(i).is_some_and(|p| {
            voyage::CENTRE + p.xy().as_::<i32>() == cell.xy()
        }))
    }

    /// Shared by the brass rail and the expedition map, including when
    /// the keeper is following the animal away from any station.
    pub fn relay_status(chart: &Chart, now: i64) -> Option<(&'static str, i64)> {
        let run = chart.relay.as_ref()?;
        if run.delivered.is_some() {
            return Some(("orun-relay-delivered", 0));
        }
        if chart.sample.is_some() || now >= chart.passage.as_ref()?.closes() {
            return None;
        }
        let label = if !chart.flowing(now) {
            "orun-relay-wait"
        } else if chart.pour_due().is_none() {
            "orun-relay-short"
        } else if run.south() {
            "orun-relay-south"
        } else {
            "orun-relay-cross"
        };
        Some((label, seconds(run.due() - now)))
    }

    fn public_rail(&mut self, board: common_net::msg::orun::SailingBoard, captain: bool, signed: bool, sneak: bool) {
        use common_net::msg::orun::Berth;
        if !signed && self.station == Some(Station::Board) {
            self.notes = "orun-sail-plan";
            let berth = if sneak { board.mordane } else { board.pelagos };
            if matches!(berth, Berth::Full | Berth::Away) {
                self.action = None;
            }
            self.hint = match (sneak, berth) {
                (false, Berth::Open) => "orun-fleet-pelagos",
                (true, Berth::Open) => "orun-fleet-mordane",
                (false, Berth::Recruiting) => "orun-fleet-join-pelagos",
                (true, Berth::Recruiting) => "orun-fleet-join-mordane",
                (_, Berth::Full) => "orun-fleet-full",
                (_, Berth::Away) => "orun-fleet-away",
            };
        } else if signed && !captain && self.station == Some(Station::Locker) {
            self.action = Some(Action::Pack(Kit::Bank));
            self.hint = "orun-fleet-leave";
        } else if self.hint == "orun-sail-wait" || self.hint == "orun-sail-captain" {
            self.hint = "orun-fleet-wait";
        }
    }

    fn preview(
        chart: &Chart,
        now: i64,
        owner: Uuid,
        host: bool,
        captain_away: bool,
        pos: Vec3<f32>,
        dock: Dock,
        chalk: bool,
        pet: Option<Uuid>,
        sneak: bool,
        cistern: Option<u8>,
    ) -> Option<Self> {
        let soil = dock.stock.fill;
        let logs = dock.stock.logs;
        let station = chart.rail(pos, dock.signal).map(|(s, _)| s);
        let delta = chart.port == Port::Pelagos;
        let away = chart.port != Port::Orun;
        if !away && station.is_none() {
            return None;
        }
        let trip = chart.passage.as_ref();
        let loading = host && station == Some(Station::Board) && trip.is_some_and(|t| t.flooded);
        if chalk && !delta && !loading {
            return None;
        }
        let contact = super::nell::vane::Contact::from_chart(chart, now);
        let (opens, close, packet) = (contact.opens, contact.closes, contact.packet);
        let mut card = Self {
            span: SpanCard::default(),
            title: if trip.is_some_and(|t| t.destination() == Port::Mordane) {
                "orun-kiln-title"
            } else if delta || trip.is_some() {
                "orun-sail-delta"
            } else { "orun-sail-chart" },
            beat: furnace::beat(now),
            away,
            clock: contact.label,
            warning: contact.warning,
            seconds: contact.seconds,
            next: contact.next,
            flow: seconds(chart.latch_until.unwrap_or(now) - now),
            trail: 0,
            relay: 0,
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
            stamp: stamp(chart).unwrap_or_default(),
            target: None,
            action: None,
            station,
        };
        let packed = trip.is_some_and(|t| t.packed());
        let span = trip.and_then(|t| t.span);
        let affordable = span.map_or_else(|| TreadPlan::affordable(soil, logs), |c| dock.can_sail(c));
        if chalk {
            card.notes = "orun-sail-chalk-off";
            if now >= close {
                card.hint = "orun-sail-closed";
            } else if loading {
                card.route = "orun-sail-kit";
                card.notes = "orun-sail-cost";
                card.hint = if packed {
                    card.action = Some(Action::LoadDeck(false));
                    "orun-sail-unload"
                } else if chart.plan.is_none() {
                    "orun-sail-no-plan"
                } else if !affordable {
                    "orun-sail-short"
                } else {
                    card.action = Some(Action::LoadDeck(true));
                    "orun-sail-load"
                };
            } else if station == Some(Station::Pier) && packed && chart.site != Site::Salvaged {
                let install = chart.site == Site::Empty;
                let pier = TreadPlan::pier();
                let near = (pos + Vec3::unit_z())
                    .distance(pier.as_::<f32>() + Vec3::broadcast(0.5))
                    <= common::orun::REACH;
                let edit = if install {
                    Edit {
                        pos: pier,
                        tile: Tile::Footing,
                    }
                } else {
                    Edit {
                        pos: pier + Vec3::unit_z(),
                        tile: Tile::Cut,
                    }
                };
                let busy = TreadPlan::cells().into_iter().any(|p| Self::under_carrier(chart, now, p));
                let ready = near && !busy
                    && chart.can_work(now, install)
                    && !TreadPlan::cells()
                        .into_iter()
                        .any(|p| common::orun::work::occupied(p, pos));
                card.target = Some((edit, ready));
                card.action = ready.then_some(Action::FitDeck(install));
                card.route = "orun-sail-kit";
                card.notes = "orun-sail-cost";
                card.hint = if busy {
                    "orun-relay-clear"
                } else if !ready {
                    "orun-sail-step"
                } else if install {
                    "orun-sail-fit"
                } else {
                    "orun-sail-lift"
                };
            } else {
                card.hint = if chart.site == Site::Salvaged {
                    "orun-sail-stowed"
                } else if packed {
                    "orun-sail-step"
                } else {
                    "orun-sail-no-work"
                };
            }
            if now < close && (loading || delta) {
                dock.preview(&mut card, chart, pos, now);
            }
            return Some(card);
        }
        if chart.port == Port::Mordane {
            let face = chart.face();
            let done = matches!(face, Face::Cut(_));
            let aboard = chart.strike.is_some_and(|s| trip.is_some_and(|t| s.voyage == t.id) && s.finish.is_some());
            let (goal, route) = match face {
                _ if now >= close => (Station::Jetty, "orun-sail-closed"),
                Face::Crust => (Station::Whistle, "orun-kiln-road"),
                Face::Split => (Station::Whistle, "orun-kiln-fork"),
                Face::Cut(_) if !aboard => (Station::Jetty, "orun-kiln-spent"),
                Face::Cut(Choice::Vent) => (Station::Jetty, "orun-kiln-blue"),
                Face::Cut(Choice::Mine) => (Station::Jetty, "orun-kiln-amber"),
            };
            let diff = goal.pos() - pos;
            card.east = diff.x.round() as i32;
            card.north = diff.y.round() as i32;
            card.route = route;
            card.notes = if face == Face::Split && now < close {
                "orun-kiln-trade"
            } else { "orun-sail-offset" };
            (card.hint,card.action) = match station {
                Some(Station::Jetty) if !host && !captain_away => ("orun-sail-captain",None),
                Some(Station::Jetty) if (close..packet).contains(&now) => ("orun-sail-hold",None),
                Some(Station::Jetty) if aboard || done || now >= close => ("orun-kiln-home",Some(Action::Return)),
                Some(Station::Jetty) => ("orun-kiln-early",sneak.then_some(Action::Return)),
                _ if done || now >= close => ("orun-kiln-back",None),
                Some(Station::Whistle) if chart.can_strike(now,None) => ("orun-kiln-chip",Some(Action::Chip)),
                Some(Station::Ore) if chart.can_strike(now,Some(Choice::Mine)) => {
                    card.notes = "orun-kiln-cost";
                    ("orun-kiln-mine",Some(Action::Finish(Choice::Mine)))
                },
                Some(Station::Vent) if face == Face::Split => {
                    card.notes = "orun-kiln-spare";
                    if chart.can_strike(now,Some(Choice::Vent)) {
                        ("orun-kiln-now",Some(Action::Finish(Choice::Vent)))
                    } else { ("orun-kiln-count",None) }
                },
                _ if face == Face::Split => ("orun-kiln-count",None),
                _ => ("orun-kiln-follow",None),
            };
            return Some(card);
        }
        if delta {
            let rescued = chart.sample.is_some();
            let goal = if rescued || now >= close {
                Station::Ferry
            } else if chart.flowing(now) {
                Station::Nursery
            } else {
                Station::Latch
            };
            let shore = chart.shore(now);
            let goal = match shore {
                Some(Shore::Crossing(_) | Shore::East) if !rescued => Station::East,
                Some(Shore::Learned) if goal == Station::Latch
                    && pos.distance(Station::East.pos()) < pos.distance(Station::Latch.pos()) => Station::East,
                _ => goal,
            };
            let diff = goal.pos() - pos;
            card.east = diff.x.round() as i32;
            card.north = diff.y.round() as i32;
            card.route = match goal {
                Station::Nursery => "orun-sail-flow",
                Station::East if shore == Some(Shore::Learned) => "orun-ink-near",
                Station::East => "orun-ink-cross",
                Station::Ferry if !rescued => "orun-sail-closed",
                Station::Ferry => "orun-sail-safe",
                _ => "orun-sail-dry",
            };
            card.notes = match (chart.walk(), chart.site) {
                (Walk::Flooded, Site::Salvaged) => "orun-sail-stowed",
                (Walk::Flooded, _) if packed && now < close => "orun-sail-pier",
                (Walk::Flooded, _) => "orun-sail-detour",
                (Walk::Bridged, _) if now < close => "orun-sail-recover",
                (Walk::Bridged, _) => "orun-sail-spent",
                _ => "orun-sail-offset",
            };
            let long = trip.is_some_and(|t| {
                chart.fish_run(t.encounter)
                    || chart
                        .sounding
                        .is_some_and(|s| s.voyage == t.id && s.branch == Branch::Fish)
            });
            if now < close {
                match chart.intake() {
                    Intake::Exposed if !rescued => card.notes = "orun-sail-arch",
                    Intake::Set(branch) => {
                        card.notes = match chart.sounding.unwrap().result {
                            Yield::Aboard if branch == Branch::Fish => "orun-sail-school",
                            Yield::Aboard => "orun-sail-flask",
                            _ => "orun-sail-spent-ebb",
                        };
                    },
                    _ => {},
                }
            }
            if let Some(phase) = shore {
                match phase {
                    Shore::West if now + voyage::TRAIL_MS < close => {
                        if station == Some(Station::Pier) {
                            card.action = Some(Action::FollowInk);
                            card.hint = "orun-ink-call";
                            if !packed { card.notes = "orun-ink-purpose"; }
                            return Some(card);
                        }
                        if !rescued && (!packed || station == Some(Station::East)) {
                            card.notes = "orun-ink-west";
                        }
                    },
                    Shore::Crossing(elapsed) => {
                        card.trail = seconds(voyage::TRAIL_MS - elapsed);
                        card.notes = "orun-ink-moving";
                    },
                    Shore::East => {
                        card.notes = "orun-ink-east";
                        if station == Some(Station::East) {
                            card.hint = "orun-ink-read";
                            card.action = Some(Action::ReadInk);
                            return Some(card);
                        }
                    },
                    Shore::Learned if !chart.flowing(now) => {
                        card.notes = "orun-ink-available";
                        if station == Some(Station::East) {
                            card.hint = if long { "orun-ink-long" } else { "orun-ink-pull" };
                            card.action = Some(Action::EastLatch);
                            return Some(card);
                        }
                    },
                    Shore::Learned if station == Some(Station::East) => {
                        card.notes = "orun-ink-known";
                    },
                    _ => {},
                }
            }
            if let Some(jaw) = chart.jaw(now) {
                if station == Some(Station::Salt) {
                    match jaw {
                        Jaw::Caked => {
                            card.hint = "orun-salt-open";
                            card.notes = "orun-salt-where";
                        },
                        Jaw::Filtering => {
                            let rinse = chart.can_scrape(now, SaltUse::Rinse);
                            let learn = chart.can_scrape(now, SaltUse::Study);
                            let pick = if sneak { SaltUse::Study } else { SaltUse::Rinse };
                            card.action = chart.can_scrape(now, pick).then_some(Action::Scrape(pick));
                            card.hint = if rinse { "orun-salt-rinse" } else { "orun-salt-late" };
                            card.notes = if learn { "orun-salt-study" } else { "orun-salt-known" };
                        },
                        Jaw::Clean(choice) => {
                            card.hint = "orun-salt-done";
                            card.notes = if choice == SaltUse::Rinse { "orun-salt-rinsed" }
                                else if chart.salt.is_some_and(|m| trip.is_some_and(|t| m.voyage == t.id)) {
                                    if rescued { "orun-salt-ready" } else { "orun-salt-cut" }
                                } else { "orun-salt-past" };
                        },
                    }
                    return Some(card);
                }
                if jaw == Jaw::Filtering && station == Some(Station::Latch) {
                    card.notes = "orun-salt-where";
                }
                if jaw == Jaw::Clean(SaltUse::Study)
                    && chart.salt.is_some_and(|m| trip.is_some_and(|t| m.voyage == t.id))
                    && matches!(station, Some(Station::Nursery | Station::Ferry))
                    && chart.site != Site::Installed {
                    card.notes = if rescued { "orun-salt-ready" } else { "orun-salt-cut" };
                }
            }
            (card.hint, card.action) = match station {
                Some(Station::Intake) if chart.can_set(now) => {
                    let draw = cistern.is_some_and(|n| n < common::orun::tank::CAPACITY);
                    card.notes = if draw {
                        "orun-sail-draw"
                    } else {
                        "orun-sail-no-room"
                    };
                    let action = if !sneak {
                        Some(Action::SetIntake(Branch::Fish))
                    } else {
                        draw.then_some(Action::SetIntake(Branch::Draw))
                    };
                    ("orun-sail-fish", action)
                },
                Some(Station::Intake) if goal == Station::Latch => ("orun-sail-first", None),
                Some(Station::Latch) if !chart.flowing(now) && now < close && long => {
                    ("orun-sail-long", Some(Action::Latch))
                },
                Some(Station::Latch) if !chart.flowing(now) && now < close => {
                    ("orun-sail-latch", Some(Action::Latch))
                },
                Some(Station::Nursery) if chart.flowing(now) && !rescued && now < close => {
                    ("orun-sail-sample", Some(Action::Sample))
                },
                Some(Station::Ferry) if !host && !captain_away => ("orun-sail-captain", None),
                Some(Station::Ferry) if (close..packet).contains(&now) => ("orun-sail-hold", None),
                Some(Station::Ferry) if chart.site == Site::Installed => {
                    ("orun-sail-leave", sneak.then_some(Action::Return))
                },
                Some(Station::Ferry) if !rescued => {
                    ("orun-sail-early", sneak.then_some(Action::Return))
                },
                Some(Station::Ferry) => ("orun-sail-return", Some(Action::Return)),
                _ => ("orun-sail-walk", None),
            };
            if station == Some(Station::Latch) && chart.can_send(owner, now) {
                card.notes = "orun-relay-offer";
                if sneak {
                    card.action = Some(Action::SendCarrier);
                    card.hint = "orun-relay-send";
                }
            }
            if let Some((label, eta)) = Self::relay_status(chart, now) {
                card.relay = eta;
                if rescued {
                    card.notes = label;
                } else {
                    card.route = label;
                }
            }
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
                if loading {
                    card.notes = if packed {
                        "orun-sail-loaded"
                    } else {
                        "orun-sail-option"
                    };
                }
                card.hint = if packed && !affordable {
                    if span.is_some() { "orun-cross-repack" } else { "orun-sail-short" }
                } else if soil < 1 {
                    "orun-sail-dig"
                } else if ready {
                    "orun-sail-depart"
                } else {
                    "orun-sail-ready"
                };
                card.action = if sneak {
                    Some(Action::Cancel)
                } else {
                    (ready && soil >= 1 && (!packed || affordable)).then_some(Action::Depart)
                };
            } else if seat.kit == Some(Kit::Bank) {
                card.hint = "orun-sail-banked";
            }
        } else if host {
            card.action = Some(if sneak { Action::OpenMordane } else { Action::Open });
            card.hint = "orun-sail-plan";
        }
        if !delta && station == Some(Station::Board) && trip.is_none() {
            let next = chart.window(now).0;
            if chart.fish_run(next) {
                card.route = "orun-sail-shoal";
            } else if chart.high_tide(next) {
                card.route = "orun-sail-detour";
            } else if chart.ebb(next) {
                card.route = if chart.sounding.is_some_and(|s| s.encounter == next) {
                    "orun-sail-spent-ebb"
                } else {
                    "orun-sail-ebb"
                };
            }
            if let Some(s) = chart.sounding {
                card.stamp = format!("P{} · {}s", s.encounter, s.active_ms / 1000);
                card.notes = match s.result {
                    Yield::Shoal => "orun-sail-fish-log",
                    Yield::Stored => "orun-sail-store-log",
                    _ => "orun-sail-lost-log",
                };
            }
        }
        Some(card)
    }
}

impl Client {
    fn commands_boat(&self, actor: Uuid) -> bool {
        if self.orun_sailings.is_none() { return self.orun_is_host; }
        self.orun_chart.passage.as_ref().is_none_or(|t| t.crew.first().is_some_and(|s| s.keeper == actor))
    }

    fn passage_preview(&self, sneak: bool, chalk: bool) -> Option<VoyageCard> {
        let actor = self.player_list.get(&self.uid()?)?.uuid;
        let pet = self
            .local_carrier()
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
        let pulse = self.orun_pulse()?;
        let now = pulse.ms;
        let stock = self.orun?;
        let current = stock.joinery.drawing.and_then(Crossing::from_sheet);
        let cuts = current.zip(self.orun_chart.passage.as_ref()).map(|(c,t)| CutList::new(t.id,c,self.orun_span));
        let mut card = VoyageCard::preview(
            &self.orun_chart,
            now,
            actor,
            self.commands_boat(actor),
            captain_away,
            self.position()?,
            Dock {
                stock: common::orun::work::Bill::available(stock, self.orun_builder.is_some()),
                current, cuts, signal: pulse.refuge(),
            },
            chalk,
            pet,
            sneak,
            self.orun_dew
                .as_ref()
                .and_then(|track| track.current.cistern),
        )?;
        if let Some(kiln) = self.kiln()
            && let Some(trip) = self.orun_chart.passage.as_ref()
            && trip.destination() == Port::Mordane && now < trip.closes()
        {
            if kiln.smith.is_some_and(|s| s.aboard == Some(trip.id)) {
                card.notes = "orun-temper-aboard";
            } else if kiln.taken || kiln.smith.is_some() {
                if card.hint == "orun-kiln-count" { card.hint = "orun-temper-empty"; }
            } else {
                if self.orun_chart.port == Port::Orun && matches!(card.station, Some(Station::Locker | Station::Board)) {
                    card.notes = "orun-temper-pot";
                } else if self.orun_chart.strike.is_some_and(|s| s.voyage == trip.id
                    && s.finish.is_some_and(|e| e.choice == Choice::Vent)) {
                    let pot = trip.seat(actor).is_some_and(|s| s.kit == Some(Kit::Pot));
                    card.notes = if pot { "orun-temper-call" } else { "orun-temper-pot" };
                    if card.station == Some(Station::Vent) && pot {
                        card.hint = if kiln.bond(&self.orun_chart, now, actor).is_some() {
                            "orun-temper-now"
                        } else { "orun-temper-wait" };
                    }
                }
            }
        }
        if let Some(board) = self.orun_sailings {
            card.public_rail(board, self.commands_boat(actor), self.orun_chart.passage.is_some(), sneak);
        }
        Some(card)
    }

    pub fn voyage_card(&self) -> Option<VoyageCard> {
        self.passage_preview(
            self.current::<CharacterState>()
                .is_some_and(|s| s.is_stealthy()),
            false,
        )
    }

    pub fn reed_stamp(&self) -> Option<String> { stamp(&self.orun_chart) }

    pub fn voyage_chalk(&self) -> Option<VoyageCard> { self.passage_preview(false, true) }

    pub fn apply_voyage_chalk(&mut self) {
        if let Some(card) = self.voyage_chalk() {
            self.send_passage(card);
        }
    }

    pub(super) fn sail_if_near(&mut self, sneak: bool) -> bool {
        let Some(card) = self.passage_preview(sneak, false) else {
            return false;
        };
        self.send_passage(card)
    }

    fn send_passage(&mut self, card: VoyageCard) -> bool {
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
        card.station.is_some() || card.away
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use voyage::{Passage, Seat};
    fn stores(fill:i64, logs:i64) -> Dock {
        Dock { stock: common::orun::work::Bill::new(fill, logs, 0, 0), ..Default::default() }
    }
    #[test]
    fn a_resident_can_join_one_coast_while_the_other_is_at_sea() {
        use common_net::msg::orun::{Berth, SailingBoard};
        let board = SailingBoard {
            pelagos: Berth::Recruiting,
            mordane: Berth::Away,
            carrier_away: true,
        };
        let who = Uuid::new_v4();
        let preview = |sneak| {
            let mut card = VoyageCard::preview(&Chart::default(), 0, who, true, false,
                Station::Board.pos(), stores(1,0), false, None, sneak, None).unwrap();
            card.public_rail(board, true, false, sneak);
            card
        };
        assert_eq!(preview(false).hint, "orun-fleet-join-pelagos");
        assert_eq!(preview(false).action, Some(Action::Open));
        assert_eq!(preview(true).hint, "orun-fleet-away");
        assert_eq!(preview(true).action, None);
    }

    #[test]
    fn loft_boarding_follows_the_pressure_and_the_same_public_seat_limit() {
        use common_net::msg::orun::{Berth, SailingBoard, voyage::refuge::{self, Signal}};
        let who = Uuid::new_v4();
        let preview = |signal, pos, sneak| {
            VoyageCard::preview(&Chart::default(), 0, who, true, false, pos,
                Dock { signal, ..stores(1, 0) }, false, None, sneak, None)
        };
        for signal in [None, Some(Signal::Low)] {
            assert!(preview(signal, refuge::landing(), false).is_none());
            assert_eq!(preview(signal, Station::Board.pos(), false).unwrap().action, Some(Action::Open));
        }
        let high = Some(Signal::High);
        let mut card = preview(high, refuge::landing(), false).unwrap();
        assert_eq!(card.action, Some(Action::Open));
        let board = SailingBoard {
            pelagos: Berth::Full, mordane: Berth::Open, carrier_away: false,
        };
        card.public_rail(board, true, false, false);
        assert_eq!(card.action, None);
        assert_eq!(preview(high, refuge::landing(), true).unwrap().action, Some(Action::OpenMordane));
    }

    #[test]
    fn the_vent_opens_on_three_and_both_branches_show_the_return() {
        let who = Uuid::new_v4();
        let card = |c: &Chart, now, station: Station, sneak| VoyageCard::preview(
            c, now, who, true, false, station.pos(), stores(1,0), false, None, sneak, None,
        ).unwrap();
        let mut c = Chart::default();
        assert_eq!(card(&c,0,Station::Board,false).action, Some(Action::Open));
        assert_eq!(card(&c,0,Station::Board,true).action, Some(Action::OpenMordane));
        c.passage = Some(Passage {
            id: who, encounter: 1, opens: 0, packages: [[0; 32], furnace::package()],
            crew: vec![Seat { keeper: who, kit: None, cargo: None }], flooded: false, span: None, deck: None,
        });
        assert_eq!(card(&c,0,Station::Board,false).title, "orun-kiln-title");
        assert_eq!(card(&c,0,Station::Board,false).action,Some(Action::Pack(Kit::Pot)));
        c.port = Port::Mordane;
        assert_eq!(card(&c,0,Station::Jetty,false).action,None);
        assert_eq!(card(&c,0,Station::Whistle,false).action,Some(Action::Chip));
        assert_eq!(card(&c,0,Station::Ore,false).action,None);
        c.strike = Some(furnace::Strike {
            voyage: who, encounter: 1, keeper: who, active_ms: 1, revision: 1, finish: None,
        });
        assert_eq!(card(&c,1999,Station::Vent,false).action,None);
        assert_eq!(card(&c,2000,Station::Vent,false).action,Some(Action::Finish(Choice::Vent)));
        assert_eq!(card(&c,3000,Station::Vent,false).action,None);
        assert_eq!(card(&c,3000,Station::Ore,false).action,Some(Action::Finish(Choice::Mine)));
        for choice in [Choice::Vent,Choice::Mine] {
            c.strike.as_mut().unwrap().finish = Some(furnace::Finish { keeper: who, choice, active_ms: 2000, revision: 2 });
            assert_eq!(card(&c,3000,Station::Ore,false).action,None);
            assert_eq!(card(&c,3000,Station::Jetty,false).action,Some(Action::Return));
            assert_eq!(card(&c,voyage::CONTACT,Station::Jetty,false).action,None);
            assert_eq!(card(&c,voyage::CONTACT + voyage::PACKET,Station::Jetty,false).action,Some(Action::Return));
        }
    }

    #[test]
    fn salt_choice_uses_the_live_contact_and_the_current_manifest() {
        let who = Uuid::new_v4();
        let mut c = Chart {
            port: Port::Pelagos,
            passage: Some(Passage {
                id: who, encounter: 1, opens: 0, packages: [[0; 32], voyage::package()],
                crew: Vec::new(), flooded: false, span: None, deck: None,
            }),
            ..Default::default()
        };
        let card = |c: &Chart, now, sneak| VoyageCard::preview(
            c, now, who, false, false, Station::Salt.pos(), stores(0,0), false, None, sneak, None,
        ).unwrap();
        assert_eq!(card(&c, 0, false).hint, "orun-salt-open");
        c.latch_until = Some(1000);
        assert_eq!(card(&c, 999, true).action, Some(Action::Scrape(SaltUse::Study)));
        assert_eq!(card(&c, 999, false).action, Some(Action::Scrape(SaltUse::Rinse)));
        assert_eq!(card(&c, 1000, false).action, None);
        c.sample = Some(who);
        assert_eq!(card(&c, 1, true).action, None);
        c.sample = None;
        assert_eq!(card(&c, 999, true).action, Some(Action::Scrape(SaltUse::Study)));
        c.passage.as_mut().unwrap().packages[1] = [0; 32];
        assert_eq!(card(&c, 1, true).station, None);
        assert_eq!(card(&c, 1, true).action, None);
        c.passage.as_mut().unwrap().flooded = true;
        assert_eq!(c.shore(2), None);
    }

    #[test]
    fn chalk_loads_and_recovers_only_the_pinned_kit() {
        let who = Uuid::new_v4();
        let plan = Some(TreadPlan {
            author: who,
            revision: 2,
            version: 1,
        });
        let mut chart = Chart {
            passage: Some(Passage {
                id: Uuid::new_v4(),
                encounter: 2,
                opens: 0,
                packages: [[0; 32], voyage::package()],
                flooded: true,
                span: None,
                deck: None,
                crew: vec![Seat {
                    keeper: who,
                    kit: Some(Kit::Pot),
                    cargo: Some(Uuid::new_v4()),
                }],
            }),
            first_landing: Some(1),
            plan,
            ..Default::default()
        };
        let tool = |c: &Chart, station: Station, at, soil, chalk| {
            VoyageCard::preview(
                c,
                at,
                who,
                true,
                false,
                station.pos(),
                stores(soil,1),
                chalk,
                None,
                false,
                None,
            )
            .unwrap()
        };
        assert_eq!(tool(&chart, Station::Board, 0, 2, true).action, None);
        assert_eq!(
            tool(&chart, Station::Board, 0, 3, true).action,
            Some(Action::LoadDeck(true))
        );
        assert_eq!(
            tool(&chart, Station::Board, 0, 1, false).action,
            Some(Action::Depart)
        );
        chart.passage.as_mut().unwrap().deck = plan;
        assert_eq!(
            tool(&chart, Station::Board, 0, 3, true).action,
            Some(Action::LoadDeck(false))
        );
        assert_eq!(tool(&chart, Station::Board, 0, 2, false).action, None);
        chart.port = Port::Pelagos;
        let order = tool(&chart, Station::Pier, 0, 0, true);
        assert_eq!(order.action, Some(Action::FitDeck(true)));
        assert_eq!(order.target.unwrap().0.pos, TreadPlan::pier());
        assert_eq!(tool(&chart, Station::Pier, 0, 0, false).action, Some(Action::FollowInk));
        chart.site = Site::Installed;
        assert_eq!(
            tool(&chart, Station::Pier, 0, 0, true).action,
            Some(Action::FitDeck(false))
        );
        chart.relay = Some(voyage::relay::Relay {
            started: 0, opened: 0, delivered: None,
            feet: (13..=17).map(|x| Vec3::new(x, 18, 2)).collect(),
        });
        let blocked = tool(&chart, Station::Pier, 0, 0, true);
        assert_eq!((blocked.action, blocked.hint), (None, "orun-relay-clear"));
        assert_eq!(tool(&chart, Station::Pier, 5000, 0, true).action, Some(Action::FitDeck(false)));
        assert_eq!(
            tool(&chart, Station::Pier, voyage::CONTACT, 0, true).action,
            None
        );
        assert_eq!(
            tool(&chart, Station::Latch, voyage::CONTACT, 0, false).action,
            None
        );
        chart.site = Site::Salvaged;
        assert_eq!(tool(&chart, Station::Pier, 0, 0, true).action, None);
    }

    #[test]
    fn a_survey_follows_the_high_water_crossing_without_stealing_the_original_latch() {
        let who = Uuid::new_v4();
        let mut c = Chart {
            port: Port::Pelagos,
            first_landing: Some(1),
            passage: Some(Passage {
                id: who, encounter: 2, opens: 0, packages: [[0; 32], voyage::package()],
                flooded: true, span: None, deck: None, crew: vec![],
            }),
            ..Default::default()
        };
        let card = |c: &Chart, station: Station, now| VoyageCard::preview(
            c, now, who, true, false, station.pos(), stores(0,0), false, None, false, None,
        ).unwrap();
        assert_eq!(card(&c, Station::Pier, 0).action, Some(Action::FollowInk));
        assert_eq!(card(&c, Station::East, 0).action, None);
        assert_eq!(card(&c, Station::Pier, voyage::CONTACT - 100).action, None);
        c.ink = Some(voyage::Ink { voyage: who, encounter: 2, west: who, start_ms: 0, reading: None });
        assert_eq!(card(&c, Station::East, 4000).trail, 4);
        assert_eq!(card(&c, Station::East, 7999).action, None);
        assert_eq!(card(&c, Station::East, 8000).action, Some(Action::ReadInk));
        assert_eq!(card(&c, Station::Latch, 8000).action, Some(Action::Latch));
        c.ink.as_mut().unwrap().reading = Some(voyage::Reading {
            east: who, active_ms: 8000, revision: 123, span: 3, drop: 1,
        });
        assert_eq!(card(&c, Station::East, 9000).action, Some(Action::EastLatch));
        c.latch_until = Some(54000);
        assert_eq!(card(&c, Station::East, 9000).action, None);
        assert_eq!(card(&c, Station::Nursery, 9000).action, Some(Action::Sample));
        assert_eq!(card(&c, Station::East, voyage::CONTACT).action, None);
    }

    #[test]
    fn the_sling_keeper_can_dispatch_without_taking_away_the_normal_sluice() {
        let who = Uuid::new_v4();
        let mut c = Chart {
            port: Port::Pelagos,
            passage: Some(Passage {
                id: Uuid::new_v4(), encounter: 1, opens: 0, packages: [[0; 32], voyage::package()],
                crew: vec![Seat {
                    keeper: who, kit: Some(Kit::Sling(Uuid::new_v4())), cargo: Some(Uuid::new_v4()),
                }],
                deck: None, span: None, flooded: false,
            }),
            ..Chart::default()
        };
        let gate = |c: &Chart, actor, now, sneak| VoyageCard::preview(
            c, now, actor, false, false, Station::Latch.pos(), stores(0, 0), false, None, sneak, None,
        ).unwrap();
        assert_eq!(gate(&c, who, 0, false).action, Some(Action::Latch));
        assert_eq!(gate(&c, who, 0, false).notes, "orun-relay-offer");
        assert_eq!(gate(&c, who, 0, true).action, Some(Action::SendCarrier));
        assert_eq!(gate(&c, Uuid::new_v4(), 0, true).action, Some(Action::Latch));
        c.latch_until = Some(voyage::FLOW);
        assert_eq!(gate(&c, who, 1000, true).action, Some(Action::SendCarrier));
        c.relay = Some(voyage::relay::Relay {
            started: 0, opened: 0, delivered: None,
            feet: (2..=22).map(|x| Vec3::new(x, 17, 2)).collect(),
        });
        let moving = gate(&c, who, 3000, true);
        assert_eq!(moving.route, "orun-relay-cross");
        assert_eq!((moving.action, moving.relay, moving.flow), (None, 25, 42));
        c.latch_until = Some(27_500);
        assert_eq!(gate(&c, who, 3000, false).route, "orun-relay-short");
        let dry = gate(&c, who, 27_500, false);
        assert_eq!(dry.route, "orun-relay-wait");
        assert_eq!(dry.action, Some(Action::Latch));
        assert_eq!(gate(&c, who, voyage::CONTACT, true).action, None);
    }

    #[test]
    fn only_a_live_unsampled_ebb_can_turn_the_valve() {
        let who = Uuid::new_v4();
        let mut c = Chart {
            port: Port::Pelagos,
            first_landing: Some(1),
            passage: Some(Passage {
                id: Uuid::new_v4(),
                encounter: 3,
                opens: 0,
                packages: [[0; 32], [0; 32]],
                flooded: false,
                span: None,
                deck: None,
                crew: vec![Seat {
                    keeper: who,
                    kit: Some(Kit::Pot),
                    cargo: Some(Uuid::new_v4()),
                }],
            }),
            ..Default::default()
        };
        let card = |c: &Chart, now, sneak, water| {
            VoyageCard::preview(
                c,
                now,
                who,
                true,
                false,
                Station::Intake.pos(),
                stores(1,0),
                false,
                None,
                sneak,
                water,
            )
            .unwrap()
        };
        assert_eq!(card(&c, 10, false, None).station, None);
        c.passage.as_mut().unwrap().packages[1] = voyage::package();
        assert_eq!(card(&c, 10, false, None).hint, "orun-sail-first");
        c.latch_until = Some(200);
        assert_eq!(
            card(&c, 199, false, None).action,
            Some(Action::SetIntake(Branch::Fish))
        );
        assert_eq!(card(&c, 199, true, None).action, None);
        assert_eq!(card(&c, 199, true, Some(4)).action, None);
        assert_eq!(
            card(&c, 199, true, Some(0)).action,
            Some(Action::SetIntake(Branch::Draw))
        );
        assert_eq!(card(&c, 200, false, None).action, None);
        c.sample = Some(Uuid::new_v4());
        assert_eq!(card(&c, 100, false, None).action, None);
        c.sample = None;
        c.latch_until = Some(voyage::CONTACT + 500);
        assert_eq!(card(&c, voyage::CONTACT, false, None).action, None);
    }

    #[test]
    fn consent_and_last_ferry_follow_the_displayed_clock() {
        let who = Uuid::new_v4();
        let pet = Uuid::new_v4();
        let card = |c: &Chart, at, where_: Station, sneak| {
            VoyageCard::preview(
                c,
                at,
                who,
                true,
                false,
                where_.pos(),
                stores(1,0),
                false,
                Some(pet),
                sneak,
                None,
            )
            .unwrap()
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
            packages: [[0; 32], voyage::package()],
            flooded: false,
            span: None,
            deck: None,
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
