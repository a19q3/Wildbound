//! Freeport is a view of the operator's order book. It has no signing
//! authority.
use client::joyid::{
    self,
    freeport::{self, Lesson, Operation, Order, Page, Phase, Role, Selection, Status, View},
};
use common::uuid::Uuid;
use conrod_core::{
    Borderable, Color, Colorable, Labelable, Positionable, Sizeable, UiCell, Widget,
    text::font,
    widget::{Button, Id, Image, Rectangle, Text},
};
use i18n::Localization;
use tokio::{runtime::Runtime, sync::oneshot};

pub(super) const WIDGETS: usize = 122;
mod funding;
pub(in crate::hud) fn enabled() -> bool {
    std::env::var("WILDBOUND_FREEPORT_JOURNAL").as_deref() == Ok("1")
}

#[derive(Default)]
pub(super) struct Journal {
    player: Option<Uuid>,
    view: View,
    cursors: Vec<Uuid>,
    page: Option<Page>,
    pending: Option<oneshot::Receiver<Option<Page>>>,
    reviewing: Option<oneshot::Receiver<Option<Uuid>>>,
    actions: bool,
    focus: Option<Uuid>,
    uncertain: bool,
    selected: usize,
    history: bool,
    later: bool,
    selection: Selection,
}

impl Journal {
    fn load(&mut self, runtime: &Runtime) {
        let Some(player) = self.player else { return };
        let view = self.view;
        let after = self.cursors.last().copied();
        let focus = self.focus;
        let (send, recv) = oneshot::channel();
        self.page = None;
        self.pending = Some(recv);
        self.selected = 0;
        self.history = false;
        self.selection = Selection::default();
        runtime.spawn(async move {
            let _ = send.send(match focus {
                Some(id) => freeport::receipt(player, id).await,
                None => freeport::fetch(player, view, after).await,
            });
        });
    }

    fn finish(&mut self, runtime: &Runtime, id: Option<Uuid>) {
        self.reviewing = None;
        self.focus = id;
        self.uncertain = id.is_none();
        self.view = View::Mine;
        self.cursors.clear();
        self.load(runtime);
    }

    pub(super) fn show(
        &mut self,
        ui: &mut UiCell,
        root: Id,
        ids: &[Id],
        lang: &Localization,
        font: font::Id,
        portraits: &[conrod_core::image::Id; 4],
        runtime: &Runtime,
    ) {
        let player = joyid::profile().map(|p| p.player);
        if self.player != player {
            *self = Self {
                player,
                ..Self::default()
            };
            self.load(runtime);
        }
        if let Some(rx) = &mut self.pending {
            match rx.try_recv() {
                Ok(reply) => {
                    if let Some(page) = &reply {
                        self.actions = page.actions && freeport::enabled();
                    }
                    self.page = reply;
                    self.pending = None;
                },
                Err(oneshot::error::TryRecvError::Closed) => self.pending = None,
                Err(oneshot::error::TryRecvError::Empty) => {},
            }
        }
        if let Some(rx) = &mut self.reviewing {
            match rx.try_recv() {
                Ok(id) => self.finish(runtime, id),
                Err(oneshot::error::TryRecvError::Closed) => self.finish(runtime, None),
                Err(oneshot::error::TryRecvError::Empty) => {},
            }
        }
        let mut paper = Paper {
            ui,
            root,
            ids: ids.iter(),
            lang,
            font,
            portraits,
        };
        if let Some(action) = self.paint(&mut paper, chrono::Utc::now().timestamp_millis()) {
            if self.reviewing.is_some() {
                if matches!(action, Action::Stop) {
                    self.finish(runtime, None);
                }
                return;
            }
            if !matches!(action, Action::Select(_)) {
                self.uncertain = false;
            }
            match action {
                Action::Stop => return,
                Action::History => {
                    self.history = !self.history;
                    self.later = false;
                    return;
                },
                Action::MoreWork => {
                    self.later = !self.later;
                    return;
                },
                Action::Cycle(fee) => {
                    if fee {
                        self.selection.fee = self.selection.fee.wrapping_add(1);
                    } else {
                        self.selection.deposit = self.selection.deposit.wrapping_add(1);
                        self.selection.fee = 0;
                    }
                    return;
                },
                Action::Pick | Action::Choose => {
                    let Some(player) = self.player else { return };
                    let Some(order) = self
                        .page
                        .as_ref()
                        .and_then(|p| p.orders.get(self.selected))
                        .cloned()
                    else {
                        return;
                    };
                    let Some(id) = order.id else { return };
                    self.focus = Some(id);
                    self.cursors.clear();
                    self.page = None;
                    self.selected = 0;
                    let selection = std::mem::take(&mut self.selection);
                    let (send, recv) = oneshot::channel();
                    self.pending = Some(recv);
                    runtime.spawn(async move {
                        let result = if matches!(action, Action::Pick) {
                            freeport::options(player, id).await
                        } else if freeport::choose(player, order, selection).await == Some(id) {
                            freeport::receipt(player, id).await
                        } else {
                            None
                        };
                        let _ = send.send(result);
                    });
                    return;
                },
                Action::Review => {
                    let Some(player) = self.player else { return };
                    let Some(order) = self
                        .page
                        .as_ref()
                        .and_then(|p| p.orders.get(self.selected))
                        .cloned()
                    else {
                        return;
                    };
                    let (mut send, recv) = oneshot::channel();
                    self.reviewing = Some(recv);
                    runtime.spawn(async move {
                        tokio::select! {
                            _ = send.closed() => {},
                            id = freeport::review(player,order) => { let _ = send.send(id); },
                        }
                    });
                    return;
                },
                Action::Select(n) => {
                    self.history = false;
                    self.selected = n;
                    return;
                },
                Action::Tab(view) => {
                    self.focus = None;
                    self.view = view;
                    self.cursors.clear();
                },
                Action::Refresh => {},
                Action::Next(after) => self.cursors.push(after),
                Action::Back => {
                    self.focus = None;
                    self.cursors.pop();
                },
            }
            self.load(runtime);
        }
    }
}

