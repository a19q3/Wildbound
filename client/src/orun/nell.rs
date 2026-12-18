//! Nell's card is a reading of existing evidence. It never advances the room,
//! grants a companion or makes an interaction depend on reading a page.
use super::{
    Client, Uuid, Vec3,
    field::{Page, Sign},
    jug, orun, pump,
};
use common_net::msg::orun::{spray, voyage::Port, wild};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};
use tempfile::NamedTempFile;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Margin {
    names: BTreeMap<Uuid, String>,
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
    pub lines: [Ink; 6],
    pub next: Option<Stop>,
    pub answered: bool,
    pub heard: bool,
    pub quiet: bool,
    pub guest: bool,
    pub runner: Option<(Uuid, &'a str)>,
    pub count: usize,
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
        let arch = if !state.planked && state.logs == 0 && !state.felled && !pulse.irrigated {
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
        let lines = [
            boot,
            arch,
            beds,
            garden,
            ink(pulse.notes > 0, "pulse", pump::trough()),
            ink(pulse.sight.is_some(), "roof", pump::ring()),
        ];
        let next = if !pulse.irrigated
            && state.jug.carried > 0
            && pulse.stage == pump::Stage::Running
            && invitation.is_none()
            && wheel.run.is_none()
        {
            Some(Beds)
        } else {
            suggest(
                &lines,
                pulse,
                invitation.is_some() || wheel.run.is_some(),
                f.grove.visible() && f.grove.courier.is_none_or(|c| c.keeper == actor),
            )
        };
        Some(Card {
            lines,
            next,
            answered: pulse.answered(),
            heard: margin.heard,
            quiet: margin.quiet,
            runner,
            count,
            guest: !self.orun_is_host,
        })
    }

    pub fn mark_nell(&mut self, pencil: Pencil) {
        let allowed = match &pencil {
            Pencil::Name(id, name) => {
                fits(name)
                    && (0..=wild::COUNT).any(|slot| {
                        self.nell(slot)
                            .and_then(|c| c.runner)
                            .is_some_and(|(who, _)| who == *id)
                    })
            },
            Pencil::Heard => self.nell(0).is_some_and(|c| c.answered),
            Pencil::Quiet(_) => true,
        };
        if !allowed {
            return;
        }
        if let Some(j) = self.orun_journal.as_mut() {
            match pencil {
                Pencil::Name(id, name) if name.trim().is_empty() => {
                    j.margin.names.remove(&id);
                },
                Pencil::Name(id, name) => {
                    j.margin.names.insert(id, name.trim().into());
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
    fn private_ink_survives_a_restart_and_preserves_damaged_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("orun-home-a.pending");
        let mut m = Margin::load(&path);
        let who = Uuid::new_v4();
        m.names.insert(who, "Pip".into());
        m.heard = true;
        m.save(&path).unwrap();
        let read = Margin::load(&path);
        assert_eq!(read.names[&who], "Pip");
        assert!(read.heard);
        assert!(!Margin::load(&dir.path().join("orun-home-b.pending")).heard);
        fs::write(path.with_extension("nell.json"), "broken").unwrap();
        assert!(Margin::load(&path).save(&path).is_err());
        assert!(!fits("too\nlong") && !fits("123456789012345"));
    }
}
