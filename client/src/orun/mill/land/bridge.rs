//! A copy on the clipboard is only a recipe. Every pin and every
//! installation still needs the receiving plot's current offer.
use super::*;
use common::orun::work::plan::{self, Site, Span};
use common_net::msg::orun::{
    mill::Stamp,
    parcel::{Bridge, Job},
};

#[derive(Clone, Copy, Default)]
pub(in crate::orun::mill) struct Tool {
    pub(super) active: bool,
    span: Span,
    turn: u8,
    choice: Option<(Stamp, Task)>,
}

fn options(b: Bridge, owner: bool) -> Vec<Task> {
    use Job::*;
    let mut jobs = vec![];
    if let Some(receipt) = b.load {
        jobs.push(Task::Bridge(Return(receipt)));
    } else if b.carrier.is_none() && !b.remaining().is_empty() {
        if b.authorised {
            jobs.push(Task::Bridge(Lift));
        } else if b.candidate.is_none() && b.builder.is_none() {
            jobs.push(Task::Bridge(Offer));
        }
    }
    if jobs.is_empty() {
        jobs.push(Task::Look);
    }
    if owner {
        if b.candidate.is_some() && b.carrier.is_none() {
            jobs.push(Task::Bridge(Assign));
        }
        if b.builder.is_some() || b.candidate.is_some() {
            jobs.push(Task::Bridge(Dismiss));
        }
        if b.carrier.is_some() && b.load.is_none() {
            jobs.push(Task::Bridge(Recall));
        }
        if b.carrier.is_none() {
            jobs.push(Task::Bridge(Clear));
        }
    }
    jobs
}

impl Tool {
    fn copy(&mut self, b: Bridge) {
        self.span = b.span;
        self.turn = b.site.turn;
        self.choice = None;
    }

    pub(super) fn selected(self, q: View) -> Task {
        let Some(b) = q.bridge else {
            return Task::Fund(self.span, self.turn);
        };
        let list = options(b, q.owner);
        self.choice
            .filter(|(stamp, task)| *stamp == q.stamp && list.contains(task))
            .map_or(list[0], |(_, task)| task)
    }

    pub(super) fn input(&mut self, q: View, button: Button, edit: &mut Edit) -> Option<Task> {
        let selected = self.selected(q);
        match (button, q.bridge) {
            (Button::Change, None) => {
                self.span.length = if self.span.length >= 7 {
                    Span::MIN
                } else {
                    self.span.length + 1
                };
            },
            (Button::Change, Some(b)) => {
                let list = options(b, q.owner);
                let i = list.iter().position(|t| *t == selected)?;
                self.choice = Some((q.stamp, list[(i + 1) % list.len()]));
            },
            (Button::Apply, None) => self.span.footings = !self.span.footings,
            (Button::Apply, Some(b)) if b.authorised => {
                let token = b.load?;
                *edit = *b.remaining().first()?;
                return Some(Task::Fit(edit.tile, token));
            },
            (Button::Order, _)
                if matches!(selected, Task::Bridge(_))
                    || q.owner && matches!(selected, Task::Fund(..)) =>
            {
                return Some(selected);
            },
            _ => {},
        }
        None
    }
}

impl Client {
    pub fn bridge_mode(&self) -> bool {
        self.surveying()
            && self
                .orun_journal
                .as_ref()
                .is_some_and(|j| j.mill.bridge.active)
    }

    pub fn toggle_bridge(&mut self) {
        if let Some(j) = &mut self.orun_journal {
            let tool = &mut j.mill.bridge;
            tool.active = !tool.active;
            tool.choice = None;
            j.mill.last = None;
        }
    }

    pub fn bridge_copy_or_turn(&mut self, edit: Edit) {
        let Some((q, _)) = self.survey_card(edit) else {
            return;
        };
        let m = &mut self.orun_journal.as_mut().unwrap().mill;
        m.bridge.choice = None;
        if let Some(b) = q.bridge {
            m.bridge.copy(b);
            m.last = Some((Status::Land(S::Copied), Instant::now()));
        } else {
            m.bridge.turn = (m.bridge.turn + 1) % 4;
            m.last = None;
        }
    }

