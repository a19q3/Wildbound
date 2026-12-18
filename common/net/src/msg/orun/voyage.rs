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

pub fn package() -> [u8; 32] {
    static HASH: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    *HASH.get_or_init(|| {
        Sha256::new()
            .chain_update(include_bytes!("../../../../../world/src/pelagos.rs"))
            .chain_update(include_bytes!("voyage.rs"))
            .finalize()
            .into()
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Port {
    #[default]
    Orun,
    Pelagos,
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
        let local = p.0.xy() - CENTRE.as_::<f32>();
        let remote = local.x.abs().max(local.y.abs()) <= RADIUS as f32 + 8.;
        match self {
            Port::Orun if !remote => return exploration::constrain(p, v),
            Port::Pelagos
                if remote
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
                        p.0[axis] = CENTRE[axis] as f32 + d.clamp(-r, r);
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
}

impl Passage {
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
}

impl Chart {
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
        let stations = match self.port {
            Port::Orun => &[Station::Board, Station::Locker][..],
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
}

impl Station {
    pub fn pos(self) -> Vec3<f32> {
        match self {
            Self::Board => Port::Orun.berth(),
            Self::Locker => orun::feet(Vec3::new(103, 405, 24)),
            Self::Ferry => Port::Pelagos.berth(),
            Self::Latch => delta(0, 18),
            Self::Nursery => delta(24, 18),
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
}
impl Action {
    pub fn station(self) -> Station {
        match self {
            Self::Pack(Kit::Bank) => Station::Locker,
            Self::Latch => Station::Latch,
            Self::Sample => Station::Nursery,
            Self::Return => Station::Ferry,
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
