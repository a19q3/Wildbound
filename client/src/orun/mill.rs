//! One durable, price-bound request at a time. Inspections never write a file.
pub mod land;
use parcel::Timber;
use super::{Client, ClientGeneral, Journal, OrunStatus, Uuid};
use common::orun::{
    self,
    work::{Edit, Tile},
};
pub use common_net::msg::orun::{
    mill::{Action, Bank, Need, Quote, Rack, Reply, Request, Result as Status, Reward, RiverBoard},
    parcel,
};
use std::{
    fs, io,
    time::{Duration, Instant},
};
use vek::Vec3;

#[derive(Clone, Copy)]
pub enum Button {
    Order,
    Change,
    Apply,
}

// Cycle past the last choice to cancel. A changed roster never silently
// substitutes a different station or turns a pledge into a withdrawal.
fn next_bank(board: RiverBoard, town: i32, selected: Action) -> Option<Action> {
    let mut choices = Bank::ALL.into_iter().map(Some).chain([None])
        .filter_map(|bank| board.change(town, bank).map(Action::SignRiver));
    if matches!(selected, Action::SignRiver(_)) && !choices.any(|a| a == selected) {
        return None;
    }
    choices.next()
}

#[derive(Default)]
pub(super) struct Counter {
    target: Option<(Vec3<i32>, bool)>,
    check: Option<(Uuid, Instant)>,
    visible: Option<Quote>,
    surveying: bool,
    plot: Option<parcel::View>,
    plan: u8,
    bridge: land::bridge::Tool,
    shop_choice: Option<parcel::Command>,
    selection: Option<Action>,
    pub(super) pending: Option<(Request, Instant)>,
    last: Option<(Status, Instant)>,
}

impl Journal {
    pub(super) fn restore_mill(&mut self, now: Instant) -> io::Result<()> {
        let bytes = match fs::read(self.path.with_extension("mill.pending")) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        let (package, req): ([u8; 32], Request) = serde_json::from_slice(&bytes)?;
        if self.package != package
            || req.id.is_nil()
            || req.action.inspect()
            || req.accepted.is_none()
            || !orun::work::in_bounds(req.pos)
        {
            return Err(io::Error::other("Incompatible mill request"));
        }
        self.mill.pending = Some((req, now));
        Ok(())
    }

    fn save_mill(&mut self, req: Request, now: Instant) -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(self.path.parent().unwrap())?;
        serde_json::to_writer(&mut file, &(self.package, req))?;
        file.as_file().sync_data()?;
        file.persist_noclobber(self.path.with_extension("mill.pending"))
            .map_err(|e| e.error)?;
        self.mill.pending = Some((req, now));
        self.mill.check = None;
        Ok(())
    }

    fn reply_mill(&mut self, r: Reply, now: Instant) -> io::Result<()> {
        let m = &mut self.mill;
        let paid = m.pending.is_some_and(|(req, _)| req.id == r.id);
        if !paid && m.check.is_none_or(|(id, _)| id != r.id) {
            return Ok(());
        }
        if paid {
            if matches!(r.result, Status::Busy | Status::Unavailable) {
                return Ok(());
            }
            fs::remove_file(self.path.with_extension("mill.pending"))?;
            m.pending = None;
            m.shop_choice = None;
            if m.surveying && matches!(r.result, Status::Land(_)) {
                m.last = Some((r.result, now));
            }
        }
        if m.target == Some((r.pos, r.private))
            && (!paid
                || m.surveying == matches!(r.result, Status::Land(_))
                || r.quote.is_none() && r.land.is_none())
        {
            m.visible = r.quote;
            m.plot = r.land;
            if m.surveying && !paid && r.land.is_none() {
                m.last = Some((r.result, now));
            }
            if paid {
                if r.result == Status::Uncoupled || matches!(m.selection, Some(Action::SignRiver(_))) {
                    m.selection = None;
                }
                m.last = Some((r.result, now));
                m.check = None;
            }
        }
        Ok(())
    }
}

