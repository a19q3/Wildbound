//! A local chalk selection pins both the old component and the revision
//! on which the keeper reviewed the material exchange.
use super::{Client, Feedback, Intent, Outcome};
use common::orun::work::{Bill, Refit};
use vek::Vec3;

#[derive(Clone, Copy)]
pub struct Draft {
    pub op: Refit,
    revision: i64,
}

/// Return one location for the single-cell outline and the first affected
/// neighbour. The server checks all dependencies before any mutation.
pub fn marks(
    op: Refit,
    preview: Result<(), Outcome>,
    installed: impl Fn(Vec3<i32>) -> Option<common::orun::work::Tile>,
) -> Vec<(Vec3<i32>, super::drawing::Ink)> {
    use super::drawing::Ink;
    let mut marks = vec![(
        op.edit.pos,
        if preview.is_ok() {
            Ink::Ready
        } else {
            Ink::Blocked
        },
    )];
    if preview == Err(Outcome::Bearing)
        && let Err(q) = op.bearings(installed)
    {
        marks.push((q, Ink::Waiting));
    }
    marks
}

impl Client {
    pub fn pick_refit(&self, p: Vec3<i32>) -> Option<Draft> {
        let op = Refit::first(p, self.orun_sync.tile(p)?)?;
        Some(Draft {
            op,
            revision: self.orun?.revision,
        })
    }

    pub fn refit_preview(&self, draft: Draft) -> Result<(), Outcome> {
        let room = self.orun.ok_or(Outcome::Unavailable)?;
        let op = draft.op;
        if draft.revision != room.revision {
            return Err(Outcome::Stale);
        }
        if !self.orun_is_host && !self.orun_workshops.iter().copied().any(|w| op.permits(w)) {
            return Err(Outcome::HostOnly);
        }
        if op.reserved(room) {
            return Err(Outcome::Reserved);
        }
        if !matches!(self.orun_feedback(), None | Some(Feedback::Result(_))) {
            return Err(Outcome::Busy);
        }
        let pos = op.edit.pos;
        op.check(
            &self.state().terrain(),
            self.position().ok_or(Outcome::Unavailable)?,
            Bill::available(room, self.orun_builder.is_some()),
            self.orun_sync.patch(pos).and_then(|p| p.cycle(pos)),
            |p| self.orun_sync.tile(p),
            |p| self.orun_sync.protected(p),
        )?;
        if self.dewgullet().is_some_and(|dew| {
            common::orun::work::occupied(pos, dew.pos)
                || dew
                    .family
                    .and_then(|f| f.child)
                    .is_some_and(|y| common::orun::work::occupied(pos, y.pos))
        }) {
            return Err(Outcome::WorkOccupied);
        }
        Ok(())
    }

    pub fn confirm_refit(&mut self, draft: Draft) -> bool {
        if self.refit_preview(draft).is_err() {
            return false;
        }
        self.stage_intent(Intent::Refit(draft.op), draft.revision);
        true
    }
}
