//! Command feedback is separate from the shared stock total. Displaying a
//! recovered receipt must never appear to grant the yield a second time.
use client::orun::Feedback;
use common::orun::Outcome;

pub(super) fn label(feedback: Feedback) -> &'static str {
    match feedback {
        Feedback::HostAway(_) => "orun-host-away",
        Feedback::RoomRecovering => "orun-room-recovering",
        Feedback::Syncing => "orun-syncing",
        Feedback::Refreshing => "orun-refreshing",
        Feedback::Sending => "orun-sending",
        Feedback::Recovering => "orun-recovering",
        Feedback::Spilled => "orun-spilled",
        Feedback::Storage => "orun-storage",
        Feedback::Result(r) => outcome(r.outcome, r.replay),
    }
}

fn outcome(result: Outcome, replay: bool) -> &'static str {
    match result {
        Outcome::Protected => "orun-chalk-protected",
        Outcome::WorkOccupied => "orun-chalk-occupied",
        Outcome::Bearing => "orun-chalk-bearing",
        Outcome::NeedFill => "orun-chalk-need",
        Outcome::NoExit => "orun-chalk-exit",
        Outcome::Excavated | Outcome::Packed | Outcome::Founded | Outcome::Decked
            | Outcome::Reclaimed if replay => "orun-chalk-confirmed",
        Outcome::Excavated => "orun-chalk-dug",
        Outcome::Packed => "orun-chalk-packed",
        Outcome::Founded => "orun-chalk-founded",
        Outcome::Decked => "orun-chalk-decked",
        Outcome::Reclaimed => "orun-chalk-return",
        Outcome::Dug | Outcome::Backfilled if replay => "orun-gallery-confirmed",
        Outcome::Dug => "orun-gallery-dug",
        Outcome::Backfilled => "orun-gallery-filled",
        Outcome::GalleryOccupied => "orun-gallery-occupied",
        Outcome::Filled | Outcome::Watered if replay => "orun-jug-confirmed",
        Outcome::Filled => "orun-filled",
        Outcome::Watered => "orun-watered",
        Outcome::Spilled => "orun-spilled",
        Outcome::Felled if replay => "orun-timber-confirmed",
        Outcome::Felled => "orun-timber-added",
        Outcome::Opened | Outcome::Closed if replay => "orun-gate-confirmed",
        Outcome::Opened => "orun-opened",
        Outcome::Closed => "orun-closed",
        Outcome::Stale => "orun-stale",
        Outcome::IdConflict => "orun-conflict",
        Outcome::HostOnly => "orun-edit-host",
        Outcome::Fitted | Outcome::Salvaged if replay => "orun-plank-confirmed",
        Outcome::Fitted => "orun-plank-fitted",
        Outcome::Salvaged => "orun-plank-salvaged",
        Outcome::NeedTimber => "orun-need-timber",
        Outcome::Occupied => "orun-plank-occupied",
        Outcome::OutOfReach => "orun-too-far",
        Outcome::Obstructed => "orun-obstructed",
        Outcome::Exhausted => "orun-exhausted",
        Outcome::Busy | Outcome::Unavailable => "orun-recovering",
    }
}

use client::orun::pump::{BEAT_MS, Pulse, Stage};
use conrod_core::{
    Color, Colorable, Positionable, UiCell, Widget,
    widget::{Rectangle, Text, Triangles, triangles::Triangle},
};
use std::f64::consts::TAU;

type Point = [f64; 2];
type Shapes = Vec<Triangle<Point>>;

fn offset([x, y]: Point, radius: f64, theta: f64) -> Point {
    [x + radius * theta.cos(), y + radius * theta.sin()]
}

fn disc(out: &mut Shapes, centre: Point, radius: f64) {
    for i in 0..40 {
        let a = TAU * i as f64 / 40.;
        out.push(Triangle([
            centre,
            offset(centre, radius, a),
            offset(centre, radius, a + TAU / 40.),
        ]));
    }
}

fn needle(out: &mut Shapes, centre: Point, radius: f64, theta: f64) {
    out.push(Triangle([
        offset(centre, 2.5, theta - TAU / 4.),
        offset(centre, 2.5, theta + TAU / 4.),
        offset(centre, radius, theta),
    ]));
}