enum Action {
    History,
    MoreWork,
    Pick,
    Cycle(bool),
    Choose,
    Review,
    Stop,
    Tab(View),
    Refresh,
    Next(Uuid),
    Back,
    Select(usize),
}
const INK: Color = Color::Rgba(0.066, 0.125, 0.137, 1.);
const PAGE: Color = Color::Rgba(0.102, 0.184, 0.187, 1.);
const SELECT: Color = Color::Rgba(0.165, 0.309, 0.298, 1.);
const WHITE: Color = Color::Rgba(0.988, 0.947, 0.827, 1.);
const MUTED: Color = Color::Rgba(0.682, 0.799, 0.751, 1.);
const GOLD: Color = Color::Rgba(0.983, 0.764, 0.391, 1.);
const MINT: Color = Color::Rgba(0.468, 0.893, 0.761, 1.);

struct Paper<'a, 'ui> {
    ui: &'a mut UiCell<'ui>,
    root: Id,
    ids: std::slice::Iter<'a, Id>,
    lang: &'a Localization,
    font: font::Id,
    portraits: &'a [conrod_core::image::Id; 4],
}
impl Paper<'_, '_> {
    fn id(&mut self) -> Id { *self.ids.next().expect("Freeport widget count") }

    fn msg(&self, key: &str) -> String { self.lang.get_msg(key).into_owned() }

    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: Color) {
        Rectangle::fill_with([w, h], color)
            .top_left_with_margins_on(self.root, y, x)
            .set(self.id(), self.ui);
    }

    fn text(&mut self, x: f64, y: f64, size: u32, color: Color, value: &str) {
        Text::new(value)
            .font_id(self.font)
            .font_size(size)
            .color(color)
            .top_left_with_margins_on(self.root, y, x)
            .set(self.id(), self.ui);
    }

    fn button(&mut self, x: f64, y: f64, w: f64, label: &str, active: bool) -> bool {
        Button::new()
            .w_h(w, 46.)
            .border(0.)
            .color(if active { GOLD } else { SELECT })
            .hover_color(if active {
                GOLD
            } else {
                Color::Rgba(0.23, 0.40, 0.37, 1.)
            })
            .label_color(if active { INK } else { WHITE })
            .label_font_size(20)
            .label_font_id(self.font)
            .label(label)
            .top_left_with_margins_on(self.root, y, x)
            .set(self.id(), self.ui)
            .was_clicked()
    }
}

fn ckb(n: u64) -> String {
    let s = format!("{}.{:08}", n / 100_000_000, n % 100_000_000);
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}
fn status(o: &Order) -> (&'static str, Color) {
    match o.status {
        Status::Ready => ("orun-fp-ready", MINT),
        Status::Open => ("orun-fp-open", MINT),
        Status::Held => ("orun-fp-held", GOLD),
        Status::Settling => ("orun-fp-settling", GOLD),
        Status::Sold => ("orun-fp-sold", MINT),
        Status::Quarantined => ("orun-fp-quarantine", GOLD),
        Status::Expired => ("orun-fp-expired", MUTED),
        Status::Cancelled => ("orun-fp-cancelled", MUTED),
        Status::Invalidated => ("orun-fp-invalid", GOLD),
    }
}

