//! The native ledge stays empty after its occupant emigrates. The fired
//! washer belongs to the pump house and stays behind when a smith leaves.
use super::{
    pump::Joint,
    voyage::{
        Chart, Kit, Port, Station,
        furnace::{self, Choice},
    },
};
use common::{
    orun::{BEAT_MS, sill},
    uuid::Uuid,
};
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub fn identity(campaign: &str) -> Uuid {
    super::wild::founder(b"wildbound:orun:tempertoe:1\0", campaign, 0)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Smith {
    pub id: Uuid,
    pub keeper: Uuid,
    pub forged: u32,
    pub aboard: Option<Uuid>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Kiln {
    pub taken: bool,
    pub smith: Option<Smith>,
    pub spare: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Task {
    Bond { voyage: Uuid, revision: i64 },
    Fire { event: i64 },
}

impl Task {
    pub fn target(self) -> Vec3<f32> {
        match self {
            Self::Bond { .. } => Station::Vent.pos(),
            Self::Fire { .. } => sill::ridge_target(),
        }
    }

    pub fn event(self) -> &'static str {
        match self {
            Self::Bond { .. } => "tempertoe",
            Self::Fire { .. } => "fire",
        }
    }
}

impl Kiln {
    pub fn valid(self) -> bool {
        self.smith.is_none_or(|s| {
            !s.id.is_nil()
                && !s.keeper.is_nil()
                && s.aboard
                    .is_none_or(|id| self.taken && !id.is_nil() && s.forged == 0)
        })
    }

    pub fn bond(self, chart: &Chart, ms: i64, actor: Uuid) -> Option<Task> {
        let t = chart.passage.as_ref()?;
        let end = chart.strike.filter(|s| s.voyage == t.id)?.finish?;
        (!self.taken
            && self.smith.is_none()
            && chart.port == Port::Mordane
            && t.seat(actor)?.kit == Some(Kit::Pot)
            && end.choice == Choice::Vent
            && (end.active_ms.saturating_add(BEAT_MS)..t.closes()).contains(&ms)
            && furnace::beat(ms) == 3)
            .then_some(Task::Bond {
                voyage: t.id,
                revision: end.revision,
            })
    }

    pub fn fire(self, actor: Uuid, joint: Joint) -> Option<Task> {
        let smith = self.smith?;
        (smith.keeper == actor && smith.aboard.is_none() && joint.bank.ridge && !self.spare)
            .then_some(Task::Fire {
                event: joint.events,
            })
    }
}