    pub fn bridge_preview(
        &self,
        p: Vec3<i32>,
        q: View,
        task: Task,
    ) -> (Vec<(Vec3<i32>, Ink)>, orun::work::Bill) {
        if let Some(b) = q.bridge {
            let left = b.remaining();
            let mut marks: Vec<_> = left
                .iter()
                .enumerate()
                .map(|(i, e)| (e.pos, if i == 0 { Ink::Next } else { Ink::Waiting }))
                .collect();
            if !left.is_empty() && left[0].pos != b.site.anchor {
                marks.push((b.site.anchor, Ink::Source));
            }
            return (marks, plan::bill(left));
        }
        let mut marks = Vec::new();
        let mut unpaid = Vec::new();
        if let Task::Fund(span, turn) = task
            && let Ok(sheet) = span.compile(Uuid::nil())
        {
            let site = Site { anchor: p, turn };
            let terrain = self.state().terrain();
            for edit in sheet.edits(site) {
                let base = edit.pos - Vec3::unit_z();
                let support = sheet
                    .edits(site)
                    .find(|part| part.pos == base)
                    .map(|part| part.tile)
                    .or_else(|| self.installed_work(base));
                let existing = self.installed_work(edit.pos);
                let ink = if !q.owner || !q.area.covers(edit.pos) {
                    Ink::Blocked
                } else if existing == Some(edit.tile) {
                    Ink::Source
                } else if existing.is_some_and(|t| t != Tile::Cut)
                    || parcel::check_socket(edit, &terrain, support, self.orun_sync.protected(base))
                        .is_err()
                {
                    Ink::Blocked
                } else {
                    unpaid.push(edit);
                    if edit.pos == p { Ink::Next } else { Ink::Ready }
                };
                marks.push((edit.pos, ink));
            }
        }
        (marks, plan::bill(unpaid))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use parcel::{Area, Job::*};

    fn parcel_with_bridge() -> View {
        let anchor = Vec3::new(100, 350, 10);
        View {
            stamp: Stamp {
                site: Uuid::new_v4(),
                revision: 3,
                bin: 0,
                outlet: None,
                survey: None,
                sheltered: false,
                grant: None,
            },
            area: Area::new(anchor),
            town: 2,
            owner: false,
            helpers: 0,
            stock: Default::default(),
            capacity: 0,
            common: None,
            status: S::Closed,
            desk: None,
            cargo: None,
            route: None,
            demand: None,
            roof: None,
            bridge: Some(Bridge {
                site: Site { anchor, turn: 3 },
                span: Span {
                    length: 4,
                    footings: true,
                    ..Default::default()
                },
                installed: 1,
                candidate: None,
                builder: Some(3),
                carrier: Some(3),
                load: Some(Uuid::new_v4()),
                authorised: true,
            }),
        }
    }

    #[test]
    fn a_copied_drawing_has_no_worker_stock_receipt_or_progress() {
        let mut q = parcel_with_bridge();
        let mut tool = Tool::default();
        let b = q.bridge.take().unwrap();
        tool.copy(b);
        let mut edit = Edit {
            pos: Vec3::zero(),
            tile: Tile::Post,
        };
        assert_eq!(tool.input(q, Button::Order, &mut edit), None);
        q.owner = true;
        tool.input(q, Button::Apply, &mut edit);
        assert_eq!(
            tool.input(q, Button::Order, &mut edit),
            Some(Task::Fund(
                Span {
                    footings: false,
                    ..b.span
                },
                3
            ))
        );
    }

    #[test]
    fn a_paid_worker_targets_the_next_socket_and_can_only_return_after_dismissal() {
        let mut q = parcel_with_bridge();
        let mut tool = Tool::default();
        let b = q.bridge.unwrap();
        let mut edit = Edit {
            pos: Vec3::zero(),
            tile: Tile::Cut,
        };
        assert_eq!(
            tool.input(q, Button::Apply, &mut edit),
            Some(Task::Fit(Tile::Footing, b.load.unwrap()))
        );
        assert_eq!(edit, b.remaining()[0]);
        q.bridge.as_mut().unwrap().authorised = false;
        assert_eq!(tool.input(q, Button::Apply, &mut edit), None);
        assert_eq!(options(q.bridge.unwrap(), false), [Task::Bridge(Return(
            b.load.unwrap()
        ))]);
        assert_eq!(
            tool.input(q, Button::Order, &mut edit),
            Some(Task::Bridge(Return(b.load.unwrap())))
        );
    }

    #[test]
    fn a_new_offer_cannot_inherit_a_foreman_selection() {
        let mut q = parcel_with_bridge();
        let mut tool = Tool::default();
        q.owner = true;
        q.bridge.as_mut().unwrap().load = None;
        let mut edit = Edit {
            pos: Vec3::zero(),
            tile: Tile::Post,
        };
        assert_eq!(tool.selected(q), Task::Look);
        tool.input(q, Button::Change, &mut edit);
        assert_eq!(tool.selected(q), Task::Bridge(Dismiss));
        q.stamp.revision += 1;
        assert_eq!(tool.selected(q), Task::Look);
        assert_eq!(tool.input(q, Button::Order, &mut edit), None);
    }
}