impl Journal {
    fn paint(&self, p: &mut Paper<'_, '_>, time: i64) -> Option<Action> {
        let mut action = None;
        p.rect(0., 0., 1198., 838., INK);
        p.text(42., 30., 39, WHITE, &p.msg("orun-freeport"));
        p.text(
            42.,
            84.,
            18,
            MUTED,
            &p.msg(if self.actions {
                "orun-fp-dev"
            } else {
                "orun-fp-notice"
            }),
        );
        if self.actions {
            if p.button(
                397.,
                39.,
                176.,
                &p.msg("orun-fp-stable"),
                self.view == View::Stable,
            ) {
                action = Some(Action::Tab(View::Stable));
            }
        } else {
            p.id();
        }
        for (i, (tab, key)) in [
            (View::Market, "orun-fp-market"),
            (View::Mine, "orun-fp-mine"),
        ]
        .into_iter()
        .enumerate()
        {
            if p.button(
                583. + i as f64 * 198.,
                39.,
                188.,
                &p.msg(key),
                self.view == tab,
            ) {
                action = Some(Action::Tab(tab));
            }
        }
        if self.reviewing.is_some() {
            if p.button(980., 39., 173., &p.msg("orun-fp-stop"), false) {
                action = Some(Action::Stop);
            }
        } else if p.button(980., 39., 173., &p.msg("orun-fp-refresh"), false) {
            action = Some(Action::Refresh);
        }
        p.rect(42., 122., 1112., 2., SELECT);
        // Keep optional navigation, status and each row on fixed IDs.
        // Conrod retains pressed state across responses and tab switches.
        let slots = p.ids.as_slice();
        if (!self.cursors.is_empty() || self.focus.is_some())
            && p.button(
                42.,
                743.,
                180.,
                &p.msg(if self.focus.is_some() {
                    "orun-fp-all"
                } else {
                    "orun-fp-back"
                }),
                false,
            )
        {
            action = Some(Action::Back);
        }
        p.ids = slots[58..].iter();
        if self.uncertain {
            p.text(42., 801., 18, GOLD, &p.msg("orun-fp-uncertain"));
        }
        p.ids = slots[2..].iter();
        let Some(page) = &self.page else {
            let key = if self.player.is_none() {
                "orun-fp-signin"
            } else if self.pending.is_some() {
                "orun-fp-loading"
            } else {
                "orun-fp-error"
            };
            p.text(42., 187., 24, WHITE, &p.msg(key));
            return action;
        };
        p.ids = slots[1..].iter();
        if let Some(after) = page.next
            && p.button(354., 743., 159., &p.msg("orun-fp-next"), false)
        {
            action = Some(Action::Next(after));
        }
        p.ids = slots[2..].iter();
        let Some(order) = page.orders.get(self.selected) else {
            p.text(
                42.,
                187.,
                24,
                WHITE,
                &p.msg(if self.view == View::Stable {
                    "orun-fp-no-stable"
                } else if self.view == View::Mine {
                    "orun-fp-no-orders"
                } else {
                    "orun-fp-empty"
                }),
            );
            return action;
        };
        p.ids = slots[3..].iter();
        let species = p.msg("orun-fp-dew");
        for (i, o) in page.orders.iter().enumerate() {
            let y = 150. + 95. * i as f64;
            let id = p.id();
            if Button::new()
                .w_h(471., 88.)
                .border(0.)
                .color(if self.selected == i { SELECT } else { PAGE })
                .hover_color(SELECT)
                .top_left_with_margins_on(p.root, y, 42.)
                .set(id, p.ui)
                .was_clicked()
            {
                action = Some(Action::Select(i));
            }
            let (key, tint) = status(o);
            let title = format!("{}   #{:08X}", species, o.asset.as_fields().0);
            let subtitle = match o.id {
                Some(id) => format!("{}   /   {:08X}", p.msg(key), id.as_fields().0),
                None => p.msg(key),
            };
            let price = format!("{} CKB", ckb(o.price));
            for (x, dy, size, color, value) in [
                (21., 12., 22, WHITE, &title),
                (21., 49., 17, tint, &subtitle),
                (330., 31., 20, GOLD, &price),
            ] {
                Text::new(value)
                    .font_size(size)
                    .font_id(p.font)
                    .color(color)
                    .graphics_for(id)
                    .top_left_with_margins_on(id, dy, x)
                    .set(p.id(), p.ui);
            }
        }
        p.ids = slots[3 + 6 * 4..].iter();
        if self.actions && !self.uncertain && self.reviewing.is_none() {
            if order.candidates(self.selection).is_some() {
                p.ids = slots[61..].iter();
                return p.coins(order, self.selection, time).or(action);
            }
        }
        let events = order.history.as_ref().map(|h| &h.training).or_else(|| {
            order
                .channel
                .as_ref()?
                .delivery
                .as_ref()
                .map(|d| &d.training)
        });
        if self.history
            && let Some(events) = events
        {
            p.ids = slots[90..].iter();
            return p.work(order, events, self.later).or(action);
        }
        p.detail(order);
        p.ids = slots[52..].iter();
        if self.reviewing.is_some() {
            p.text(574., 731., 18, GOLD, &p.msg("orun-fp-wait"));
            return action.filter(|a| matches!(a, Action::Stop));
        }
        p.ids = slots[54..].iter();
        if matches!(order.status, Status::Held | Status::Open)
            && order.held_until.unwrap_or(order.expires) <= time
        {
            p.ids = slots[55..].iter();
            p.text(574., 731., 18, GOLD, &p.msg("orun-fp-stale"));
            return action;
        }
        let mut split = events.is_some();
        if split {
            p.ids = slots[60..].iter();
            let (x, y) = if order.status == Status::Sold {
                (944., 650.)
            } else {
                (574., 717.)
            };
            if p.button(x, y, 174., &p.msg("orun-fp-history"), false) {
                action = Some(Action::History);
            }
        }
        if self.actions
            && !self.uncertain
            && let Some(w) = &order.wallet
        {
            p.ids = slots[59..].iter();
            if !w.selected {
                split = order.role == Role::Seller;
                if p.button(
                    574.,
                    717.,
                    if split { 174. } else { 544. },
                    &p.msg("orun-fp-pick"),
                    true,
                ) {
                    action = Some(Action::Pick)
                }
            }
        }
        p.ids = slots[54..].iter();
        if self.actions
            && !self.uncertain
            && let Some(op) = order.operation(time)
        {
            let label = match op {
                Operation::List => "orun-fp-list",
                Operation::Hold => "orun-fp-hold",
                Operation::Cancel if split => "orun-fp-cancel-short",
                Operation::Cancel => "orun-fp-cancel",
                Operation::Channel(Phase::Deposit) => "orun-fp-sign-deposit",
                Operation::Channel(Phase::Fund) => "orun-fp-sign-fund",
                Operation::Channel(Phase::Sale) => "orun-fp-sign-sale",
                Operation::Channel(Phase::Fee) => "orun-fp-sign-fee",
            };
            if p.button(
                if split { 760. } else { 574. },
                717.,
                if split { 358. } else { 544. },
                &p.msg(label),
                !(split && op == Operation::Cancel),
            ) {
                return Some(Action::Review);
            }
        }
        action
    }
}

