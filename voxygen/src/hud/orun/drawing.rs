//! Shared workshop drawing. The counts are remaining material costs and
//! current hand stock, independent of the original site's inventory.
use super::*;
use crate::hud::{Fonts, GameInput, Ids};
use client::orun::drawing::{Field, Phase, View};
use common::orun::{
    Snapshot,
    crew::{Haul, Order, Pause},
    work::{Bill, plan::Supplies},
};

pub(super) fn material(item: &str) -> &'static str {
    match item {
        "fill" => "orun-plan-soil",
        "log" => "orun-plan-log",
        "board" => "orun-plan-board",
        "brick" => "orun-plan-brick",
        "shingle" => "orun-plan-tile",
        "cord" => "orun-plan-cord",
        "clay" => "orun-plan-clay",
        "gutter" => "orun-plan-gutter",
        "sleeve" => "orun-plan-pipe",
        "blank" => "orun-salvage-blank",
        "reed" => "orun-plan-reeds",
        "charcoal" => "orun-plan-charcoal",
        "can_water" => "orun-plan-can",
        _ => unreachable!("unlisted drawing material"),
    }
}

pub(super) fn status(j: Haul) -> &'static str {
    match j.pause {
        Some(Pause::Supplies) if j.assembly.is_some_and(|a| a.supply.is_some()) => {
            "orun-plan-racks"
        },
        Some(Pause::Supplies) => "orun-plan-supplies",
        Some(Pause::StoreFull) => "orun-crew-held",
        Some(Pause::Occupied) => "orun-crew-occupied",
        Some(Pause::NoExit) => "orun-chalk-exit",
        Some(Pause::Unloaded) => "orun-crew-unloaded",
        Some(Pause::Permission) => "orun-crew-permission",
        Some(Pause::Bearing) => "orun-chalk-bearing",
        Some(_) => "orun-crew-path",
        None if let Some(f) = j.freight => match (f.product, j.carrying) {
            (common::orun::work::orders::Product::Cord, false) => "orun-plan-pick-cord",
            (common::orun::work::orders::Product::Cord, true) => "orun-plan-bring-cord",
            (_, false) => "orun-plan-pick-boards",
            (_, true) => "orun-plan-bring-boards",
        },
        None if j.assembly.is_some_and(|a| a.remaining == 0) && j.carrying => "orun-plan-refund",
        None if j.taps > 0 => "orun-plan-hammer",
        None if j.carrying => "orun-plan-loaded",
        None => "orun-plan-fetch",
    }
}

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
        Phase::Preview if v.landing.is_some() && v.field.is_some() => "orun-landing-edit",
        Phase::Preview if v.landing.is_some() => "orun-landing-preview",
        Phase::Build if v.landing.is_some() => "orun-landing-build",
        Phase::Preview if v.field.is_some() => "orun-span-edit",
        Phase::Preview if v.span.is_some() => "orun-span-preview",
        Phase::Build if v.span.is_some() => "orun-span-build",
        Phase::Start => "orun-plan-start",
        Phase::Corner => "orun-plan-corner",
        Phase::Preview => "orun-plan-preview",
        Phase::Build => "orun-plan-build",
    });
    let highlight = |field, label: String| {
        if v.field == Some(field) {
            format!("[ {label} ]")
        } else {
            label
        }
    };
    let title = format!(
        "{}     {}/{}     ·     {}",
        phase,
        v.done,
        v.total,
        highlight(Field::Turn, format!("{}°", 90 * i32::from(v.turn)))
    );
    let settings = v
        .span
        .map(|span| {
            let base = if span.footings {
                "orun-span-stone"
            } else {
                "orun-span-wood"
            };
            [
                highlight(
                    Field::Length,
                    format!("{} {}", i18n.get_msg("orun-span-length"), span.length),
                ),
                highlight(
                    Field::Rise,
                    format!("{} {}", i18n.get_msg("orun-span-rise"), span.rise),
                ),
                highlight(
                    Field::Spacing,
                    format!("{} {}", i18n.get_msg("orun-span-spacing"), span.spacing),
                ),
                highlight(Field::Base, i18n.get_msg(base).into_owned()),
            ]
            .join("     ·     ")
        })
        .or_else(|| {
            v.landing.map(|d| {
                let side = if d.mirror {
                    "orun-landing-mirror"
                } else {
                    "orun-landing-side"
                };
                let frame = if d.masonry {
                    "orun-landing-stone"
                } else {
                    "orun-landing-timber"
                };
                [
                    highlight(
                        Field::Length,
                        format!("{} {}", i18n.get_msg("orun-landing-decks"), d.length),
                    ),
                    highlight(Field::Mirror, i18n.get_msg(side).into_owned()),
                    highlight(Field::Base, i18n.get_msg(frame).into_owned()),
                ]
                .join("     ·     ")
            })
        });
    let assigned = stock
        .yard
        .and_then(|y| y.job)
        .filter(|j| j.assembly.is_some());
    let complete = v.total > 0 && v.done == v.total;
    let info = i18n.get_msg(match (v.issue, v.phase) {
        (Some(e), _) => outcome(e, false),
        (_, Phase::Preview) if v.landing.is_some() && v.marks.is_empty() && !complete => {
            "orun-landing-aim"
        },
        (_, Phase::Preview) if v.span.is_some() && v.marks.is_empty() && !complete => {
            "orun-span-aim"
        },
        (_, Phase::Start) => "orun-plan-first",
        (_, Phase::Corner) if v.saved => "orun-plan-replace",
        (_, Phase::Corner) => "orun-plan-last",
        _ if complete => "orun-plan-done",
        (_, Phase::Build) if v.next.is_none() && v.assigned.is_some() => "orun-plan-paid",
        (_, Phase::Preview) if v.marks.is_empty() => "orun-plan-aim",
        (_, Phase::Preview) => "orun-plan-unpaid",
        (_, Phase::Build) => v.next.map_or("orun-plan-aim", |e| placement_tool(e.tile)),
    });
    let args = i18n::fluent_args! {
        "sneak" => key(GameInput::Sneak),
        "apply" => key(GameInput::Primary), "back" => key(GameInput::Secondary),
        "roll" => key(GameInput::Roll), "lift" => key(GameInput::Interact), "close" => key(GameInput::Chalk),
    };
    let keys = i18n.get_msg_ctx(
        match v.phase {
            Phase::Build if v.racks.is_some() => "orun-plan-assign-racks",
            Phase::Build if v.order == Some(Order::Assemble) => "orun-plan-assign",
            Phase::Build if matches!(v.order, Some(Order::Receive { .. })) => "orun-plan-unload",
            Phase::Build
                if v.order == Some(Order::Cancel)
                    && assigned.is_some_and(|j| j.assembly.unwrap().remaining == 0) =>
            {
                "orun-plan-release"
            },
            Phase::Build if v.order == Some(Order::Cancel) => "orun-plan-recall",
            Phase::Build if !v.manage => "orun-plan-help",
            Phase::Build if complete => "orun-plan-finish",
            Phase::Build => "orun-plan-install",
            Phase::Start if !v.saved => "orun-plan-pick",
            Phase::Start | Phase::Corner => "orun-plan-trace",
            Phase::Preview if v.field.is_some() => "orun-span-adjust",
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
            let label = i18n.get_msg(material(item));
            format!("{label}  {have}/{count}")
        })
        .collect::<Vec<_>>();
    let costs = items
        .chunks(3)
        .map(|row| row.join("      "))
        .collect::<Vec<_>>()
        .join("\n");
    let costs_h = 20. * items.len().div_ceil(3) as f64;
    // Only the reserved pair affects the forecast. Keep the stock column
    // unchanged until delivery and do not assume another trip will run.
    let incoming = assigned.and_then(|j| j.freight).map(|f| f.product.pair());
    let mut expected = hand;
    if let Some(pair) = incoming {
        expected.boards += pair.boards;
        expected.cord += pair.cord;
    }
    let quote = Supplies::for_parts(v.bill, expected);
    let rows = |label: &str, amounts: Bill| {
        let cells = amounts
            .lines()
            .map(|(item, qty)| format!("{} {qty}", i18n.get_msg(material(item))))
            .collect::<Vec<_>>();
        cells
            .chunks(3)
            .enumerate()
            .map(|(i, row)| {
                let heading = if i == 0 {
                    i18n.get_msg(label).into_owned()
                } else {
                    String::new()
                };
                format!("{heading}    {}", row.join("     "))
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let gather = if incoming.is_some() && short && quote == Supplies::default() {
        i18n.get_msg("orun-plan-inbound").into_owned()
    } else if quote.gather == Bill::default() && short {
        i18n.get_msg("orun-plan-in-store").into_owned()
    } else {
        rows("orun-plan-gather", quote.gather)
    };
    let batches = rows("orun-plan-batches", quote.batches);
    let spare = rows("orun-plan-spare", quote.spare);
    let height = |s: &str| s.lines().count() as f64 * 19.;
    let gather_h = height(&gather);
    let runs_h = height(&batches);
    let parts_h = costs_h + gather_h + runs_h + height(&spare);
    let legend = i18n.get_msg(if items.is_empty() {
        if v.span.is_some() || v.landing.is_some() {
            "orun-span-reuse"
        } else {
            "orun-plan-limit"
        }
    } else if short {
        "orun-plan-short"
    } else {
        "orun-plan-cost"
    });
    let note = match client.orun_feedback() {
        _ if v.unsupported && v.landing.is_some() => "orun-landing-gap",
        _ if v.unsupported => "orun-span-gap",
        _ if v.blocked_lane => "orun-landing-blocked",
        _ if v.field.is_some() && v.saved => "orun-span-replace",
        _ if v.field.is_some() && v.landing.is_some() => "orun-landing-lane",
        _ if v.field.is_some() => "orun-span-cost",
        Some(Feedback::Result(receipt))
            if matches!(
                receipt.outcome,
                Outcome::PlanNoFrame
                    | Outcome::OutsideYard
                    | Outcome::OutOfReach
                    | Outcome::Reserved
                    | Outcome::StoreFull
                    | Outcome::PlanSaved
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
        _ if assigned.is_some_and(|j| {
            j.workshop.is_some() && j.pause == Some(Pause::Supplies)
                && j.assembly.zip(stock.joinery.drawing).is_some_and(|(a,d)| {
                    a.parts(&d).any(|(_,e)| e.tile == common::orun::work::Tile::Panel)
                })
        }) && hand.cord == 0 && hand.boards > 0 => "orun-roof-job-hint",
        _ if assigned.is_some_and(|j| j.pause == Some(Pause::Supplies))
            && v.bill.logs > 0
            && hand.logs == 1
            && stock.joinery.reserves.spendable(hand).logs == 0 =>
        {
            "orun-plan-reserve"
        },
        _ if let Some(j) = assigned => status(j),
        _ if v.racks.is_some() => "orun-plan-ready",
        _ if v.order == Some(Order::Assemble) => "orun-plan-how",
        _ if v.phase == Phase::Build && stock.yard.is_none() && !complete => "orun-plan-flag",
        _ if matches!(v.phase, Phase::Build | Phase::Preview) => "orun-plan-legend",
        _ => "orun-plan-copy",
    };
    let (boards, cord) = v.racks.unwrap_or_default();
    let note = i18n.get_msg_ctx(
        note,
        &i18n::fluent_args! {"boards" => boards, "cord" => cord},
    );
    let pad = if settings.is_some() { 24. } else { 0. };
    let h = 136. + parts_h + pad;
    Rectangle::fill([478., h])
        .rgba(0.96, 0.92, 0.81, 0.98)
        .mid_top_with_margin_on(ui.window, 24.)
        .set(ids.orchard_paper, ui);
    Rectangle::fill([5., h])
        .color(teal)
        .top_left_of(ids.orchard_paper)
        .graphics_for(ids.orchard_paper)
        .set(ids.orchard_tab, ui);
    if let Some(settings) = settings {
        Text::new(&settings)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(14))
            .color(teal)
            .top_left_with_margins_on(ids.orchard_paper, 33., 18.)
            .graphics_for(ids.orchard_paper)
            .set(ids.span_setting, ui);
    }
    for (id, line, y, size, color) in [
        (ids.orchard_stock, title.as_str(), 8., 16, teal),
        (
            ids.orchard_route,
            info.as_ref(),
            33. + pad,
            14,
            if v.issue.is_some() { rust } else { ink },
        ),
        (
            ids.orchard_water,
            legend.as_ref(),
            56. + pad,
            13,
            if short { rust } else { teal },
        ),
        (ids.work_reserve, costs.as_str(), 75. + pad, 14, ink),
        (
            ids.drawing_gather,
            gather.as_str(),
            75. + costs_h + pad,
            13,
            if quote.gather == Bill::default() {
                teal
            } else {
                rust
            },
        ),
        (
            ids.drawing_runs,
            batches.as_str(),
            75. + costs_h + gather_h + pad,
            13,
            ink,
        ),
        (
            ids.drawing_spare,
            spare.as_str(),
            75. + costs_h + gather_h + runs_h + pad,
            13,
            teal,
        ),
        (
            ids.orchard_feedback,
            note.as_ref(),
            80. + parts_h + pad,
            13,
            if v.unsupported || v.blocked_lane {
                rust
            } else {
                ink
            },
        ),
        (
            ids.orchard_prompt,
            keys.as_ref(),
            106. + parts_h + pad,
            14,
            teal,
        ),
    ] {
        if line.is_empty() {
            continue;
        }
        Text::new(line)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(size))
            .color(color)
            .top_left_with_margins_on(ids.orchard_paper, y, 18.)
            .graphics_for(ids.orchard_paper)
            .set(id, ui);
    }
}
