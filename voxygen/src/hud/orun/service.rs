//! Compare hydraulic capacity with the next real pour. A closed circuit
//! can reach two beds even if there is only one stored measure left.
use super::*;
use crate::hud::{Fonts, Ids};
use client::orun::service::Forecast;
use common::orun::{Snapshot, tank::Line};

pub(in crate::hud) fn card(
    ui: &mut UiCell<'_>,
    ids: &Ids,
    fonts: &Fonts,
    i18n: &i18n::Localization,
    view: &Forecast,
    room: Snapshot,
) {
    let old = view.before;
    let mut proposed = view.after;
    let mut jug = room.jug;
    let pour = proposed.release(&mut jug);
    let pump = |connected| {
        i18n.get_msg(if connected {
            "orun-flow-on"
        } else {
            "orun-flow-off"
        })
        .into_owned()
    };
    let flow = i18n.get_msg_ctx("orun-flow-change", &i18n::fluent_args! {
        "old"=>i32::from(old.rows()),"new"=>i32::from(proposed.rows()),
        "was"=>pump(old.pump_link()),"now"=>pump(proposed.pump_link()),
        "level"=>i32::from(old.water),"capacity"=>i32::from(old.limit())
    });
    let (hint, count) = match proposed.line {
        Line::Joined { sections, .. } if view.bypass => ("orun-flow-bypass", sections),
        Line::Joined {
            sections, open: 0, ..
        } => ("orun-flow-sealed", sections),
        Line::Joined { sections, .. } => ("orun-flow-channel", sections),
        Line::Shut => ("orun-flow-shut", 0),
        Line::Gap => ("orun-flow-gap", 0),
        Line::Uphill => ("orun-flow-rise", 0),
        Line::Detached => ("orun-flow-detached", 0),
    };
    let detail = i18n.get_msg_ctx(hint, &i18n::fluent_args! {
        "count"=>count, "pour"=>i32::from(pour)
    });
    let warning = old.rows() > proposed.rows() || (old.pump_link() && !proposed.pump_link());
    let ink = if warning {
        Color::Rgba(0.65, 0.16, 0.06, 1.)
    } else {
        Color::Rgba(0.04, 0.33, 0.32, 1.)
    };
    let card = ids.service_card;
    Rectangle::fill([452., 54.])
        .rgba(0.96, 0.92, 0.81, 0.98)
        .down_from(ids.orchard_paper, 3.)
        .set(card, ui);
    for (id, line, y, size) in [
        (ids.service_flow, flow.as_ref(), 7., 14),
        (ids.service_detail, detail.as_ref(), 30., 13),
    ] {
        Text::new(line)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(size))
            .color(ink)
            .top_left_with_margins_on(card, y, 16.)
            .graphics_for(card)
            .set(id, ui);
    }
}