impl Client {
    pub fn inspect_mill(&mut self, edit: Option<Edit>, private: bool) {
        let surveying = self.surveying();
        let target = edit
            .filter(|e| {
                self.in_reach(e.target())
                    && (surveying
                        || matches!(e.tile, Tile::Bench | Tile::Coppice)
                            && self.installed_work(e.pos) == Some(e.tile))
            })
            .map(|e| (e.pos, !surveying && private));
        let Some(j) = &mut self.orun_journal else {
            return;
        };
        let m = &mut j.mill;
        if target != m.target {
            m.visible = None;
            m.plot = None;
            m.target = target;
            m.check = None;
            m.selection = None;
            m.shop_choice = None;
            if !surveying {
                m.last = None;
            }
        }
        let Some((pos, private)) = target else { return };
        if m.pending.is_some()
            || self.orun_status != OrunStatus::Active
            || m.check
                .is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        let id = Uuid::new_v4();
        m.check = Some((id, Instant::now()));
        self.send_msg(ClientGeneral::OrunMill(Request {
            id,
            pos,
            private,
            action: if surveying {
                Action::Land(parcel::Action::Look)
            } else {
                Action::Inspect
            },
            accepted: None,
        }));
    }

    pub fn mill_card(&self, e: Edit) -> Option<(Quote, bool, Action, Option<Status>)> {
        let m = &self.orun_journal.as_ref()?.mill;
        let (p, private) = m.target?;
        let quote = m.visible?;
        let tile = if quote.grove.is_some() {
            Tile::Coppice
        } else {
            Tile::Bench
        };
        if e.pos != p || e.tile != tile {
            return None;
        }
        let feedback = if m.pending.is_some() {
            Some(Status::Busy)
        } else {
            m.last
                .filter(|(_, at)| at.elapsed() < Duration::from_secs(3))
                .map(|(s, _)| s)
        };
        Some((
            quote,
            private,
            m.selection.unwrap_or(Action::Stock),
            feedback,
        ))
    }

    pub fn arch_order(&self, pos: Vec3<i32>, q: Quote) -> Option<Action> {
        let state = self.orun?;
        if let Some(run) = state.arch_run {
            return (run.bench == pos && run.leg != orun::crew::ArchLeg::Home
                && Some(run.actor) == self.crew_player()).then_some(Action::RecallArch(run.order));
        }
        q.arch.map(Action::Repair)
    }

    pub fn caravan_order(&self, pos: Vec3<i32>, q: Quote) -> Option<Action> {
        let reach = q.reach?;
        if let Some(run) = reach.caravan {
            return run.may_recall(self.crew_player()?, pos).then_some(Action::TurnBack(run.order));
        }
        reach.offer.map(Action::Charter)
    }

    /// Cycle through actual shipments in bag order. Loose timber has a
    /// separate choice, even when it shares the same ingredient definition.
    fn stow_choices(&self, id: i64, timber: Timber) -> Vec<Action> {
        let bags = self.inventories();
        let mut choices = Vec::new();
        let mut loose = false;
        if let Some(bag) = bags.get(self.entity()) {
            for item in bag.slots().flatten().filter(|i| timber.matches(i)) {
                if let Some(seal) = item.waybill() {
                    choices.push(Action::Stow(id, timber, Some(seal.dispatch)));
                } else {
                    loose = true;
                }
            }
        }
        if loose || choices.is_empty() {
            choices.push(Action::Stow(id, timber, None));
        }
        choices
    }

    pub fn selected_waybill(&self, action: Action) -> Option<orun::crew::caravan::Waybill> {
        let Action::Stow(_, timber, Some(issue)) = action else { return None };
        self.inventories().get(self.entity())?.slots().flatten()
            .filter(|item| timber.matches(item))
            .filter_map(|item| item.waybill())
            .find(|seal| seal.dispatch == issue)
    }

