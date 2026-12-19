//! One return pump, one workbench and one garden. A dispatch is a request,
//! never a hold on the builder. Wedgeknuckle makes a replacement seal at
//! its pile in one ledger operation, without moving or claiming a footing.
use super::{Action, Carrier, Result, Snapshot, Uuid, jug};
use common_net::msg::orun::{
    dew::{Service, Wait},
    nursery::Care,
};
use serde::{Deserialize, Serialize};

const TIMEOUT: u16 = 30 * 30;

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize)]
enum Phase {
    #[default]
    Sound,
    Tilted,
    Idle,
    Pending(Uuid),
    Released,
}

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize)]
pub(super) struct Pump {
    phase: Phase,
    spent: bool,
    ticks: u16,
    // Any progress on the crop or a different shift starts a fresh wait.
    progress: Option<(i16, bool)>,
}

// Stable station task IDs. Only unstarted free work may supply a release
// priority. Committed incubation and paid holds live outside this queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Task {
    Repair,
    Harvest,
    Irrigate,
    Pump,
}

enum Need {
    Job(Task),
    External(Wait),
    Ready,
}

// Follow the current waits. Only the repeated suffix is a cycle. A
// higher-priority task or protected hold upstream cannot affect the choice.
fn resolve(
    start: Task,
    dependency: impl Fn(Task) -> Need,
    priority: impl Fn(Task) -> Option<u8>,
    ticks: u16,
) -> (Wait, Option<Task>) {
    let mut path = Vec::with_capacity(4);
    let mut task = start;
    loop {
        if let Some(first) = path.iter().position(|&prev| prev == task) {
            let remaining = TIMEOUT.saturating_sub(ticks);
            let victim = if remaining == 0 {
                path[first..]
                    .iter()
                    .copied()
                    .filter_map(|t| priority(t).map(|p| (p, t)))
                    .min()
                    .map(|(_, id)| id)
            } else {
                None
            };
            return (Wait::Cycle(remaining.div_ceil(30) as u8), victim);
        }
        path.push(task);
        match dependency(task) {
            Need::Job(next) => task = next,
            Need::External(wait) => return (wait, None),
            Need::Ready => return (Wait::Ready, None),
        }
    }
}

// A queued request owns nothing. At completion lock the same idle builder
// as construction and fence its official assignment before spending food.
pub(super) fn claim(tx: &mut postgres::Transaction<'_>, id: &str, s: &Snapshot) -> Result<()> {
    let worker = s
        .yard
        .filter(|y| y.job.is_none())
        .ok_or("no idle builder")?
        .worker;
    tx.query_one(
        "SELECT 1 FROM orun_rooms WHERE campaign=$1 AND wedge_id=$2
        AND yard::jsonb->>'worker'=$2 AND yard::jsonb->>'job' IS NULL FOR UPDATE",
        &[&id, &worker.to_string()],
    )?;
    super::registry::builder(tx, id)
}

impl Pump {
    pub(super) fn valid(self) -> bool {
        self.ticks < TIMEOUT
            && (self.ticks > 0) == self.progress.is_some()
            && self
                .progress
                .is_none_or(|(n, _)| (0..jug::ROWS).contains(&n))
            && match self.phase {
                Phase::Pending(id) => !id.is_nil(),
                _ => self.ticks == 0,
            }
    }

    pub(super) fn ticks_running(self) -> bool { self.ticks > 0 }

    pub(super) fn stalled(self) -> bool { !matches!(self.phase, Phase::Sound) }

    fn reset(&mut self) {
        self.ticks = 0;
        self.progress = None;
    }

    fn set(&mut self, phase: Phase) {
        self.phase = phase;
        self.reset();
    }
}

impl Carrier {
    // The plate gesture and the tripped pump are checkpointed together.
    // A first wild encounter always uses the spring directly.
    pub(in crate::orun::ledger) fn plate_changed(&mut self, tilted: bool) -> Result<bool> {
        let phase =
            if tilted && (self.owner.is_some() || self.night_assigned() || self.pump.stalled()) {
                Phase::Tilted
            } else if !tilted && matches!(self.pump.phase, Phase::Tilted) {
                Phase::Idle
            } else {
                return Ok(false);
            };
        self.settle()?;
        self.pump.set(phase);
        self.sequence += 1;
        Ok(true)
    }