fn instruction(pulse: Pulse) -> &'static str {
    match pulse.stage {
        Stage::Running => "orun-pump-stop",
        Stage::Still => "orun-pump-dip",
        Stage::Dipped => "orun-pump-open",
        Stage::Open => "orun-pump-close",
        Stage::Early => "orun-pump-early",
        Stage::Late => "orun-pump-late",
        Stage::Echo if pulse.warm() => "orun-pump-note",
        Stage::Echo => "orun-pump-wait",
    }
}

/// Two ceramic faces flank the bowl. Keep discrete pressure and beat marks
/// readable with movement disabled or sound muted.
pub(super) fn instrument(
    ui: &mut UiCell<'_>,
    ids: &super::Ids,
    fonts: &super::Fonts,
    i18n: &i18n::Localization,
    pulse: Pulse,
    motion: bool,
    host: bool,
    plate: bool,
    key: &str,
) {
    let ink = Color::Rgba(0.12, 0.20, 0.22, 1.);
    let paper = Color::Rgba(0.96, 0.92, 0.81, 0.98);
    let copper = Color::Rgba(0.68, 0.31, 0.16, 1.);
    let water = if (plate && pulse.plate.tilted()) || (!plate && pulse.warm()) {
        Color::Rgba(0.96, 0.64, 0.22, 1.)
    } else {
        Color::Rgba(0.10, 0.65, 0.66, 1.)
    };
    let anchor = ids.orchard_paper;
    Rectangle::fill([354., 204.])
        .color(paper)
        .mid_top_with_margin_on(ui.window, 24.)
        .set(anchor, ui);
    let Some(rect) = ui.rect_of(anchor) else {
        return;
    };
    let [x, y] = rect.xy();
    let centres = [[x - 97., y + 42.], [x, y + 42.], [x + 97., y + 42.]];
    let [wheel, bowl, tap] = centres;
    let mut dials = vec![];
    let mut face = vec![];
    let mut hands = vec![];
    let mut rim = vec![];
    for at in centres {
        disc(&mut dials, at, 26.);
        disc(&mut face, at, 23.);
    }
    let running = pulse.stage == Stage::Running;
    let phase = (pulse.ms % BEAT_MS) as f64 / BEAT_MS as f64;
    let beat = pulse.beat() % 3;
    let angle = if motion && running {
        phase * TAU / 6.
    } else {
        0.
    };
    if plate {
        // The plumb bob rests off centre when the local bearing is overloaded.
        let top = [wheel[0], wheel[1] + 16.];
        let angle = -TAU / 4. + if pulse.plate.tilted() { 0.44 } else { 0. };
        needle(&mut hands, top, 30., angle);
        disc(&mut rim, offset(top, 29., angle), 5.);
        if pulse.plate.full {
            disc(&mut rim, bowl, 19.);
        }
    } else {
        for i in 0..6 {
            needle(&mut hands, wheel, 21., angle + TAU * i as f64 / 6.);
        }
        disc(&mut hands, wheel, 5.);
        needle(&mut rim, wheel, 22., if running { 0.85 } else { 3.55 });
    }
    let stroke = if motion { (1. - phase).powi(5) } else { 0. };
    for i in 0..3 {
        let mark = offset(tap, 17., 2.55 - i as f64);
        disc(if beat == i { &mut rim } else { &mut hands }, mark, 2.6);
    }
    needle(&mut hands, tap, 12. + stroke * 4., 2.55 - beat as f64);
    disc(&mut hands, tap, 3.);
    if !plate && !matches!(pulse.stage, Stage::Running | Stage::Still) {
        disc(&mut rim, bowl, 20.);
        if pulse.ripple() {
            let radius = if motion { 3. + 16. * phase } else { 17. };
            // A narrow annulus drawn over the water.
            for i in 0..40 {
                let a = TAU * i as f64 / 40.;
                let b = a + TAU / 40.;
                let [p, q, r, s] = [
                    offset(bowl, radius, a),
                    offset(bowl, radius, b),
                    offset(bowl, radius - 1.8, a),
                    offset(bowl, radius - 1.8, b),
                ];
                hands.extend([Triangle([p, q, r]), Triangle([r, s, q])]);
            }
        }
    }
    for (id, colour, shapes) in [
        (ids.pump_dials, copper, dials),
        (ids.pump_face, Color::Rgba(1., 0.98, 0.90, 1.), face),
        (ids.pump_rim, water, rim),
        (ids.pump_hand, ink, hands),
    ] {
        Triangles::single_color(colour, shapes)
            .with_bounding_rect(rect)
            .graphics_for(anchor)
            .set(id, ui);
    }
    let status = if plate {
        i18n.get_msg_ctx("orun-plate-meters", &i18n::fluent_args! {
            "load" => pulse.plate.load(), "limit" => client::orun::pump::Plate::LIMIT,
            "water" => pulse.plate.tank(), "tap" => (beat + 1) as i32
        })
    } else { i18n.get_msg_ctx("orun-pump-meters", &i18n::fluent_args! {
        "pressure" => i32::from(running), "tap" => (beat+1) as i32
    }) };
    let notes = if plate {
        i18n.get_msg(if !host { "orun-plate-watch" } else if pulse.plate.braced {
            "orun-plate-unbrace"
        } else { "orun-plate-brace" })
    } else { i18n.get_msg_ctx(
        "orun-pump-notes",
        &i18n::fluent_args! {"notes" => pulse.notes},
    ) };
    let prompt = i18n.get_msg_ctx(
        if plate {
            match (host, pulse.plate.full) {
                (false, _) => "orun-plate-guest",
                (true, false) => "orun-plate-fill",
                (true, true) => "orun-plate-drain",
            }
        } else if host {
            instruction(pulse)
        } else {
            "orun-pump-watch"
        },
        &i18n::fluent_args! {"key" => key},
    );
    let title = i18n.get_msg(if !plate { "orun-pump-title" }
        else if pulse.plate.tilted() { "orun-plate-spill" }
        else { "orun-plate-steady" });
    let colony = pulse.colony;
    let count = i18n.get_msg_ctx("orun-colony-count", &i18n::fluent_args! {
        "inner" => colony.banks[0].count_ones() as i32,
        "moving" => colony.moving.count_ones() as i32,
        "outer" => colony.banks[1].count_ones() as i32,
    });
    let observation = i18n.get_msg(
        match (
            colony.moving != 0,
            colony.southbound,
            colony.notes,
            pulse.plate.tilted(),
        ) {
            (true, true, _, _) => "orun-colony-out",
            (true, false, _, _) => "orun-colony-back",
            (_, _, _, true) if colony.banks[0] != 0 => "orun-colony-dry",
            (_, _, _, false) if colony.banks[1] != 0 => "orun-colony-wait",
            (_, _, 3, false) => "orun-colony-returned",
            (_, _, _, true) => "orun-colony-south",
            _ => "orun-colony-watch",
        },
    );
    for (id, line, top, size, colour) in [
        (ids.habitat_count,count,158.,14,ink),
        (ids.habitat_note,observation,179.,12,copper),
        (ids.pump_title, title, 6., 15, ink),
        (ids.pump_reading, status, 90., 13, ink),
        (ids.pump_action, prompt, 111., 15, copper),
        (ids.pump_notes, notes, 136., 12, ink),
    ] {
        Text::new(&line)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(size))
            .color(colour)
            .mid_top_with_margin_on(anchor, top)
            .graphics_for(anchor)
            .set(id, ui);
    }
}

