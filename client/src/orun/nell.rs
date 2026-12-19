//! Nell's card is a reading of existing evidence. It never advances the room,
//! grants a companion or makes an interaction depend on reading a page.
pub mod rinse;
pub mod vane;

/// The title and its musical answer share the last page’s playback clock.
pub const TITLE_AT: f32 = 7.55;

use super::{
    Client, Uuid, Vec3,
    field::{Page, Sign},
    jug, orun, pump,
};
use common::character::register::{Keepsake, Stamp};
use common_net::msg::orun::{spray, voyage::Port, wild};
use rinse::{Rubbing, Trail};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};
use tempfile::NamedTempFile;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Margin {
    #[serde(default)]
    wax: BTreeMap<Uuid, Rubbing>,
    #[serde(default)]
    vanes: std::collections::BTreeSet<Uuid>,
    #[serde(skip)]
    attempt: Option<rinse::Attempt>,
    #[serde(skip)]
    spinning: Option<(Uuid, rinse::Print)>,
    names: BTreeMap<Uuid, String>,
    #[serde(default)]
    leads: BTreeMap<Uuid, Option<Keepsake>>,
    #[serde(default)]
    inspected: std::collections::BTreeSet<Uuid>,
    heard: bool,
    quiet: bool,
    #[serde(skip)]
    unavailable: bool,
}