    pub fn use_mill(&mut self, e: Edit, private: bool, button: Button) -> bool {
        let Some((quote, locker, selected, _)) = self.mill_card(e) else {
            return false;
        };
        let character = self.presence().and_then(|p| p.character_id()).map(|id| id.0);
        let caravan = if private { None } else { self.caravan_order(e.pos, quote) };
        let arch = if private { None } else { self.arch_order(e.pos, quote) };
        let next_cargo = if matches!(button, Button::Change) {
            match selected {
                Action::Contribute => character.map(|id| self.stow_choices(id, Timber::Log)[0]),
                Action::Stow(id, kind, _) => {
                    let options = self.stow_choices(id, kind);
                    options.windows(2).find(|w| w[0] == selected).map(|w| w[1])
                        .or_else(|| private.then_some(Action::Pack(id, kind)))
                        .or_else(|| (kind == Timber::Log).then(|| self.stow_choices(id, Timber::Pair)[0]))
                },
                Action::Pack(id, Timber::Log) => Some(self.stow_choices(id, Timber::Pair)[0]),
                _ => None,
            }
        } else { None };
        let j = self.orun_journal.as_mut().unwrap();
        if j.mill.pending.is_some() || private != locker || self.orun_status != OrunStatus::Active {
            return true;
        }
        let action = match button {
            Button::Order if quote.stamp.survey.is_some() && private => Action::Register,
            _ if quote.stamp.survey.is_some() => return true,
            Button::Order if quote.grove.is_some() => Action::Harvest,
            Button::Change if private && quote.grove.is_some_and(|g| g.steward) => {
                j.mill.selection = quote.grove.and_then(|g| g.river)
                    .filter(|b| b.live || quote.open && quote.collect && quote.contribute)
                    .and_then(|b| next_bank(b, quote.town, selected));
                return true;
            },
            Button::Apply if let Action::SignRiver(change) = selected => {
                if !private || quote.grove.filter(|g| g.steward).and_then(|g| g.river)
                    .and_then(|b| b.change(quote.town, change.sign)) != Some(change)
                    || change.sign.is_some() && !(quote.open && quote.collect && quote.contribute)
                {
                    return true;
                }
                selected
            },
            Button::Change if quote.grove.is_some_and(|g| g.steward) && !private => {
                Action::ToggleShare
            },
            _ if quote.grove.is_some() => return true,
            Button::Order => {
                if quote.rack == Rack::Empty {
                    Action::Cut
                } else {
                    Action::Collect
                }
            },
            // A refresh must not silently reprice a selected commission
            // or turn its confirmation into a common stock withdrawal.
            Button::Apply if matches!(selected, Action::Fulfil(old) if Some(old) != quote.commission) => {
                return true;
            },
            Button::Apply if matches!(selected, Action::FinishByHand(old) if Some(old) != quote.hand_cut()) => {
                return true;
            },
            Button::Apply if selected.caravan() && caravan != Some(selected) => return true,
            Button::Apply if selected.arch() && arch != Some(selected) => return true,
            Button::Apply if selected.character().is_some() && selected.character() != character => return true,
            Button::Apply => selected,
            Button::Change => {
                j.mill.selection = Some(match selected {
                    Action::Stock if private && quote.stamp.bin >= 0 => {
                        quote.commission.map_or(Action::Power, Action::Fulfil)
                    },
                    Action::Stock => caravan.unwrap_or(Action::Power),
                    Action::Charter(_) | Action::TurnBack(_) => Action::Power,
                    Action::Fulfil(_) => Action::Power,
                    Action::Power if let Some(hand) = quote.hand_cut() => Action::FinishByHand(hand),
                    Action::Power if quote.reach.is_some_and(|r| r.wheel) => Action::RiverCut,
                    Action::Power | Action::RiverCut | Action::FinishByHand(_) => Action::Contribute,
                    Action::Contribute | Action::Stow(..) | Action::Pack(_, Timber::Log) =>
                        next_cargo.or(arch).unwrap_or(Action::Stock),
                    _ => Action::Stock,
                });
                return true;
            },
        };
        let now = Instant::now();
        let req = Request {
            id: Uuid::new_v4(),
            pos: e.pos,
            action,
            private,
            accepted: Some(quote.stamp),
        };
        if let Err(e) = j.save_mill(req, now) {
            self.storage_error(e, now);
        }
        true
    }