    // Evaluate from current inventory and collision results. A hand jug,
    // a night outlet or a worker already carrying water can break the loop.
    fn seal_available(&self) -> bool {
        self.nest.is_some_and(|n| n.plot.screen.paired() || n.kiln.spare || n.pods > 0)
    }

    fn dependency(&self, s: &Snapshot, task: Task) -> Need {
        use Need::{External, Job, Ready};
        match task {
            Task::Pump if matches!(self.pump.phase, Phase::Tilted) => External(Wait::Tilted),
            Task::Pump => Job(Task::Repair),
            Task::Repair => {
                let Some(yard) = s.yard else {
                    return External(Wait::Yard);
                };
                if yard.job.is_some() {
                    return External(Wait::Builder);
                }
                match self.pump.phase {
                    Phase::Released => External(Wait::Released),
                    Phase::Pending(worker) if worker == yard.worker => {
                        if self.seal_available() {
                            Ready
                        } else {
                            Job(Task::Harvest)
                        }
                    },
                    _ => External(Wait::Dispatch),
                }
            },
            Task::Harvest if s.jug.watered == jug::ROWS => External(Wait::Crop),
            Task::Harvest => Job(Task::Irrigate),
            Task::Irrigate if s.jug.carried != 0 => External(Wait::Jug),
            Task::Irrigate => {
                let ready = if self.night {
                    self.night_assigned() && self.second_action() == Some(Action::Home)
                } else {
                    self.working
                        && matches!(self.action, Action::Home | Action::Drink)
                        && !self.reserved()
                };
                if !ready {
                    External(Wait::Water)
                } else if self.clock.blocked {
                    External(Wait::Route)
                } else {
                    Job(Task::Pump)
                }
            },
        }
    }

    fn plan(&self, s: &Snapshot) -> (Wait, Option<Task>) {
        resolve(
            Task::Pump,
            |task| self.dependency(s, task),
            |task| match task {
                Task::Repair => Some(1),
                Task::Harvest => Some(2),
                Task::Irrigate => Some(3),
                Task::Pump => None,
            },
            self.pump.ticks,
        )
    }

    pub(super) fn service(&self, s: &Snapshot) -> Option<Service> {
        self.pump.stalled().then(|| Service {
            wait: self.plan(s).0,
            ration: !self.pump.spent,
        })
    }

