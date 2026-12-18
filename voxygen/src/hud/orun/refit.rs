//! The pinned cell stays visible while the keeper compares alternatives.
use super::*;
use crate::hud::{Fonts, GameInput, Ids};
use client::orun::refit::Draft;
use common::orun::{
    Snapshot,
    work::{Bill, Tile},
};

pub(super) fn name(tile: Tile) -> &'static str {
    use Tile::*;
    match tile {
        Fill => "orun-refit-earth",
        Footing => "orun-refit-foot",
        Post => "orun-refit-post",
        Pier => "orun-refit-pier",
        Beam => "orun-refit-beam",
        Lintel => "orun-refit-lintel",
        Deck => "orun-refit-deck",
        Floor => "orun-refit-floor",
        Stair => "orun-refit-stair",
        Roof => "orun-refit-roof",
        Panel => "orun-refit-panel",
        Press => "orun-salvage-press",
        Splitter => "orun-salvage-splitter",
        Coppice => "orun-salvage-coppice",
        ReedBed => "orun-salvage-reeds",
        SplitBlock => "orun-salvage-saw",
        Twister => "orun-salvage-twister",
        DryingRack => "orun-loft-name",
        Bench => "orun-salvage-bench",
        Kiln => "orun-salvage-kiln",
        Gutter => "orun-salvage-gutter",
        Sleeve => "orun-salvage-sleeve",
        Valve => "orun-flow-open-valve",
        ShutValve => "orun-flow-closed-valve",
        Cut => "orun-chalk-cut",
    }
}

pub(super) fn materials(i18n: &i18n::Localization, delta: Bill, hand: Bill) -> String {
    let changes = delta
        .lines()
        .map(|(item, n)| {
            let label = i18n.get_msg(drawing::material(item));
            let have = hand
                .lines()
                .find_map(|(k, qty)| (k == item).then_some(qty))
                .unwrap_or(0);
            format!("{label}  {:+}  ({})", n, have.max(0))
        })
        .collect::<Vec<_>>();
    if changes.is_empty() {
        i18n.get_msg("orun-refit-reuse").into_owned()
    } else {
        changes.join("     ")
    }
}

pub(in crate::hud) fn card(
    ui: &mut UiCell<'_>,
    ids: &Ids,
    fonts: &Fonts,
    i18n: &i18n::Localization,
    client: &client::Client,
    draft: Draft,
    stock: Snapshot,
    key: impl Fn(GameInput) -> String,
) {
    let op = draft.op;
    let preview = client.refit_preview(draft);
    let ink = Color::Rgba(0.12, 0.20, 0.22, 1.);
    let jade = Color::Rgba(0.03, 0.38, 0.33, 1.);
    let rust = Color::Rgba(0.64, 0.19, 0.08, 1.);
    let accent = if preview.is_ok() { jade } else { rust };
    let title = format!(
        "{}    →    {}",
        i18n.get_msg(name(op.from)),
        i18n.get_msg(name(op.edit.tile))
    );
    let hand = Bill::available(stock, client.orun_builder.is_some());
    let summary = materials(i18n, op.delta(), hand);
    let legend = i18n.get_msg("orun-refit-legend");
    let reason = i18n.get_msg(match preview {
        Err(Outcome::Bearing) if op.bearings(|p| client.installed_work(p)).is_err() => {
            "orun-refit-bearing"
        },
        Err(Outcome::Stale) => "orun-refit-again",
        Err(r) => outcome(r, false),
        Ok(()) => "orun-refit-ready",
    });
    let keys = i18n.get_msg_ctx(
        if preview.is_ok() {
            "orun-refit-keys"
        } else {
            "orun-refit-browse"
        },
        &i18n::fluent_args! {
            "apply"=>key(GameInput::Primary),"back"=>key(GameInput::Secondary),
            "roll"=>key(GameInput::Roll),
        },
    );
    let paper = ids.orchard_paper;
    Rectangle::fill([470., 140.])
        .rgba(0.96, 0.92, 0.81, 0.98)
        .mid_top_with_margin_on(ui.window, 24.)
        .set(paper, ui);
    Rectangle::fill([5., 140.])
        .color(accent)
        .top_left_of(paper)
        .graphics_for(paper)
        .set(ids.orchard_tab, ui);
    for (id, line, y, size, color) in [
        (ids.orchard_stock, title.as_str(), 8., 17, jade),
        (ids.orchard_route, summary.as_str(), 36., 15, ink),
        (ids.orchard_water, legend.as_ref(), 60., 13, ink),
        (ids.orchard_feedback, reason.as_ref(), 83., 14, accent),
        (ids.orchard_prompt, keys.as_ref(), 110., 13, ink),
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