pub(super) fn dew_hint(
    d: client::orun::Dew,
    near: bool,
    stock: common::orun::Snapshot,
) -> &'static str {
    use client::orun::DewAction::*;
    let planked = stock.planked;
    let gravity = stock.diverted && stock.crop_flow >= 2;
    match d.action {
        _ if d.sleeping && d.owner.is_some() && stock.jug.watered == common::orun::jug::ROWS => "orun-cistern-wet",
        _ if d.sleeping && d.owner.is_some() && gravity => "orun-dew-gravity",
        _ if d.sleeping && d.owner.is_some() => "orun-dew-night",
        _ if d.sleeping => "orun-dew-sleep",
        Offer if near => "orun-dew-tame",
        Offer => "orun-dew-trust",
        _ if near && !d.working => "orun-dew-assign",
        _ if d.owner.is_some() && !d.working && d.action != Home => "orun-dew-stopped",
        Pour if d.cistern.is_some_and(|n| n < common_net::msg::orun::dew::CAPACITY)
            && stock.jug.carried + stock.jug.watered == common::orun::jug::ROWS => "orun-cistern-fill",
        Pour if stock.jug.carried + stock.jug.watered == common::orun::jug::ROWS => {
            if stock.jug.carried > 0 {
                "orun-dew-wait-jug"
            } else {
                "orun-dew-wait-bed"
            }
        },
        _ if near && d.working => "orun-dew-pause",
        Home if d.working && d.cistern.is_none() => "orun-cistern-guide",
        Home if d.working => "orun-dew-duty",
        Home => "orun-dew-idle",
        Sulk => "orun-dew-spill",
        Pour => "orun-dew-pour",
        Return if d.pouch > 0 && !planked => "orun-dew-mend",
        Return => "orun-dew-return",
        Drink => "orun-dew-drink",
        Haul if !planked => "orun-dew-climb",
        Haul => "orun-dew-haul",
    }
}

