//! The passage clock is the room's active millisecond clock. Positions in
//! each port are local. Only the transport adapter knows the chunk offsets.
use common::{
    comp::{Pos, Vel},
    orun,
    terrain::exploration,
    uuid::Uuid,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vek::{Vec2, Vec3};

pub const NOTICE: i64 = 60_000;
pub const CONTACT: i64 = 20 * 60_000;
pub const WARNING: i64 = 5 * 60_000;
pub const INTERVAL: i64 = CONTACT + 5 * 60_000;
pub const FLOW: i64 = 45_000;
pub const PACKET: i64 = 30_000;
pub const CENTRE: Vec2<i32> = Vec2::new(496, 496);
pub const RADIUS: i32 = 64;

// An expedition accepted by the original delta build must still be able
// to disembark and take the packet after an upgrade.
pub const ORIGINAL: [u8; 32] = [
    0x92, 0x9e, 0x25, 0x17, 0x49, 0xe8, 0x00, 0x5f, 0xbb, 0x2e, 0xf1, 0x59, 0x76, 0x5f, 0x4f, 0xa1,
    0x70, 0x62, 0x57, 0xb3, 0x7a, 0xfa, 0xd3, 0xd0, 0x9d, 0xc6, 0xf5, 0xe4, 0xd9, 0x8e, 0x04, 0xc7,
];

// The deck build has no intake, even on its later dry crossings.
pub const TREAD: [u8; 32] = [
    0xbf, 0x0d, 0x4d, 0x2a, 0x92, 0x8e, 0x31, 0xc1, 0x7e, 0xf5, 0x23, 0x09, 0x94, 0x7a, 0x0d, 0xe4,
    0xdf, 0xbc, 0xf6, 0x98, 0x33, 0xd8, 0x29, 0xb8, 0x8d, 0x17, 0x90, 0x22, 0x10, 0xfa, 0xf6, 0xb2,
];

/// Twin arches predate the east pull. Keep the intake available until return.
pub const ARCHES: [u8; 32] = [
    0x42, 0x79, 0x9d, 0x53, 0xd8, 0x3b, 0xf7, 0x98, 0x89, 0xa3, 0x08, 0xcf, 0x0e, 0x92, 0x56, 0x80,
    0xdb, 0xc4, 0xd2, 0xfb, 0xf8, 0x24, 0x5d, 0x91, 0x70, 0x58, 0xc8, 0xf1, 0xbe, 0xf9, 0x8d, 0x00,
];

/// The previous landing included the ink crossing but no salt study.
pub const INK: [u8; 32] = [
    0x15, 0x7a, 0x1c, 0xab, 0x08, 0x01, 0x6e, 0x35, 0x15, 0x5c, 0xd6, 0xb0, 0xb8, 0x98, 0x8a, 0xce,
    0x47, 0xf8, 0xce, 0x63, 0xe7, 0x32, 0xff, 0xf9, 0xb5, 0x7b, 0x80, 0xe6, 0x4d, 0x72, 0xbd, 0x6a,
];

/// Version 36 includes the salt flats and the east pull.
pub const SALT: [u8; 32] = [
    0x61, 0xcd, 0x17, 0x33, 0xc4, 0xa6, 0x36, 0x06, 0x00, 0x1b, 0x14, 0x87, 0x0e, 0xc2, 0x6b, 0x2e,
    0x31, 0xb3, 0x5a, 0x13, 0xee, 0x78, 0x57, 0xb6, 0x18, 0xb9, 0xf5, 0xff, 0x22, 0x9e, 0xd2, 0x4c,
];

// Protocol 51 hashed this module into both destinations. Keep both
// landings available for crews and their historical receipts.
pub const DELTA_51: [u8; 32] = [
    0x76, 0x1e, 0xda, 0x87, 0xee, 0x0e, 0xd5, 0x6e, 0x8e, 0xbb, 0xfe, 0xb6, 0x8f, 0x1d, 0x04, 0x1f,
    0xdc, 0xc7, 0x29, 0x85, 0x24, 0xa3, 0x38, 0x22, 0x86, 0xe0, 0xf7, 0xc6, 0xfb, 0x90, 0x52, 0x4c,
];
pub const CALDERA_51: [u8; 32] = [
    0xe3, 0x3a, 0xcb, 0x5c, 0x93, 0x43, 0x9d, 0x12, 0x94, 0xee, 0xf9, 0xb4, 0xc9, 0xcb, 0xf4, 0x95,
    0x85, 0x5c, 0x1b, 0x7d, 0xf2, 0x06, 0x88, 0x21, 0x64, 0xdc, 0x87, 0x79, 0xaf, 0xdc, 0x44, 0x68,
];

pub mod span;
pub use span::Crossing;
pub mod furnace;
use furnace::{CALDERA, Choice, Strike, Tools, furnace};

pub fn supported(package_id: [u8; 32]) -> bool {
    matches!(package_id, ORIGINAL | TREAD | ARCHES | INK | SALT | DELTA_51 | CALDERA_51) || package_id == package() || package_id == furnace::package()
}

pub const RINSE_MS: i64 = 30_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaltUse {
    Rinse,
    Study,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaltMark {
    pub voyage: Uuid,
    pub encounter: i64,
    pub keeper: Uuid,
    pub active_ms: i64,
    pub revision: i64,
    pub choice: SaltUse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Jaw {
    Caked,
    Filtering,
    Clean(SaltUse),
}

pub const TRAIL_MS: i64 = 8_000;
pub const SHORE_SPAN: u8 = 3;
pub const SHORE_DROP: u8 = 1;

/// Shellscript follows the exposed southern edge of the flooded gap.
/// Observation time is measured by the room, even across a publisher change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ink {
    pub voyage: Uuid,
    pub encounter: i64,
    pub west: Uuid,
    pub start_ms: i64,
    pub reading: Option<Reading>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    pub east: Uuid,
    pub active_ms: i64,
    pub revision: i64,
    pub span: u8,
    pub drop: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shore {
    West,
    Crossing(i64),
    East,
    Learned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Branch {
    Fish,
    Draw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Yield {
    Aboard,
    Shoal,
    Stored,
    Lost,
}

/// One setting per contact, shared across repeat trips by the whole crew.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sounding {
    pub voyage: Uuid,
    pub encounter: i64,
    pub keeper: Uuid,
    pub active_ms: i64,
    pub branch: Branch,
    pub result: Yield,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intake {
    Hidden,
    Exposed,
    Set(Branch),
}

/// Approval comes from a committed Broken Arch fitting. The plan contains
/// neither the original blocks nor permission to draw from the store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreadPlan {
    pub author: Uuid,
    pub revision: i64,
    pub version: u8,
}

impl TreadPlan {
    pub fn bill() -> (i64, i64) {
        use orun::work::Tile;
        (Tile::Footing.cost().fill, Tile::Deck.cost().logs)
    }

    pub fn affordable(soil: i64, free_logs: i64) -> bool {
        let (earth, timber) = Self::bill();
        soil > earth && free_logs >= timber // leave one soil for the fare
    }

    pub fn cells() -> [Vec3<i32>; 3] {
        let anchor = Self::pier() + Vec3::unit_z();
        orun::plank_cells().map(|p| anchor + Vec3::unit_x() * (p.y - orun::plank_cells()[1].y))
    }

    pub fn pier() -> Vec3<i32> { (CENTRE + Vec2::new(15, 18)).with_z(orun::SEA) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Walk {
    Original,
    Dry,
    Flooded,
    Bridged,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Site {
    #[default]
    Empty,
    Installed,
    Salvaged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screen {
    pub voyage: Uuid,
    pub encounter: i64,
    pub case: Uuid,
    pub landed_ms: i64,
}

pub fn package() -> [u8; 32] {
    static HASH: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    *HASH.get_or_init(|| {
        Sha256::new()
            .chain_update(include_bytes!("../../../../../world/src/pelagos.rs"))
            .chain_update(include_bytes!("voyage.rs"))
            .chain_update(include_bytes!("voyage/span.rs"))
            .chain_update(include_bytes!("../../../../src/orun/work/plan/span.rs"))
            .finalize()
            .into()
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Port {
    #[default]
    Orun,
    Pelagos,
    Mordane,
}

pub fn delta(x: i32, y: i32) -> Vec3<f32> {
    (CENTRE + Vec2::new(x, y))
        .with_z(orun::SEA + 2)
        .as_::<f32>()
        + Vec3::new(0.5, 0.5, 0.)
}

impl Port {
    pub fn berth(self) -> Vec3<f32> {
        match self {
            Self::Orun => orun::feet(Vec3::new(110, 405, 24)),
            Self::Pelagos => delta(0, 0),
            Self::Mordane => furnace(0, 0),
        }
    }

    pub fn landing(self, seat: usize) -> Vec3<f32> {
        self.berth()
            + Vec3::new(
                [-1., 1., -1., 1.][seat.min(3)],
                if seat < 2 { 1. } else { 3. },
                0.,
            )
    }

    pub fn constrain(self, seat: usize, p: &mut Pos, v: &mut Vel) -> bool {
        let near = |centre: Vec2<i32>| {
            let d = p.0.xy() - centre.as_::<f32>();
            d.x.abs().max(d.y.abs()) <= RADIUS as f32 + 8.
        };
        let centre = if self == Self::Mordane { CALDERA } else { CENTRE };
        let local = p.0.xy() - centre.as_::<f32>();
        match self {
            Port::Orun if !near(CENTRE) && !near(CALDERA) => return exploration::constrain(p, v),
            Port::Pelagos | Port::Mordane
                if near(centre)
                    && p.0.z > (orun::SEA - 8) as f32
                    && p.0
                        .into_array()
                        .into_iter()
                        .chain(v.0.into_array())
                        .all(f32::is_finite) =>
            {
                let mut changed = false;
                for axis in 0..2 {
                    let r = RADIUS as f32 - 0.5;
                    let d = local[axis];
                    if d.abs() > r {
                        p.0[axis] = centre[axis] as f32 + d.clamp(-r, r);
                        if v.0[axis] * d > 0. {
                            v.0[axis] = 0.;
                        }
                        changed = true;
                    }
                }
                return changed;
            },
            _ => {},
        }
        *p = Pos(self.landing(seat));
        *v = Vel::zero();
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kit {
    Pot,
    Sling(Uuid),
    Bank,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seat {
    pub keeper: Uuid,
    pub kit: Option<Kit>,
    pub cargo: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Passage {
    pub id: Uuid,
    pub encounter: i64,
    pub opens: i64,
    pub packages: [[u8; 32]; 2],
    pub crew: Vec<Seat>,
    #[serde(default)]
    pub flooded: bool,
    #[serde(default)]
    pub deck: Option<TreadPlan>,
    #[serde(default)]
    pub span: Option<Crossing>,
}

impl Passage {
    fn has_salt(&self) -> bool {
        matches!(self.packages[1], SALT | DELTA_51) || self.packages[1] == package()
    }

    pub fn destination(&self) -> Port {
        if self.packages[1] == CALDERA_51 || self.packages[1] == furnace::package() { Port::Mordane } else { Port::Pelagos }
    }

    pub fn seat(&self, actor: Uuid) -> Option<&Seat> {
        self.crew.iter().find(|s| s.keeper == actor)
    }

    pub fn pet(&self) -> Option<Uuid> {
        self.crew.iter().find_map(|s| match s.kit {
            Some(Kit::Sling(id)) => Some(id),
            _ => None,
        })
    }

    pub fn ready(&self) -> bool { self.crew.iter().all(|s| s.kit.is_some()) }

    pub fn closes(&self) -> i64 { self.opens + CONTACT }
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chart {
    pub sequence: i64,
    pub first: Option<i64>,
    pub passage: Option<Passage>,
    pub port: Port,
    /// The home berths outlive the manifest so returning keepers do not
    /// all materialize in the same cell.
    pub returning: Vec<Uuid>,
    pub latch_until: Option<i64>,
    /// Serial of the case holding the reed cutting.
    pub sample: Option<Uuid>,
    pub filter: bool,
    #[serde(default)]
    pub first_landing: Option<i64>,
    #[serde(default)]
    pub plan: Option<TreadPlan>,
    #[serde(default)]
    pub site: Site,
    #[serde(default)]
    pub screen: Option<Screen>,
    #[serde(default)]
    pub sounding: Option<Sounding>,
    #[serde(default)]
    pub ink: Option<Ink>,
    /// The last tide mark and the first study delivered with a live cutting.
    #[serde(default)]
    pub salt: Option<SaltMark>,
    #[serde(default)]
    pub lesson: Option<SaltMark>,
    #[serde(default)]
    pub strike: Option<Strike>,
    #[serde(default)]
    pub tools: Tools,
}

impl Chart {
    pub fn high_tide(&self, encounter: i64) -> bool {
        self.first_landing
            .is_some_and(|first| encounter > first && (encounter - first) % 2 == 1)
    }

    pub fn ebb(&self, encounter: i64) -> bool {
        self.first_landing
            .is_some_and(|first| encounter > first && !self.high_tide(encounter))
    }

    pub fn intake(&self) -> Intake {
        let Some(t) = self.passage.as_ref() else {
            return Intake::Hidden;
        };
        if self.port != Port::Pelagos || (!matches!(t.packages[1], ARCHES | INK) && !t.has_salt()) || !self.ebb(t.encounter) {
            return Intake::Hidden;
        }
        match self.sounding.filter(|s| s.encounter == t.encounter) {
            Some(s) => Intake::Set(s.branch),
            None => Intake::Exposed,
        }
    }

    pub fn shore(&self, now: i64) -> Option<Shore> {
        let t = self.passage.as_ref()?;
        if self.port != Port::Pelagos || !t.flooded || (t.packages[1] != INK && !t.has_salt())
            || !(t.opens..t.closes()).contains(&now) {
            return None;
        }
        match self.ink {
            None => Some(Shore::West),
            Some(ink) if ink.reading.is_some() => Some(Shore::Learned),
            Some(ink) if ink.voyage == t.id => {
                let elapsed = now.saturating_sub(ink.start_ms).max(0);
                Some(if elapsed >= TRAIL_MS { Shore::East } else { Shore::Crossing(elapsed) })
            },
            _ => None,
        }
    }

    pub fn jaw(&self, now: i64) -> Option<Jaw> {
        let t = self.passage.as_ref()?;
        if self.port != Port::Pelagos || !t.has_salt()
            || !(t.opens..t.closes()).contains(&now) {
            return None;
        }
        if let Some(mark) = self.salt.filter(|m| m.encounter == t.encounter) {
            return Some(Jaw::Clean(mark.choice));
        }
        if self.sample.is_some() { return None; }
        Some(if self.flowing(now) { Jaw::Filtering } else { Jaw::Caked })
    }

    pub fn can_scrape(&self, now: i64, choice: SaltUse) -> bool {
        self.jaw(now) == Some(Jaw::Filtering)
            && match choice {
                SaltUse::Study => self.lesson.is_none(),
                SaltUse::Rinse => self.passage.as_ref().is_some_and(|t|
                    self.latch_until.is_some_and(|end| end < t.closes())),
            }
    }

    pub fn fish_run(&self, encounter: i64) -> bool {
        self.sounding
            .is_some_and(|s| s.result == Yield::Shoal && s.encounter + 1 == encounter)
    }

    pub fn can_set(&self, now: i64) -> bool {
        self.intake() == Intake::Exposed
            && self.sample.is_none()
            && self.flowing(now)
            && self.passage.as_ref().is_some_and(|t| now < t.closes())
    }

    pub fn walk(&self) -> Walk {
        match &self.passage {
            Some(t) if self.port == Port::Pelagos && t.packages[1] != ORIGINAL => {
                if !t.flooded {
                    Walk::Dry
                } else if self.site == Site::Installed {
                    Walk::Bridged
                } else {
                    Walk::Flooded
                }
            },
            _ => Walk::Original,
        }
    }

    pub fn can_work(&self, now: i64, install: bool) -> bool {
        self.port == Port::Pelagos
            && self
                .passage
                .as_ref()
                .is_some_and(|t| t.flooded && t.packed() && now < t.closes())
            && self.site
                == if install {
                    Site::Empty
                } else {
                    Site::Installed
                }
    }

    pub fn flowing(&self, now: i64) -> bool {
        self.sample.is_some() || self.latch_until.is_some_and(|end| now < end)
    }

    pub fn window(&self, now: i64) -> (i64, i64) {
        let first = self.first.unwrap_or(now + NOTICE);
        let i = (now - first).max(0) / INTERVAL;
        let i = i + i64::from(now >= first + i * INTERVAL + CONTACT);
        (i + 1, first + i * INTERVAL)
    }

    pub fn index(&self, actor: Uuid) -> Option<usize> {
        if self.port == Port::Orun {
            return self.returning.iter().position(|p| *p == actor);
        }
        self.passage
            .as_ref()?
            .crew
            .iter()
            .position(|s| s.keeper == actor && s.kit != Some(Kit::Bank))
    }

    pub fn allowed(&self, actor: Uuid) -> bool {
        self.port == Port::Orun || self.index(actor).is_some()
    }

    pub fn at(&self, p: Vec3<f32>) -> Option<Station> {
        if self.port == Port::Pelagos
            && self.passage.as_ref().is_some_and(Passage::has_salt)
            && Station::Salt.pos().distance(p) <= 2.55 {
            return Some(Station::Salt);
        }
        let stations = match self.port {
            Port::Mordane => &[Station::Jetty, Station::Whistle, Station::Ore, Station::Vent][..],
            Port::Orun => &[Station::Board, Station::Locker][..],
            Port::Pelagos if matches!(self.walk(), Walk::Flooded | Walk::Bridged) => &[
                Station::Ferry,
                Station::Latch,
                Station::Nursery,
                Station::Pier,
                Station::East,
            ][..],
            Port::Pelagos if self.intake() != Intake::Hidden => &[
                Station::Ferry,
                Station::Latch,
                Station::Nursery,
                Station::Intake,
            ][..],
            Port::Pelagos => &[Station::Ferry, Station::Latch, Station::Nursery][..],
        };
        stations
            .iter()
            .copied()
            .find(|s| s.pos().distance(p) <= 2.7)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station {
    Board,
    Locker,
    Ferry,
    Latch,
    Nursery,
    Pier,
    East,
    Intake,
    Salt,
    Jetty,
    Whistle,
    Ore,
    Vent,
}

impl Station {
    pub fn pos(self) -> Vec3<f32> {
        match self {
            Self::Board => Port::Orun.berth(),
            Self::Locker => orun::feet(Vec3::new(103, 405, 24)),
            Self::Ferry => Port::Pelagos.berth(),
            Self::Latch => delta(0, 18),
            Self::Nursery => delta(24, 18),
            Self::Pier => delta(12, 18),
            Self::East => delta(18, 18),
            Self::Intake => delta(14, 8),
            Self::Salt => delta(7, 20),
            Self::Jetty => Port::Mordane.berth(),
            Self::Whistle => furnace(0, 16),
            Self::Ore => furnace(16, 16),
            Self::Vent => furnace(-16, 16),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Open,
    Pack(Kit),
    Depart,
    Cancel,
    Latch,
    Sample,
    Return,
    LoadDeck(bool),
    FitDeck(bool),
    SetIntake(Branch),
    FollowInk,
    ReadInk,
    EastLatch,
    Scrape(SaltUse),
    OpenMordane,
    Chip,
    Finish(Choice),
    LoadSpan(Crossing),
}
impl Action {
    pub fn station(self, port: Port) -> Station {
        match self {
            Self::Pack(Kit::Bank) => Station::Locker,
            Self::Latch => Station::Latch,
            Self::Sample => Station::Nursery,
            Self::Return if port == Port::Mordane => Station::Jetty,
            Self::Return => Station::Ferry,
            Self::Chip => Station::Whistle,
            Self::Finish(Choice::Mine) => Station::Ore,
            Self::Finish(Choice::Vent) => Station::Vent,
            Self::FitDeck(_) | Self::FollowInk => Station::Pier,
            Self::ReadInk | Self::EastLatch => Station::East,
            Self::SetIntake(_) => Station::Intake,
            Self::Scrape(_) => Station::Salt,
            _ => Station::Board,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub epoch: i64,
    pub sequence: i64,
    pub action: Action,
    pub package: [u8; 32],
}
