//! One server-observed spill on a full uphill crossing. This job has no
//! network input. Hold the pour until the durable projection catches up.
#[cfg(test)] mod tests;
use super::{Command, Entity, Intent, Job, Snapshot, TerrainGrid, Uuid, district};
use common::{orun::jug, terrain::Block, vol::ReadVol};
use std::time::{Duration, Instant};
use vek::Vec3;

#[derive(Default)]
pub(super) struct Crossing {
    last: Option<(Entity, Vec3<f32>)>,
    pending: Option<(Command, Option<Instant>)>,
}

impl Crossing {
    pub fn pending(&self) -> bool { self.pending.is_some() }

    pub fn observe(
        &mut self,
        host: Option<(Entity, Vec3<f32>)>,
        state: Snapshot,
        terrain: &TerrainGrid,
    ) {
        let previous = self.last.take();
        if state.jug.carried < jug::ROWS {
            self.pending = None;
            return;
        }
        self.last = host;
        if self.pending.is_none()
            && !state.planked
            && let Some((e, from)) = previous
            && let Some((keeper, to)) = host
            && e == keeper
            && jug::crossed_lip(from, to)
            && district::arch::matches(false, |p| terrain.get(p).ok().copied())
        {
            self.pending = Some((Self::spill(state.revision), None));
        }
    }

    fn spill(expected: i64) -> Command {
        Command {
            id: Uuid::new_v4(),
            expected,
            intent: Intent::Spill,
        }
    }

    pub fn poll(&mut self, actor: Uuid, state: Snapshot, now: Instant) -> Option<Job> {
        let (entity, _) = self.last?;
        let (cmd, sent) = self.pending.as_mut()?;
        // Unrelated guest edits may win the previous revision. Rebase
        // only while the same full jug is still awaiting settlement.
        if cmd.expected != state.revision {
            *cmd = Self::spill(state.revision);
        } else if sent.is_some_and(|at| now.duration_since(at) < Duration::from_millis(750)) {
            return None;
        }
        *sent = Some(now);
        Some(Job::Action(entity, actor, state.epoch, *cmd, None, Default::default(), None))
    }
}

pub(super) fn reachable(terrain: &TerrainGrid, eye: Vec3<f32>, draw: bool, jug: jug::Jug) -> bool {
    let target = if draw { jug::pool() } else { jug::bed() };
    let mut first = None;
    let (_, hit) = terrain
        .ray(eye, target)
        .for_each(|b, p| {
            if b.is_solid() {
                first = Some(p)
            }
        })
        .until(Block::is_solid)
        .cast();
    let clear = if draw {
        matches!(hit, Ok(None))
    } else {
        first == Some(district::water::native(jug::BED))
            && matches!(hit, Ok(Some(b)) if *b == district::terrace::lip(jug.watered))
    };
    clear && district::terrace::accessible(draw, jug, |p| terrain.get(p).ok().copied())
}