impl Paper<'_, '_> {
    fn detail(&mut self, o: &Order) {
        self.rect(543., 150., 611., 639., PAGE);
        Image::new(self.portraits[usize::from(o.look - 1)])
            .w_h(160., 160.)
            .top_left_with_margins_on(self.root, 148., 979.)
            .set(self.id(), self.ui);
        let (key, tint) = status(o);
        let channel = o.channel.as_ref();
        let delivery = channel.and_then(|c| c.delivery.as_ref());
        let (stamina, jobs, revision) = delivery
            .map(|d| (d.stamina, d.jobs, d.revision))
            .unwrap_or((o.stamina, o.jobs, o.revision));
        let role = self.msg(match o.role {
            Role::Visitor => "orun-fp-offer",
            Role::Buyer => "orun-fp-buy",
            Role::Seller => "orun-fp-sell",
        });
        self.text(
            574.,
            178.,
            20,
            tint,
            &if let Some(c) = channel {
                let phase = match c.phase {
                    Phase::Deposit => "orun-fp-deposit-phase",
                    Phase::Fund => "orun-fp-fund-phase",
                    Phase::Sale => "orun-fp-sale-phase",
                    Phase::Fee => "orun-fp-fee-phase",
                };
                format!("{}   /   {}", role, self.msg(phase))
            } else if o.id.is_none() {
                self.msg(key)
            } else {
                format!("{}   /   {}   /   v{}", role, self.msg(key), o.version)
            },
        );
        self.text(
            574.,
            218.,
            35,
            WHITE,
            &format!(
                "{}  #{:08X}",
                self.msg("orun-fp-dew"),
                o.asset.as_fields().0
            ),
        );
        self.text(
            574.,
            273.,
            20,
            MUTED,
            &self.msg(if delivery.is_some() {
                "orun-fp-delivery"
            } else if o.work.is_some() && o.status != Status::Sold {
                "orun-fp-training-pending"
            } else if o.skill.is_some() {
                "orun-fp-irrigate"
            } else {
                "orun-fp-untrained"
            }),
        );
        self.text(
            574.,
            318.,
            21,
            WHITE,
            &self
                .lang
                .get_msg_ctx("orun-fp-progress", &i18n::fluent_args! {
                    "stamina"=>stamina,"jobs"=>jobs,"revision"=>revision,
                }),
        );
        self.rect(574., 360., 544., 7., INK);
        if stamina > 0 {
            self.rect(574., 360., 544. * f64::from(stamina) / 80., 7., MINT);
        } else {
            self.id();
        }
        let rows = if channel.is_some() {
            let buyer = o.role == Role::Buyer;
            [
                ("orun-fp-price", o.price),
                (
                    "orun-fp-your-deposit",
                    if buyer { 1600 } else { 600 } * 100_000_000,
                ),
                (
                    "orun-fp-your-payout",
                    if buyer { 600 } else { 1600 } * 100_000_000,
                ),
                if buyer {
                    ("orun-fp-close", o.close_fee)
                } else {
                    ("orun-fp-fund", o.fund_fee)
                },
            ]
        } else {
            [
                ("orun-fp-price", o.price),
                ("orun-fp-fee", o.market_fee),
                ("orun-fp-fund", o.fund_fee),
                ("orun-fp-close", o.close_fee),
            ]
        };
        for (i, (key, value)) in rows.into_iter().enumerate() {
            let y = 400. + 38. * i as f64;
            let color = if i == 0 { GOLD } else { WHITE };
            self.text(574., y, 21, color, &self.msg(key));
            self.text(928., y, 21, color, &format!("{} CKB", ckb(value)));
        }
        self.text(
            574.,
            564.,
            18,
            MUTED,
            &self.msg(if o.disputed {
                "orun-fp-dispute"
            } else {
                "orun-fp-coop"
            }),
        );
        self.rect(574., 604., 544., 2., SELECT);
        self.text(574., 629., 18, MUTED, &match (o.id, channel) {
            (Some(id), Some(c)) => format!(
                "{} {:08X}   /   {} {}...{}",
                self.msg("orun-fp-order"),
                id.as_fields().0,
                self.msg(if c.phase == Phase::Sale {
                    "orun-fp-agreement"
                } else {
                    "orun-fp-tx"
                }),
                &c.reference[..12],
                &c.reference[58..]
            ),
            (Some(id), None) => format!("{}   {}", self.msg("orun-fp-order"), id),
            (None, _) => format!("{}   {}", self.msg("orun-fp-asset"), o.asset),
        });
        if let Some(c) = channel {
            let key = if c.phase == Phase::Fee {
                "orun-fp-fee-only"
            } else if c.approved {
                "orun-fp-signed"
            } else if c.other {
                "orun-fp-other"
            } else {
                "orun-fp-both"
            };
            self.text(
                574.,
                666.,
                18,
                if c.approved || c.other { MINT } else { GOLD },
                &self.msg(key),
            );
            if c.approved && c.delivery.is_none() {
                self.text(574., 728., 18, MUTED, &self.msg("orun-fp-check"));
            }
        } else if o.wallet.as_ref().is_some_and(|w| w.selected) {
            self.text(574., 670., 18, MINT, &self.msg("orun-fp-chosen"));
        } else if o.wallet.as_ref().is_some_and(|w| w.closing()) {
            self.text(574., 670., 18, GOLD, &self.msg("orun-fp-fee-only"));
        } else if o.status == Status::Ready {
            self.text(574., 672., 18, WHITE, &self.msg("orun-fp-term"));
        } else if let Some(tx) = &o.settlement {
            self.text(574., 672., 18, MINT, &self.msg("orun-fp-receipt"));
            self.text(574., 706., 17, WHITE, &tx[..34]);
            self.text(574., 732., 17, WHITE, &tx[34..]);
        } else if matches!(o.status, Status::Open | Status::Held) {
            let (key, deadline) = match o.held_until {
                Some(t) => ("orun-fp-until", t),
                None => ("orun-fp-expires", o.expires),
            };
            if let Some(t) = chrono::DateTime::from_timestamp_millis(deadline) {
                self.text(
                    574.,
                    679.,
                    19,
                    WHITE,
                    &format!("{}   {}", self.msg(key), t.format("%Y-%m-%d %H:%M:%S UTC")),
                );
            }
        } else if matches!(o.status, Status::Settling | Status::Quarantined) {
            self.text(574., 679., 19, GOLD, &self.msg("orun-fp-pending"));
        }
    }
}

#[cfg(test)] mod tests;