impl Margin {
    pub(super) fn load(path: &Path) -> Self {
        match fs::read(path.with_extension("nell.json")) {
            Ok(bytes) => {
                if let Ok(m) = serde_json::from_slice(&bytes) {
                    return m;
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Self::default(),
            Err(_) => {},
        }
        tracing::warn!("Unable to read Nell's page. Keeping the original file.");
        Self {
            unavailable: true,
            ..Self::default()
        }
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        if self.unavailable {
            return Err(io::Error::other("Unreadable journal"));
        }
        let mut file = NamedTempFile::new_in(path.parent().unwrap())?;
        serde_json::to_writer(&mut file, self)?;
        file.persist(path.with_extension("nell.json"))
            .map_err(|e| e.error)?;
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub enum Pencil {
    Name(Uuid, String),
    Heard,
    Quiet(bool),
    TurnLead,
    FitVane,
    Pin(Option<Trail>),
    LongRinse(bool),
}

pub fn fits(name: &str) -> bool {
    name.chars().count() <= 14 && !name.chars().any(char::is_control)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Wheel,
    Arch,
    Beds,
    Garden,
    Bowl,
    Ring,
}
use Stop::*;
pub const STOPS: [Stop; 6] = [Wheel, Arch, Beds, Garden, Bowl, Ring];

#[derive(Clone, Copy, Debug)]
pub struct Ink {
    pub done: bool,
    pub clue: &'static str,
    pub delta: Vec3<f32>,
}

pub struct Card<'a> {
    pub rubbing: Rubbing,
    pub trails: [Ink; 5],
    pub guide: Option<Trail>,
    pub lines: [Ink; 6],
    pub founder: Option<orun::ArchCredit>,
    pub carpenter: Option<orun::ArchCredit>,
    pub stamp: Option<Stamp>,
    pub lead: Option<Keepsake>,
    pub next: Option<Stop>,
    pub answered: bool,
    pub heard: bool,
    pub quiet: bool,
    pub guest: bool,
    pub runner: Option<(Uuid, &'a str)>,
    pub count: usize,
}

impl Margin {
    fn lead(&self, stamp: Stamp) -> Option<Keepsake> {
        self.leads
            .get(&stamp.request)
            .copied()
            .unwrap_or(Some(stamp.entry.keepsake))
    }

    fn turn(&mut self, stamp: Stamp) {
        let next = match self.lead(stamp) {
            Some(k) => Keepsake::ALL.get(k as usize).copied(),
            None => Some(Keepsake::ALL[0]),
        };
        self.leads.insert(stamp.request, next);
        self.inspected.remove(&stamp.request);
    }
}

/// The wet paw is a bearing, including when a visitor joins someone
/// else's excavation. No quest flags to catch up on after a backfill.
fn paw(joint: pump::Joint, mask: u64, pos: Vec3<f32>) -> Ink {
    use orun::{clutch, gallery, sill, sounding, warning};
    let rack = joint.trial.rack;
    let mark = |clue, point| Ink {
        done: false,
        clue,
        delta: point - pos,
    };
    let timber = |high| sounding::timber(high).as_::<f32>() + Vec3::new(-1., 0.5, 0.5);
    if joint.clutch.nest == clutch::Nest::Low && !joint.clutch.flume && joint.shelf_spill() {
        return mark("wet-paw", clutch::target(false));
    }
    if joint.load > sill::LIMIT {
        return mark("timber", timber(false));
    }
    if rack.head == sounding::Head::Bare {
        if joint.clutch.taught() {
            return mark("copy-paw", timber(true));
        }
        if rack.shored || joint.trial.cut != warning::Cut::Uncut {
            return mark("cast-bell", timber(true));
        }
        return mark("knocks", warning::target() - Vec3::unit_x() * 1.5);
    }
    // Approach from the nearest mouth. A single missing shoulder block
    // can still close an otherwise finished walk.
    if let Some((i, point)) = (4..8)
        .chain(16..20)
        .filter(|&i| !gallery::is_open(mask, i))
        .map(|i| {
            (
                i,
                gallery::cell(i).unwrap().as_::<f32>() + Vec3::broadcast(0.5),
            )
        })
        .min_by(|(_, a), (_, b)| a.distance_squared(pos).total_cmp(&b.distance_squared(pos)))
    {
        return mark(if i < 12 { "boots" } else { "shoulders" }, point);
    }
    Ink {
        done: true,
        ..mark("passage", timber(true))
    }
}

// Point only at a bank where the runner would accept a call right now.
// Following a migrating animal into a dry channel will not earn its trust.
fn whistle(
    pulse: pump::Pulse,
    shoal: wild::Shoal,
    actor: Uuid,
    pos: Vec3<f32>,
) -> Option<Vec3<f32>> {
    let south = pulse.plate.tilted();
    (0..wild::COUNT as u8)
        .filter_map(|slot| {
            let call = wild::Call {
                slot,
                south,
                gesture: wild::Gesture::Whistle,
            };
            let (at, _, false) = pulse.wild(slot)? else {
                return None;
            };
            shoal
                .allows(call, pulse.colony, pulse.plate, actor)
                .then_some(at)
        })
        .min_by(|a, b| a.distance_squared(pos).total_cmp(&b.distance_squared(pos)))
}

fn suggest(lines: &[Ink; 6], pulse: pump::Pulse, called: bool, garden: bool) -> Option<Stop> {
    if pulse.answered() {
        return None;
    }
    if pulse.stage != pump::Stage::Running && pulse.notes == 0 {
        return Some(Bowl);
    }
    if called {
        return Some(Wheel);
    }
    // A keeper who went straight to either instrument already has a lead.
    let early = pulse.sight.is_none() && pulse.notes == 0;
    STOPS.into_iter().find(|&s| {
        !lines[s as usize].done
            && match s {
                Wheel => early && pulse.colony.live != 0 && !pulse.irrigated,
                Arch => !pulse.irrigated,
                Garden => early && garden,
                _ => true,
            }
    })
}

impl Client {
    // Once the keeper has seen the obstacle, keep pointing at timber on
    // the walk back. Otherwise crossing the observation radius flips the
    // bearing back and forth between the tree and the carrier.
    pub(super) fn inspect_crossing(&mut self) {
        if self.orun_chart.port != Port::Orun || self.orun_pulse().is_none() {
            return;
        }
        let (Some(stamp), Some(journal)) = (self.keeper_stamp(), self.orun_journal.as_ref()) else {
            return;
        };
        if journal.margin.inspected.contains(&stamp.request) {
            return;
        }
        let target = match journal.margin.lead(stamp) {
            Some(Keepsake::Hammer) => orun::plank_rim(),
            Some(Keepsake::Sword) => {
                let Some(dew) = self.dewgullet().filter(|d| !d.sleeping) else {
                    return;
                };
                dew.pos
            },
            _ => return,
        };
        if self.position().is_some_and(|p| p.distance(target) <= 4.)
            && let Some(j) = self.orun_journal.as_mut()
        {
            j.margin.inspected.insert(stamp.request);
            if let Err(e) = j.margin.save(&j.path) {
                tracing::warn!(?e, "The crossing note will only last this session");
            }
        }
    }

    pub fn runner_name(&self, card: &super::WildCard) -> Option<&str> {
        self.nickname(card.individual)
    }

    pub fn nickname(&self, id: Uuid) -> Option<&str> {
        self.orun_journal
            .as_ref()?
            .margin
            .names
            .get(&id)
            .map(String::as_str)
    }

    pub fn nell(&self, slot: usize) -> Option<Card<'_>> {
        if self.orun_chart.port != Port::Orun {
            return None;
        }
        let margin = &self.orun_journal.as_ref()?.margin;
        let pos = self.position()?;
        let pulse = self.orun_pulse()?;
        let state = self.orun?;
        let dew = self.dewgullet()?;
        let f = dew.family?;
        let shoal = f.shoal;
        let actor = self.crew_player()?;
        let mut pets = shoal
            .roost
            .iter()
            .flatten()
            .filter(|r| r.keeper == actor)
            .map(|r| r.id)
            .chain((dew.owner == Some(actor)).then_some(dew.individual));
        let count = pets.clone().count();
        let runner = pets
            .nth(slot % count.max(1))
            .map(|id| (id, margin.names.get(&id).map_or("", String::as_str)));
        let ink = |done, clue, point| Ink {
            done,
            clue,
            delta: point - pos,
        };
        let invitation = shoal
            .signals
            .iter()
            .enumerate()
            .find_map(|(i, signal)| match signal {
                wild::Signal::Listening { south, .. } => Some(pump::bank(i as u8, *south)),
                _ => None,
            });
        let wheel = shoal.wheel;
        let boot = if let Some(bank) = invitation {
            ink(true, "hand", bank)
        } else if let Some(r) = wheel.run {
            if r.impact == Some(spray::Impact::Reverse) && !r.owned() {
                ink(true, "hand", pump::bank(r.call.slot, r.call.south))
            } else {
                ink(wheel.learned, "dodge", spray::mark())
            }
        } else {
            ink(wheel.learned || count > 0, "boot", spray::mark())
        };
        let arch = if let Some(run) = state.arch_run.filter(|_| !state.planked) {
            ink(false, run.hint().trim_start_matches("orun-nell-"), orun::crew::centre(run.mark()))
        } else if !state.planked && state.logs == 0 && !state.felled && !pulse.irrigated {
            ink(false, "tree", orun::trunk())
        } else {
            ink(state.planked || pulse.irrigated, "step", orun::plank_rim())
        };
        let beds = if state.jug.carried > 0 || pulse.irrigated {
            ink(pulse.irrigated, "pour", jug::bed())
        } else if state.jug.remaining() > 0 {
            ink(false, "fill", jug::pool())
        } else {
            ink(false, "dew", pump::doorway())
        };
        let flowers = self
            .field_notes()
            .iter()
            .any(|n| matches!(n.sign, Sign::Cross))
            || f.grove.courier.is_some_and(|c| c.trips > 0);
        let garden = Ink {
            done: flowers,
            clue: if f.grove.courier.is_some() {
                "carry"
            } else {
                "flower"
            },
            delta: self.field_bearing(Page::Pleatwing)?,
        };
        let observer = (!self.can_tend_pump()).then_some(if self.orun_land_registry {
            "shared"
        } else {
            "guest"
        });
        let mut lines = [
            boot,
            arch,
            beds,
            garden,
            ink(pulse.notes > 0, observer.unwrap_or("pulse"), pump::trough()),
            ink(pulse.sight.is_some(), observer.unwrap_or("roof"), pump::ring()),
        ];
        let stamp = self.keeper_stamp();
        let lead = stamp.and_then(|s| margin.lead(s));
        let inspected = stamp.is_some_and(|s| margin.inspected.contains(&s.request));
        let garden_open = f.grove.visible() && f.grove.courier.is_none_or(|c| c.keeper == actor);
        let called = invitation.is_some() || wheel.run.is_some();
        let next = if !pulse.irrigated
            && state.jug.carried > 0
            && pulse.stage == pump::Stage::Running
            && invitation.is_none()
            && wheel.run.is_none()
        {
            Some(Beds)
        } else {
            let normal = suggest(&lines, pulse, called, garden_open);
            if called || pulse.answered() || pulse.stage != pump::Stage::Running {
                normal
            } else {
                match lead {
                    Some(Keepsake::Hammer) if !arch.done => {
                        let rim = orun::plank_rim();
                        if !inspected && !state.felled && state.logs == 0 && state.arch_run.is_none() {
                            lines[Arch as usize] = ink(false, "footing", rim);
                        }
                        Some(Arch)
                    },
                    Some(Keepsake::Book) if !boot.done && pulse.colony.live != 0 => {
                        lines[Wheel as usize] = ink(false, "track", spray::mark());
                        Some(Wheel)
                    },
                    Some(Keepsake::Compass) if pulse.sight.is_none() && self.can_tend_pump() => {
                        Some(Ring)
                    },
                    Some(Keepsake::Whistle) if count == 0 => {
                        if let Some(at) = whistle(pulse, shoal, actor, pos) {
                            lines[Wheel as usize] = ink(false, "whistle", at);
                            Some(Wheel)
                        } else {
                            normal
                        }
                    },
                    Some(Keepsake::Sword)
                        if !arch.done && !dew.sleeping && !state.felled && state.logs == 0 && state.arch_run.is_none() =>
                    {
                        if !inspected {
                            lines[Arch as usize] = ink(false, "escort", dew.pos);
                        }
                        Some(Arch)
                    },
                    Some(Keepsake::Seed) if !garden.done && garden_open => Some(Garden),
                    _ => normal,
                }
            }
        };
        let rubbing = margin.rubbing(stamp.map_or(actor, |s| s.request));
        let hub = if let Some(bank) = invitation {
            ink(false, "hand", bank)
        } else if let Some(bank) = whistle(pulse, shoal, actor, pos) {
            ink(false, "whistle", bank)
        } else if let Some(i) = shoal
            .roost
            .iter()
            .position(|seat| seat.is_some_and(|r| r.keeper == actor))
        {
            ink(false, "home", wild::perch(i as u8))
        } else {
            ink(false, "empty", spray::mark())
        };
        let trails = [
            ink(false, "key", rinse::socket()),
            hub,
            ink(
                false,
                "petal",
                common_net::msg::orun::wing::downwind(super::pollen::Bloom::Bell),
            ),
            paw(pulse.joint, state.gallery, pos),
            ink(
                pulse.notes > 0,
                observer.unwrap_or("pulse"),
                pump::trough(),
            ),
        ];
        Some(Card {
            rubbing,
            trails,
            guide: rubbing.guide(
                wheel.learned
                    && !called
                    && (pulse.answered() || pulse.stage == pump::Stage::Running),
            ),
            lines,
            founder: state.first_arch,
            carpenter: state.arch,
            stamp,
            lead,
            next,
            answered: pulse.answered(),
            heard: margin.heard,
            quiet: margin.quiet,
            runner,
            count,
            guest: !self.orun_is_host && !self.orun_land_registry,
        })
    }

    pub fn mark_nell(&mut self, pencil: Pencil) {
        let stamp = self.keeper_stamp();
        let allowed = match &pencil {
            Pencil::TurnLead => stamp.is_some() && self.nell(0).is_some_and(|c| !c.answered),
            Pencil::Name(id, name) => {
                fits(name)
                    && (0..=wild::COUNT).any(|slot| {
                        self.nell(slot)
                            .and_then(|c| c.runner)
                            .is_some_and(|(who, _)| who == *id)
                    })
            },
            Pencil::FitVane => self.orun_pulse().is_some_and(pump::Pulse::can_fit_vane),
            Pencil::Heard => self.nell(0).is_some_and(|c| c.answered),
            Pencil::Pin(_) | Pencil::LongRinse(_) => self.nell(0).is_some(),
            Pencil::Quiet(_) => true,
        };
        if !allowed {
            return;
        }
        let key = stamp.map(|s| s.request).or_else(|| self.crew_player());
        if let Some(j) = self.orun_journal.as_mut() {
            match pencil {
                Pencil::Pin(pin) => {
                    if let Some(key) = key {
                        j.margin.wax.entry(key).or_default().select(pin);
                        if pin.is_some() {
                            j.margin.quiet = false;
                        }
                    }
                },
                Pencil::LongRinse(long) => {
                    if let Some(key) = key {
                        j.margin.wax.entry(key).or_default().long = long;
                    }
                },
                Pencil::Name(id, name) if name.trim().is_empty() => {
                    j.margin.names.remove(&id);
                },
                Pencil::Name(id, name) => {
                    j.margin.names.insert(id, name.trim().into());
                },
                Pencil::TurnLead => {
                    if let Some(stamp) = stamp {
                        j.margin.turn(stamp);
                    }
                },
                Pencil::FitVane => {
                    if let Some(key) = key {
                        j.margin.vanes.insert(key);
                    }
                },
                Pencil::Heard => j.margin.heard = true,
                Pencil::Quiet(quiet) => j.margin.quiet = quiet,
            }
            if let Err(e) = j.margin.save(&j.path) {
                tracing::warn!(?e, "Nell's annotations will only last this session");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paw_follows_both_arrival_orders_and_a_late_backfill() {
        use orun::{
            clutch::{Nest, Route},
            gallery,
            sounding::Head,
            warning::Cut,
        };
        let mut j = pump::Joint::default();
        let pos = gallery::cell(4).unwrap().as_::<f32>() - Vec3::unit_x();
        let walk = (15 << 4) | (15 << 16);
        assert_eq!(paw(j, 0, pos).clue, "knocks");
        j.trial.cut = Cut::Groove;
        assert_eq!(paw(j, 0, pos).clue, "cast-bell");
        j.trial.cut = Cut::Uncut;
        j.clutch.nest = Nest::Family(Route::Roof);
        assert_eq!(paw(j, 0, pos).clue, "copy-paw");
        j.trial.rack.head = Head::Traced;
        assert!(paw(j, walk, pos).done);
        assert_eq!(paw(j, walk ^ (1 << 17), pos).clue, "shoulders");
        assert_eq!(paw(j, walk ^ (1 << 7), pos).clue, "boots");
        j.load = 6;
        assert_eq!(paw(j, walk, pos).clue, "timber");
        j.clutch.nest = Nest::Low;
        j.exposed = true;
        assert_eq!(paw(j, walk, pos).clue, "wet-paw");
    }

    #[test]
    fn the_answer_depends_only_on_shared_evidence_in_any_order() {
        let mut p = pump::Pulse::default();
        p.colony.live = 63;
        let mut lines = [Ink {
            done: false,
            clue: "",
            delta: Vec3::zero(),
        }; 6];
        assert_eq!(suggest(&lines, p, false, true), Some(Wheel));
        lines[0].done = true;
        assert_eq!(suggest(&lines, p, false, true), Some(Arch));
        p.irrigated = true;
        lines[2].done = true;
        assert_eq!(suggest(&lines, p, false, true), Some(Garden));
        p.sight = Some(420);
        assert_eq!(suggest(&lines, p, false, true), Some(Bowl));
        p.notes = 1;
        assert_eq!(suggest(&lines, p, true, true), None);
        p.sight = None;
        lines[4].done = true;
        assert_eq!(suggest(&lines, p, false, true), Some(Ring));
    }

    #[test]
    fn the_whistle_passes_hidden_moving_and_unreachable_animals() {
        let actor = Uuid::new_v4();
        let mut p = pump::Pulse::default();
        let mut shoal = wild::Shoal::default();
        let at = pump::bank(0, false);
        p.colony.live = 15;
        p.colony.banks = [7, 8];
        p.colony.moving = 2;
        assert_eq!(whistle(p, shoal, actor, at), Some(at));
        shoal.signals[0] = wild::Signal::Hidden(1);
        assert_eq!(whistle(p, shoal, actor, at), Some(pump::bank(2, false)));
        shoal.signals[2] = wild::Signal::Hidden(1);
        assert_eq!(whistle(p, shoal, actor, at), None);
    }

    #[test]
    fn each_keeper_has_a_private_changeable_pin_and_a_free_choice() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("orun-home-a.pending");
        fs::write(
            path.with_extension("nell.json"),
            br#"{"names":{},"heard":false,"quiet":false}"#,
        )
        .unwrap();
        let mut m = Margin::load(&path);
        let stamp = Stamp {
            request: Uuid::new_v4(),
            entry: Default::default(),
            starter: true,
        };
        let other = Stamp {
            request: Uuid::new_v4(),
            ..stamp
        };
        for expected in [
            Some(Keepsake::Book),
            Some(Keepsake::Compass),
            Some(Keepsake::Whistle),
            Some(Keepsake::Sword),
            Some(Keepsake::Seed),
            None,
            Some(Keepsake::Hammer),
        ] {
            assert_eq!(m.lead(stamp), expected);
            m.inspected.insert(stamp.request);
            m.turn(stamp);
            assert!(!m.inspected.contains(&stamp.request));
            m.save(&path).unwrap();
            m = Margin::load(&path);
            assert_eq!(m.lead(other), Some(Keepsake::Book));
        }
        assert_eq!(m.lead(stamp), Some(Keepsake::Book));
    }

    #[test]
    fn private_ink_survives_a_restart_and_preserves_damaged_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("orun-home-a.pending");
        let mut m = Margin::load(&path);
        let who = Uuid::new_v4();
        m.names.insert(who, "Pip".into());
        m.vanes.insert(who);
        m.heard = true;
        m.save(&path).unwrap();
        let read = Margin::load(&path);
        assert_eq!(read.names[&who], "Pip");
        assert!(read.heard);
        assert!(read.vanes.contains(&who));
        assert!(!read.vanes.contains(&Uuid::new_v4()));
        assert!(!Margin::load(&dir.path().join("orun-home-b.pending")).heard);
        fs::write(path.with_extension("nell.json"), "broken").unwrap();
        assert!(Margin::load(&path).save(&path).is_err());
        assert!(!fits("too\nlong") && !fits("123456789012345"));
    }
}
