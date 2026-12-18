//! Read the load path and the exact bill for the next hand action.
use super::*;
use crate::hud::{Fonts, GameInput, Ids};
use client::orun::salvage::Tool;
use common::orun::{
    Snapshot,
    work::{Bill, salvage::LIMIT},
};

pub(in crate::hud) fn card(
    ui: &mut UiCell<'_>,
    ids: &Ids,
    fonts: &Fonts,
    i18n: &i18n::Localization,
    tool: &Tool,
    stock: Snapshot,
    held: bool,
    key: impl Fn(GameInput) -> String,
) {
    let name = |t| i18n.get_msg(refit::name(t));
    let parts = tool.parts();
    let shore = tool.shore();
    let title = i18n.get_msg_ctx("orun-salvage-title", &i18n::fluent_args! {
        "part"=>name(tool.root.tile).into_owned(),
    });
    let route = if let Some(prop) = shore {
        i18n.get_msg_ctx("orun-salvage-shore", &i18n::fluent_args! {
            "prop"=>name(prop.tile).into_owned(), "n"=>parts.len().saturating_sub(1) as i64,
        })
        .into_owned()
    } else if parts.is_empty() {
        i18n.get_msg_ctx(
            "orun-salvage-limit",
            &i18n::fluent_args! {"limit"=>LIMIT as i64},
        )
        .into_owned()
    } else {
        let mut path = parts
            .iter()
            .take(3)
            .map(|e| name(e.tile))
            .collect::<Vec<_>>()
            .join("  →  ");
        if parts.len() > 3 {
            path.push_str("  …");
        }
        i18n.get_msg_ctx("orun-salvage-order", &i18n::fluent_args! {
            "n"=>parts.len() as i64, "path"=>path,
        })
        .into_owned()
    };
    let bill = tool.proposal().map_or_else(String::new, |(_, delta)| {
        refit::materials(i18n, delta, Bill::available(stock, held))
    });
    let info = i18n.get_msg(if shore.is_some() {
        "orun-salvage-keep"
    } else {
        "orun-salvage-first"
    });
    let reason = i18n.get_msg(match tool.status {
        _ if parts.is_empty() => "orun-salvage-smaller",
        Err(Outcome::Stale) => "orun-refit-again",
        Err(r) => outcome(r, false),
        Ok(()) if shore.is_some() => "orun-salvage-prop",
        Ok(()) if parts.len() > 1 => "orun-salvage-path",
        Ok(()) => "orun-salvage-one",
    });
    let keys = i18n.get_msg_ctx(match (tool.status.is_ok(), tool.choices()>0) {
        (true,true) => "orun-salvage-options",
        (true,false)=>"orun-salvage-confirm",
        (false,true)=>"orun-salvage-cycle",
        (false,false)=>"orun-salvage-back",
    },&i18n::fluent_args!{
        "apply"=>key(GameInput::Primary),"back"=>key(GameInput::Secondary),"roll"=>key(GameInput::Roll)
    });
    let ink = Color::Rgba(0.12, 0.20, 0.22, 1.);
    let accent = if tool.status.is_ok() {
        Color::Rgba(0.03, 0.38, 0.33, 1.)
    } else {
        Color::Rgba(0.64, 0.19, 0.08, 1.)
    };
    let paper = ids.orchard_paper;
    Rectangle::fill([510., 164.])
        .rgba(0.96, 0.92, 0.81, 0.98)
        .mid_top_with_margin_on(ui.window, 24.)
        .set(paper, ui);
    Rectangle::fill([5., 164.])
        .color(accent)
        .top_left_of(paper)
        .graphics_for(paper)
        .set(ids.orchard_tab, ui);
    for (id, line, y, size, color) in [
        (ids.orchard_stock, title.as_ref(), 8., 17, accent),
        (ids.orchard_route, route.as_str(), 36., 15, ink),
        (ids.orchard_water, info.as_ref(), 61., 13, ink),
        (ids.orchard_jug, bill.as_str(), 82., 15, ink),
        (ids.orchard_feedback, reason.as_ref(), 108., 14, accent),
        (ids.orchard_prompt, keys.as_ref(), 134., 13, ink),
    ] {
        Text::new(line)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(size))
            .color(color)
            .top_left_with_margins_on(paper, y, 17.)
            .graphics_for(paper)
            .set(id, ui);
    }
}
