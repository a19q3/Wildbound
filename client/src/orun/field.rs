//! The field book belongs to one local player in one campaign. Only matched
//! room receipts can add observations. No action ever reads the book to
//! determine ownership, access or rewards.
use super::{Client, Journal, Talk, Uuid, Vec3, orun};
use common::orun::{Intent, Outcome, crew, sill};
use common_net::msg::orun::{
    dew::Decision,
    nursery::Care,
    pollen::{Bloom, Seed},
    pump,
    spring::{self, Find, Glass},
    terrace::{Spot, Tend},
    voyage::{Chart, Port},
    wild, wing,
};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::NamedTempFile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dewgullet,
    Wedgeknuckle,
    Pleatwing,
    Thimbleroot,
    Spoutail,
    Rillcomb,
    Claypalm,
    Dapplelid,
    Sighstep,
    Beadwalker,
    Moonseam,
    Palesleeve,
    Moltbag,
}

use Page::*;

pub const PAGES: [Page; 13] = [
    Dewgullet,
    Wedgeknuckle,
    Pleatwing,
    Thimbleroot,
    Spoutail,
    Rillcomb,
    Claypalm,
    Dapplelid,
    Sighstep,
    Beadwalker,
    Moonseam,
    Palesleeve,
    Moltbag,
];

