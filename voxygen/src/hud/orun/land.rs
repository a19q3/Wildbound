//! The survey is always priced against the parcel, even over a public yard.
use super::{
    super::{Fonts, GameInput, Ids},
    *,
};
use client::orun::mill::{
    Status,
    parcel::{self, Action, Command, Stage, Status as S, SupplyItem, Transfer},
};
use common::orun::{
    local,
    work::{Edit, Tile},
};

fn message(s: S) -> &'static str {
    match s {
        S::Available => "orun-land-open",
        S::Claimed => "orun-land-claimed",
        S::Own => "orun-land-own",
        S::Guest => "orun-land-guest",
        S::Shared => "orun-land-shared",
        S::Closed => "orun-land-closed",
        S::Protected => "orun-land-protected",
        S::Water => "orun-land-water",
        S::Terrain => "orun-land-terrain",
        S::Overlap => "orun-land-overlap",
        S::AlreadyHeld => "orun-land-held",
        S::Full => "orun-land-full",
        S::Outside => "orun-land-outside",
        S::Changed => "orun-land-changed",
        S::Enlarged => "orun-land-enlarged",
        S::Limit => "orun-land-limit",
        S::NeedBoards => "orun-land-boards",
        S::Station => "orun-land-station",
        S::Funded => "orun-bridge-funded",
        S::Volunteer => "orun-bridge-volunteer",
        S::Lifted => "orun-bridge-lifted",
        S::Restowed => "orun-bridge-restowed",
        S::Cleared => "orun-bridge-cleared",
        S::Depot => "orun-bridge-depot",
        S::Pinned => "orun-bridge-pinned",
        S::Copied => "orun-bridge-copied",
        S::Asked => "orun-shipment-asked",
        S::Earmarked => "orun-shipment-funded",
        S::TwistedToOrder => "orun-shipment-twisted",
        S::Loading => "orun-shipment-loaded",
        S::Unloaded => "orun-shipment-unloaded",
        S::Refunded => "orun-shipment-refunded",
        S::Dropped => "orun-shipment-dropped",
        S::NoHolding => "orun-shipment-holding",
        S::DepotFull => "orun-shipment-full",
        S::ReservedLog => "orun-shipment-reserve",
        S::Posted => "orun-roof-job-posted",
        S::Withdrawn => "orun-roof-job-withdrawn",
        S::Bound => "orun-roof-job-bound",
        S::Unbound => "orun-roof-job-unbound",
        S::Paid => "orun-roof-job-paid",
        S::DepotInUse => "orun-shipment-in-use",
        S::Requested => "orun-shop-requested",
        S::Stocking => "orun-shop-stocking",
        S::Stopped => "orun-shop-stopped",
        S::Collected => "orun-shop-collected",
        S::Carrying => "orun-shop-carrying",
        S::Donated => "orun-shop-donated",
        S::Returned => "orun-shop-returned",
        S::Granted => "orun-shop-granted",
        S::Revoked => "orun-shop-revoked",
        S::Busy => "orun-shop-busy",
        S::NoLog => "orun-shop-no-log",
        S::Waiting => "orun-shop-empty",
        S::HeldBack => "orun-shop-held",
        S::Released => "orun-shop-released",
        S::Refused(Outcome::NeedCord) => "orun-peg-need-cord",
        S::Refused(Outcome::NeedReeds) => "orun-peg-need-reeds",
        S::Refused(Outcome::NeedBoards) => "orun-shipment-need-boards",
        S::Applied(o) | S::Refused(o) => outcome(o, false),
    }
}
pub(super) fn card(
    ui: &mut UiCell<'_>,
    ids: &Ids,
    fonts: &Fonts,
    i18n: &i18n::Localization,
    client: &client::Client,
    edit: Option<Edit>,
    key: impl Fn(GameInput) -> String,
) {
    let ink = Color::Rgba(0.12, 0.20, 0.22, 1.);
    let accent = Color::Rgba(0.03, 0.38, 0.33, 1.);
    let response = client.survey_feedback();
    let feedback = match response {
        Some(Status::Land(S::Granted)) if client.bridge_mode() => Some("orun-bridge-granted"),
        Some(Status::Land(S::Revoked)) if client.bridge_mode() => Some("orun-bridge-revoked"),
        Some(Status::Land(S::Busy)) if client.bridge_mode() => Some("orun-bridge-busy"),
        Some(Status::Land(s)) => Some(message(s)),
        Some(Status::Busy) => Some("orun-land-busy"),
        Some(Status::OutOfReach) => Some(outcome(Outcome::OutOfReach, false)),
        Some(Status::Conflict) => Some(outcome(Outcome::IdConflict, false)),
        Some(_) => Some("orun-land-unavailable"),
        None => None,
    };
    let mut args = i18n::fluent_args! {
        "order"=>key(GameInput::Interact),"apply"=>key(GameInput::Primary),
        "cycle"=>key(GameInput::Secondary),"next"=>key(GameInput::Roll),
        "sneak"=>key(GameInput::Sneak), "close"=>key(GameInput::Chalk), "price"=>parcel::EXTEND_COST,"grant"=>parcel::HELP,
    };
    let labels = if let Some((e, q, task)) =
        edit.and_then(|e| client.survey_card(e).map(|(q, t)| (e, q, t)))
    {
        let p = local(q.area.ground.xy());
        let stock = q.stock;
        let proposal = match task {
            Action::Extend(a, up) => a.extended(up),
            _ => None,
        };
        let a = proposal.unwrap_or(q.area);
        let width = a.radius * 2 + 1;
        let yard = q.common.map(|v| local(v.xy())).unwrap_or_default();
        let seconds = client.work_cycle(e).map(|(ms, _)| (ms + 999) / 1000);
        args.set("town", q.town);
        args.set("east", p.x);
        args.set("south", p.y);
        args.set("level", q.area.ground.z - common::orun::SEA);
        args.set("width", width);
        args.set("height", a.height + 2);
        args.set("volume", a.volume());
        args.set("left", q.capacity);
        args.set("earth", stock.fill);
        args.set("logs", stock.logs);
        args.set("boards", stock.boards);
        args.set("reeds", stock.reeds);
        args.set("cord", stock.cord);
        args.set("helpers", q.helpers);
        args.set("yardEast", yard.x);
        args.set("yardSouth", yard.y);
        args.set("secs", seconds.unwrap_or_default());
        let name = |item| {
            i18n.get_msg(match item {
                SupplyItem::Log => "orun-shipment-log",
                SupplyItem::Pair => "orun-shipment-pair",
                SupplyItem::Reeds => "orun-shipment-reeds",
                SupplyItem::Cord => "orun-shipment-cord",
            })
            .into_owned()
        };
        let demand = q.demand.map(|wanted| {
            let at = local(wanted.station.xy());
            args.set("needed", name(wanted.item));
            args.set("sourceE", at.x);
            args.set("sourceS", at.y);
            if SupplyItem::offered_at(Tile::Twister).contains(&wanted.item) {
                "orun-peg-demand"
            } else {
                "orun-saw-demand"
            }
        });
        let roof = q.roof.map(|n| {
            let flag = local(n.roof.flag.xy());
            args.set("flagE", flag.x);
            args.set("flagS", flag.y);
            if n.mine {
                "orun-roof-job-mine"
            } else if !n.live {
                "orun-roof-job-return"
            } else if n.pickup.is_some() {
                "orun-roof-job-walk"
            } else if n.ticket.is_none() {
                "orun-roof-job-recruit"
            } else {
                "orun-roof-job-advert"
            }
        });
        let route = q.route.map(|route| {
            let o = route.order;
            let dest = local(if o.stage == Stage::InTransit {
                route.home.xy()
            } else {
                route.from.xy()
            });
            args.set("destE", dest.x);
            args.set("destS", dest.y);
            args.set("load", name(o.item));
            match o.stage {
                Stage::InTransit => "orun-shipment-heading",
                _ if !o.current => "orun-shipment-expired",
                Stage::Requested => "orun-shipment-pending",
                Stage::Ready if SupplyItem::offered_at(Tile::Twister).contains(&o.item) => {
                    "orun-shipment-peg-ready"
                },
                Stage::Ready => "orun-shipment-ready",
            }
        });
        if client.bridge_mode()
            && let Some(b) = q.bridge
        {
            use parcel::Job::*;
            let tag = |id: Option<u32>| {
                id.map(|v| format!("#{v:08x}"))
                    .unwrap_or_else(|| "—".to_owned())
            };
            let parts = b.remaining();
            let bill = common::orun::work::plan::bill(parts.iter().copied());
            let depot = local(b.site.anchor.xy());
            args.set("depotE", depot.x);
            args.set("depotS", depot.y);
            args.set("worker", tag(b.builder.or(b.candidate)));
            args.set("carrier", tag(b.carrier));
            args.set("leftParts", parts.len() as i32);
            args.set("wood", bill.boards);
            args.set("soil", bill.fill);
            args.set("length", i32::from(b.span.length));
            let action = match task {
                Action::Bridge(Offer) => "orun-bridge-offer",
                Action::Bridge(Assign) => "orun-bridge-assign",
                Action::Bridge(Dismiss) => "orun-bridge-dismiss",
                Action::Bridge(Lift) => "orun-bridge-lift",
                Action::Bridge(Return(_)) => "orun-bridge-return",
                Action::Bridge(Recall) => "orun-bridge-recall",
                Action::Bridge(Clear) => "orun-bridge-clear",
                _ if parts.is_empty() => "orun-bridge-complete",
                _ => "orun-bridge-watch",
            };
            let hint = if b.load.is_some() && b.authorised {
                "orun-bridge-fit"
            } else if b.load.is_some() {
                "orun-bridge-revoked"
            } else if parts.is_empty() {
                "orun-bridge-complete"
            } else {
                "orun-bridge-depot"
            };
            [
                if b.span.footings {
                    "orun-bridge-earth"
                } else {
                    "orun-bridge-wood"
                },
                "orun-bridge-paid",
                if b.candidate.is_some() {
                    "orun-bridge-candidate"
                } else {
                    "orun-bridge-crew"
                },
                action,
                hint,
                "orun-bridge-keys",
                feedback.unwrap_or("orun-bridge-back"),
            ]
        } else if let Action::Fund(span, _) = task {
            let (marks, bill) = client.bridge_preview(e.pos, q, task);
            let blocked = marks
                .iter()
                .any(|(_, ink)| matches!(ink, client::orun::drawing::Ink::Blocked));
            args.set("wood", bill.boards);
            args.set("soil", bill.fill);
            args.set("length", i32::from(span.length));
            [
                if span.footings {
                    "orun-bridge-earth"
                } else {
                    "orun-bridge-wood"
                },
                if q.owner {
                    "orun-bridge-cost"
                } else {
                    "orun-bridge-away"
                },
                if q.owner {
                    "orun-join-stock"
                } else {
                    "orun-shop-hidden"
                },
                if blocked {
                    "orun-bridge-blocked"
                } else {
                    "orun-bridge-fund"
                },
                "orun-bridge-draw",
                "orun-bridge-turn",
                feedback.unwrap_or("orun-bridge-back"),
            ]
        } else if q.town == 0
            && let Some(n) = q.roof.filter(|n| n.live && n.roof.at_flag(e.pos))
        {
            [
                "orun-roof-job-title",
                "orun-roof-job-flag",
                "orun-roof-job-kit",
                match task {
                    Action::Roof(_, parcel::Exchange::Post(_)) => "orun-roof-job-post",
                    Action::Roof(_, parcel::Exchange::Sell { .. }) => "orun-roof-job-sell",
                    _ if n.mine => "orun-roof-job-mine",
                    _ if n.ticket.is_some() => "orun-roof-job-seek",
                    _ => "orun-roof-job-bring",
                },
                if n.ticket.is_some() {
                    "orun-roof-job-offer"
                } else {
                    "orun-roof-job-recruit"
                },
                "orun-land-exit",
                if response == Some(Status::Land(S::Changed)) {
                    "orun-roof-job-check"
                } else {
                    feedback.unwrap_or("orun-land-yard")
                },
            ]
        } else if q.town == 0 {
            [
                "orun-land-survey",
                "orun-land-size",
                "orun-land-lane",
                if q.common.is_some() {
                    "orun-land-yard"
                } else {
                    "orun-land-start"
                },
                if q.status == S::Available {
                    "orun-land-claim"
                } else {
                    "orun-land-move"
                },
                "orun-land-exit",
                feedback.or(route).or(roof).unwrap_or(if q.cargo.is_some() {
                    "orun-shop-carrying"
                } else {
                    message(q.status)
                }),
            ]
        } else if let Some(d) = q.desk
            && !SupplyItem::offered_at(e.tile).is_empty()
            && client.installed_work(e.pos) == Some(e.tile)
        {
            let tag = |id: Option<u32>| {
                id.map(|v| format!("#{v:08x}"))
                    .unwrap_or_else(|| "—".to_owned())
            };
            args.set("donor", tag(d.donor));
            args.set("operator", tag(d.operator));
            args.set("requester", tag(d.requester));
            args.set("pairs", i32::from(d.ready));
            args.set("floor", i32::from(d.reserve));
            args.set("time", (d.left_ms.unwrap_or_default() + 999) / 1000);
            args.set("duration", if d.sheltered { 20 } else { 30 });
            let count = d.orders.iter().flatten().count();
            args.set("requests", count as i32);
            let mut recipient = None;
            let plan = match task {
                Action::Shop(cmd) => match cmd {
                    Command::MakeTwo => "orun-shop-make",
                    Command::KeepFour => "orun-shop-keep",
                    Command::Stop => "orun-shop-stop",
                    Command::Collect => "orun-shop-collect",
                    Command::Take => "orun-shop-take",
                    Command::Deliver(_) if q.owner => "orun-shop-return",
                    Command::Deliver(_) => "orun-shop-deliver",
                    Command::Grant => "orun-shop-grant",
                    Command::Revoke => "orun-shop-revoke",
                    Command::Reserve if d.reserve => "orun-shop-release",
                    Command::Reserve => "orun-shop-reserve",
                    Command::Withdraw(_) => "orun-roof-job-withdraw",
                    Command::UnpackCord(_) => "orun-roof-job-unpack",
                    Command::PackCord { twist, .. } => {
                        recipient = Some("orun-roof-job-offer");
                        if twist {
                            "orun-roof-job-twist"
                        } else {
                            "orun-roof-job-pack"
                        }
                    },
                    Command::Supply(action) => {
                        use Transfer::*;
                        let order = d
                            .orders
                            .iter()
                            .flatten()
                            .copied()
                            .chain(q.route.map(|r| r.order))
                            .find(|o| Some(o.ticket) == action.ticket());
                        if let Some(o) = order {
                            args.set("shipment", name(o.item));
                            args.set("to", o.town);
                            args.set("recipient", tag(Some(o.keeper)));
                            recipient = Some(if !o.current && o.stage != Stage::InTransit {
                                "orun-shipment-stale"
                            } else {
                                "orun-shipment-recipient"
                            });
                        }
                        match action {
                            Ask(item) => {
                                args.set("shipment", name(item));
                                "orun-shipment-ask"
                            },
                            Fund(_) => "orun-shipment-fund",
                            Twist(_) => "orun-shipment-twist",
                            PickUp(_) => "orun-shipment-pickup",
                            Unload(_) => "orun-shipment-unload",
                            Cancel(_) if order.is_some_and(|o| o.stage == Stage::Ready) => {
                                "orun-shipment-refund"
                            },
                            Cancel(_) => "orun-shipment-cancel",
                            Recall(_) if q.owner => "orun-shipment-recall",
                            Recall(_) => "orun-shipment-return",
                        }
                    },
                },
                _ if q.owner && q.roof.is_some_and(|n| n.mine || n.pickup.is_some()) => {
                    "orun-roof-job-options"
                },
                _ if route.is_some() => "orun-shipment-options",
                _ if e.tile == Tile::Twister && q.owner => "orun-peg-hand",
                _ if e.tile == Tile::Twister => "orun-shipment-holding",
                _ => "orun-shop-visitor",
            };
            let peg = e.tile == Tile::Twister;
            let next = if peg {
                "orun-peg-recipe"
            } else if d.manual {
                "orun-shop-hand"
            } else if d.left_ms.is_some() {
                "orun-shop-cut"
            } else if d.waiting && d.reserve && stock.logs > 0 {
                "orun-shop-min"
            } else if d.waiting {
                "orun-shop-missing"
            } else if d.ready > 0 {
                "orun-shop-ready"
            } else {
                "orun-shop-idle"
            };
            let note = if peg {
                "orun-peg-use"
            } else if q.cargo.is_some() {
                "orun-shop-carrying"
            } else if d.repeating {
                "orun-shop-stocking"
            } else if d.occupied() {
                "orun-shop-paid"
            } else if q.owner {
                "orun-shop-manual"
            } else {
                "orun-shop-destination"
            };
            [
                if q.owner {
                    "orun-shop-home"
                } else {
                    "orun-shop-away"
                },
                if peg {
                    if q.owner {
                        "orun-peg-stock"
                    } else {
                        "orun-peg-guest"
                    }
                } else if q.owner {
                    "orun-shop-bill"
                } else {
                    "orun-shop-private"
                },
                next,
                plan,
                recipient.unwrap_or(if peg {
                    "orun-peg-delivery"
                } else if d.operator.is_some() || d.donor.is_some() {
                    "orun-shop-crew"
                } else {
                    "orun-shop-log"
                }),
                "orun-shop-keys",
                feedback.or(route).or(roof).unwrap_or(if count > 0 {
                    "orun-shipment-queue"
                } else {
                    demand.unwrap_or(note)
                }),
            ]
        } else {
            let plan = match task {
                _ if q.status == S::Outside => "orun-land-outside",
                _ if !q.owner => message(q.status),
                Action::Extend(..) if proposal.is_none() => "orun-land-limit",
                Action::Extend(_, true) => "orun-land-tall",
                Action::Extend(_, false) => "orun-land-wide",
                _ if q.helpers > 0 => "orun-land-revoke",
                _ => "orun-land-help",
            };
            let tool = if e.tile.processes(client.installed_work(e.pos)) {
                match e.tile {
                    _ if seconds.is_some_and(|s| s > 0) => "orun-land-time",
                    Tile::Coppice => "orun-join-prune",
                    Tile::ReedBed => "orun-join-gather",
                    Tile::Twister => "orun-join-spin",
                    _ if seconds.is_some() => "orun-join-take",
                    _ => "orun-join-split",
                }
            } else {
                placement_tool(e.tile)
            };
            let preview = client.survey_preview(e).err().unwrap_or(q.status);
            [
                if q.owner {
                    "orun-land-mine"
                } else {
                    "orun-land-visit"
                },
                if proposal.is_some() {
                    "orun-land-preview"
                } else {
                    demand.unwrap_or("orun-land-size")
                },
                if q.owner {
                    "orun-join-stock"
                } else {
                    "orun-shop-hidden"
                },
                plan,
                tool,
                if q.owner {
                    "orun-land-keys"
                } else {
                    "orun-land-visit-keys"
                },
                feedback.or(route).or(roof).unwrap_or(if q.cargo.is_some() {
                    "orun-shop-carrying"
                } else {
                    message(preview)
                }),
            ]
        }
    } else {
        [
            "orun-land-title",
            "orun-land-aim",
            "orun-land-lane",
            "orun-land-start",
            "orun-land-move",
            "orun-land-exit",
            feedback.unwrap_or("orun-land-wait"),
        ]
    };
    Rectangle::fill([484., 176.])
        .rgba(0.96, 0.92, 0.81, 0.98)
        .mid_top_with_margin_on(ui.window, 24.)
        .set(ids.orchard_paper, ui);
    Rectangle::fill([5., 176.])
        .color(accent)
        .top_left_of(ids.orchard_paper)
        .graphics_for(ids.orchard_paper)
        .set(ids.orchard_tab, ui);
    for (i, id) in [
        ids.orchard_stock,
        ids.orchard_route,
        ids.orchard_water,
        ids.orchard_prompt,
        ids.work_service,
        ids.pump_action,
        ids.orchard_feedback,
    ]
    .into_iter()
    .enumerate()
    {
        let text = i18n.get_msg_ctx(labels[i], &args);
        Text::new(text.as_ref())
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(if i == 0 { 16 } else { 13 }))
            .color(if matches!(i, 3 | 6) { accent } else { ink })
            .top_left_with_margins_on(ids.orchard_paper, 8. + i as f64 * 23., 16.)
            .graphics_for(ids.orchard_paper)
            .set(id, ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::ice::RawFont;
    use common::assets::AssetExt;
    use conrod_core::text;

    #[test]
    fn workshop_routes_and_dispatch_prices_fit_the_survey_card() {
        for locale in ["en", "zh-Hans"] {
            let handle = i18n::LocalizationHandle::load_expect(locale);
            let lang = handle.read();
            let face = &lang.fonts()["cyri"];
            let raw = RawFont::load(&face.asset_key).unwrap().cloned();
            let font = text::Font::from_bytes(raw.0).unwrap();
            let scale = text::f32_pt_to_scale(face.scale(13) as f32);
            for item in [
                "orun-shipment-log",
                "orun-shipment-pair",
                "orun-shipment-reeds",
                "orun-shipment-cord",
            ] {
                let args = i18n::fluent_args! {
                    "order"=>"E","next"=>"Roll","shipment"=>lang.get_msg(item).into_owned(),
                    "to"=>12345,"recipient"=>"#abcdef01","load"=>lang.get_msg(item).into_owned(),
                    "destE"=> -1024,"destS"=> -1024, "requests"=> 4,
                    "apply"=>"Primary","reeds"=>999,"cord"=>999,
                    "flagE"=> -1024, "flagS"=> -1024,
                    "needed"=>lang.get_msg(item).into_owned(), "sourceE"=>-1024, "sourceS"=>-1024,
                };
                for key in [
                    "orun-roof-job-check",
                    "orun-shop-carrying",
                    "orun-roof-job-hint",
                    "orun-roof-job-title",
                    "orun-roof-job-flag",
                    "orun-roof-job-kit",
                    "orun-roof-job-offer",
                    "orun-roof-job-post",
                    "orun-roof-job-bring",
                    "orun-roof-job-seek",
                    "orun-roof-job-sell",
                    "orun-roof-job-mine",
                    "orun-roof-job-return",
                    "orun-roof-job-walk",
                    "orun-roof-job-recruit",
                    "orun-roof-job-advert",
                    "orun-roof-job-pack",
                    "orun-roof-job-twist",
                    "orun-roof-job-unpack",
                    "orun-roof-job-withdraw",
                    "orun-roof-job-posted",
                    "orun-roof-job-withdrawn",
                    "orun-roof-job-bound",
                    "orun-roof-job-unbound",
                    "orun-roof-job-paid",
                    "orun-roof-job-options",
                    "orun-shipment-ask",
                    "orun-shipment-fund",
                    "orun-shipment-twist",
                    "orun-shipment-peg-ready",
                    "orun-peg-demand",
                    "orun-saw-demand",
                    "orun-peg-use",
                    "orun-peg-recipe",
                    "orun-peg-hand",
                    "orun-peg-stock",
                    "orun-peg-delivery",
                    "orun-peg-guest",
                    message(S::TwistedToOrder),
                    message(S::Refused(Outcome::NeedCord)),
                    message(S::Refused(Outcome::NeedReeds)),
                    message(S::Refused(Outcome::NeedBoards)),
                    "orun-shipment-pickup",
                    "orun-shipment-unload",
                    "orun-shipment-return",
                    "orun-shipment-refund",
                    "orun-shipment-cancel",
                    "orun-shipment-recall",
                    "orun-shipment-recipient",
                    "orun-shipment-pending",
                    "orun-shipment-heading",
                    "orun-shipment-ready",
                    "orun-shipment-expired",
                    "orun-shipment-queue",
                    message(S::DepotInUse),
                    message(S::Earmarked),
                    message(S::ReservedLog),
                    message(S::Unloaded),
                ] {
                    let label = lang.get_msg_ctx(key, &args);
                    assert!(label != key && !label.contains('{'), "{locale} {label}");
                    for g in font.layout(&label, scale, text::rt::point(0., 0.)) {
                        assert_ne!(g.id().0, 0, "{locale} {label}");
                        if let Some(bounds) = g.pixel_bounding_box() {
                            assert!(bounds.max.x <= 452, "{locale} {label} {bounds:?}");
                        }
                    }
                }
            }
        }
    }
}
