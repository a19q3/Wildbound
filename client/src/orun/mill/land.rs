//! Land surveys share the durable mill outbox, never the public supply bill.
pub(super) mod bridge;
use super::*;
use crate::orun::drawing::Ink;
use common::orun::Outcome;
use parcel::{Action as Task, Command, Desk, Status as S, View};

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

// Keep manual work on Primary. The station menu is only available with
// the matching tool, so cycling through plot options never spends a log.
fn choices(desk: Desk, owner: bool, cargo: Option<Uuid>) -> Vec<Command> {
    use Command::*;
    let mut list = vec![];
    if desk.may_collect && desk.ready > 0 {
        list.push(Collect)
    }
    if !desk.manual && !desk.occupied() && desk.may_order {
        list.push(MakeTwo);
        if owner {
            list.push(KeepFour);
        }
    }
    if owner && (desk.repeating || desk.waiting) {
        list.push(Stop);
    }
    if let Some(token) = cargo {
        list.push(Deliver(token))
    } else if owner {
        list.push(Take)
    }
    if owner {
        list.push(Reserve);
        if desk.operator.is_some() {
            list.push(Revoke)
        } else if desk.donor.is_some() && !desk.occupied() {
            list.push(Grant)
        }
    }
    list
}

impl Client {
    pub fn surveying(&self) -> bool {
        self.orun_land_registry && self.orun_journal.as_ref().is_some_and(|j| j.mill.surveying)
    }

    pub fn survey_mode(&mut self, on: bool) {
        if let Some(j) = &mut self.orun_journal
            && j.mill.surveying != on
        {
            let mut bridge = j.mill.bridge;
            bridge.active = false;
            j.mill = Counter {
                bridge,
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
        if m.bridge.active {
            return Some((q, m.bridge.selected(q)));
        }
        if let Some(desk) = q.desk
            && edit.tile.saw()
            && self.installed_work(edit.pos) == Some(edit.tile)
        {
            let list = choices(desk, q.owner, q.cargo);
            if let Some(cmd) = m
                .shop_choice
                .filter(|c| list.contains(c))
                .or_else(|| list.first().copied())
            {
                return Some((q, Task::Shop(cmd)));
            }
        }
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
        if q.bridge.is_some_and(|b| {
            b.span
                .compile(Uuid::nil())
                .is_ok_and(|s| s.edits(b.site).any(|part| part.pos == e.pos))
        }) {
            return Err(S::Pinned);
        }
        if q.desk.is_some_and(Desk::occupied) && (e.tile == Tile::Cut || e.tile.saw()) {
            return Err(S::Busy);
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

    pub fn survey_input(&mut self, mut edit: Edit, button: Button) {
        let Some((q, plan)) = self.survey_card(edit) else {
            return;
        };
        if self.orun_status != OrunStatus::Active || !self.in_reach(edit.target()) {
            return;
        }
        if self.bridge_mode()
            && matches!(button, Button::Order)
            && matches!(plan, Task::Fund(..))
            && self
                .bridge_preview(edit.pos, q, plan)
                .0
                .iter()
                .any(|(_, ink)| matches!(ink, Ink::Blocked))
        {
            return;
        }
        let j = self.orun_journal.as_mut().unwrap();
        if j.mill.pending.is_some() {
            return;
        }
        let task = if j.mill.bridge.active {
            j.mill.last = None;
            let Some(command) = j.mill.bridge.input(q, button, &mut edit) else {
                return;
            };
            command
        } else {
            match button {
                Button::Change if let (Some(desk), Task::Shop(selected)) = (q.desk, plan) => {
                    let list = choices(desk, q.owner, q.cargo);
                    if let Some(idx) = list.iter().position(|c| *c == selected) {
                        j.mill.shop_choice = Some(list[(idx + 1) % list.len()]);
                        j.mill.last = None;
                    }
                    return;
                },
                Button::Order if matches!(plan, Task::Shop(_)) => plan,
                Button::Change if q.owner => {
                    j.mill.plan = (j.mill.plan + 1) % 3;
                    j.mill.last = None;
                    return;
                },
                Button::Order if matches!(q.status, S::Available | S::Own) => plan,
                Button::Apply if matches!(q.status, S::Own | S::Guest) => Task::Work(edit.tile),
                _ => return,
            }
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
    fn the_visitor_menu_keeps_donation_and_machine_rights_separate() {
        let token = Uuid::new_v4();
        let d = Desk::default();
        assert!(choices(d, false, None).is_empty());
        assert_eq!(choices(d, false, Some(token)), [Command::Deliver(token)]);
        let op = Desk {
            may_order: true,
            ..d
        };
        assert_eq!(choices(op, false, None), [Command::MakeTwo]);
        let paid = Desk { ready: 2, ..op };
        assert!(choices(paid, false, None).is_empty());
        assert_eq!(
            choices(
                Desk {
                    may_collect: true,
                    ..paid
                },
                false,
                None
            ),
            [Command::Collect]
        );
        let repeated = Desk {
            repeating: true,
            may_collect: true,
            ..paid
        };
        let orders = choices(repeated, true, None);
        assert!(orders.contains(&Command::Stop) && orders.contains(&Command::Collect));
        assert!(!orders.contains(&Command::KeepFour));
    }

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