    pub(super) fn dispatch(&mut self, care: Care, s: &Snapshot) -> Option<&'static str> {
        let yard = s.yard?;
        if yard.job.is_some() || matches!(self.pump.phase, Phase::Sound | Phase::Tilted) {
            return None;
        }
        match care {
            Care::Repair(id)
                if id == yard.worker && !matches!(self.pump.phase, Phase::Pending(_)) =>
            {
                self.pump.set(Phase::Pending(id));
            },
            Care::Ration(id) if id == yard.worker && !self.seal_available() && !self.pump.spent => {
                self.pump.spent = true;
                self.pump.set(Phase::Sound);
            },
            _ => return None,
        }
        self.sequence += 1;
        Some(care.event())
    }

    pub(super) fn work_order(&mut self, s: &Snapshot, dt: f32) -> Option<&'static str> {
        let Phase::Pending(_) = self.pump.phase else {
            return None;
        };
        match self.plan(s).0 {
            Wait::Ready => {
                // The input, idle worker and failed destination were checked
                // on this same snapshot. Publish all three or none of them.
                let nest = self.nest.as_mut()?;
                if !nest.plot.screen.fit() && !std::mem::take(&mut nest.kiln.spare) {
                    nest.pods = nest.pods.checked_sub(1)?;
                }
                self.pump.set(Phase::Sound);
                self.sequence += 1;
                Some("repair")
            },
            Wait::Cycle(_) => {
                let marker = Some((s.jug.watered, self.night));
                if self.pump.progress != marker {
                    self.pump.reset();
                }
                let ticks = (dt * 30.).round() as u16;
                if ticks == 0 {
                    return None;
                }
                self.pump.progress = marker;
                self.pump.ticks = self.pump.ticks.saturating_add(ticks);
                if self.pump.ticks < TIMEOUT {
                    return None;
                }
                let victim = self.plan(s).1;
                self.pump.reset();
                if victim == Some(Task::Repair) {
                    self.pump.set(Phase::Released);
                    self.sequence += 1;
                    return Some("release_repair");
                }
                None
            },
            _ => {
                self.pump.reset();
                None
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::orun::crew::Yard;
    use vek::Vec3;

    #[test]
    fn only_the_cycle_can_release_unstarted_work_in_priority_then_id_order() {
        use Task::*;
        let graph = |task| {
            Need::Job(match task {
                Pump | Irrigate => Repair,
                Repair => Harvest,
                Harvest => Irrigate,
            })
        };
        let rank = |task| match task {
            Pump => Some(0), // not in the cycle
            Harvest | Repair => Some(2),
            Irrigate => Some(1),
        };
        assert_eq!(
            resolve(Pump, graph, rank, TIMEOUT - 1),
            (Wait::Cycle(1), None)
        );
        assert_eq!(resolve(Pump, graph, rank, TIMEOUT).1, Some(Irrigate));
        // A committed task cannot be released, even with lower priority.
        assert_eq!(
            resolve(
                Pump,
                graph,
                |t| if t == Irrigate { None } else { rank(t) },
                TIMEOUT
            )
            .1,
            Some(Repair)
        );
        assert_eq!(resolve(Pump, graph, |_| None, TIMEOUT).1, None);
        assert_eq!(
            resolve(Pump, |_| Need::External(Wait::Route), rank, TIMEOUT).1,
            None
        );
    }

    #[test]
    fn restored_path_starts_a_new_wait_and_cargo_survives_the_trip() -> Result<()> {
        let worker = Uuid::new_v4();
        let mut s = Snapshot {
            yard: Some(Yard {
                worker,
                source: Vec3::zero(),
                feet: Vec3::zero(),
                grant: None,
                job: None,
            }),
            tank: None,
            epoch: 1,
            revision: 0,
            felled: true,
            fill: 0,
            bricks: None,
            shingles: None,
            joinery: Default::default(),
            logs: 0,
            arch: None,
            first_arch: None,
            arch_run: None,
            planked: true,
            diverted: false,
            crop_flow: 0,
            route_mm: None,
            jug: Default::default(),
            gallery: 0,
        };
        let mut c = Carrier {
            owner: Some(Uuid::new_v4()),
            working: true,
            learned_irrigation: true,
            action: Action::Home,
            nest: Some(Default::default()),
            ..Default::default()
        };
        c.nest.as_mut().unwrap().pods = 0;
        c.plate_changed(true)?;
        c.plate_changed(false)?;
        assert_eq!(c.dispatch(Care::Repair(worker), &s), Some("dispatch"));
        assert_eq!(c.step(&mut s, 29., false), None);
        c.clock.blocked = true;
        assert_eq!(c.step(&mut s, 35., false), None);
        assert_eq!(c.service(&s).unwrap().wait, Wait::Route);
        c.clock.blocked = false;
        assert_eq!(c.step(&mut s, 1., false), None);
        assert_eq!(c.service(&s).unwrap().wait, Wait::Cycle(29));
        c.pouch = 2;
        c.action = Action::Pour;
        assert_eq!(c.step(&mut s, 2., false), Some("pour"));
        assert_eq!(s.jug.watered, 2);
        assert_eq!(c.service(&s).unwrap().wait, Wait::Crop);

        // A fired seal can break the dependency cycle before the harvest,
        // and takes priority even if a pod arrives on the same tick.
        for pods in [0, 1] {
            let mut saved = c.clone();
            let n = saved.nest.as_mut().unwrap();
            n.pods = pods;
            n.kiln.spare = true;
            assert_eq!(saved.service(&s).unwrap().wait, Wait::Ready);
            assert_eq!(saved.dispatch(Care::Ration(worker), &s), None);
            assert_eq!(saved.work_order(&s, 0.1), Some("repair"));
            assert_eq!(saved.work_order(&s, 0.1), None);
            assert_eq!(saved.nest.unwrap().pods, pods);
            assert!(!saved.nest.unwrap().kiln.spare);
        }
        Ok(())
    }
}