    pub(crate) fn receive_mill(&mut self, r: Reply) {
        let now = Instant::now();
        if let Some(j) = &mut self.orun_journal
            && let Err(e) = j.reply_mill(r, now)
        {
            self.storage_error(e, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common_net::msg::{orun::mill::Stamp, orun_profile};

    #[test]
    fn selecting_a_bank_skips_taken_roles_and_requires_a_fresh_preview() {
        use common_net::msg::orun::mill::Signature;
        let mut b = RiverBoard::default();
        b.banks[1] = Some(Signature {town: 2, bench: Vec3::zero(), receipt: Uuid::new_v4()});
        let intake = next_bank(b, 1, Action::Stock).unwrap();
        assert_eq!(intake, Action::SignRiver(b.change(1, Some(Bank::Intake)).unwrap()));
        let farm = next_bank(b, 1, intake).unwrap();
        assert_eq!(farm, Action::SignRiver(b.change(1, Some(Bank::Farm)).unwrap()));
        assert_eq!(next_bank(b, 1, farm), None);
        assert_eq!(next_bank(b, 2, Action::Stock), b.change(2, None).map(Action::SignRiver));
        b.banks[1].as_mut().unwrap().receipt = Uuid::new_v4();
        assert_eq!(next_bank(b, 1, intake), None);
        b.live = true;
        b.pinned = true;
        assert_eq!(next_bank(b, 2, Action::Stock), None);
    }

    #[test]
    fn a_donation_retry_keeps_the_exact_carrier_load_and_receiving_plot() {
        let root = tempfile::tempdir().unwrap();
        let world = orun_profile("sawmill".into());
        let carrier = Uuid::new_v4();
        let now = Instant::now();
        let open = |who| Journal::open(root.path(), &world, who, now).unwrap();
        let load = Uuid::new_v4();
        let gift = Request {
            id: Uuid::new_v4(),
            pos: orun::world(vek::Vec2::new(155, 346)).with_z(orun::SEA + 19),
            private: false,
            action: Action::Land(parcel::Action::Shop(parcel::Command::Deliver(load))),
            accepted: Some(Stamp {
                site: Uuid::new_v4(),
                revision: 15,
                bin: 0,
                outlet: None,
                sheltered: false,
                survey: None,
                grant: None,
            }),
        };
        open(carrier).save_mill(gift, now).unwrap();
        assert!(open(Uuid::new_v4()).mill.pending.is_none());
        let mut retry = open(carrier);
        assert_eq!(retry.mill.pending.unwrap().0, gift);
        let done = Status::Land(parcel::Status::Donated);
        let other = Request {
            id: Uuid::new_v4(),
            ..gift
        };
        retry.reply_mill(other.reply(done), now).unwrap();
        assert_eq!(open(carrier).mill.pending.unwrap().0, gift);
        retry
            .reply_mill(
                Reply {
                    replay: true,
                    ..gift.reply(done)
                },
                now,
            )
            .unwrap();
        assert!(open(carrier).mill.pending.is_none());
    }

    #[test]
    fn a_lost_wheel_reply_preserves_the_payer_price_and_request_on_restart() {
        let root = tempfile::tempdir().unwrap();
        let world = orun_profile("sawmill".into());
        let payer = Uuid::new_v4();
        let now = Instant::now();
        let open = |who| Journal::open(root.path(), &world, who, now).unwrap();
        let request = Request {
            id: Uuid::new_v4(),
            pos: orun::world(vek::Vec2::new(124, 384)).with_z(orun::SEA + 24),
            private: true,
            action: Action::Power,
            accepted: Some(Stamp {
                site: Uuid::new_v4(),
                revision: 21,
                bin: 5,
                outlet: Some(Uuid::new_v4()),
                sheltered: true,
                survey: None,
                grant: None,
            }),
        };
        let mut journal = open(payer);
        journal.save_mill(request, now).unwrap();
        assert!(open(Uuid::new_v4()).mill.pending.is_none());
        let mut retry = open(payer);
        assert_eq!(retry.mill.pending.unwrap().0, request);
        retry.reply_mill(request.reply(Status::Busy), now).unwrap();
        let mut again = open(payer);
        assert_eq!(again.mill.pending.unwrap().0, request);
        again
            .reply_mill(
                Reply {
                    replay: true,
                    ..request.reply(Status::Powered)
                },
                now,
            )
            .unwrap();
        assert!(open(payer).mill.pending.is_none());
    }
}
