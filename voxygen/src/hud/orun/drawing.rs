//! Shared workshop drawing. The counts are remaining material costs and
//! current hand stock, independent of the original site's inventory.
use super::*;
use crate::hud::{Fonts, GameInput, Ids};
use client::orun::drawing::{Phase, View};
use common::orun::{Snapshot, work::Bill};

pub(in crate::hud) fn card(
    ui: &mut UiCell<'_>,
    ids: &Ids,
    fonts: &Fonts,
    i18n: &i18n::Localization,
    client: &client::Client,
    v: &View,
    stock: Snapshot,
    key: impl Fn(GameInput) -> String,
) {
    let ink = Color::Rgba(0.10, 0.21, 0.24, 1.);
    let teal = Color::Rgba(0.02, 0.38, 0.33, 1.);
    let rust = Color::Rgba(0.66, 0.21, 0.11, 1.);
    let phase = i18n.get_msg(match v.phase {
        Phase::Start => "orun-plan-start",
        Phase::Corner => "orun-plan-corner",
        Phase::Preview => "orun-plan-preview",
        Phase::Build => "orun-plan-build",
    });
    let title = format!(
        "{}     {}/{}     ·     {}°",
        phase,
        v.done,
        v.total,
        90 * i32::from(v.turn)
    );
    let complete = v.total > 0 && v.done == v.total;
    let info = i18n.get_msg(match (v.issue, v.phase) {
        (Some(e), _) => outcome(e, false),
        (_, Phase::Start) => "orun-plan-first",
        (_, Phase::Corner) if v.saved => "orun-plan-replace",
        (_, Phase::Corner) => "orun-plan-last",
        _ if complete => "orun-plan-done",
        (_, Phase::Preview) if v.marks.is_empty() => "orun-plan-aim",
        (_, Phase::Preview) => "orun-plan-unpaid",
        (_, Phase::Build) => v.next.map_or("orun-plan-aim", |e| placement_tool(e.tile)),
    });
    let args = i18n::fluent_args! {
        "apply" => key(GameInput::Primary), "back" => key(GameInput::Secondary),
        "roll" => key(GameInput::Roll), "lift" => key(GameInput::Interact), "close" => key(GameInput::Chalk),
    };
    let keys = i18n.get_msg_ctx(
        match v.phase {
            Phase::Build if !v.manage => "orun-plan-help",
            Phase::Build if complete => "orun-plan-finish",
            Phase::Build => "orun-plan-install",
            Phase::Start if !v.saved => "orun-plan-pick",
            Phase::Start | Phase::Corner => "orun-plan-trace",
            Phase::Preview => "orun-plan-place",
        },
        &args,
    );
    let hand = Bill::available(stock, client.orun_builder.is_some());
    let mut short = false;
    let items = v
        .bill
        .lines()
        .map(|(item, count)| {
            let have = hand
                .lines()
                .find_map(|(k, n)| (k == item).then_some(n))
                .unwrap_or(0)
                .max(0);
            short |= have < count;
            let label = i18n.get_msg(match item {
                "fill" => "orun-plan-soil",
                "log" => "orun-plan-log",
                "board" => "orun-plan-board",
                "brick" => "orun-plan-brick",
                "shingle" => "orun-plan-tile",
                "cord" => "orun-plan-cord",
                "clay" => "orun-plan-clay",
                "gutter" => "orun-plan-gutter",
                "sleeve" => "orun-plan-pipe",
                _ => unreachable!("unlisted drawing material"),
            });
            format!("{label}  {have}/{count}")
        })
        .collect::<Vec<_>>();
    let costs = items
        .chunks(3)
        .map(|row| row.join("      "))
        .collect::<Vec<_>>()
        .join("\n");
    let costs_h = 20. * items.len().div_ceil(3) as f64;
    let legend = i18n.get_msg(if items.is_empty() {
        "orun-plan-limit"
    } else if short {
        "orun-plan-short"
    } else {
        "orun-plan-cost"
    });
    let note = match client.orun_feedback() {
        Some(Feedback::Result(receipt))
            if matches!(
                receipt.outcome,
                Outcome::PlanSaved
                    | Outcome::PlanPinned
                    | Outcome::PlanLifted
                    | Outcome::NoExit
                    | Outcome::WorkOccupied
                    | Outcome::HostOnly
                    | Outcome::Stale
                    | Outcome::Protected
            ) =>
        {
            outcome(receipt.outcome, receipt.replay)
        },
        Some(Feedback::HostAway(_)) => "orun-room-recovering",
        Some(f) if !matches!(f, Feedback::Result(_)) => label(f),
        _ if matches!(v.phase, Phase::Build | Phase::Preview) => "orun-plan-legend",
        _ => "orun-plan-copy",
    };
    let note = i18n.get_msg(note);
    let h = 136. + costs_h;
    Rectangle::fill([478., h])
        .rgba(0.96, 0.92, 0.81, 0.98)
        .mid_top_with_margin_on(ui.window, 24.)
        .set(ids.orchard_paper, ui);
    Rectangle::fill([5., h])
        .color(teal)
        .top_left_of(ids.orchard_paper)
        .graphics_for(ids.orchard_paper)
        .set(ids.orchard_tab, ui);
    for (id, line, y, size, color) in [
        (ids.orchard_stock, title.as_str(), 8., 16, teal),
        (
            ids.orchard_route,
            info.as_ref(),
            33.,
            14,
            if v.issue.is_some() { rust } else { ink },
        ),
        (
            ids.orchard_water,
            legend.as_ref(),
            56.,
            13,
            if short { rust } else { teal },
        ),
        (ids.work_reserve, costs.as_str(), 75., 14, ink),
        (ids.orchard_feedback, note.as_ref(), 80. + costs_h, 13, ink),
        (ids.orchard_prompt, keys.as_ref(), 106. + costs_h, 14, teal),
    ] {
        Text::new(line)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(size))
            .color(color)
            .top_left_with_margins_on(ids.orchard_paper, y, 18.)
            .graphics_for(ids.orchard_paper)
            .set(id, ui);
    }
}
