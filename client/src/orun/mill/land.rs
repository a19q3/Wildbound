//! Land surveys share the durable mill outbox, never the public supply bill.
use super::*;
use crate::orun::drawing::Ink;
use common::orun::Outcome;
use parcel::{Action as Task, Status as S, View};

pub fn next(tile: Tile) -> Tile {
    use Tile::*;
    // A new resident can make every item here from the ground up.
    let choices = [
        Cut, Fill, Coppice, SplitBlock, ReedBed, Twister, Bench, Footing, Deck, Post, Beam, Floor,
        Stair, Panel,
    ];
    choices
        .iter()
        .position(|&t| t == tile)
        .map(|i| choices[(i + 1) % choices.len()])
        .unwrap_or(Cut)
}

pub fn marks(q: View, task: Task) -> Vec<(Vec3<i32>, Ink)> {
    let proposed = match task {
        Task::Extend(a, up) => a.extended(up),
        _ => None,
    };
    let a = proposed.unwrap_or(q.area);
    let ink = match q.status {
        S::Available | S::Own if proposed.is_some() => Ink::Waiting,
        S::Available | S::Own => Ink::Ready,
        S::Guest => Ink::Source,
        _ => Ink::Blocked,
    };
    let r = a.radius;
    let mut marks = Vec::new();
    for x in -r..=r {
        for y in -r..=r {
            if x.abs().max(y.abs()) != r {
                continue;
            }
            marks.push((a.ground + Vec3::new(x, y, 1), ink));
            if x.abs() == r && y.abs() == r {
                marks.push((a.ground + Vec3::new(x, y, a.height), ink));
            }
        }
    }
    marks
}

impl Client {
    pub fn surveying(&self) -> bool {
        self.orun_land_registry && self.orun_journal.as_ref().is_some_and(|j| j.mill.surveying)
    }

    pub fn survey_mode(&mut self, on: bool) {
        if let Some(j) = &mut self.orun_journal
            && j.mill.surveying != on
        {
            j.mill = Counter {
                surveying: on,
                pending: j.mill.pending,
                ..Default::default()
            };
        }
    }

    pub fn survey_card(&self, edit: Edit) -> Option<(View, Task)> {
        let m = &self.orun_journal.as_ref()?.mill;
        if !self.surveying() || m.target != Some((edit.pos, false)) {
            return None;
        }
        let q = m.plot?;
        let task = match (q.town, q.owner, m.plan) {
            (0, ..) => Task::Claim,
            (_, true, 1) => Task::Extend(q.area, false),
            (_, true, 2) => Task::Extend(q.area, true),
            _ => Task::Helpers,
        };
        Some((q, task))
    }

    pub fn survey_feedback(&self) -> Option<Status> {
        let m = &self.orun_journal.as_ref()?.mill;
        if m.pending.is_some() {
            return Some(Status::Busy);
        }
        m.last
            .filter(|(_, at)| at.elapsed() < Duration::from_secs(3))
            .map(|(s, _)| s)
    }

    pub fn survey_preview(&self, e: Edit) -> Result<(), S> {
        let (q, _) = self.survey_card(e).ok_or(S::Changed)?;
        if q.town == 0 || !q.area.covers(e.pos) {
            return Err(q.status);
        }
        if !q.owner && (q.helpers == 0 || !parcel::helper(e.tile)) {
            return Err(S::Closed);
        }
        if !parcel::allowed(e.tile) {
            return Err(S::Station);
        }
        let cycle = self.work_cycle(e);
        if e.tile.processes(self.installed_work(e.pos))
            && cycle.is_some_and(|(ms, c)| !c.warm() && ms > 0)
        {
            return Err(S::Refused(Outcome::Working));
        }
        e.check(
            &self.state().terrain(),
            self.position().ok_or(S::Outside)?,
            q.stock,
            cycle.map(|(_, c)| c),
            |p| self.installed_work(p),
            |p| self.orun_sync.protected(p),
        )
        .map_err(S::Refused)
    }

    pub fn survey_input(&mut self, edit: Edit, button: Button) {
        let Some((q, plan)) = self.survey_card(edit) else {
            return;
        };
        if self.orun_status != OrunStatus::Active || !self.in_reach(edit.target()) {
            return;
        }
        let j = self.orun_journal.as_mut().unwrap();
        if j.mill.pending.is_some() {
            return;
        }
        let task = match button {
            Button::Change if q.owner => {
                j.mill.plan = (j.mill.plan + 1) % 3;
                j.mill.last = None;
                return;
            },
            Button::Order if matches!(q.status, S::Available | S::Own) => plan,
            Button::Apply if matches!(q.status, S::Own | S::Guest) => Task::Work(edit.tile),
            _ => return,
        };
        let request = Request {
            id: Uuid::new_v4(),
            pos: edit.pos,
            private: false,
            action: Action::Land(task),
            accepted: Some(q.stamp),
        };
        let now = Instant::now();
        if let Err(e) = j.save_mill(request, now) {
            self.storage_error(e, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parcel_palette_has_only_supported_materials_and_wraps() {
        let mut seen = Vec::new();
        let mut t = Tile::Cut;
        while !seen.contains(&t) {
            assert!(parcel::allowed(t));
            seen.push(t);
            t = next(t);
        }
        assert_eq!(t, Tile::Cut);
        assert_eq!(seen.len(), 14);
    }
}