impl Page {
    pub fn number(self) -> &'static str {
        match self {
            Dewgullet => "001",
            Wedgeknuckle => "002",
            Pleatwing => "003",
            Thimbleroot => "004",
            Spoutail => "005",
            Rillcomb => "007",
            Claypalm => "008",
            Dapplelid => "013",
            Sighstep => "022",
            Beadwalker => "026",
            Moonseam => "033",
            Palesleeve => "034",
            Moltbag => "055",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sign {
    Whistle,
    Recoil,
    Webbing,
    Condensation,
    Shutter,
    Nightpod,
    FirstLight,
    Friend,
    Relay,
    Order,
    Call,
    Fold,
    Open,
    Honey,
    Marsh,
    Cross,
    Hole,
    Plant,
    Prime,
    Rake,
    Press,
    Hood,
    Track,
    Decant,
    Wake,
    Lens,
    Sight,
    Store,
    Strut,
    Groove,
    Rescue,
    Flume,
    Spray,
    Windbreak,
    Sounding,
    Shore,
    Shed,
    Intervention,
    Bond,
}

impl Sign {
    pub fn page(self) -> Page {
        use Sign::*;
        match self {
            Whistle | Recoil | Friend | Relay | Spray | Webbing | Condensation | Shutter | Nightpod | FirstLight => Dewgullet,
            Order | Strut | Groove | Rescue | Flume | Sounding | Shore => Wedgeknuckle,
            Call | Fold | Open | Honey | Marsh | Cross | Windbreak => Pleatwing,
            Hole | Plant => Thimbleroot,
            Prime => Spoutail,
            Rake => Rillcomb,
            Press => Claypalm,
            Hood => Dapplelid,
            Track => Sighstep,
            Decant | Store => Beadwalker,
            Wake => Moonseam,
            Lens | Sight => Palesleeve,
            Shed | Intervention | Bond => Moltbag,
        }
    }

    fn work(intent: Intent, result: Outcome) -> Option<Self> {
        Some(match (intent, result) {
            (
                Intent::Crew {
                    order: crew::Order::Brace(_),
                    ..
                },
                Outcome::Ordered,
            ) => Self::Order,
            (Intent::TendSill { task, .. }, Outcome::SillTended) => match task {
                sill::Task::Prime => Self::Prime,
                sill::Task::Rake => Self::Rake,
                sill::Task::Press | sill::Task::Haul | sill::Task::Patch => Self::Press,
                sill::Task::Strut => Self::Strut,
                sill::Task::Groove => Self::Groove,
                sill::Task::NestEggs => Self::Rescue,
                sill::Task::FitFlume => Self::Flume,
                sill::Task::CastHead | sill::Task::TraceHead => Self::Sounding,
                sill::Task::Shore => Self::Shore,
                sill::Task::Unshore => return None,
                sill::Task::Knock | sill::Task::Scatter | sill::Task::LiftEggs |
                sill::Task::ReturnEggs | sill::Task::PackFlume => return None,
            },
            _ => return None,
        })
    }

    fn encounter(talk: Talk, result: Decision) -> Option<(Self, Option<Uuid>)> {
        let individual = Some(talk.individual);
        let Some(care) = talk.care else {
            return (result == Decision::Befriend).then_some((Self::Friend, individual));
        };
        if result != care.result() {
            return None;
        }
        let sign = match care {
            Care::FirstLight(_) => return Some((Self::FirstLight, individual)),
            Care::Trail(task) => {
                use common_net::msg::orun::mist::Task::*;
                match task {
                    Print => Self::Webbing,
                    Dew => Self::Condensation,
                    Weave | Screen => return Some((Self::Shutter, individual)),
                    Pick => return Some((Self::Nightpod, individual)),
                    Light => return None,
                }
            },
            Care::Wild(c) => {
                return Some((
                    match c.gesture {
                        wild::Gesture::Whistle => Self::Whistle,
                        wild::Gesture::Flinch => Self::Recoil,
                        wild::Gesture::Bond => Self::Friend,
                        wild::Gesture::Send => Self::Relay,
                        wild::Gesture::Lure | wild::Gesture::Screen => Self::Spray,
                    },
                    individual,
                ));
            },
            Care::Wing(w) => {
                return Some((
                    match w {
                        wing::Task::Invite(_) => Self::Call,
                        wing::Task::Reach(_) => Self::Fold,
                        wing::Task::Bond(_) => Self::Open,
                        wing::Task::Send(Seed::Honey) => Self::Honey,
                        wing::Task::Send(Seed::Marsh) => Self::Marsh,
                        wing::Task::Collect(_) => Self::Cross,
                    },
                    individual,
                ));
            },
            // The garden helper acts through the primary carrier's order
            // slot. Never label it with that carrier's identity.
            Care::Flower(super::pollen::Task::Save(..)) => Self::Cross,
            Care::Terrace(job) => match job {
                Tend::Stamp(_) => Self::Hole,
                Tend::Plant(..) => Self::Plant,
                Tend::Spread(_) => Self::Hood,
                Tend::Decant => Self::Decant,
                Tend::Store(_) => Self::Store,
                Tend::Turn(_) => Self::Windbreak,
                Tend::Fill(_) => return None,
            },
            Care::Survey(job) => match job {
                Find::Listen(_) => Self::Track,
                Find::Wake => Self::Wake,
                Find::Polish => Self::Lens,
                Find::Align => Self::Sight,
                Find::Chart => return None,
            },
            _ => return None,
        };
        Some((sign, None))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub observed: Vec<Sign>,
    pub individual: Option<Uuid>,
    pub first: i64,
    pub last: i64,
    pub visits: u32,
    pub sign: Sign,
    revision: i64,
}

#[derive(Default)]
pub(super) struct Book {
    notes: Vec<Note>,
    unavailable: bool,
}

impl Book {
    pub(super) fn load(path: &Path) -> Self {
        match fs::read(path.with_extension("field.json")) {
            Ok(bytes) => {
                if let Ok(notes) = serde_json::from_slice(&bytes) {
                    return Self {
                        notes,
                        unavailable: false,
                    };
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Self::default(),
            Err(_) => {},
        }
        tracing::warn!("Could not load the local field notes");
        Self {
            unavailable: true,
            ..Default::default()
        }
    }

    fn record(&mut self, path: &Path, sign: Sign, individual: Option<Uuid>, revision: i64) {
        let page = sign.page();
        let old = self
            .notes
            .iter()
            .position(|n| n.sign.page() == page && n.individual == individual);
        if old.is_some_and(|i| self.notes[i].revision >= revision) {
            return;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let mut note = old.map(|i| self.notes.remove(i)).unwrap_or(Note {
            first: now,
            last: now,
            visits: 0,
            observed: Vec::new(),
            sign,
            individual,
            revision,
        });
        if !note.observed.contains(&sign) {
            note.observed.push(sign);
        }
        note.sign = sign;
        note.last = now;
        note.visits = note.visits.saturating_add(1);
        note.revision = revision;
        self.notes.insert(0, note);
        if !self.unavailable
            && let Err(e) = self.save(path)
        {
            tracing::warn!(?e, "Could not save the local field notes");
        }
    }

    fn range(&mut self, path: &Path, note: common_net::msg::orun::RangeNote) {
        use common_net::msg::orun::RangeSign;
        let sign = match note.sign {
            RangeSign::Shed => Sign::Shed,
            RangeSign::Intervention => Sign::Intervention,
            RangeSign::Bond => Sign::Bond,
        };
        if let Ok(beat) = i64::try_from(note.beat) {
            self.record(path, sign, Some(note.individual), beat);
        }
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        let mut file = NamedTempFile::new_in(path.parent().unwrap())?;
        serde_json::to_writer(&mut file, &self.notes)?;
        file.persist(path.with_extension("field.json"))
            .map_err(|e| e.error)?;
        Ok(())
    }
}

impl Journal {
    pub(super) fn note_work(&mut self, intent: Intent, receipt: orun::Receipt) {
        if let Some(sign) = Sign::work(intent, receipt.outcome) {
            self.book.record(&self.path, sign, None, receipt.revision);
        }
    }

    pub(super) fn note_encounter(&mut self, talk: Talk, reply: super::Reply) {
        if let Some((sign, id)) = Sign::encounter(talk, reply.result) {
            self.book.record(&self.path, sign, id, reply.revision);
        }
    }
}

impl Client {
    pub(crate) fn note_range(&mut self, note: common_net::msg::orun::RangeNote) {
        if let Some(journal) = &mut self.orun_journal {
            journal.book.range(&journal.path, note);
        }
    }

    /// Shared chart entries come from the room, never the personal note cache.
    pub fn expedition_chart(&self) -> &Chart { &self.orun_chart }

    pub fn field_notes(&self) -> &[Note] {
        self.orun_journal
            .as_ref()
            .map_or(&[], |j| j.book.notes.as_slice())
    }

    /// Straight-line bearing to the current working site. Never project
    /// a home coordinate onto the Pelagos delta.
    pub fn field_bearing(&self, page: Page) -> Option<Vec3<f32>> {
        if page == Moltbag {
            use common::comp::{Body, Pos, quadruped_small};
            use specs::Join;
            let here = self.position()?;
            return (&self.state.read_storage::<Body>(), &self.state.read_storage::<Pos>())
                .join()
                .filter_map(|(body, at)| match body {
                    Body::QuadrupedSmall(b) if b.species == quadruped_small::Species::Moltbag => Some(at.0 - here),
                    _ => None,
                })
                .filter(|d| d.magnitude_squared() <= 64. * 64.)
                .min_by(|a, b| a.magnitude_squared().total_cmp(&b.magnitude_squared()));
        }
        if self.orun_chart.port != Port::Orun {
            return None;
        }
        let f = self.dewgullet()?.family?;
        if page == Dewgullet {
            if let Some(run) = f.shoal.wheel.run {
                return Some(run.pose().0 - self.position()?);
            }
            for (i, signal) in f.shoal.signals.iter().enumerate() {
                if let wild::Signal::Listening { south, .. } = signal {
                    return Some(pump::bank(i as u8, *south) - self.position()?);
                }
            }
        }
        let target = match page {
            Dewgullet if f.lane.pool != f.lane.saddle => {
                use common_net::msg::orun::mist::Site;
                if f.lane.pool { Site::Saddle.feet() } else { Site::Pool.feet() }
            },
            Dewgullet if f.lane.matched() && (f.lane.ripe || !f.lane.spent && f.egg.is_none()) => {
                common_net::msg::orun::mist::Site::Lamp.feet()
            },
            Dewgullet if !f.shoal.wheel.learned => common_net::msg::orun::spray::mark(),
            Dewgullet if !self.orun?.planked && self.dewgullet()?.deliveries == 0 => orun::plank_rim(),
            Dewgullet => pump::doorway(),
            Wedgeknuckle if self.clutch_trail().is_some() => {
                let way = self.clutch_trail()?;
                if way == orun::clutch::Trail::Cradle { orun::clutch::target(true) } else { orun::feet(way.point()) }
            },
            Wedgeknuckle if self.west_post() || (self.orun?.yard.is_none()
                && self.orun_pulse().is_some_and(|p| p.sight.is_some())) => orun::warning::target(),
            Wedgeknuckle => self.orun?.yard.map_or_else(
                || orun::feet(Vec3::new(122, 384, 24)),
                |y| crew::centre(y.source),
            ),
            Pleatwing => match (f.grove.phase, f.grove.courier) {
                (wing::Phase::Visit(k, _) | wing::Phase::Out(k, _), _) => {
                    wing::downwind(wing::donor(k))
                },
                (wing::Phase::Return(..), _) => wing::downwind(Bloom::Bell),
                (_, Some(c)) if c.pollen.is_some() => wing::downwind(Bloom::Bell),
                _ if !f.grove.visible() => Bloom::Sun.downwind(),
                _ => wing::downwind(if self.orun?.jug.watered < 2 {
                    Bloom::Wild
                } else {
                    Bloom::Sun
                }),
            },
            Thimbleroot => Spot::Track(f.plot.terrace.holes.min(2)).feet(),
            Spoutail | Rillcomb | Claypalm => sill::brush_target(),
            Dapplelid => Spot::Hood.feet(),
            Beadwalker => Spot::Basin.feet(),
            Sighstep => Find::Listen(f.survey.stops).point(),
            Moonseam if f.survey.swim > 0 => spring::bank(),
            Moonseam => spring::shore(),
            Moltbag => return None,
            Palesleeve => match f.survey.glass {
                Glass::Fog => spring::lens(),
                Glass::Clear => spring::sight(),
                Glass::Aligned => spring::bank(),
            },
        };
        Some(target - self.position()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orun::{Reply, orun_profile};
    use std::time::Instant;

    #[test]
    fn moltbag_signs_share_one_individual_across_reconnect_and_ignore_replay() {
        use common_net::msg::orun::{RangeNote, RangeSign};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wild");
        let mut book = Book::load(&path);
        let mut entry = RangeNote { individual: Uuid::new_v4(), beat: 8, sign: RangeSign::Shed };
        book.range(&path, entry);
        let old = entry;
        entry.beat += 1;
        entry.sign = RangeSign::Intervention;
        book.range(&path, entry);
        let mut book = Book::load(&path);
        assert_eq!(book.notes[0].sign, Sign::Intervention);
        entry.beat += 3;
        entry.sign = RangeSign::Bond;
        book.range(&path, entry);
        book.range(&path, entry);
        book.range(&path, old);
        let notes = Book::load(&path).notes;
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].visits, 3);
        assert_eq!(notes[0].individual, Some(old.individual));
        assert_eq!(notes[0].observed, [Sign::Shed, Sign::Intervention, Sign::Bond]);
        assert_eq!(notes[0].sign, Sign::Bond);
        assert_eq!(notes[0].sign.page().number(), "055");
    }

    #[test]
    fn a_personal_page_survives_reconnect_without_counting_a_receipt_twice() {
        let dir = tempfile::tempdir().unwrap();
        let profile = orun_profile("bell".into());
        let actor = Uuid::new_v4();
        let now = Instant::now();
        let open = |p| Journal::open(dir.path(), &profile, p, now).unwrap();
        let mut talk = Talk {
            id: Uuid::new_v4(),
            individual: Uuid::new_v4(),
            epoch: 1,
            sequence: 5,
            install: None,
            care: Some(Care::Wing(wing::Task::Invite(Seed::Honey))),
        };
        let mut reply = Reply {
            id: talk.id,
            revision: 7,
            replay: false,
            result: Decision::Declined,
        };
        let mut j = open(actor);
        j.stage_carrier(talk, now).unwrap();
        j.carrier_reply(reply).unwrap();
        assert!(j.book.notes.is_empty());
        reply.result = Decision::Pollination;
        reply.replay = true;
        for _ in 0..2 {
            open(actor).stage_carrier(talk, now).unwrap();
            open(actor).carrier_reply(reply).unwrap();
        }
        let mut j = open(actor);
        assert_eq!(j.book.notes.len(), 1);
        assert_eq!(j.book.notes[0].visits, 1);
        let first = j.book.notes[0].first;
        talk.id = Uuid::new_v4();
        talk.care = Some(Care::Wing(wing::Task::Bond(Seed::Honey)));
        j.stage_carrier(talk, now).unwrap();
        j.carrier_reply(Reply {
            id: talk.id,
            revision: 8,
            result: Decision::Captured,
            replay: false,
        })
        .unwrap();
        let entry = open(actor).book.notes.remove(0);
        assert_eq!(
            (entry.first, entry.visits, entry.sign, entry.individual),
            (first, 2, Sign::Open, Some(talk.individual))
        );
        assert!(open(Uuid::new_v4()).book.notes.is_empty());
        let other = orun_profile("other".into());
        assert!(
            Journal::open(dir.path(), &other, actor, now)
                .unwrap()
                .book
                .notes
                .is_empty()
        );
        talk.id = Uuid::new_v4();
        talk.individual = Uuid::new_v4();
        j.stage_carrier(talk, now).unwrap();
        j.carrier_reply(Reply {
            id: talk.id,
            revision: 9,
            result: Decision::Captured,
            replay: false,
        })
        .unwrap();
        assert_eq!(open(actor).book.notes.len(), 2);
    }

    #[test]
    fn only_finished_work_adds_a_west_post_note() {
        let work = |task, outcome| Sign::work(Intent::TendSill { epoch: 1, event: 4, task }, outcome);
        assert_eq!(work(sill::Task::Knock, Outcome::SillTended), None);
        assert_eq!(work(sill::Task::LiftEggs, Outcome::SillTended), None);
        assert_eq!(work(sill::Task::PackFlume, Outcome::SillTended), None);
        for (task, sign) in [
            (sill::Task::Strut, Sign::Strut),
            (sill::Task::Groove, Sign::Groove),
            (sill::Task::NestEggs, Sign::Rescue),
            (sill::Task::FitFlume, Sign::Flume),
            (sill::Task::CastHead, Sign::Sounding),
            (sill::Task::TraceHead, Sign::Sounding),
            (sill::Task::Shore, Sign::Shore),
        ] {
            assert_eq!(work(task, Outcome::Stale), None);
            assert_eq!(work(task, Outcome::SillTended), Some(sign));
            assert_eq!(sign.page(), Wedgeknuckle);
        }
    }

    #[test]
    fn helper_records_require_success_and_never_borrow_a_carrier_id() {
        let dir = tempfile::tempdir().unwrap();
        let profile = orun_profile("silt".into());
        let now = Instant::now();
        let actor = Uuid::new_v4();
        let open = || Journal::open(dir.path(), &profile, actor, now).unwrap();
        for outcome in [Outcome::OutOfReach, Outcome::SillTended] {
            let mut j = open();
            j.stage(
                Intent::TendSill {
                    epoch: 1,
                    event: 0,
                    task: sill::Task::Rake,
                },
                4,
                now,
            )
            .unwrap();
            let id = j.read().unwrap().unwrap().id;
            j.acknowledge(
                orun::Receipt {
                    id,
                    outcome,
                    revision: 5,
                    replay: false,
                },
                now,
            )
            .unwrap();
            assert_eq!(
                j.book.notes.len(),
                usize::from(outcome == Outcome::SillTended)
            );
        }
        assert_eq!(open().book.notes[0].sign.page(), Rillcomb);
        let t = Talk {
            id: Uuid::new_v4(),
            individual: Uuid::new_v4(),
            epoch: 1,
            sequence: 8,
            install: None,
            care: Some(Care::Survey(Find::Wake)),
        };
        assert_eq!(
            Sign::encounter(t, Decision::Surveyed),
            Some((Sign::Wake, None))
        );
        let path = open().path.with_extension("field.json");
        fs::write(&path, b"unfinished").unwrap();
        let mut j = open();
        j.stage_carrier(t, now).unwrap();
        j.carrier_reply(Reply {
            id: t.id,
            revision: 9,
            replay: false,
            result: Decision::Surveyed,
        })
        .unwrap();
        assert_eq!(fs::read(path).unwrap(), b"unfinished");
        assert!(open().carrier.is_none());
    }
}
