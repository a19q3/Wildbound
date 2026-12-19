//! The survey is always priced against the parcel, even over a public yard.
use super::{
    super::{Fonts, GameInput, Ids},
    *,
};
use client::orun::mill::{
    Status,
    parcel::{self, Action, Status as S},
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
    let feedback = match client.survey_feedback() {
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
        "close"=>key(GameInput::Chalk), "price"=>parcel::EXTEND_COST,"grant"=>parcel::HELP,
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
        if q.town == 0 {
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
                feedback.unwrap_or(message(q.status)),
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
                    "orun-land-size"
                },
                "orun-join-stock",
                plan,
                tool,
                if q.owner {
                    "orun-land-keys"
                } else {
                    "orun-land-visit-keys"
                },
                feedback.unwrap_or(message(preview)),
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
