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
        Feedback::Result(r) => match r.outcome {
            Outcome::Dug | Outcome::Backfilled if r.replay => "orun-gallery-confirmed",
            Outcome::Dug => "orun-gallery-dug",
            Outcome::Backfilled => "orun-gallery-filled",
            Outcome::GalleryOccupied => "orun-gallery-occupied",
            Outcome::Filled | Outcome::Watered if r.replay => "orun-jug-confirmed",
            Outcome::Filled => "orun-filled",
            Outcome::Watered => "orun-watered",
            Outcome::Spilled => "orun-spilled",
            Outcome::Felled if r.replay => "orun-timber-confirmed",
            Outcome::Felled => "orun-timber-added",
            Outcome::Opened | Outcome::Closed if r.replay => "orun-gate-confirmed",
            Outcome::Opened => "orun-opened",
            Outcome::Closed => "orun-closed",
            Outcome::Stale => "orun-stale",
            Outcome::IdConflict => "orun-conflict",
            Outcome::HostOnly => "orun-edit-host",
            Outcome::Fitted | Outcome::Salvaged if r.replay => "orun-plank-confirmed",
            Outcome::Fitted => "orun-plank-fitted",
            Outcome::Salvaged => "orun-plank-salvaged",
            Outcome::NeedTimber => "orun-need-timber",
            Outcome::Occupied => "orun-plank-occupied",
            Outcome::OutOfReach => "orun-too-far",
            Outcome::Obstructed => "orun-obstructed",
            Outcome::Exhausted => "orun-exhausted",
            Outcome::Busy | Outcome::Unavailable => "orun-recovering",
        },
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
    key: &str,
) {
    let ink = Color::Rgba(0.12, 0.20, 0.22, 1.);
    let paper = Color::Rgba(0.96, 0.92, 0.81, 0.98);
    let copper = Color::Rgba(0.68, 0.31, 0.16, 1.);
    let water = if pulse.warm() {
        Color::Rgba(0.96, 0.64, 0.22, 1.)
    } else {
        Color::Rgba(0.10, 0.65, 0.66, 1.)
    };
    let anchor = ids.orchard_paper;
    Rectangle::fill([342., 160.])
        .color(paper)
        .mid_top_with_margin_on(ui.window, 24.)
        .set(anchor, ui);
    let Some(rect) = ui.rect_of(anchor) else {
        return;
    };
    let [x, y] = rect.xy();
    let centres = [[x - 97., y + 20.], [x, y + 20.], [x + 97., y + 20.]];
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
    for i in 0..6 {
        needle(&mut hands, wheel, 21., angle + TAU * i as f64 / 6.);
    }
    disc(&mut hands, wheel, 5.);
    needle(&mut rim, wheel, 22., if running { 0.85 } else { 3.55 });
    let stroke = if motion { (1. - phase).powi(5) } else { 0. };
    for i in 0..3 {
        let mark = offset(tap, 17., 2.55 - i as f64);
        disc(if beat == i { &mut rim } else { &mut hands }, mark, 2.6);
    }
    needle(&mut hands, tap, 12. + stroke * 4., 2.55 - beat as f64);
    disc(&mut hands, tap, 3.);
    if !matches!(pulse.stage, Stage::Running | Stage::Still) {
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
    let status = i18n.get_msg_ctx("orun-pump-meters", &i18n::fluent_args! {
        "pressure" => i32::from(running), "tap" => (beat+1) as i32
    });
    let notes = i18n.get_msg_ctx(
        "orun-pump-notes",
        &i18n::fluent_args! {"notes" => pulse.notes},
    );
    let prompt = i18n.get_msg_ctx(
        if host {
            instruction(pulse)
        } else {
            "orun-pump-watch"
        },
        &i18n::fluent_args! {"key" => key},
    );
    let title = i18n.get_msg("orun-pump-title");
    for (id, line, top, size, colour) in [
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
