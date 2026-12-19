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
    if let Some(n) = q.roof.filter(|n| n.live) {
        if n.roof.at_flag(q.area.ground) && q.town == 0 {
            marks.clear();
        }
        marks.push((n.roof.flag, Ink::Source));
        marks.push((n.roof.panel, Ink::Waiting));
    }
    if let Some(demand) = q.demand {
        marks.push((demand.station, Ink::Waiting));
    }
    if let Some(route) = q.route {
        let pick = route.order.stage != parcel::Stage::InTransit;
        marks.push(if pick {
            (
                route.from,
                if route.order.stage == parcel::Stage::Ready && route.order.current {
                    Ink::Source
                } else {
                    Ink::Waiting
                },
            )
        } else {
            (route.home + Vec3::unit_z(), Ink::Source)
        });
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

fn menu(desk: Desk, q: View, edit: Edit) -> Vec<Command> {
    use parcel::{Stage::*, SupplyItem, Transfer::*};
    let travelling = q.route.is_some_and(|r| r.order.stage == InTransit);
    let mut list = if edit.tile.saw() {
        choices(desk, q.owner, q.cargo)
    } else {
        Vec::new()
    };
    if let Some(n) = q.roof {
        if n.pickup.is_some() {
            list.retain(|c| *c != Command::Take);
        }
        if q.owner {
            if edit.tile == Tile::Twister
                && let Some(k) = q.cargo
            {
                list.push(Command::Deliver(k));
            }
            if let Some(k) = n.pickup {
                list.push(Command::UnpackCord(k));
            } else if let Some(ticket) = n.ticket {
                if n.mine {
                    list.push(Command::Withdraw(ticket));
                } else if n.live && edit.tile == Tile::Twister && q.cargo.is_none() && !travelling {
                    if q.stock.cord > 0 {
                        list.push(Command::PackCord {
                            ticket,
                            twist: false,
                        });
                    }
                    list.push(Command::PackCord {
                        ticket,
                        twist: true,
                    });
                }
            }
        }
    }
    if travelling {
        list.retain(|c| *c != Command::Take);
    }
    let mut add = |action| list.push(Command::Supply(action));
    if let Some(route) = q.route {
        let order = route.order;
        if order.stage == InTransit && q.owner && order.town == q.town {
            add(Unload(order.ticket));
        } else if route.from == edit.pos {
            if order.stage == Ready
                && order.current
                && q.cargo.is_none()
                && q.roof.is_none_or(|n| n.pickup.is_none())
            {
                add(PickUp(order.ticket));
            }
            add(if order.stage == InTransit {
                Recall(order.ticket)
            } else {
                Cancel(order.ticket)
            });
        }
    } else if desk.may_ask {
        for &item in SupplyItem::offered_at(edit.tile) {
            add(Ask(item));
        }
    }
    for order in desk.orders.into_iter().flatten() {
        if order.stage == Requested && order.current {
            if order.item == SupplyItem::Cord {
                if q.stock.cord > 0 {
                    add(Fund(order.ticket));
                }
                add(Twist(order.ticket));
            } else {
                add(Fund(order.ticket));
            }
        }
        add(if order.stage == InTransit {
            Recall(order.ticket)
        } else {
            Cancel(order.ticket)
        });
    }
    list
}

// Never silently replace a reviewed dispatch with the next ticket or
// turn an expired pickup into a cancellation during a survey refresh.
fn selected(list: &[Command], choice: Option<Command>) -> Task {
    match choice {
        Some(c) if list.contains(&c) => Task::Shop(c),
        Some(_) => Task::Look,
        None => match list.first() {
            Some(Command::Supply(parcel::Transfer::Cancel(_) | parcel::Transfer::Recall(_)))
            | Some(Command::Withdraw(_) | Command::UnpackCord(_))
            | None => Task::Look,
            Some(c) => Task::Shop(*c),
        },
    }
}

fn at_flag(q: View, pos: Vec3<i32>) -> Option<Task> {
    let n = q
        .roof
        .filter(|n| q.town == 0 && n.live && n.roof.at_flag(pos))?;
    Some(match (n.ticket, n.pickup, q.cargo) {
        (None, None, Some(log)) => Task::Roof(n.roof, parcel::Exchange::Post(log)),
        (Some(ticket), Some(pickup), _) if !n.mine => {
            Task::Roof(n.roof, parcel::Exchange::Sell { ticket, pickup })
        },
        _ => Task::Look,
    })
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
        if let Some(action) = at_flag(q, edit.pos) {
            return Some((q, action));
        }
        if let Some(desk) = q.desk
            && !parcel::SupplyItem::offered_at(edit.tile).is_empty()
            && self.installed_work(edit.pos) == Some(edit.tile)
        {
            return Some((q, selected(&menu(desk, q, edit), m.shop_choice)));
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
        let (q, task) = self.survey_card(e).ok_or(S::Changed)?;
        if matches!(task, Task::Roof(..)) {
            return Ok(());
        }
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
        if e.tile == Tile::Cut
            && q.desk.is_some_and(|d| {
                d.orders
                    .iter()
                    .flatten()
                    .any(|o| o.stage != parcel::Stage::Requested)
            })
        {
            return Err(S::DepotInUse);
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
                Button::Change
                    if let Some(desk) = q.desk
                        && matches!(plan, Task::Shop(_) | Task::Look) =>
                {
                    let list = menu(desk, q, edit);
                    let idx = list
                        .iter()
                        .position(|c| Task::Shop(*c) == plan)
                        .map_or(0, |i| i + 1);
                    j.mill.shop_choice = list.get(idx).or_else(|| list.first()).copied();
                    j.mill.last = None;
                    return;
                },
                Button::Order if plan == Task::Look => return,
                Button::Order if matches!(plan, Task::Shop(_) | Task::Roof(..)) => plan,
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

    fn peg() -> (Edit, Desk, View) {
        use common_net::msg::orun::mill::Stamp;
        let pos = Vec3::zero();
        let edit = Edit {
            pos,
            tile: Tile::Twister,
        };
        let desk = Desk {
            may_ask: true,
            ..Desk::default()
        };
        let plot = View {
            stamp: Stamp {
                site: Uuid::new_v4(),
                revision: 1,
                bin: 0,
                outlet: None,
                sheltered: false,
                survey: None,
                grant: None,
            },
            area: parcel::Area::new(pos),
            town: 2,
            owner: false,
            helpers: 0,
            stock: Default::default(),
            capacity: 0,
            common: None,
            status: S::Closed,
            desk: Some(desk),
            cargo: None,
            route: None,
            demand: None,
            roof: None,
            bridge: None,
        };
        (edit, desk, plot)
    }

    #[test]
    fn a_roof_sale_uses_the_exact_flag_and_never_defaults_to_withdrawal() {
        use parcel::{Command::*, Exchange, Notice, Roof};
        let (e, _, mut q) = peg();
        let d = Desk::default();
        q.owner = true;
        q.stock.cord = 1;
        let [job, ticket, pickup] = [(); 3].map(|_| Uuid::new_v4());
        let flag = Vec3::new(12, 15, 30);
        let roof = Roof {
            job,
            bit: 4,
            flag,
            panel: flag + Vec3::unit_y(),
        };
        let n = Notice {
            roof,
            ticket: Some(ticket),
            live: true,
            mine: false,
            pickup: None,
        };
        q.roof = Some(n);
        assert_eq!(menu(d, q, e), [
            PackCord {
                ticket,
                twist: false
            },
            PackCord {
                ticket,
                twist: true
            }
        ]);
        assert_eq!(at_flag(q, flag), None);
        q.roof = Some(Notice { mine: true, ..n });
        assert_eq!(menu(d, q, e), [Withdraw(ticket)]);
        assert_eq!(selected(&menu(d, q, e), None), Task::Look);
        q.roof = Some(Notice {
            pickup: Some(pickup),
            ..n
        });
        assert_eq!(menu(d, q, e), [UnpackCord(pickup)]);
        assert_eq!(selected(&menu(d, q, e), None), Task::Look);
        q.town = 0;
        let sell = Task::Roof(roof, Exchange::Sell { ticket, pickup });
        assert_eq!(at_flag(q, flag), Some(sell));
        assert_eq!(at_flag(q, flag - Vec3::unit_z()), Some(sell));
        assert_eq!(at_flag(q, roof.panel), None);
        q.roof.as_mut().unwrap().live = false;
        assert_eq!(at_flag(q, flag), None);
        q.cargo = Some(pickup);
        q.roof = Some(Notice { ticket: None, ..n });
        assert_eq!(
            at_flag(q, flag),
            Some(Task::Roof(roof, Exchange::Post(pickup)))
        );
        assert!(marks(q, Task::Look).contains(&(flag, Ink::Source)));
    }

    #[test]
    fn the_peg_separates_requests_existing_stock_and_a_fresh_twist() {
        use parcel::{Command::Supply, Order, Stage, SupplyItem::*, Transfer::*};
        let (edit, mut desk, mut plot) = peg();
        let pos = edit.pos;
        assert_eq!(menu(desk, plot, edit), [
            Supply(Ask(Cord)),
            Supply(Ask(Reeds))
        ]);
        plot.owner = true;
        desk.may_ask = false;
        let k = Uuid::new_v4();
        desk.orders[0] = Some(Order {
            ticket: k,
            town: 1,
            keeper: 3,
            item: Cord,
            stage: Stage::Requested,
            current: true,
        });
        plot.demand = Some(parcel::Demand {
            station: pos,
            item: Cord,
        });
        assert!(marks(plot, Task::Look).contains(&(pos, Ink::Waiting)));
        let make = Supply(Twist(k));
        let stop = Supply(Cancel(k));
        let stock = Supply(Fund(k));
        assert_eq!(menu(desk, plot, edit), [make, stop]);
        plot.stock.cord = 1;
        assert_eq!(menu(desk, plot, edit), [stock, make, stop]);
        desk.orders[0].as_mut().unwrap().item = Reeds;
        let list = menu(desk, plot, edit);
        assert_eq!(list, [stock, stop]);
        assert_eq!(selected(&list, Some(make)), Task::Look);
        desk.orders[0].as_mut().unwrap().current = false;
        assert_eq!(menu(desk, plot, edit), [stop]);
        assert_eq!(selected(&[stop], None), Task::Look);
    }

    #[test]
    fn a_dispatch_cannot_inherit_the_next_recipients_confirmation() {
        use parcel::{Command::Supply, Transfer::*};
        let first = Uuid::new_v4();
        let other = Uuid::new_v4();
        let queue = [Supply(Fund(other)), Supply(Cancel(other))];
        assert_eq!(selected(&queue, Some(Supply(Fund(first)))), Task::Look);
        assert_eq!(
            selected(&queue, Some(Supply(Fund(other)))),
            Task::Shop(Supply(Fund(other)))
        );
        let funded = [Supply(PickUp(first)), Supply(Cancel(first))];
        assert_eq!(selected(&funded, None), Task::Shop(Supply(PickUp(first))));
        assert_eq!(
            selected(&funded[1..], Some(Supply(PickUp(first)))),
            Task::Look
        );
        assert_eq!(selected(&[Supply(Recall(first))], None), Task::Look);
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