pub(super) fn work_card(
    ui: &mut UiCell<'_>, ids: &super::Ids, fonts: &super::Fonts, i18n: &i18n::Localization,
    room: common::orun::Snapshot, tile: common::orun::work::Tile,
    preview: Option<(common::orun::work::Edit, Result<(), Outcome>)>,
    feedback: Option<Feedback>, key: impl Fn(super::GameInput) -> String,
) {
    use common::orun::{local, work::Tile};
    use super::GameInput;
    let ink = Color::Rgba(0.12, 0.20, 0.22, 1.);
    let accent = if matches!(preview, Some((_, Ok(())))) {
        Color::Rgba(0.03, 0.38, 0.33, 1.)
    } else {
        Color::Rgba(0.62, 0.21, 0.12, 1.)
    };
    let tool = i18n.get_msg(match tile {
        Tile::Cut => "orun-chalk-cut",
        Tile::Fill => "orun-chalk-fill",
        Tile::Footing => "orun-chalk-foot",
        Tile::Deck => "orun-chalk-deck",
    });
    let stock = i18n.get_msg_ctx("orun-chalk-stock", &i18n::fluent_args! {
        "earth" => room.fill, "logs" => room.logs,
    });
    let target = match preview {
        None => i18n.get_msg("orun-chalk-aim").to_string(),
        Some((_, Err(reason))) => i18n.get_msg(outcome(reason, false)).to_string(),
        Some((e, Ok(()))) => {
            let p = local(e.pos.xy());
            format!("{}   {} / {} / {:+}", i18n.get_msg("orun-chalk-site"),
                p.x, p.y, e.pos.z - common::orun::SEA)
        },
    };
    let controls = i18n.get_msg_ctx("orun-chalk-keys", &i18n::fluent_args! {
        "apply" => key(GameInput::Primary), "cycle" => key(GameInput::Secondary),
        "pick" => key(GameInput::Roll), "close" => key(GameInput::Chalk),
    });
    let reply = feedback.map(|f| match f {
        Feedback::HostAway(seconds) =>
            i18n.get_msg_ctx(label(f), &i18n::fluent_args! {"seconds" => seconds}).to_string(),
        _ => i18n.get_msg(label(f)).to_string(),
    }).unwrap_or_default();
    let h = if reply.is_empty() { 104. } else { 126. };
    Rectangle::fill([390., h]).rgba(0.96, 0.92, 0.81, 0.98)
        .mid_top_with_margin_on(ui.window, 24.).set(ids.orchard_paper, ui);
    Rectangle::fill([5., h]).color(accent).top_left_of(ids.orchard_paper)
        .graphics_for(ids.orchard_paper).set(ids.orchard_tab, ui);
    for (id, line, y, size, color) in [
        (ids.orchard_stock, tool.as_ref(), 7., 16, ink),
        (ids.orchard_route, stock.as_ref(), 31., 14, ink),
        (ids.orchard_water, &target, 53., 14, accent),
        (ids.orchard_prompt, controls.as_ref(), 76., 13, ink),
        (ids.orchard_feedback, &reply, 98., 13, ink),
    ] {
        Text::new(line).font_id(fonts.cyri.conrod_id).font_size(fonts.cyri.scale(size))
            .color(color).top_left_with_margins_on(ids.orchard_paper, y, 16.)
            .graphics_for(ids.orchard_paper).set(id, ui);
    }
}
