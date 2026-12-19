//! Command feedback is separate from the shared stock total. Displaying a
//! recovered receipt must never appear to grant the yield a second time.
mod land;
pub(super) mod sight;
pub(super) mod drawing;
pub(super) mod refit;
pub(super) mod salvage;
pub(super) mod service;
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
        Feedback::Declined => "orun-nest-declined",
        Feedback::Storage => "orun-storage",
        Feedback::Result(r) => outcome(r.outcome, r.replay),
    }
}

fn outcome(result: Outcome, replay: bool) -> &'static str {
    match result {
        Outcome::SillTended => "orun-bank-tended",
        Outcome::SillPaid => "orun-sill-paid",
        Outcome::SillCleared => "orun-sill-cleared",
        Outcome::TankBuilt => "orun-tank-built",
        Outcome::TankLifted => "orun-tank-lifted",
        Outcome::TankFilled => "orun-tank-filled",
        Outcome::TankWatered => "orun-tank-watered",
        Outcome::TankDrained => "orun-tank-drained",
        Outcome::TankPacked => "orun-tank-packed",
        Outcome::TankNotEmpty => "orun-tank-not-empty",
        Outcome::NoHead => "orun-tank-head",
        Outcome::TankOffline => "orun-tank-offline",
        Outcome::TankEmpty => "orun-tank-empty",
        Outcome::TankFull => "orun-tank-full",
        Outcome::Ordered => "orun-crew-done",
        Outcome::OutsideYard => "orun-crew-limits",
        Outcome::Reserved => "orun-crew-reserved",
        Outcome::StoreFull => "orun-crew-full",
        Outcome::NoApproach => "orun-crew-path",
        Outcome::Protected => "orun-chalk-protected",
        Outcome::WorkOccupied => "orun-chalk-occupied",
        Outcome::Bearing => "orun-chalk-bearing",
        Outcome::NeedFill => "orun-chalk-need",
        Outcome::NoExit => "orun-chalk-exit",
        Outcome::Refitted | Outcome::Excavated | Outcome::Packed | Outcome::Founded | Outcome::Decked
            | Outcome::Built | Outcome::Pressed | Outcome::SplitTiles | Outcome::HarvestLogs | Outcome::HarvestReeds
            | Outcome::Twisted | Outcome::Sawing | Outcome::BoardsReady | Outcome::Reclaimed
            | Outcome::MadeGutters | Outcome::PressedClay | Outcome::Charring
            | Outcome::Firing | Outcome::Charred | Outcome::Fired
            | Outcome::Smelting | Outcome::Smelted | Outcome::BentElbow | Outcome::FittedValve
            | Outcome::Queued | Outcome::Stocking | Outcome::Stopped | Outcome::Collected
            | Outcome::PriorityChanged | Outcome::ReservesChanged
            | Outcome::ShuttersClosed | Outcome::ShuttersOpen | Outcome::SawPowered
            | Outcome::OpenedValve | Outcome::ClosedValve if replay => "orun-chalk-confirmed",
        Outcome::PlanEmpty => "orun-plan-empty",
        Outcome::PlanLimit => "orun-plan-limit",
        Outcome::PlanActive => "orun-plan-active",
        Outcome::PlanSaved => "orun-plan-saved",
        Outcome::PlanPinned => "orun-plan-pinned",
        Outcome::PlanLifted => "orun-plan-lifted",
        Outcome::PlanNoFrame => "orun-plan-no-frame",
        Outcome::Refitted => "orun-refit-done",
        Outcome::SawPowered => "orun-mill-paid",
        Outcome::NeedSpillway => "orun-mill-site",
        Outcome::NeedDrySaw => "orun-mill-dry",
        Outcome::ShuttersClosed => "orun-loft-shut",
        Outcome::ShuttersOpen => "orun-loft-open",
        Outcome::PriorityChanged => "orun-order-priority",
        Outcome::ReservesChanged => "orun-order-protection",
        Outcome::Queued => "orun-order-queued",
        Outcome::Stocking => "orun-order-stocking",
        Outcome::Stopped => "orun-order-stop",
        Outcome::Collected => "orun-order-collected",
        Outcome::OrderActive => "orun-order-active",
        Outcome::Excavated => "orun-chalk-dug",
        Outcome::Packed => "orun-chalk-packed",
        Outcome::Founded => "orun-chalk-founded",
        Outcome::Decked => "orun-chalk-decked",
        Outcome::Built => "orun-mason-built",
        Outcome::Pressed => "orun-mason-pressed",
        Outcome::SplitTiles => "orun-mason-split",
        Outcome::HarvestLogs => "orun-join-harvest-logs",
        Outcome::HarvestReeds => "orun-join-harvest-reeds",
        Outcome::NeedLoft => "orun-loft-floor",
        Outcome::Twisted => "orun-join-twisted",
        Outcome::Sawing => "orun-join-sawing",
        Outcome::BoardsReady => "orun-join-boards-ready",
        Outcome::MadeGutters => "orun-fire-made-gutters",
        Outcome::PressedClay => "orun-fire-pressed-clay",
        Outcome::Charring => "orun-fire-charring",
        Outcome::Firing => "orun-fire-firing",
        Outcome::Charred => "orun-fire-charred",
        Outcome::Fired => "orun-fire-fired",
        Outcome::NeedGutter => "orun-fire-need-gutter",
        Outcome::NeedSleeve => "orun-fire-need-sleeve",
        Outcome::NeedCoal => "orun-fire-need-coal",
        Outcome::NeedClay => "orun-fire-need-clay",
        Outcome::NeedCan => "orun-fire-need-can",
        Outcome::NeedVent => "orun-fire-need-vent",
        Outcome::OpenTop => "orun-fire-open-top",
        Outcome::Smelting => "orun-copper-smelting",
        Outcome::Smelted => "orun-copper-smelted",
        Outcome::BentElbow => "orun-copper-bent-elbow",
        Outcome::FittedValve => "orun-copper-fitted-valve",
        Outcome::OpenedValve => "orun-copper-opened-valve",
        Outcome::ClosedValve => "orun-copper-closed-valve",
        Outcome::NeedOre => "orun-copper-need-ore",
        Outcome::NeedBlank => "orun-copper-need-blank",
        Outcome::NeedElbow => "orun-copper-need-elbow",
        Outcome::NeedBoards => "orun-join-need-boards",
        Outcome::NeedCord => "orun-join-need-cord",
        Outcome::NeedReeds => "orun-join-need-reeds",
        Outcome::NeedPost => "orun-join-need-post",
        Outcome::NeedStair => "orun-join-need-stair",
        Outcome::Working => "orun-join-working",
        Outcome::CollectFirst => "orun-join-collect-first",
        Outcome::NeedBase => "orun-mason-base",
        Outcome::NeedBrick => "orun-mason-brick",
        Outcome::NeedShingle => "orun-mason-shingle",
        Outcome::NeedPier => "orun-mason-column",
        Outcome::NeedSpan => "orun-mason-span",
        Outcome::NeedRoofSeat => "orun-mason-seat",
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
        Outcome::TreadDenied => "orun-plank-denied",
        Outcome::TreadBooked => "orun-arch-booked",
        Outcome::Fitted | Outcome::Salvaged | Outcome::ReturnedPair if replay => "orun-plank-confirmed",
        Outcome::Fitted => "orun-plank-fitted",
        Outcome::Salvaged => "orun-plank-salvaged",
        Outcome::ReturnedPair => "orun-arch-returned",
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
        if pulse.notes > 0 && running { "orun-pump-ferry" } else { "orun-pump-notes" },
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
            (false, _, _, _) if colony.banks == [0,0] => "orun-colony-gone",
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

pub(super) fn spring_card(
    ui: &mut UiCell<'_>, ids: &super::Ids, fonts: &super::Fonts, i18n: &i18n::Localization,
    pulse: client::orun::pump::Pulse,
    tools: common_net::msg::orun::voyage::furnace::Tools,
    kiln: Option<&'static str>,
    west: bool,
    trail: Option<common::orun::clutch::Trail>,
    key_active: bool,
    pinned: bool,
) {
    use common::orun::{clutch::{FLOOD, Nest, Route, Trail}, sill::Seal};
    let (joint, ms) = (pulse.joint, pulse.ms);
    let wash = joint.wash();
    let nest = joint.clutch;
    let danger = !nest.flume && joint.shelf_spill();
    let rescue = match nest.nest {
        Nest::Held { .. } if trail.is_some() => "orun-clutch-carry",
        Nest::Held { .. } => "orun-clutch-other",
        Nest::High => "orun-clutch-hatch",
        Nest::Empty if danger => "orun-clutch-fled",
        Nest::Empty => "orun-clutch-drain",
        Nest::Family(Route::Roof) => "orun-clutch-roof",
        Nest::Family(Route::Timber) => "orun-clutch-timber",
        Nest::Family(Route::Groove) => "orun-clutch-groove",
        Nest::Low if danger => "orun-clutch-danger",
        Nest::Low if nest.sheltered > 0 => "orun-clutch-hatch",
        Nest::Low if nest.flume => "orun-clutch-screen",
        Nest::Low if nest.line > 0 => "orun-clutch-drain",
        Nest::Low if nest.fled => "orun-clutch-retry",
        Nest::Low => "orun-clutch-find",
    };
    let hint = if let Some(next) = trail {
        match next {
            Trail::Shoulder => "orun-clutch-west",
            Trail::North => "orun-clutch-north",
            Trail::Turn => "orun-clutch-turn",
            Trail::Stair => "orun-clutch-climb",
            Trail::Cradle => "orun-clutch-target",
        }
    }
    else if west { post_hint(pulse) }
    else if !joint.exposed && nest.taught() { "orun-clutch-lesson" }
    else if let Some(key) = kiln { key }
    else if joint.exposed || tools == Default::default() {
        spring_hint(joint)
    } else if tools.shock(ms) == 0 { "orun-kiln-safe" }
    else if tools.timing { "orun-kiln-wait" }
    else { "orun-kiln-collar" };
    let cycles = match joint.bank.seal {
        Seal::Wet(n) if joint.rinsed => i32::from(n),
        Seal::Wet(_) => 2,
        Seal::Drying => 1,
        _ => 0,
    };
    let args = i18n::fluent_args! {
        "line" => i32::from(nest.line),
        "limit" => i32::from(FLOOD),
        "time" => match nest.nest { Nest::Held { left, .. } => i32::from(left)*3, _ => 0 },
        "knocks" => match joint.trial.knock {
            _ if joint.trial.cue(ms) == common::orun::warning::Cue::Slow => 0,
            common::orun::warning::Knock::One => 1,
            common::orun::warning::Knock::Two => 2,
            common::orun::warning::Knock::Three => 3,
            _ => 0,
        },
        "beat" => common_net::msg::orun::voyage::furnace::beat(ms),
        "shock" => i32::from(tools.shock(ms)),
        "crust" => i32::from(joint.mineral), "pain" => i32::from(joint.irritation),
        "load" => i32::from(joint.load), "peak" => i32::from(joint.last_warning),
        "wash" => i32::from(wash.through), "vent" => i32::from(wash.vent), "cycles" => cycles,
    };
    let ink = Color::Rgba(0.98, 0.91, 0.76, 1.);
    let early = crate::scene::spring_call(joint);
    let title = if west { "orun-post-title" }
        else if early { "orun-sill-call" }
        else if joint.restoration.open.is_some() { "orun-sill-rescue" }
        else { "orun-sill-title" };
    let signal = if early || joint.flex || joint.load > common::orun::sill::LIMIT {
        Color::Rgba(1., 0.64, 0.35, 1.)
    } else {
        Color::Rgba(0.49, 0.93, 0.87, 1.)
    };
    Rectangle::fill([428., if key_active { 146. } else { 120. }]).rgba(0.06, 0.17, 0.18, 0.94)
        .top_left_with_margins_on(ui.window, if pinned { 182. } else { 30. }, 18.)
        .set(ids.dew_back, ui);
    if key_active {
        let key = key_hint(pulse, tools.timing);
        let brass = Color::Rgba(1., 0.82, 0.47, 1.);
        for (id, x, y, w, h) in [
            (ids.spring_key_bow, 12., 116., 8., 8.),
            (ids.spring_key_stem, 20., 119., 11., 2.),
            (ids.spring_key_bit, 28., 121., 3., 4.),
        ] {
            Rectangle::fill_with([w, h], brass).top_left_with_margins_on(ids.dew_back, y, x)
                .graphics_for(ids.dew_back).set(id, ui);
        }
        Text::new(&i18n.get_msg(key)).font_id(fonts.cyri.conrod_id).font_size(fonts.cyri.scale(14))
            .color(brass).top_left_with_margins_on(ids.dew_back, 113., 40.)
            .graphics_for(ids.dew_back).set(ids.spring_key, ui);
    }
    for (id, key, color, y) in [
        (ids.dew_line, title, signal, 9.),
        (ids.dew_guide, "orun-sill-meter", ink, 35.),
        (ids.pump_action, hint, signal, 61.),
        (ids.clutch_line, rescue, if danger && matches!(nest.nest, Nest::Low | Nest::Empty) {
            Color::Rgba(1.,0.67,0.37,1.)
        } else { ink }, 87.),
    ] {
        let line = i18n.get_msg_ctx(key, &args);
        Text::new(&line).font_id(fonts.cyri.conrod_id).font_size(fonts.cyri.scale(14))
            .color(color).top_left_with_margins_on(ids.dew_back, y, 12.)
            .graphics_for(ids.dew_back).set(id, ui);
    }
}

fn key_hint(pulse: Pulse, timing: bool) -> &'static str {
    let j = pulse.joint;
    // The key never grants a mining technique or promises a safe overload.
    // A change of current is due at the boundary after beat three.
    match pulse.beat() % 3 {
        2 if j.next_vent > j.wash().vent => "orun-key-surge",
        2 if j.next_vent < j.wash().vent => "orun-key-return",
        1 if !j.exposed && (timing || j.clutch.taught()) => "orun-key-ready",
        1 => "orun-key-third",
        _ => "orun-key-rest",
    }
}

fn post_hint(pulse: client::orun::pump::Pulse) -> &'static str {
    use common::orun::warning::{Cue, Cut};
    let j = pulse.joint;
    match j.trial.cue(pulse.ms) {
        Cue::Wait => "orun-post-wait",
        Cue::Tap => "orun-post-now",
        Cue::Quiet => "orun-post-quiet",
        Cue::Answer if !j.rinsed => "orun-post-dry",
        Cue::Answer => "orun-post-wet",
        Cue::Fast => "orun-post-fast",
        Cue::Slow => "orun-post-slow",
        Cue::Fourth => "orun-post-fourth",
        Cue::Listen => match j.trial.cut {
            Cut::Uncut if pulse.sight.is_some() => "orun-post-ring",
            Cut::Uncut => "orun-post-listen",
            Cut::Strut => "orun-post-strut",
            Cut::Groove => "orun-post-groove",
        }
    }
}

fn spring_hint(sill: client::orun::pump::Joint) -> &'static str {
    use common::orun::sill::{Seal, Siphon};
    match sill {
        s if s.load > common::orun::sill::LIMIT => "orun-sill-rib",
        s if s.exposed && matches!(s.bank.seal, Seal::Wet(_) | Seal::Drying) =>
            if s.rinsed { "orun-bank-drain" } else { "orun-bank-dry" },
        s if s.exposed && s.bank.ridge && s.rinsed => "orun-bank-ready",
        s if s.exposed && s.bank.ridge => "orun-bank-ridge",
        s if s.bank.siphon != Siphon::Empty => "orun-bank-flow",
        s if s.exposed && s.bank.seal == Seal::Bare && !s.rinsed && s.mineral >= 2 => "orun-bank-silt",
        s if s.exposed && s.rinsed && s.wash().vent > 0 => "orun-bank-vent",
        s if s.exposed && !s.rinsed && s.bank.seal == Seal::Set => "orun-bank-set",
        s if s.exposed && s.mineral >= 4 => "orun-sill-plug",
        s if s.flex && !s.rinsed => "orun-sill-warning",
        s if s.flex => "orun-sill-ease",
        s if s.exposed && !s.rinsed => "orun-sill-dry",
        s if s.rinsed && (s.mineral > 0 || s.irritation > 0) => "orun-sill-rinse",
        s if s.restoration.open.is_some() => "orun-sill-hold",
        s if s.restoration.last.is_some() && s.irritation == 0 => "orun-sill-rest",
        s if s.exposed => "orun-sill-clear",
        _ => "orun-sill-listen",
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
    if d.route_blocked
        && ((!d.sleeping && (d.owner.is_none() || d.working) && d.action != Offer)
            || (d.sleeping && d.family.and_then(|f| f.child).is_some_and(|y| y.assigned)))
    {
        return "orun-dew-blocked";
    }
    if let Some(f) = d.family && (d.owner.is_some() || f.child.is_some()) && !near {
        if f.egg.is_some() { return "orun-nest-timer"; }
        if let Some(y) = f.child {
            if y.relay.active() { return "orun-light-running"; }
            if !y.taught { return "orun-nest-born"; }
            if y.assigned && f.night {
                return if f.pods == 0 && y.action == Home { "orun-nest-hungry" }
                    else { "orun-nest-shift" };
            }
        } else if f.keeper.is_some() || f.pods < 2 {
            return "orun-nest-back";
        } else {
            return "orun-nest-find";
        }
    }
    match d.action {
        _ if d.sleeping && d.owner.is_some() && stock.jug.watered == common::orun::jug::ROWS => "orun-cistern-wet",
        _ if d.sleeping && d.owner.is_some() && gravity => "orun-dew-gravity",
        _ if d.sleeping && d.owner.is_some() => "orun-dew-night",
        _ if d.sleeping => "orun-dew-sleep",
        Offer if near => "orun-dew-tame",
        Offer => "orun-dew-trust",
        _ if near && !d.working => "orun-dew-assign",
        _ if d.owner.is_some() && !d.working && d.action != Home => "orun-dew-stopped",
        Pour if (d.cistern.is_some_and(|n| n < common_net::msg::orun::dew::CAPACITY)
            || stock.tank.is_some_and(|t| t.needs_pump()))
            && stock.jug.carried + stock.jug.watered == common::orun::jug::ROWS => "orun-cistern-fill",
        Pour if stock.jug.carried + stock.jug.watered == common::orun::jug::ROWS => {
            if stock.jug.carried > 0 {
                "orun-dew-wait-jug"
            } else {
                "orun-dew-wait-bed"
            }
        },
        _ if near && d.working => "orun-dew-pause",
        Home if d.working && d.cistern.is_none() && stock.joinery.free_elbows(stock.tank.is_some(), false) > 0 => "orun-cistern-guide",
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

fn placement_tool(tile: common::orun::work::Tile) -> &'static str {
    use common::orun::work::Tile;
    match tile {
        Tile::Valve | Tile::ShutValve => "orun-copper-tool",
        Tile::Kiln => "orun-fire-kiln",
        Tile::Gutter => "orun-fire-gutter",
        Tile::Sleeve => "orun-fire-sleeve",
        Tile::Cut => "orun-chalk-cut",
        Tile::Fill => "orun-chalk-fill",
        Tile::Footing => "orun-chalk-foot",
        Tile::Deck => "orun-chalk-deck",
        Tile::Press => "orun-mason-press",
        Tile::Pier => "orun-mason-pier",
        Tile::Lintel => "orun-mason-lintel",
        Tile::Splitter => "orun-mason-splitter",
        Tile::Roof => "orun-mason-roof",
        Tile::Coppice => "orun-join-coppice",
        Tile::ReedBed => "orun-join-reedbed",
        Tile::SplitBlock => "orun-join-splitblock",
        Tile::Twister => "orun-join-twister",
        Tile::DryingRack => "orun-loft-build",
        Tile::Post => "orun-join-post",
        Tile::Beam => "orun-frame-tool",
        Tile::Panel => "orun-join-panel",
        Tile::Bench => "orun-join-bench",
        Tile::Stair => "orun-join-stair",
        Tile::Floor => "orun-join-floor",
    }
}

fn order_supply(
    product: common::orun::work::orders::Product,
    free: Option<common::orun::work::Bill>,
    reserves: common::orun::work::orders::Reserves,
) -> &'static str {
    use common::orun::work::orders::Product;
    let Some(stock) = free else { return "orun-order-owner" };
    // Point to a real shortage before offering to change a reserve.
    match product.missing(stock) {
        Some(Outcome::NeedReeds) => return "orun-loft-short",
        Some(Outcome::NeedTimber) => return "orun-order-log",
        Some(Outcome::NeedOre) => return "orun-order-ore",
        Some(Outcome::NeedClay) => return "orun-order-clay",
        Some(Outcome::NeedCoal) => return "orun-order-coal",
        Some(Outcome::NeedCan) => return "orun-order-water",
        _ => {},
    }
    match product.missing(reserves.spendable(stock)) {
        Some(Outcome::NeedReeds) => "orun-loft-kept",
        Some(Outcome::NeedTimber) => "orun-order-kept-log",
        Some(Outcome::NeedOre) => "orun-order-kept-metal",
        Some(Outcome::NeedClay | Outcome::NeedCan) => "orun-order-kept-pipes",
        Some(Outcome::NeedCoal) => match (reserves.protects(Product::Sleeves), reserves.protects(Product::Copper)) {
            (true, true) => "orun-order-kept-both",
            (true, false) => "orun-order-kept-pipes",
            _ => "orun-order-kept-metal",
        },
        _ => "orun-order-next",
    }
}

#[test]
fn order_hint_identifies_which_manual_job_is_holding_fuel() {
    use common::orun::work::orders::{Product::*, Reserves};
    let mut r = Reserves::default();
    r.toggle(Sleeves);
    let mut stock = Copper.recipe().input;
    assert_eq!(order_supply(Copper, Some(stock), r), "orun-order-kept-pipes");
    stock.coal += 1;
    assert_eq!(order_supply(Copper, Some(stock), r), "orun-order-next");
    stock.ore *= 2;
    r.toggle(Copper);
    assert_eq!(order_supply(Copper, Some(stock), r), "orun-order-kept-both");
    stock.ore = 0;
    assert_eq!(order_supply(Copper, Some(stock), r), "orun-order-ore");
}

/// An unfunded common-store transfer does not prevent local production.
/// Give the town's next useful job only while the public bench is idle.
fn river_work(r: common_net::msg::orun::mill::Reach, town: i32, logs: i64) -> Option<&'static str> {
    let m = r.market;
    if r.caravan.is_some() || r.offer.is_some() || r.bounty {
        return None;
    }
    if town == r.farms {
        if r.market.arch == Some(common_net::msg::orun::mill::ArchStock::Hauling) {
            return None;
        }
        return match (m.farm_pairs, m.bid, m.farm_logs) {
            (1.., _, _) => Some("orun-pact-use"),
            (0, None, 0..=1) => Some("orun-pact-save"),
            _ => None,
        };
    }
    if town == r.intake && m.intake_pairs == 0 && m.mill_pair.is_none() {
        return Some(if logs > 0 { "orun-pact-backup" } else { "orun-pact-prune" });
    }
    if r.wheel && m.mill_pair.is_none() && m.bid.is_none() {
        return Some(if logs == 0 { "orun-pact-prune" }
            else if r.through == 0 { "orun-river-dry" }
            else { "orun-pact-start" });
    }
    None
}

#[test]
fn public_river_prompts_follow_the_available_stock_and_water() {
    use common_net::msg::orun::mill::{Market, Reach};
    let mut r = Reach {
        intake: 1, mill: 2, farms: 3, wheel: false, through: 3, mineral: 0, remaining: 0,
        bounty: false, offer: None, caravan: None,
        market: Market {
            arch: None, intake_pairs: 0, farm_logs: 0, farm_pairs: 0, recent_use: false, last: None,
            mill_pair: None, bid: None,
        },
    };
    assert_eq!(river_work(r, 1, 0), Some("orun-pact-prune"));
    assert_eq!(river_work(r, 1, 2), Some("orun-pact-backup"));
    r.market.intake_pairs = 1;
    assert_eq!(river_work(r, 1, 1), None);
    assert_eq!(river_work(r, 3, 0), Some("orun-pact-save"));
    r.market.arch = Some(common_net::msg::orun::mill::ArchStock::Hauling);
    assert_eq!(river_work(r, 3, 0), None);
    r.market.arch = None;
    r.market.farm_pairs = 1;
    assert_eq!(river_work(r, 3, 0), Some("orun-pact-use"));
    r.wheel = true;
    assert_eq!(river_work(r, 2, 1), Some("orun-pact-start"));
    r.through = 0;
    assert_eq!(river_work(r, 2, 1), Some("orun-river-dry"));
    r.bounty = true;
    assert_eq!(river_work(r, 2, 1), None);
}

pub(super) fn work_card(
    ui: &mut UiCell<'_>, ids: &super::Ids, fonts: &super::Fonts, i18n: &i18n::Localization,
    room: common::orun::Snapshot, tile: common::orun::work::Tile,
    preview: Option<(common::orun::work::Edit, Result<(), Outcome>)>,
    workshop: Option<common::orun::work::Workshop>,
    fixed_cistern: bool,
    time: Option<(i64, common::orun::work::Cycle)>,
    site: Option<common::orun::work::Tile>,
    loft: Option<common::orun::work::loft::Air>,
    dry_saw: bool,
    client: &client::Client,
    crew_hint: &'static str,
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
    use common::orun::work::Fire;
    use common::orun::work::orders::{Product, Mode, CAPACITY};
    if client.surveying() {
        return land::card(ui, ids, fonts, i18n, client, preview.map(|(edit, _)| edit), key);
    }
    if let Some((q,private,selected,result)) = preview.and_then(|(e,_)| client.mill_card(e)) {
        use client::orun::mill::{Action as Plan, Bank, Need, Rack, Reward, Status, parcel::Timber};
        use common::orun::crew::caravan::{Leg, Trail};
        let trip = q.reach.and_then(|r| r.caravan);
        let market = q.reach.filter(|_| q.grove.is_none()).map(|r| r.market);
        let price = trip.map(|r| r.price).or_else(|| market?.bid);
        let missing = market.map_or(0, |m| m.shortfall());
        use common_net::msg::orun::mill::ArchStock;
        let fitted = match market.and_then(|m| m.arch) {
            Some(ArchStock::Refill(lot)) => super::util::lot_mark(lot),
            _ => String::new(),
        };
        let wheel_pair = market.and_then(|m| m.mill_pair);
        let batch = trip.map(|run| run.boards)
            .or(wheel_pair)
            .or_else(|| q.reach?.offer.map(|o| o.boards))
            .map(super::util::lot_mark).unwrap_or_default();
        let charter = preview.and_then(|(e, _)| client.caravan_order(e.pos, q)).filter(|_| !private);
        let arch = preview.and_then(|(e, _)| client.arch_order(e.pos, q));
        let shipment = client.selected_waybill(selected);
        let river = q.grove.and_then(|g| g.river);
        let binding = match selected {
            Plan::SignRiver(c) if river.and_then(|b| b.change(q.town, c.sign)) != Some(c)
                || c.sign.is_some() && !(q.open && q.collect && q.contribute) => "orun-pact-stale",
            Plan::SignRiver(c) => match c.sign {
                Some(Bank::Intake) => "orun-pact-intake",
                Some(Bank::Wheel) => "orun-pact-wheel",
                Some(Bank::Farm) => "orun-pact-farm",
                None if river.is_some_and(|b| b.live) => "orun-pact-close",
                None => "orun-pact-leave",
            },
            Plan::Stow(_, _, Some(_)) if shipment.is_none() => "orun-waybill-gone",
            plan if plan.caravan() && Some(plan) != charter => "orun-depot-requote",
            Plan::Charter(_) if wheel_pair.is_some() => "orun-caravan-mill",
            Plan::Charter(_) => "orun-caravan-charter",
            Plan::TurnBack(_) => "orun-caravan-cancel",
            plan if plan.arch() && Some(plan) != arch => "orun-depot-requote",
            Plan::Repair(_) => "orun-depot-repair",
            Plan::RecallArch(_) => "orun-depot-recall",
            Plan::Fulfil(old) if q.commission != Some(old) => "orun-depot-requote",
            Plan::Fulfil(order) if order.need.boards() => "orun-depot-sell-boards",
            Plan::Fulfil(_) => "orun-depot-sell-log",
            Plan::FinishByHand(hand) if Some(hand) != q.hand_cut() => "orun-depot-requote",
            Plan::FinishByHand(_) => "orun-river-hand",
            Plan::RiverCut if !q.reach.is_some_and(|r| r.wheel && r.through>0) => "orun-river-dry",
            Plan::RiverCut => "orun-river-start",
            Plan::Power if !q.open => "orun-depot-closed",
            Plan::Power if q.water == 0 || !q.stamp.sheltered || q.stamp.outlet.is_none() => "orun-depot-head",
            Plan::Power => "orun-depot-power",
            Plan::Stow(..) if !q.open || !private && !q.contribute => "orun-depot-closed",
            Plan::Stow(_, Timber::Pair, _) if private => "orun-depot-store-pair",
            Plan::Stow(_, Timber::Pair, _) => "orun-depot-donate-pair",
            Plan::Stow(..) if private => "orun-depot-stow",
            Plan::Stow(..) => "orun-depot-donate",
            Plan::Pack(..) if !q.collect => "orun-depot-closed",
            Plan::Pack(_, Timber::Pair) => "orun-depot-pack-pair",
            Plan::Pack(..) => "orun-depot-pack",
            Plan::Contribute if q.contribute => "orun-depot-send",
            Plan::Contribute => "orun-depot-closed",
            _ if !q.open => "orun-depot-closed",
            _ if q.allowance == 0 && q.reach.is_some() && !private => "orun-pact-local",
            _ if q.allowance == 0 => "orun-depot-limit",
            _ => "orun-depot-stock",
        };
        let rack = match q.rack {
            Rack::Empty if !q.open => "orun-depot-closed",
            Rack::Empty => "orun-depot-cut",
            Rack::River { .. } if q.hand_cut().is_some() => "orun-river-stopped",
            Rack::River { .. } => "orun-river-cut",
            Rack::Finishing(_) if q.stamp.sheltered => "orun-river-finishing-dry",
            Rack::Finishing(_) => "orun-river-finishing-open",
            Rack::Cutting(_) if !q.stamp.sheltered => "orun-depot-open-cut",
            Rack::Cutting(_) => "orun-depot-time",
            Rack::Reserved => "orun-depot-reserved",
            Rack::Ready if !q.collect => "orun-depot-closed",
            Rack::Ready => "orun-depot-take",
        };
        let feedback = match result {
            Some(Status::Changed) if q.grove.is_some() => "orun-pact-stale",
            Some(Status::Changed) => "orun-depot-change",
            Some(Status::RiverSigned) => "orun-pact-signed",
            Some(Status::RiverOpened) => "orun-pact-opened",
            Some(Status::RiverWithdrew) => "orun-pact-withdrew",
            Some(Status::RiverClosed) => "orun-pact-closed",
            Some(Status::RiverPinned) => "orun-pact-busy",
            Some(Status::RiverTooFar) => "orun-pact-far",
            Some(Status::Registered) => "orun-grove-registered",
            Some(Status::Harvested) => "orun-grove-stored",
            Some(Status::Regrowing) => "orun-grove-time",
            Some(Status::NoShare) => "orun-grove-public",
            Some(Status::ShareOpened) => "orun-grove-open",
            Some(Status::ShareClosed) => "orun-grove-public",
            Some(Status::SurveyChanged) => "orun-grove-stale",
            Some(Status::Supplied(Reward::Logs { .. })) => "orun-depot-paid-logs",
            Some(Status::Supplied(Reward::Boards(_))) => "orun-depot-paid-boards",
            Some(Status::Dispatched) => "orun-arch-booked",
            Some(Status::Chartered) => "orun-caravan-sealed",
            Some(Status::Returning) => "orun-caravan-home",
            Some(Status::Recalled) => "orun-arch-returned",
            Some(Status::Flowing) => "orun-river-paid",
            Some(Status::Packed(Timber::Pair)) => "orun-depot-packed-pair",
            Some(Status::Stowed(Timber::Pair)) if private => "orun-depot-stored-pair",
            Some(Status::Stowed(Timber::Pair)) => "orun-depot-donated-pair",
            Some(Status::EmptyBag(Timber::Pair)) => "orun-depot-missing-pair",
            Some(Status::Packed(Timber::Log)) => "orun-depot-packed",
            Some(Status::Stowed(Timber::Log)) if private => "orun-depot-stowed",
            Some(Status::Stowed(Timber::Log)) => "orun-depot-donated",
            Some(Status::EmptyBag(Timber::Log)) => "orun-depot-empty-bag",
            Some(Status::FullBag) => "orun-depot-full-bag",
            Some(Status::Stocked) => "orun-depot-stocked",
            Some(Status::Started) => "orun-depot-started",
            Some(Status::Powered) => "orun-depot-powered",
            Some(Status::Uncoupled) => "orun-river-uncoupled",
            Some(Status::Contributed) => "orun-depot-sent",
            Some(Status::Delivered) => "orun-depot-delivered",
            Some(Status::NoHead) => "orun-depot-head",
            Some(Status::Busy) => "orun-depot-busy",
            Some(Status::NoAllowance) => "orun-depot-limit",
            Some(Status::NeedLog) => "orun-depot-log",
            Some(Status::NeedBoards) => "orun-depot-pair",
            Some(Status::Working) => "orun-depot-working",
            Some(Status::Closed) => "orun-depot-closed",
            Some(Status::Reserved) => "orun-depot-reserved",
            Some(Status::Conflict) => "orun-depot-conflict",
            _ if trip.is_some_and(|r| r.trail == Trail::Occupied) => "orun-caravan-blocked",
            _ if trip.is_some_and(|r| matches!(r.trail, Trail::Turn(_))) => "orun-caravan-turn",
            _ if trip.is_some_and(|r| r.trail == Trail::Broken) => "orun-caravan-broken",
            _ if let Some(Trail::Gap(gap)) = trip.map(|r| r.trail) => {
                if gap.log.is_some() { "orun-caravan-repair" } else { "orun-caravan-gap" }
            },
            _ if trip.is_some_and(|r| r.leg == Leg::Recall) => "orun-caravan-home",
            _ if trip.is_some_and(|r| r.leg == Leg::Boards) => "orun-caravan-boards",
            _ if trip.is_some_and(|r| r.feet.is_none()) => "orun-caravan-sealed",
            _ if trip.is_some_and(|r| r.from_wheel) => "orun-caravan-wheel-out",
            _ if trip.is_some() => "orun-caravan-out",
            _ if missing > 0 && !private => "orun-market-unfunded",
            _ if q.reach.is_some_and(|r| r.offer.is_some()) => "orun-caravan-offer",
            _ if !private && q.commission.is_some_and(|c| matches!(c.need, Need::RiverBoards { .. })) =>
                "orun-depot-public-boards",
            _ if q.reach.is_some_and(|r| r.bounty) => "orun-river-bounty",
            _ if q.commission.is_some_and(|c| matches!(c.need,Need::ArchBoards{..})) => "orun-depot-arch-short",
            _ if q.stamp.survey.is_some() => "orun-grove-scope",
            _ if river.is_some_and(|b| b.pinned) => "orun-pact-busy",
            _ if river.is_some_and(|b| b.live) => "orun-pact-live",
            _ if river.is_some() && q.grove.is_some_and(|g| g.steward) && q.open =>
                if private { "orun-pact-window" } else { "orun-pact-hint" },
            _ if q.grove.is_some() => "orun-grove-hint",
            _ if !private && q.open && q.collect && q.contribute && q.rack == Rack::Empty
                && let Some(hint) = q.reach.and_then(|r| river_work(r, q.town, q.logs)) => hint,
            _ if !private && let Some(run) = room.arch_run => run.hint(),
            _ if !private && q.arch.is_some() => "orun-depot-arch-open",
            _ if !private && !room.planked && room.yard.is_none() && q.contribute => "orun-depot-flag",
            _ if q.commission.is_some() && private && q.stamp.bin < 0 => "orun-depot-first-harvest",
            _ if !private && q.commission.is_some_and(|c| c.need.boards()) => "orun-depot-public-boards",
            _ if !private && q.commission.is_some() => "orun-depot-public-log",
            _ if q.commission.is_some_and(|c| c.need.boards()) => "orun-depot-short-boards",
            _ if q.commission.is_some() => "orun-depot-short-logs",
            _ => "orun-depot-source",
        };
        use common::orun::work::{Cycle, Tile as Station};
        let dry = Cycle::start(Station::Bench, 0, q.stamp.sheltered);
        let mut powered = Cycle::start(Station::Bench, 0, true);
        powered.mill = Some(0);
        let last = market.and_then(|m| m.last).map_or_else(|| "-".to_owned(), |p| p.logs().to_string());
        let paid = match result {
            Some(Status::Supplied(reward)) => i32::from(reward.logs()),
            _ => 0,
        };
        let trail = trip.map(|r| r.mark()).unwrap_or_default();
        let animal = local(trail.xy());
        let bench = q.grove.map(|g| local(g.bench.xy())).unwrap_or_default();
        let [source, wheel_town, farm] = river.unwrap_or_default().banks.map(|s|
            s.map_or_else(|| "-".to_owned(), |p| p.town.to_string()));
        let args = i18n::fluent_args! {
            "east" => bench.x, "south" => bench.y,
            "source" => source.as_str(), "wheel_town" => wheel_town.as_str(), "farm" => farm.as_str(),
            "yield" => q.grove.map_or(0, |g| g.logs as i32),
            "grow" => q.grove.map_or(0, |g| (g.left_ms+999)/1000),
            "dry" => dry.left_ms(0) / 1000, "wheel" => powered.left_ms(0) / 1000,
            "town" => q.town, "logs" => q.logs, "boards" => q.boards,
            "level" => trail.z - common::orun::SEA, "cart_east" => animal.x, "cart_south" => animal.y,
            "bid" => i32::from(price.map_or(0, |p| p.logs())),
            "ask" => q.commission.map_or(0, |c| i32::from(c.need.price().logs())),
            "paid" => paid, "missing" => missing, "last" => last.as_str(), "batch" => batch.as_str(), "fitted" => fitted.as_str(),
            "available" => market.map_or(0, |m| m.intake_pairs * 2),
            "timber" => market.map_or(0, |m| m.farm_logs),
            "stored" => market.map_or(0, |m| m.farm_pairs * 2),
            "through" => q.reach.map_or(0, |r| i32::from(r.through)),
            "left" => q.reach.map_or(0, |r| i32::from(r.remaining)),
            "mineral" => q.reach.map_or(0, |r| i32::from(r.mineral)),
            "farms" => q.reach.map_or(0, |r| r.farms),
            "intake" => q.reach.map_or(0, |r| r.intake),
            "middle" => q.reach.map_or(0, |r| r.mill),
            "allowance" => q.allowance, "water" => q.water, "floor" => q.floor,
            "seconds" => match q.rack { Rack::Cutting(ms) | Rack::Finishing(ms) => (ms+999)/1000, _ => 0 },
            "hand" => q.hand_cut().map_or(0, |h| (h.cycle(0).left_ms(0) + 999) / 1000),
            "order" => key(GameInput::Interact), "apply" => key(GameInput::Primary),
            "next" => key(GameInput::Roll), "locker" => key(GameInput::Sneak),
        };
        let accent = Color::Rgba(0.03, 0.38, 0.33, 1.);
        let title = if private {"orun-depot-locker"} else {"orun-depot-town"};
        let (title, count, rack, binding, meter, controls) = if let Some(g) = q.grove {
            let clock = if g.left_ms>0 {"orun-grove-time"} else {"orun-grove-ripe"};
            if q.stamp.survey.is_some() {
                ("orun-grove-survey","orun-grove-address",clock,"orun-grove-register",
                 "orun-grove-budget","orun-grove-back")
            } else {
                let pick = match (q.open,private,g.private_once) {
                    (false,_,_) => "orun-depot-closed",
                    (true,true,false) => "orun-grove-public",
                    (true,true,true) => "orun-grove-mine",
                    (true,false,_) => "orun-grove-town",
                };
                let grant = match (g.steward && !private && q.open,g.private_once) {
                    (true,true) => "orun-grove-close",
                    (true,false) => "orun-grove-share",
                    (false,true) => "orun-grove-open",
                    (false,false) => "orun-grove-public",
                };
                let controls = match river {
                    Some(_) if private && g.steward && matches!(selected, Plan::SignRiver(_)) => binding,
                    Some(b) if private && g.steward && !b.pinned && (
                        b.banks.iter().flatten().any(|s| s.town == q.town)
                        || !b.live && q.open && q.collect && q.contribute
                    ) => "orun-pact-cycle",
                    _ => grant,
                };
                (title,"orun-depot-count",clock,pick,"orun-grove-address",controls)
            }
        } else {
            let gauge = if q.reach.is_some() && selected != Plan::Power {
                "orun-river-gauge"
            } else { "orun-depot-meter" };
            (title,"orun-depot-count",rack,binding,gauge,"orun-depot-controls")
        };
        let stops = river.iter().flat_map(|b| b.banks.iter().flatten()).filter(|s| s.town != q.town);
        let height = if market.is_some() || river.is_some() {
            200. + 19. * stops.clone().count() as f64
        } else { 176. };
        Rectangle::fill([462., height]).rgba(0.96,0.92,0.81,0.98)
            .mid_top_with_margin_on(ui.window,24.).set(ids.orchard_paper,ui);
        Rectangle::fill([5.,height]).color(accent).top_left_of(ids.orchard_paper)
            .graphics_for(ids.orchard_paper).set(ids.orchard_tab,ui);
        let footer = market.map(|m| match (trip, m.bid, m.recent_use) {
                (Some(_), ..) => "orun-market-locked",
                _ if m.arch == Some(ArchStock::Hauling) => "orun-market-haul",
                (_, Some(_), _) if matches!(m.arch, Some(ArchStock::Refill(_))) => "orun-market-refill",
                (_, Some(_), _) if m.mill_pair.is_some() => "orun-market-mill",
                (_, Some(_), true) => "orun-market-repeat",
                (_, Some(_), false) => "orun-market-bid",
                _ => "orun-market-stock",
            }).or_else(|| river.map(|_| "orun-pact-banks"));
        if let Some(label) = footer {
            let mut text = i18n.get_msg_ctx(label, &args).to_string();
            for stop in stops {
                let p = local(stop.bench.xy());
                text.push('\n');
                text.push_str(&i18n.get_msg_ctx("orun-pact-stop", &i18n::fluent_args! {
                    "town" => stop.town, "east" => p.x, "south" => p.y,
                    "level" => stop.bench.z - common::orun::SEA,
                }));
            }
            Text::new(&text).font_id(fonts.cyri.conrod_id).font_size(fonts.cyri.scale(13))
                .line_spacing(5.).color(ink).top_left_with_margins_on(ids.orchard_paper,171.,16.)
                .graphics_for(ids.orchard_paper).set(ids.orchard_gauge,ui);
        }
        for (id,label,y,size,color) in [
            (ids.orchard_stock,title,8.,16,ink),
            (ids.orchard_route,count,33.,14,ink),
            (ids.orchard_water,rack,56.,14,accent),
            (ids.orchard_prompt,binding,79.,14,ink),
            (ids.work_service,meter,102.,13,ink),
            (ids.pump_action,controls,125.,13,ink),
            (ids.orchard_feedback,feedback,148.,13,accent),
        ] {
            let text = match (id == ids.work_service, selected) {
                (true, Plan::Stow(_, _, Some(_))) if let Some(seal) = shipment =>
                    format!("{}   {}", super::util::lot_mark(seal.lot), super::util::waybill_text(seal, i18n)).into(),
                (true, Plan::Stow(_, _, None)) => i18n.get_msg("orun-waybill-loose"),
                _ => i18n.get_msg_ctx(label,&args),
            };
            Text::new(text.as_ref()).font_id(fonts.cyri.conrod_id).font_size(fonts.cyri.scale(size))
                .color(color).top_left_with_margins_on(ids.orchard_paper,y,16.)
                .graphics_for(ids.orchard_paper).set(id,ui);
        }
        return;
    }
    let processing = tile.processes(site);
    let station = site.and_then(|s| Product::select(tile, s));
    let order = station.and_then(|_| time?.1.order);
    let allowed = |action| preview.zip(order.map(|o|o.product).or(station)).is_some_and(|((e,_),product)|
        client.can_operate(common::orun::work::orders::Request {pos:e.pos, product, action}));
    use common::orun::work::orders::Action;
    let manage = allowed(Action::Stop);
    let free = (client.orun_is_host || allowed(Action::Collect))
        .then(|| common::orun::work::Bill::available(room, client.orun_builder.is_some()));
    let dispatch = room.yard.and_then(|y| y.job).filter(|j| j.freight.is_some());
    let assigned = dispatch.filter(|j| j.freight.is_some_and(|f| f.trips > 0)
        && preview.is_some_and(|(e, _)| e.pos == j.target));
    let can_send = free.is_some() && order.zip(preview).is_some_and(|(o,(e,_))|
        client.can_dispatch(common::orun::crew::Order::Supply {rack:e.pos,product:o.product}))
        && room.yard.is_some_and(|y| {
        y.job.is_none() && preview.is_some_and(|(e, result)| y.contains(e.pos)
            && matches!(result, Ok(()) | Err(Outcome::OrderActive)))
    });
    let offer = free.is_some() && station.is_some() && time.is_none_or(|(_,c)| c.warm())
        && !matches!(preview, Some((_, Err(Outcome::NeedVent | Outcome::Reserved |
            Outcome::OutOfReach | Outcome::Obstructed | Outcome::Protected))));
    let tile = match order.map(|o| o.product) {
        Some(Product::Copper) => Tile::Valve,
        Some(Product::Sleeves) => Tile::Sleeve,
        Some(Product::Charcoal) => Tile::Kiln,
        _ => tile,
    };
    let tool = i18n.get_msg(match tile {
        Tile::DryingRack if processing => "orun-loft-pair",
        Tile::Bench if processing && time.is_some_and(|(ms, _)| ms > 0) => "orun-mill-cut",
        Tile::Bench if order.is_some() => "orun-join-split",
        Tile::Kiln if order.is_some() => "orun-fire-char",
        Tile::Sleeve if order.is_some() => "orun-fire-bake",
        Tile::Valve if order.is_some() => "orun-copper-smelt",
        Tile::Kiln if site == Some(Tile::Press) => "orun-fire-mix",
        Tile::Gutter if processing => "orun-fire-bind",
        Tile::Valve if site == Some(Tile::Bench) => "orun-copper-bend",
        Tile::Valve if site == Some(Tile::Sleeve) => "orun-copper-fit",
        Tile::Valve if site == Some(Tile::Valve) => "orun-copper-close",
        Tile::Valve if site == Some(Tile::ShutValve) => "orun-copper-open",
        Tile::Kiln | Tile::Sleeve | Tile::Valve if processing => match time.and_then(|(_, c)| c.fire) {
            Some(Fire::Copper) => "orun-copper-take",
            None | Some(Fire::Warm) if tile == Tile::Valve => "orun-copper-smelt",
            Some(Fire::Ceramic) => "orun-fire-take-pipe",
            Some(Fire::Coal) => "orun-fire-take-coal",
            _ if tile == Tile::Sleeve => "orun-fire-bake",
            _ => "orun-fire-char",
        },
        Tile::Press if processing => "orun-mason-run-press",
        Tile::Splitter if processing => "orun-mason-run-splitter",
        Tile::Coppice if processing => "orun-join-prune",
        Tile::ReedBed if processing => "orun-join-gather",
        Tile::Twister if processing => "orun-join-spin",
        Tile::SplitBlock | Tile::Bench if processing && time.is_some() => "orun-join-take",
        Tile::SplitBlock | Tile::Bench if processing => "orun-join-split",
        _ => placement_tool(tile),
    });
    let stock_key = match (room.bricks, room.shingles) {
        _ if tile == Tile::Valve => "orun-copper-stock",
        _ if tile == Tile::Gutter => "orun-fire-wood",
        _ if matches!(tile, Tile::Kiln | Tile::Sleeve) => "orun-fire-pottery",
        _ if tile.recipe().is_some() || matches!(tile, Tile::Post | Tile::Beam | Tile::Floor | Tile::Stair | Tile::Panel) => "orun-join-stock",
        (None, None) => "orun-mason-raw",
        (_, None) => "orun-mason-stock",
        _ => "orun-chalk-stock",
    };
    let stock = i18n.get_msg_ctx(stock_key, &i18n::fluent_args! {
        "earth" => room.fill, "logs" => room.logs,
        "reeds" => room.joinery.reeds.unwrap_or_default(), "boards" => room.joinery.boards.unwrap_or_default(),
        "cord" => room.joinery.cord.unwrap_or_default(),
        "ore" => room.joinery.ore.unwrap_or_default(),
        "blanks" => room.joinery.blanks.unwrap_or_default(),
        "elbows" => room.joinery.free_elbows(room.tank.is_some(), fixed_cistern),
        "clay" => room.joinery.clay.unwrap_or_default(), "coal" => room.joinery.coal.unwrap_or_default(),
        "gutters" => room.joinery.gutters.unwrap_or_default(), "sleeves" => room.joinery.sleeves.unwrap_or_default(),
        "can" => i32::from(room.tank.map_or(0, |t| t.can)),
        "bricks" => room.bricks.unwrap_or_default(), "tiles" => room.shingles.unwrap_or_default(),
    });
    let draft = |air: common::orun::work::loft::Air| {
        if !air.overhead { "orun-loft-head" }
        else if !air.covered { "orun-loft-shade" }
        else if !air.ready() { "orun-loft-air" }
        else if air.faces[0] && air.faces[1] { "orun-loft-west" }
        else { "orun-loft-north" }
    };
    let target = match preview {
        None => i18n.get_msg("orun-chalk-aim").to_string(),
        Some((_, Err(Outcome::NeedBoards))) if tile == Tile::Beam && crew_hint == "orun-frame-send" =>
            i18n.get_msg("orun-frame-short").to_string(),
        Some((_, Err(Outcome::HostOnly))) if workshop.is_some() => {
            i18n.get_msg(if tile == Tile::Deck || tile.saw() {
                "orun-mason-public-timber"
            } else {
                "orun-mason-outside"
            }).to_string()
        },
        Some((_, Err(Outcome::Working))) => {
            let ms = time.map_or(0, |(ms, _)| ms);
            let k = if tile.growing() { "orun-join-growing" }
                else if time.is_some_and(|(_, c)| c.burning()) { "orun-fire-burning" }
                else if time.is_some_and(|(_, c)| c.sheltered && c.mill.is_some()) { "orun-mill-turning" }
                else if time.is_some_and(|(_, c)| c.sheltered) { "orun-join-dry" }
                else { "orun-join-hand" };
            i18n.get_msg_ctx(k, &i18n::fluent_args! { "secs" => (ms + 999)/1000 }).to_string()
        },
        Some((_, Err(reason))) => i18n.get_msg(outcome(reason, false)).to_string(),
        Some((_, Ok(()))) if processing && time.is_some_and(|(ms,c)| c.warm() && ms > 0) => {
            let secs = time.map_or(0, |(ms,_)| (ms + 999) / 1000);
            i18n.get_msg_ctx("orun-fire-warm", &i18n::fluent_args! { "secs" => secs }).to_string()
        },
        Some((e, Ok(()))) => loft.map_or_else(|| {
            let p = local(e.pos.xy());
            format!("{}   {} / {} / {:+}", i18n.get_msg("orun-chalk-site"),
                p.x, p.y, e.pos.z - common::orun::SEA)
        }, |air| i18n.get_msg(draft(air)).to_string()),
    };
    let reserves = room.joinery.reserves;
    let target = if let Some(o) = order
        && let Some((ms, c)) = time
        && (assigned.is_some() || matches!(preview, Some((_, Ok(()) | Err(Outcome::OrderActive)))))
    {
        let mode = match o.mode {
            Mode::Two => "orun-order-two",
            Mode::Four => "orun-order-four",
            Mode::Finish => "orun-order-final",
        };
        let state = if !o.running && o.mode == Mode::Finish { "orun-order-ready" }
            else if o.ready == CAPACITY { "orun-order-full" }
            else if c.blocked && o.product == Product::Cord {
                loft.filter(|a| !a.ready()).map(draft).unwrap_or("orun-loft-paused")
            }
            else if c.blocked { "orun-order-vent" }
            else if o.exposed() { "orun-loft-wet" }
            else if o.running && o.shuttered { "orun-loft-slow" }
            else if o.running && c.sheltered && c.mill.is_some() { "orun-mill-turning" }
            else if o.running && c.sheltered { "orun-join-dry" }
            else if o.running { "orun-order-running" }
            else { order_supply(o.product, free, reserves) };
        let secs = (ms + 999) / 1000;
        let status = if (c.blocked || o.exposed()) && o.product == Product::Cord && o.running && secs > 0 {
            let reason = i18n.get_msg(state);
            i18n.get_msg_ctx("orun-loft-hold", &i18n::fluent_args! {
                "reason" => reason.as_ref(), "secs" => secs,
            })
        } else {
            i18n.get_msg_ctx(state, &i18n::fluent_args! { "secs" => secs })
        };
        format!("{}   {}/{}   ·   {}", i18n.get_msg(mode), o.ready, CAPACITY, status)
    } else { target };
    let controls_key = match order {
        _ if assigned.is_some() => "orun-order-browse",
        Some(o) if o.ready > 0 && free.is_some() => "orun-order-keys",
        Some(_) => "orun-order-browse",
        None if tile == Tile::Cut && preview.zip(site).is_some_and(|((e,_),old)|
            common::orun::work::Refit::first(e.pos, old).is_some()) => "orun-refit-enter",
        None if tile == Tile::Cut && site.is_some_and(|t| t != Tile::Cut) => "orun-salvage-enter",
        None => "orun-chalk-keys",
    };
    let pick = i18n.get_msg(match order.filter(|o| o.can_rush() && manage) {
        Some(o) if o.rush => "orun-order-normal",
        Some(_) => "orun-order-rush",
        None => "orun-order-pick",
    });
    let controls = i18n.get_msg_ctx(controls_key, &i18n::fluent_args! {
        "action" => pick.as_ref(), "sneak" => key(GameInput::Sneak),
        "apply" => key(GameInput::Primary), "cycle" => key(GameInput::Secondary),
        "pick" => key(GameInput::Roll), "close" => key(GameInput::Chalk),
    });
    let reply = feedback.map(|f| match f {
        Feedback::HostAway(seconds) =>
            i18n.get_msg_ctx(label(f), &i18n::fluent_args! {"seconds" => seconds}).to_string(),
        _ => i18n.get_msg(label(f)).to_string(),
    }).unwrap_or_default();
    let args = i18n::fluent_args! {
        "order" => key(GameInput::Interact), "sneak" => key(GameInput::Sneak),
        "roll" => key(GameInput::Roll)
    };
    let hint = i18n.get_msg_ctx(match tile {
        Tile::Cut if client.orun_land_registry && matches!(site, None | Some(Tile::Cut)) => "orun-land-enter",
        _ if assigned.is_some_and(|j| !client.can_dispatch(j.recall())) => "orun-crew-watch",
        _ if assigned.is_some_and(|j|j.carrying) => "orun-haul-receive",
        _ if assigned.is_some() => "orun-haul-recall",
        _ if can_send && (!manage || order.is_some_and(|o| o.mode==Mode::Finish)) => "orun-haul-send",
        _ if can_send => "orun-haul-choice",
        _ if order.is_some() && free.is_none() => "orun-order-owner",
        _ if order.is_some() && !manage => "orun-order-shared",
        _ if order.is_some_and(|o| o.mode == Mode::Finish) => "orun-order-last",
        _ if order.is_some_and(|o| !o.running) => "orun-order-cancel",
        _ if order.is_some() => "orun-order-end",
        Tile::DryingRack if offer => "orun-loft-offer",
        _ if offer => "orun-order-offer",
        Tile::Cut | Tile::Fill | Tile::Footing | Tile::Deck if dispatch.is_some() => crew_hint,
        Tile::Cut | Tile::Fill | Tile::Footing | Tile::Deck if workshop.is_some() && crew_hint == "orun-crew-no-yard" => "orun-mason-public-hint",
        Tile::Valve if site == Some(Tile::Bench) => "orun-copper-both",
        Tile::Valve if matches!(site, Some(Tile::Valve | Tile::ShutValve | Tile::Sleeve)) => "orun-copper-bypass",
        Tile::Valve => "orun-copper-guide",
        Tile::Kiln => "orun-fire-vent",
        Tile::Gutter => "orun-fire-grade",
        Tile::Sleeve => "orun-fire-pressure",
        Tile::Bench => "orun-join-feed",
        Tile::DryingRack => "orun-loft-guide",
        Tile::Coppice if processing && workshop.is_some_and(|w| w.timber
            && preview.is_some_and(|(edit, _)| w.permits(edit))) => "orun-grove-link",
        Tile::Coppice | Tile::ReedBed => "orun-join-regrow",
        Tile::SplitBlock | Tile::Twister => "orun-mason-use",
        Tile::Post | Tile::Panel => "orun-join-support",
        Tile::Stair | Tile::Floor => "orun-join-rise",
        Tile::Press | Tile::Splitter if processing => "orun-mason-batch",
        Tile::Press | Tile::Splitter => "orun-mason-use",
        Tile::Pier | Tile::Lintel => "orun-mason-support",
        Tile::Roof => "orun-mason-eaves",
        _ => crew_hint,
    }, &args);
    let site = workshop.filter(|_| room.yard.is_none_or(|y| y.job.is_none())).map(|w| {
        i18n.get_msg_ctx("orun-mason-public", &i18n::fluent_args! {
            "east" => w.east, "south" => w.south, "low" => w.level - 3, "high" => w.level + 8,
        }).to_string()
    }).or_else(|| room.yard.map(|y| {
        use common::orun::crew::Pause;
        let p = local(y.source.xy());
        let target = y.job.map_or(y.feet, |j| match j.pause {
            Some(Pause::Turn(p)) => p,
            _ => j.target,
        });
        let dst = local(target.xy());
        let cargo = dispatch.and_then(|j| j.freight);
        let frame = cargo.and_then(|f| f.beam).map(|b| local(b.xy()));
        let status = match y.job {
            Some(j) => match j.pause {
                Some(Pause::Supplies) => drawing::status(j),
                Some(Pause::Rack) => "orun-haul-wait",
                Some(Pause::Drip(_)) => "orun-haul-drip",
                Some(Pause::Turn(_)) => "orun-haul-turn",
                Some(Pause::Bearing) if frame.is_some() => "orun-frame-post",
                Some(Pause::Obstacle) if frame.is_some() => "orun-frame-path",
                Some(Pause::Obstacle) if j.freight.is_some() => "orun-haul-obstacle",
                Some(Pause::Occupied) if j.freight.is_some() => "orun-haul-occupied",
                Some(Pause::Unloaded) => "orun-crew-unloaded",
                Some(Pause::Obstacle) => "orun-crew-path",
                Some(Pause::Occupied) => "orun-crew-occupied",
                Some(Pause::Permission) => "orun-crew-permission",
                Some(Pause::StoreFull) => "orun-crew-held",
                Some(Pause::NoExit) => "orun-chalk-exit",
                Some(Pause::Bearing) => "orun-chalk-bearing",
                None if cargo.is_some_and(|f| f.trips == 0) => "orun-frame-home",
                None if j.assembly.is_some() => drawing::status(j),
                None if frame.is_some() && j.taps > 0 => "orun-frame-tap",
                None if frame.is_some() && j.carrying => "orun-frame-load",
                None if j.freight.is_some() && j.carrying => "orun-haul-back",
                None if j.freight.is_some() => "orun-haul-out",
                None if !j.carrying => "orun-crew-fetch",
                None if j.taps>0 => "orun-crew-tap",
                None => "orun-crew-carry",
            },
            None if y.grant.is_some() => "orun-crew-allowance",
            None => "orun-crew-ready",
        };
        let item = cargo.map(|f| i18n.get_msg(match f.product {
            Product::Boards => "orun-haul-boards",
            Product::Charcoal => "orun-haul-charcoal",
            Product::Sleeves => "orun-haul-pipes",
            Product::Copper => "orun-haul-blanks",
            Product::Cord => "orun-loft-cargo",
        })).unwrap_or_default();
        let args = i18n::fluent_args! {
            "x" => p.x, "y" => p.y, "east" => dst.x, "south" => dst.y,
            "item" => item.as_ref(), "level" => target.z - common::orun::SEA,
            "bx" => frame.unwrap_or(dst).x, "by" => frame.unwrap_or(dst).y,
            "loads" => i32::from(cargo.map_or(0, |f| f.trips)),
            "taps" => i32::from(y.job.map_or(0, |j|j.taps)),
            "foot" => i32::from(y.grant.is_some_and(|g|g.footing)),
            "deck" => i32::from(y.grant.is_some_and(|g|g.deck))
        };
        i18n.get_msg_ctx(status, &args).to_string()
    })).unwrap_or_default();
    let reserve = station.filter(|_| client.orun_is_host).map(|product| {
        let materials = i18n.get_msg(match product {
            Product::Boards | Product::Charcoal => "orun-order-timber-kit",
            Product::Sleeves => "orun-order-pipe-kit",
            Product::Copper => "orun-order-metal-kit",
            Product::Cord => "orun-loft-kit",
        });
        let label = if reserves.protects(product) {
            "orun-order-release"
        } else { "orun-order-protect" };
        i18n.get_msg_ctx(label, &i18n::fluent_args! {
            "sneak" => key(GameInput::Sneak), "pick" => key(GameInput::Roll),
            "kit" => materials.as_ref(),
        }).to_string()
    }).unwrap_or_default();
    let service = if tile == Tile::Bench && time.is_some_and(|(ms, c)| ms > 0 && c.mill.is_some()) {
        i18n.get_msg(if time.is_some_and(|(_, c)| c.sheltered) {
            "orun-mill-metered"
        } else { "orun-mill-bypass" }).to_string()
    } else if let Some(tank) = room.tank.filter(|_| tile == Tile::Bench) {
        let p = tank.plan.saw();
        let at = local(p.xy());
        let label = if !processing || preview.is_none_or(|(e, _)| e.pos != p) { "orun-mill-find" }
            else if !dry_saw { "orun-mill-dry" }
            else if !client.orun_is_host { "orun-order-owner" }
            else if time.is_some_and(|(ms, _)| ms == 0) { "orun-mill-idle" }
            else if tank.water == 0 { "orun-mill-empty" }
            else if time.is_some() { "orun-mill-boost" }
            else { "orun-mill-fresh" };
        i18n.get_msg_ctx(label, &i18n::fluent_args! {
            "sneak" => key(GameInput::Sneak), "apply" => key(GameInput::Primary),
            "water" => i32::from(tank.water),
            "east" => at.x, "south" => at.y, "level" => p.z - common::orun::SEA,
        }).to_string()
    } else if let Some(o) = order.filter(|o| manage && o.shutters().is_some()) {
        let label = if !o.shuttered { "orun-loft-close-key" }
            else if o.spray { "orun-loft-rain-key" }
            else { "orun-loft-open-key" };
        i18n.get_msg_ctx(label, &i18n::fluent_args! {
            "sneak" => key(GameInput::Sneak), "apply" => key(GameInput::Primary),
        }).to_string()
    } else if let Some((edit, Ok(()))) = preview
        && let Some(open) = client.board_turn_preview(edit)
    {
        i18n.get_msg(if open { "orun-turn-open" } else { "orun-turn-shut" }).to_string()
    } else if let Some((edit, Ok(()))) = preview
        && let Some((before, after)) = client.eave_preview(edit)
    {
        i18n.get_msg_ctx("orun-eave-preview", &i18n::fluent_args! {
            "before" => i32::from(before), "after" => i32::from(after),
        }).to_string()
    } else if let Some((edit, Ok(()))) = preview
        && let Some((pos, wet)) = client.drip_preview(edit)
    {
        let at = local(pos.xy());
        i18n.get_msg_ctx(if wet { "orun-eave-drop" } else { "orun-eave-divert" },
            &i18n::fluent_args! { "east" => at.x, "south" => at.y }).to_string()
    } else { String::new() };
    let service_y = if reserve.is_empty() {120.} else {142.};
    let site_y = service_y + if service.is_empty() {0.} else {22.};
    let end = site_y + if site.is_empty() {3.} else {25.};
    let h = end + if reply.is_empty() { 0. } else { 22. };
    Rectangle::fill([452., h]).rgba(0.96, 0.92, 0.81, 0.98)
        .mid_top_with_margin_on(ui.window, 24.).set(ids.orchard_paper, ui);
    Rectangle::fill([5., h]).color(accent).top_left_of(ids.orchard_paper)
        .graphics_for(ids.orchard_paper).set(ids.orchard_tab, ui);
    for (id, line, y, size, color) in [
        (ids.orchard_stock, tool.as_ref(), 7., 16, ink),
        (ids.orchard_route, stock.as_ref(), 31., 14, ink),
        (ids.orchard_water, &target, 53., 14, accent),
        (ids.orchard_prompt, controls.as_ref(), 76., 13, ink),
        (ids.pump_action, hint.as_ref(), 98., 14, ink),
        (ids.work_reserve, &reserve, 120., 13, ink),
        (ids.work_service, &service, service_y, 13, ink),
        (ids.pump_reading, &site, site_y, 14, Color::Rgba(0.03,0.38,0.33,1.)),
        (ids.orchard_feedback, &reply, end - 3., 13, ink),
    ] {
        Text::new(line).font_id(fonts.cyri.conrod_id).font_size(fonts.cyri.scale(size))
            .color(color).top_left_with_margins_on(ids.orchard_paper, y, 16.)
            .graphics_for(ids.orchard_paper).set(id, ui);
    }
}

pub(super) fn voyage_card(
    ui: &mut UiCell<'_>, ids: &super::Ids, fonts: &super::Fonts, i18n: &i18n::Localization,
    card: client::orun::VoyageCard, key: impl Fn(super::GameInput) -> String,
) {
    use super::GameInput;
    let args = i18n::fluent_args! {
        "key" => key(GameInput::Interact), "sneak" => key(GameInput::Sneak),
        "chalk" => key(GameInput::Chalk), "pick" => key(GameInput::Primary),
        "stamp" => card.stamp.as_str(), "roll" => key(GameInput::Roll),
        "length" => i32::from(card.span.length), "rise" => i32::from(card.span.rise), "legs" => card.span.legs,
        "boards" => card.span.boards, "earth" => card.span.soil, "available" => card.span.available,
        "seconds" => card.seconds, "next" => card.next, "flow" => card.flow, "trail" => card.trail,
        "relay" => card.relay,
        "packed" => card.packed as i32, "total" => card.total as i32, "soil" => card.soil,
        "east" => card.east, "north" => card.north, "beat" => card.beat
    };
    let ink = Color::Rgba(0.12, 0.20, 0.22, 1.);
    let jade = Color::Rgba(0.02, 0.38, 0.33, 1.);
    let rust = Color::Rgba(0.64, 0.19, 0.08, 1.);
    let leaf = ids.orchard_paper;
    let title = card.title;
    Rectangle::fill([460., 140.]).rgba(0.96, 0.92, 0.81, 0.96)
        .mid_top_with_margin_on(ui.window, 24.).set(leaf, ui);
    Rectangle::fill([5., 140.]).color(if card.warning { rust } else { jade })
        .top_left_with_margins_on(leaf, 0., 0.).graphics_for(leaf).set(ids.pump_rim, ui);
    for (id, name, y, size, colour) in [
        (ids.orchard_stock, title, 9., 17, jade),
        (ids.orchard_route, card.clock, 37., 14, if card.warning { rust } else { ink }),
        (ids.orchard_water, card.route, 60., 14, ink),
        (ids.orchard_prompt, card.hint, 85., 15, rust),
        (ids.orchard_feedback, card.notes, 112., 13, ink),
    ] {
        let text = i18n.get_msg_ctx(name, &args);
        Text::new(&text).font_id(fonts.cyri.conrod_id).font_size(fonts.cyri.scale(size))
            .color(colour).top_left_with_margins_on(leaf, y, 17.).graphics_for(leaf).set(id, ui);
    }
}

pub(super) fn mist_card(
    ui: &mut UiCell<'_>,
    ids: &super::Ids,
    fonts: &super::Fonts,
    lang: &i18n::Localization,
    card: client::orun::MistCard,
    feedback: Option<Feedback>,
    key: impl Fn(super::GameInput) -> String,
) {
    use common_net::msg::orun::mist::{FINISH, Site};
    let f = card.family;
    let l = f.lane;
    let paper = ids.orchard_paper;
    let ink = Color::Rgba(0.11, 0.20, 0.22, 1.);
    let sea = Color::Rgba(0.04, 0.38, 0.35, 1.);
    let rust = Color::Rgba(0.62, 0.24, 0.10, 1.);
    Rectangle::fill([456., 161.])
        .rgba(0.96, 0.92, 0.81, 0.98)
        .mid_top_with_margin_on(ui.window, 24.)
        .set(paper, ui);
    let Some(rect) = ui.rect_of(paper) else {
        return;
    };
    let [x, y] = rect.xy();
    let mut pads = Shapes::new();
    let mut toes = Shapes::new();
    for (i, seen) in [l.pool, l.saddle].into_iter().enumerate() {
        let at = [x - 187. + i as f64 * 32., y + 56.];
        let stamp = if seen { &mut pads } else { &mut toes };
        disc(stamp, at, 6.);
        for a in [0.84, 1.57, 2.30] {
            disc(stamp, offset(at, 10., a), 2.8);
        }
    }
    for (id, c, marks) in [
        (ids.pump_face, sea, pads),
        (ids.pump_rim, Color::Rgba(0.72, 0.66, 0.53, 1.), toes),
    ] {
        if !marks.is_empty() {
            Triangles::single_color(c, marks)
                .with_bounding_rect(rect)
                .graphics_for(paper)
                .set(id, ui);
        }
    }
    let title = match card.site {
        Site::Pool => "orun-mist-c",
        Site::Saddle => "orun-mist-e",
        Site::Lamp => "orun-mist-f",
    };
    let args = i18n::fluent_args! {
        "key" => key(super::GameInput::Interact), "sneak" => key(super::GameInput::Sneak),
        "pods" => i32::from(f.pods), "seconds" => i32::from(FINISH.saturating_sub(l.leg).div_ceil(30)),
    };
    let prompt = match feedback {
        Some(status) if !matches!(status, Feedback::Declined | Feedback::Result(_)) => {
            label(status)
        },
        _ => card.hint,
    };
    let state = if l.ripe {
        "orun-mist-crop"
    } else if l.running(f.night) {
        "orun-mist-trip"
    } else if f.night {
        "orun-mist-night"
    } else {
        "orun-mist-day"
    };
    for (id, k, top, size, c) in [
        (ids.orchard_stock, title, 13., 17, ink),
        (ids.orchard_route, state, 49., 14, ink),
        (
            ids.orchard_prompt,
            prompt,
            82.,
            15,
            if card.action.is_some() { sea } else { rust },
        ),
        (ids.orchard_feedback, card.lead, 121., 14, ink),
    ] {
        let text = lang.get_msg_ctx(k, &args);
        Text::new(&text)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(size))
            .color(c)
            .mid_top_with_margin_on(paper, top)
            .graphics_for(paper)
            .set(id, ui);
    }
}

pub(super) fn survey_card(
    ui: &mut UiCell<'_>, ids: &super::Ids, fonts: &super::Fonts, i18n: &i18n::Localization,
    card: client::orun::SpringCard, feedback: Option<Feedback>, key: impl Fn(super::GameInput) -> String,
) {
    use common_net::msg::orun::spring::{Find::*, Glass, FINISH, SWIM};
    let f = card.family;
    let s = f.survey;
    let title = match card.place {
        Listen(_) => "orun-spring-sigh",
        Wake => "orun-spring-moon",
        Polish | Align => "orun-spring-pale",
        Chart => "orun-spring-source",
    };
    let clue = if s.charted { "orun-spring-kept" }
        else if s.clues() > 0 { "orun-spring-bank" }
        else if s.glass == Glass::Clear { "orun-spring-ring" }
        else if f.night { "orun-spring-shore" }
        else { "orun-spring-start" };
    let args = i18n::fluent_args! {
        "key" => key(super::GameInput::Interact), "pods" => i32::from(f.pods),
        "steps" => i32::from(s.stops), "leads" => i32::from(s.clues()),
        "seconds" => i32::from((SWIM+1-s.swim).div_ceil(30))
    };
    let prompt = match feedback {
        Some(Feedback::Declined) => card.hint,
        Some(status) if !matches!(status, Feedback::Result(_)) => label(status),
        _ => card.hint,
    };
    let ink = Color::Rgba(0.12, 0.20, 0.22, 1.);
    let jade = Color::Rgba(0.05, 0.43, 0.38, 1.);
    let clay = Color::Rgba(0.60, 0.27, 0.12, 1.);
    let paper = ids.orchard_paper;
    Rectangle::fill([450., 174.]).rgba(0.96, 0.92, 0.81, 0.98)
        .mid_top_with_margin_on(ui.window, 24.).set(paper, ui);
    let Some(rect) = ui.rect_of(paper) else { return };
    let [x,y] = rect.xy();
    let mut rims = Shapes::new();
    let mut marks = Shapes::new();
    let mut gleam = Shapes::new();
    // The same three seals are shown at every station, in guide order.
    for (i, earned) in [s.stops == FINISH, s.swim > SWIM, s.glass == Glass::Aligned].into_iter().enumerate() {
        let p = [x + (i as f64 - 1.) * 35., y+39.];
        disc(&mut rims, p, 11.);
        if earned { disc(&mut marks, p, 9.); }
        needle(&mut gleam, p, 7., [0.5, 1.57, 2.6][i]);
    }
    for (id, color, shapes) in [(ids.pump_face, ink, rims), (ids.pump_hand, jade, marks),
        (ids.pump_rim, Color::Rgba(1., 0.86, 0.5, 1.), gleam)] {
        if !shapes.is_empty() {
            Triangles::single_color(color, shapes).with_bounding_rect(rect).graphics_for(paper).set(id, ui);
        }
    }
    for (id, label, top, size, color) in [
        (ids.orchard_stock, title, 10., 17, ink),
        (ids.orchard_route, "orun-spring-readings", 66., 14, ink),
        (ids.orchard_water, clue, 90., 14, ink),
        (ids.orchard_prompt, prompt, 117., 15, if card.action.is_some() { jade } else { clay }),
        (ids.orchard_feedback, "orun-spring-choice", 146., 13, ink),
    ] {
        let text = i18n.get_msg_ctx(label, &args);
        Text::new(&text).font_id(fonts.cyri.conrod_id).font_size(fonts.cyri.scale(size))
            .color(color).mid_top_with_margin_on(paper, top).graphics_for(paper).set(id, ui);
    }
}

pub(super) fn terrace_card(
    ui: &mut UiCell<'_>,
    ids: &super::Ids,
    fonts: &super::Fonts,
    i18n: &i18n::Localization,
    card: client::orun::TerraceCard,
    feedback: Option<Feedback>,
    key: impl Fn(super::GameInput) -> String,
) {
    use super::GameInput;
    use client::orun::{
        pollen::Seed,
        terrace::{ANKLE, HOLES, Spot},
    };
    let plot = card.family.plot;
    let t = plot.terrace;
    let (title, line, note, count, filled) = match card.spot {
        Spot::Track(_) => (
            "orun-terrace-root",
            "orun-terrace-track",
            "orun-terrace-trail",
            HOLES,
            t.holes,
        ),
        Spot::Screen => (
            "orun-screen-title",
            "orun-screen-marks",
            if plot.screen.paired() { "orun-screen-woven" }
            else if plot.screen.sun.is_some() && plot.screen.bell == plot.screen.sun {
                "orun-screen-repeat"
            } else { "orun-screen-pair" },
            2,
            u8::from(plot.screen.sun.is_some()) + u8::from(plot.screen.bell.is_some()),
        ),
        Spot::Hood => (
            "orun-terrace-hood",
            if t.shade {
                "orun-terrace-closed"
            } else {
                "orun-terrace-open"
            },
            "orun-terrace-light",
            2,
            card.rows as u8,
        ),
        Spot::Basin => (
            "orun-terrace-bead",
            "orun-terrace-ankle",
            if card.cistern.is_some() { "orun-terrace-bay" } else { "orun-terrace-rate" },
            ANKLE,
            t.beads,
        ),
    };
    let name = |id| i18n.get_msg(id).to_string();
    let args = i18n::fluent_args! {
        "key" => key(GameInput::Interact), "sneak" => key(GameInput::Sneak),
        "sun" => name(plot.screen.sun.map_or("orun-pollen-none", Seed::name)),
        "bell" => name(plot.screen.bell.map_or("orun-pollen-none", Seed::name)),
        "seed" => name(plot.seed.map_or("orun-pollen-none", Seed::name)),
        "crop" => name(plot.crop.map_or("orun-pollen-none", |(s, _)| s.name())),
        "holes" => i32::from(t.holes), "plants" => i32::from(t.plants),
        "rows" => i32::from(card.rows), "pods" => i32::from(card.family.pods),
        "seconds" => i32::from(if card.rows > 0 {card.dry_in} else {0}),
        "tank" => i32::from(card.cistern.unwrap_or_default()),
        "beads" => i32::from(t.beads), "mist" => i32::from(t.mist)
    };
    let text = |id| i18n.get_msg_ctx(id, &args).to_string();
    let prompt = text(match feedback {
        Some(Feedback::Declined) => "orun-terrace-retry",
        Some(f) if !matches!(f, Feedback::Result(_)) => label(f),
        _ => card.hint,
    });
    let ink = Color::Rgba(0.12, 0.20, 0.22, 1.);
    let jade = Color::Rgba(0.05, 0.43, 0.38, 1.);
    let clay = Color::Rgba(0.60, 0.27, 0.12, 1.);
    let anchor = ids.orchard_paper;
    Rectangle::fill([450., 180.])
        .rgba(0.96, 0.92, 0.81, 0.98)
        .mid_top_with_margin_on(ui.window, 24.)
        .set(anchor, ui);
    let Some(rect) = ui.rect_of(anchor) else {
        return;
    };
    let [x, y] = rect.xy();
    let mut cups = Shapes::new();
    let mut stock = Shapes::new();
    let mut gleam = Shapes::new();
    for slot in 0..count {
        let px = x + 16. * (f64::from(slot) * 2. - f64::from(count - 1));
        let py = y + 42.;
        disc(&mut cups, [px, py], 9.);
        if match card.spot {
            Spot::Screen if slot == 0 => plot.screen.sun.is_some(),
            Spot::Screen => plot.screen.bell.is_some(),
            _ => slot < filled,
        } {
            disc(&mut stock, [px, py], 7.);
            let planted = matches!(card.spot, Spot::Track(_)) && slot < t.plants;
            disc(
                &mut gleam,
                [px - 2., py + 2.],
                if planted { 4. } else { 1.8 },
            );
        }
    }
    for (id, color, shapes) in [
        (ids.pump_face, ink, cups),
        (ids.pump_hand, jade, stock),
        (ids.pump_rim, Color::Rgba(1., 0.86, 0.5, 1.), gleam),
    ] {
        if !shapes.is_empty() {
            Triangles::single_color(color, shapes)
                .with_bounding_rect(rect)
                .graphics_for(anchor)
                .set(id, ui);
        }
    }
    for (id, s, y, size, colour) in [
        (ids.orchard_stock, text(title), 11., 17, ink),
        (ids.orchard_route, text(line), 64., 14, ink),
        (ids.orchard_water, text("orun-terrace-stock"), 89., 14, ink),
        (
            ids.orchard_prompt,
            prompt,
            118.,
            15,
            if card.action.is_some() { jade } else { clay },
        ),
        (ids.orchard_feedback, text(note), 149., 13, ink),
    ] {
        Text::new(&s)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(size))
            .color(colour)
            .mid_top_with_margin_on(anchor, y)
            .graphics_for(anchor)
            .set(id, ui);
    }
}

pub(super) fn flower_card(
    ui: &mut UiCell<'_>, ids: &super::Ids, fonts: &super::Fonts, i18n: &i18n::Localization,
    card: client::orun::FlowerCard, feedback: Option<Feedback>, key: impl Fn(super::GameInput) -> String,
) {
    use super::GameInput;
    use client::orun::pollen::{Bloom, Seed};
    let p = card.family.plot;
    let name = |id| i18n.get_msg(id).to_string();
    let args = i18n::fluent_args! {
        "key" => key(GameInput::Interact), "sneak" => key(GameInput::Sneak),
        "bed" => name(card.station.name()),
        "pollen" => name(p.last.map_or("orun-pollen-none", Bloom::name)),
        "to" => name(p.flight.map_or("orun-pollen-none", |(b, _)| b.name())),
        "seed" => name(p.seed.map_or("orun-pollen-none", Seed::name)),
        "crop" => name(p.crop.map_or("orun-pollen-none", |(s, _)| s.name())),
        "count" => i32::from(p.crop.map_or(0, |(_, n)| n)),
        "rows" => i32::from(card.rows),
        "need" => i32::from(p.cross().map_or(0, Seed::rows)),
        "result" => name(p.cross().map_or("orun-pollen-none", Seed::name))
    };
    let text = |id| i18n.get_msg_ctx(id, &args).to_string();
    let prompt = text(match feedback {
        Some(Feedback::Declined) if card.opening >= 1. => card.hint,
        Some(Feedback::Declined) => "orun-pollen-retry",
        Some(f) if !matches!(f, Feedback::Result(_)) => label(f),
        _ => card.hint,
    });
    let ink = Color::Rgba(0.12, 0.20, 0.22, 1.);
    let jade = Color::Rgba(0.05, 0.43, 0.38, 1.);
    let clay = Color::Rgba(0.60, 0.27, 0.12, 1.);
    let anchor = ids.orchard_paper;
    Rectangle::fill([448., 161.]).rgba(0.96, 0.92, 0.81, 0.98)
        .mid_top_with_margin_on(ui.window, 24.).set(anchor, ui);
    let Some(rect) = ui.rect_of(anchor) else { return };
    let [x, y] = rect.xy();
    let mut petals = Shapes::new();
    let spread = 6. + 4. * f64::from(card.opening);
    for (dx, spin) in [(-172., 0.), (172., 0.5)] {
        for i in 0..5 {
            let angle = (i as f64 + spin) * TAU / 5.;
            disc(&mut petals, [x + dx + spread * angle.cos(), y + 57. + spread * angle.sin()], 4.5);
        }
        if card.opening >= 1. {
            disc(&mut petals, [x + dx, y + 57.], 4.);
        }
    }
    let dye = match card.station {
        Bloom::Sun => Color::Rgba(0.87, 0.46, 0.11, 1.),
        Bloom::Bell => jade,
        Bloom::Wild => Color::Rgba(0.50, 0.31, 0.61, 1.),
    };
    Triangles::single_color(dye, petals).with_bounding_rect(rect)
        .graphics_for(anchor).set(ids.pump_rim, ui);
    let note = match p.crop {
        _ if p.detour && p.last == Some(Bloom::Wild) => "orun-screen-dusted",
        _ if p.detour => "orun-screen-divert",
        _ if p.flight.is_none() && p.tempted(card.station, card.rows) => "orun-screen-tempt",
        _ if p.screen.paired() && p.seed.is_some() => "orun-screen-woven",
        _ if p.screen.sun.is_some() != p.screen.bell.is_some() && p.seed.is_some() => "orun-screen-other",
        None if p.seed.is_some() && p.terrace.holes > 0 => "orun-terrace-sow",
        Some((kind, 2)) if p.seed == Some(kind) && p.terrace.plants > 0
            && p.terrace.plants < p.terrace.holes => "orun-terrace-sow",
        Some(_) => "orun-pollen-crop",
        None if p.seed.is_some() && card.family.pods > 0 => "orun-terrace-south",
        None if p.last == Some(Bloom::Wild) => "orun-pollen-via",
        None => "orun-pollen-path",
    };
    for (id, s, y, size, colour) in [
        (ids.orchard_stock, text("orun-pollen-title"), 12., 17, ink),
        (ids.orchard_route, text("orun-pollen-wing"), 43., 14, ink),
        (ids.orchard_water, text("orun-pollen-bed"), 69., 14, ink),
        (ids.orchard_prompt, prompt, 99., 15, if card.task.is_some() { jade } else { clay }),
        (ids.orchard_feedback, text(note), 129., 13, ink),
    ] {
        Text::new(&s).font_id(fonts.cyri.conrod_id).font_size(fonts.cyri.scale(size))
            .color(colour).mid_top_with_margin_on(anchor, y).graphics_for(anchor).set(id, ui);
    }
}

pub(super) fn nest_card(
    ui: &mut UiCell<'_>, ids: &super::Ids, fonts: &super::Fonts, i18n: &i18n::Localization,
    card: client::orun::NurseryCard, slide: [f64; 2], pulse: f64, feedback: Option<Feedback>,
    key: impl Fn(super::GameInput) -> String,
) {
    use super::GameInput;
    use client::orun::nursery::{DURATION, MEAL, PANTRY};
    let f = card.family;
    let args = i18n::fluent_args! {
        "key" => key(GameInput::Interact), "pick" => key(GameInput::Primary),
        "mist" => key(GameInput::Secondary), "sneak" => key(GameInput::Sneak),
        "yield" => i32::from(card.yield_pods),
        "extra" => i32::from(f.plot.terrace.plants.saturating_sub(1)),
        "pods" => i32::from(f.pods), "max" => i32::from(PANTRY), "cost" => i32::from(MEAL),
        "time" => DURATION as i32, "hatch" => i32::from(f.seconds),
        "haul" => i32::from(f.child.map_or(0, |y| y.pouch)),
        "beads" => i32::from(f.plot.terrace.beads.saturating_sub(
            u8::from(f.child.is_some_and(|y| y.relay.carried())))),
        "morning" => f.child.map_or(0, |y| y.relay.rows) as i32,
        "seconds" => i32::from(f.child.map_or(0, |y|
            common_net::msg::orun::firstlight::HOME.saturating_sub(y.relay.leg).div_ceil(30))),
        "trips" => f.child.map_or(0, |y| y.deliveries) as i32
    };
    let text = |name| i18n.get_msg_ctx(name, &args).to_string();
    let title = text(if card.garden { "orun-nest-garden" } else { "orun-nest-title" });
    let line = text(if card.garden && f.lane.matched() && f.egg.is_none() { "orun-mist-garden" }
        else if card.garden { "orun-nest-habitat" }
        else if f.egg.is_some() { "orun-nest-timer" }
        else if f.child.is_some_and(|y| !y.taught) { "orun-light-innate" }
        else if f.child.is_some() { "orun-nest-genome" }
        else { "orun-nest-forecast" });
    let status = text(if card.trays { "orun-nest-keys" }
        else if f.child.is_some() && !card.garden { "orun-nest-stats" }
        else { "orun-nest-parents" });
    let prompt = text(match feedback {
        Some(f) if !matches!(f, Feedback::Result(_)) => label(f),
        _ => card.hint,
    });
    let notes = text(if matches!(card.action, Some(client::orun::nursery::Care::Pair(_))) { "orun-light-cost" }
        else if card.harvest { "orun-nest-reap" }
        else if let Some(note) = card.morning { note }
        else if card.trays { "orun-light-cost" }
        else if f.lane.ripe && f.pods < PANTRY { "orun-mist-ready" }
        else if !card.garden && f.lane.covered && f.pods < MEAL { "orun-mist-next" }
        else if !card.garden && f.keeper.is_none() && !f.lane.covered && f.lane.matched() { "orun-mist-garden" }
        else if !f.lane.matched() && (f.lane.pool || f.lane.saddle) {
            if f.lane.pool { "orun-mist-pass" } else { "orun-mist-reed" }
        }
        else if !card.garden && f.keeper.is_none() && !f.shaded { "orun-mist-trail" }
        else if card.garden && !f.shaded && f.survey.charted && f.pods > 0 { "orun-spring-option" }
        else if card.garden && !f.shaded && !f.survey.charted { "orun-spring-begin" }
        else if card.garden && !f.lane.matched() { "orun-mist-trail" }
        else if card.garden { "orun-nest-map" }
        else if f.pods >= PANTRY - 2 && f.plot.terrace.holes == 0 { "orun-terrace-find" }
        else if f.pods >= PANTRY - 2 { "orun-nest-full" }
        else if f.plot.terrace.beads >= client::orun::terrace::PER_ROW { "orun-terrace-return" }
        else if f.plot.terrace.plants > 1 { "orun-terrace-yield" }
        else if f.plot.terrace.holes == 0 && f.pods > 1 { "orun-terrace-find" }
        else if let Some((seed, _)) = f.plot.crop {
            match seed {
                client::orun::pollen::Seed::Honey => "orun-pollen-honey-grow",
                client::orun::pollen::Seed::Marsh => "orun-pollen-marsh-grow",
            }
        } else { "orun-nest-grow" });
    let ink = Color::Rgba(0.12, 0.20, 0.22, 1.);
    let jade = Color::Rgba(0.05, 0.43, 0.38, 1.);
    let clay = Color::Rgba(0.60, 0.27, 0.12, 1.);
    let anchor = ids.orchard_paper;
    Rectangle::fill([426., 202.]).rgba(0.96, 0.92, 0.81, 0.98)
        .mid_top_with_margin_on(ui.window, 24.).set(anchor, ui);
    let Some(rect) = ui.rect_of(anchor) else { return };
    let [x, y] = rect.xy();
    let mut rims = Shapes::new();
    let mut faces = Shapes::new();
    let mut day = Shapes::new();
    let mut night = Shapes::new();
    let mut etching = Shapes::new();
    let mut enamel = Shapes::new();
    let locked = f.egg.is_some() || f.child.is_some();
    for (i, dx) in [-121., 0., 121.].into_iter().enumerate() {
        let p = [x + dx, y + 43.];
        disc(&mut rims, p, 21.);
        disc(&mut faces, p, 18.);
        if i == 1 && let Some(y) = f.child && y.relay.active() {
            let fraction = f64::from(y.relay.leg) / f64::from(common_net::msg::orun::firstlight::HOME);
            disc(&mut day, p, 15.);
            disc(&mut etching, p, 10.);
            needle(&mut enamel, p, 14., TAU * (0.25 - fraction));
            if y.relay.carried() { disc(&mut enamel, p, 5.); }
        } else if i == 1 && f.egg.is_some() {
            disc(&mut day, p, 14.);
            needle(&mut etching, p, 14., TAU * (0.25 + f.seconds as f64 / DURATION as f64));
        } else if i == 1 && f.child.is_none() {
            // Preview both inherited coats, never the server's roll.
            if card.trays {
                for j in 0..6 {
                    let h = y + 33. + 4. * j as f64;
                    let w = 12. - (h - p[1]).abs() * 0.6;
                    let dye = if j < 3 { &mut day } else { &mut night };
                    dye.push(Triangle([[x - w, h], [x + w, h], [x - w, h + 2.]]));
                }
            }
        } else {
            let t = if locked || card.garden { 1. } else { slide[i / 2] };
            let shift = (1. - t).powi(2);
            let a = p[0] + dx.signum() * 28. * shift;
            let b = p[1] + (1. - shift) * 1.5;
            let purple = i == 2 || (i == 1 && f.child.is_some_and(|c| c.birth.look.palette == 2));
            let dye = if purple { &mut night } else { &mut day };
            disc(dye, [a, b], 10.);
            for side in [-1., 1.] {
                dye.push(Triangle([[a + side * 4., b + 5.], [a + side * 15., b + 11.],
                    [a + side * 10., b - 2.]]));
                disc(&mut etching, [a + side * 4., b + 1.], 1.75);
            }
            disc(&mut enamel, [a, b - 6.], 4.5);
            if card.trays && i != 1 && t == 1. {
                for j in 0..7 {
                    let phase = (pulse * 0.52 + j as f64 / 7.).fract();
                    disc(dye, [x + dx.signum() * (94. - phase * 68.), p[1]], 2. - phase);
                }
            }
        }
    }
    for (id, color, shapes) in [
        (ids.pump_dials, clay, rims),
        (ids.pump_face, Color::Rgba(1., 0.98, 0.90, 1.), faces),
        (ids.pump_rim, jade, day),
        (ids.pump_hand, Color::Rgba(0.39, 0.27, 0.61, 1.), night),
        (ids.orchard_fill, ink, etching),
        (ids.orchard_tick, Color::Rgba(0.99, 0.80, 0.42, 1.), enamel),
    ] {
        if !shapes.is_empty() {
            Triangles::single_color(color, shapes).with_bounding_rect(rect)
                .graphics_for(anchor).set(id, ui);
        }
    }
    for (id, s, y, size, colour) in [
        (ids.orchard_stock, title, 9., 16, ink),
        (ids.orchard_route, status, 84., 14, ink),
        (ids.orchard_water, line, 111., 14, ink),
        (ids.orchard_prompt, prompt, 138., 15, if card.action.is_some() { jade } else { clay }),
        (ids.orchard_feedback, notes, 171., 13, ink),
    ] {
        Text::new(&s).font_id(fonts.cyri.conrod_id).font_size(fonts.cyri.scale(size))
            .color(colour).mid_top_with_margin_on(anchor, y)
            .graphics_for(anchor).set(id, ui);
    }
}

pub(super) fn tank_card(
    ui: &mut UiCell<'_>,
    ids: &super::Ids,
    fonts: &super::Fonts,
    i18n: &i18n::Localization,
    client: &client::Client,
    room: common::orun::Snapshot,
    aim: Option<common::orun::tank::Plan>,
    clearance: Option<&client::orun::service::Clearance>,
    key: impl Fn(super::GameInput) -> String,
) {
    use super::GameInput;
    use common::orun::{
        local,
        tank::{Line, Tank, BEARING},
    };
    let t = room.tank;
    let plan = t.map(|t| t.plan).or(aim);
    let preview = if t.is_some() {
        None
    } else {
        aim.map(|p| client.tank_preview(p))
    };
    let pos = plan.map(|p| local(p.outlet.xy())).unwrap_or_default();
    let line = t.map_or(Line::Detached, |t| t.line);
    let (sections, open) = match line {
        Line::Joined { sections, open, .. } => (sections, open),
        _ => (0, 0),
    };
    let braced = t.map_or_else(|| plan.is_some_and(|p| client.tank_braced(p)), |t| t.braced);
    let args = i18n::fluent_args! {
        "apply" => key(GameInput::Primary), "cycle" => key(GameInput::Secondary),
        "turn" => key(GameInput::Roll), "use" => key(GameInput::Interact), "sneak" => key(GameInput::Sneak),
        "soil" => room.fill, "logs" => room.logs, "east" => pos.x, "south" => pos.y,
        "head" => plan.map_or(0, |p|p.head()), "rows" => i32::from(t.map_or_else(|| plan.map_or(0, |p| p.rows()), Tank::rows)),
        "free" => room.joinery.free_elbows(t.is_some(), client.dewgullet().is_some_and(|d|d.cistern.is_some())),
        "sections" => sections, "open" => open, "fired" => t.map_or(0, |t| t.fired) as i64,
        "load" => i32::from(t.map_or(if braced { 1 } else { 2 }, Tank::load)),
        "limit" => if braced { 4 } else { 3 },
        "water" => i32::from(t.map_or(0, |t|t.water)), "can" => i32::from(t.map_or(0, |t|t.can)),
        "used" => t.map_or(0, |t|t.used) as i64, "spill" => t.map_or(0, |t|t.spill) as i64,
        "drained" => t.map_or(0, |t|t.drained) as i64,
        "milled" => t.map_or(0, |t|t.milled) as i64,
    };
    let msg = |s| i18n.get_msg_ctx(s, &args).to_string();
    let error = preview.and_then(Result::err);
    let title = msg(if t.is_some() {
        "orun-tank-level"
    } else {
        "orun-tank-bill"
    });
    let port = msg(match plan {
        None => "orun-chalk-aim",
        Some(p) if p.connected() => "orun-tank-connected",
        _ => match line {
            Line::Joined { open: 0, .. } => "orun-tank-sealed",
            Line::Joined { .. } => "orun-tank-open",
            Line::Shut => "orun-copper-shut",
            Line::Gap => "orun-tank-gap",
            Line::Uphill => "orun-tank-uphill",
            Line::Detached => "orun-tank-socket",
        },
    });
    let support = msg(if t.is_some_and(|t| t.load() >= BEARING) {
        "orun-tank-creak"
    } else if t.is_some() {
        "orun-tank-meter"
    } else {
        "orun-tank-bearing"
    });
    let read_only = !client.orun_is_host && plan.is_some_and(|p|
        !client.orun_workshops.iter().copied().any(|w| p.permitted(w)));
    let hint = msg(if read_only {
        "orun-tank-survey"
    } else if t.is_none() {
        "orun-tank-place"
    } else if client.at_pool() {
        "orun-tank-spring"
    } else {
        "orun-tank-service"
    });
    let detail = msg(if read_only || t.is_none() {
        "orun-tank-legend"
    } else {
        "orun-tank-salvage"
    });
    let reply = if read_only && t.is_none() {
        msg("orun-tank-stock")
    } else if let Some(reason) = error {
        msg(outcome(reason, false))
    } else if let Some(f) = client.orun_feedback() {
        match f {
            Feedback::HostAway(seconds) => i18n
                .get_msg_ctx(label(f), &i18n::fluent_args! {"seconds"=>seconds})
                .to_string(),
            _ => msg(label(f)),
        }
    } else if t.is_some() {
        msg("orun-tank-totals")
    } else {
        msg("orun-tank-stock")
    };
    let ink = Color::Rgba(0.12, 0.20, 0.22, 1.);
    let accent = if error.is_some() || t.is_some_and(|t| t.load() >= BEARING) {
        Color::Rgba(0.62, 0.21, 0.12, 1.)
    } else {
        Color::Rgba(0.03, 0.38, 0.33, 1.)
    };
    let wheel = plan.filter(|p| p.valid() && t.is_none() && room.joinery.cord.is_some()).map(|p| {
        use client::orun::drawing::Ink;
        let at = local(p.saw().xy());
        let label = match client.mill_seat(p) {
            Ink::Ready => "orun-mill-aligned",
            Ink::Blocked => "orun-mill-blocked",
            _ => "orun-mill-find",
        };
        i18n.get_msg_ctx(label, &i18n::fluent_args! {
            "east" => at.x, "south" => at.y, "level" => p.saw().z - common::orun::SEA,
        }).to_string()
    }).or_else(|| t.map(|tank| {
        let gauge = tank.rain;
        let now = client.orun_pulse().map_or(0, |p| p.ms);
        let label = if gauge.surface.rate > 0 {
            if tank.water == tank.limit() || tank.water + tank.can == common::orun::tank::CAPACITY {
                "orun-eave-full"
            } else {
                "orun-eave-wet"
            }
        } else if gauge.surface.tiles + gauge.surface.panels > 0 {
            "orun-eave-dry"
        } else {
            "orun-eave-hint"
        };
        i18n.get_msg_ctx(label, &i18n::fluent_args! {
            "tiles" => i32::from(gauge.surface.tiles), "reed" => i32::from(gauge.surface.panels),
            "seconds" => gauge.seconds_left(now).unwrap_or_default() as i32,
            "caught" => gauge.caught as i64,
        }).to_string()
    }));
    let wheel_y = if clearance.is_some() { 180. } else { 155. };
    let height = wheel_y + if wheel.is_some() { 24. } else { 0. };
    Rectangle::fill([496., height])
        .rgba(0.96, 0.92, 0.81, 0.98)
        .mid_top_with_margin_on(ui.window, 24.)
        .set(ids.orchard_paper, ui);
    Rectangle::fill([5., height])
        .color(accent)
        .top_left_of(ids.orchard_paper)
        .graphics_for(ids.orchard_paper)
        .set(ids.orchard_tab, ui);
    for (id, line, y, size, color) in [
        (ids.orchard_stock, title, 7., 16, ink),
        (ids.orchard_route, port, 33., 14, ink),
        (ids.orchard_water, support, 56., 14, accent),
        (ids.orchard_prompt, hint, 81., 14, ink),
        (ids.pump_action, detail, 104., 13, ink),
        (ids.orchard_feedback, reply, 130., 13, accent),
    ] {
        Text::new(&line)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(size))
            .color(color)
            .top_left_with_margins_on(ids.orchard_paper, y, 16.)
            .graphics_for(ids.orchard_paper)
            .set(id, ui);
    }
    if let Some(line) = wheel {
        Text::new(&line).font_id(fonts.cyri.conrod_id).font_size(fonts.cyri.scale(13))
            .color(ink).top_left_with_margins_on(ids.orchard_paper, wheel_y, 16.)
            .graphics_for(ids.orchard_paper).set(ids.work_service, ui);
    }
    if let Some(view) = clearance {
        let key = if t.is_some() { "orun-tank-restore" } else { "orun-tank-obstruct" };
        let line = i18n.get_msg_ctx(key, &i18n::fluent_args! {
            "racks" => view.racks as i32, "benches" => view.benches as i32,
        });
        Text::new(&line)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(14))
            .color(if t.is_some() { accent } else { Color::Rgba(0.62, 0.21, 0.12, 1.) })
            .top_left_with_margins_on(ids.orchard_paper, 154., 16.)
            .graphics_for(ids.orchard_paper)
            .set(ids.tank_clearance, ui);
    }
}

pub(super) fn wild_card(
    ui: &mut UiCell<'_>, ids: &super::Ids, fonts: &super::Fonts, i18n: &i18n::Localization,
    pet: Option<&str>, card: client::orun::WildCard, feedback: Option<Feedback>, key: String,
) {
    let prompt = match feedback {
        Some(status) if !matches!(status, Feedback::Result(_) | Feedback::Declined) => label(status),
        _ => card.hint,
    };
    let args = i18n::fluent_args! {
        "key" => key, "number" => i32::from(card.slot)+1,
        "count" => card.count as i32, "seconds" => i32::from(card.seconds),
        "pet" => pet.unwrap_or_default(), "drops" => card.drops as i64
    };
    let ink = Color::Rgba(0.12,0.20,0.22,1.);
    let jade = Color::Rgba(0.04,0.39,0.34,1.);
    let clay = Color::Rgba(0.56,0.25,0.11,1.);
    let paper = ids.orchard_paper;
    Rectangle::fill([412.,114.]).rgba(0.96,0.92,0.81,0.98)
        .top_right_with_margins_on(ui.window, 66., 24.).set(paper,ui);
    let Some(rect) = ui.rect_of(paper) else {return;};
    let [x,y] = rect.xy();
    let mut marks = Shapes::new();
    let mut chosen = Shapes::new();
    for i in 0..6 {
        let p = [x-171.+f64::from(i%3)*16.,y+37.-f64::from(i/3)*15.];
        disc(&mut marks,p,4.);
        if i == card.slot { disc(&mut chosen,p,6.5); }
    }
    for (id,color,shape) in [(ids.pump_face,ink,marks),(ids.pump_hand,jade,chosen)] {
        if !shape.is_empty() {
            Triangles::single_color(color,shape).with_bounding_rect(rect).graphics_for(paper).set(id,ui);
        }
    }
    let hint = match card.title {
        "orun-boot-title" => "orun-boot-foot",
        "orun-wild-bank" => "orun-wild-tell",
        _ => "orun-wild-work",
    };
    for (id,name,top,size,color) in [
        (ids.orchard_stock,if pet.is_some() && card.title == "orun-wild-roost" { "orun-nell-runner" } else {card.title},16.,16,ink),
        (ids.orchard_prompt,prompt,53.,15,if card.action.is_some(){jade}else{clay}),
        (ids.orchard_feedback,hint,83.,13,ink),
    ] {
        let text = i18n.get_msg_ctx(name,&args);
        Text::new(&text).font_id(fonts.cyri.conrod_id).font_size(fonts.cyri.scale(size))
            .color(color).mid_top_with_margin_on(paper,top).graphics_for(paper).set(id,ui);
    }
}

pub(super) fn wing_card(
    ui: &mut UiCell<'_>, ids: &super::Ids, fonts: &super::Fonts, i18n: &i18n::Localization,
    card: client::orun::WingCard, feedback: Option<Feedback>, key: String,
) {
    let prompt = match feedback {
        Some(status) if !matches!(status, Feedback::Result(_) | Feedback::Declined) => label(status),
        _ => card.hint,
    };
    let args = i18n::fluent_args! {
        "key" => key, "flower" => i18n.get_msg(card.station.name()).to_string(),
        "seed" => i18n.get_msg(card.seed.map_or("orun-wing-empty", |s|s.name())).to_string(),
        "trips" => i64::from(card.trips), "seconds" => i32::from(card.seconds)
    };
    let ink = Color::Rgba(0.12,0.20,0.22,1.);
    let accent = if card.seed == Some(common_net::msg::orun::pollen::Seed::Marsh) {
        Color::Rgba(0.38,0.24,0.56,1.)
    } else { Color::Rgba(0.58,0.30,0.07,1.) };
    let paper = ids.orchard_paper;
    Rectangle::fill([424.,124.]).rgba(0.96,0.92,0.81,0.98)
        .top_right_with_margins_on(ui.window, 66., 24.).set(paper,ui);
    let Some(rect) = ui.rect_of(paper) else {return;};
    let [x,y] = rect.xy();
    let mut marks = Shapes::new();
    let spread = 3. + 8.*f64::from(card.opening);
    for sign in [-1.,1.] {
        disc(&mut marks,[x-182.+sign*spread,y+37.],6.);
        disc(&mut marks,[x-182.+sign*spread*0.65,y+28.],4.);
    }
    Triangles::single_color(accent,marks).with_bounding_rect(rect).graphics_for(paper).set(ids.pump_face,ui);
    for (id,name,top,size,color) in [
        (ids.orchard_stock,"orun-wing-title",17.,16,ink),
        (ids.orchard_prompt,prompt,54.,15,accent),
        (ids.orchard_feedback,card.detail,90.,13,ink),
    ] {
        let text = i18n.get_msg_ctx(name,&args);
        Text::new(&text).font_id(fonts.cyri.conrod_id).font_size(fonts.cyri.scale(size))
            .color(color).mid_top_with_margin_on(paper,top).graphics_for(paper).set(id,ui);
    }
}

#[test]
fn orun_titles_match_the_selected_fonts_and_sign_in_without_fallback() {
    use crate::ui::ice::RawFont;
    use common::assets::AssetExt;
    use conrod_core::text;
    let mut translated = None;
    for locale in ["en", "zh-Hans", "zh-Hant", "zh-Hant-TW"] {
        let mut handle = i18n::LocalizationHandle::load_expect(locale);
        handle.set_english_fallback(false);
        let lang = handle.read();
        let title = lang.game_title();
        assert_eq!(lang.try_msg("main-game-title").unwrap(), title);
        if locale == "en" {
            assert_eq!(title, "Wildbound");
        } else {
            assert_eq!(title.chars().count(), 3);
            assert_eq!(translated.get_or_insert_with(|| title.to_string()), title.as_ref());
        }
        for key in ["main-notice", "orun-official-wait"] {
            let label = lang.get_msg(key);
            assert!(label.contains(title.as_ref()) && !label.contains('{'), "{locale} {key} {label}");
        }
        let face = &lang.fonts()["cyri"];
        let font = text::Font::from_bytes(RawFont::load(&face.asset_key).unwrap().cloned().0).unwrap();
        for ch in title.to_uppercase().chars() {
            assert_ne!(font.glyph(ch).id().0, 0, "{locale} {ch}");
        }
    }
}

#[test]
fn town_orders_fit_the_chalk_card() {
    use crate::ui::ice::RawFont;
    use common::assets::AssetExt;
    use conrod_core::text;

    for locale in ["en", "zh-Hans"] {
        let handle = i18n::LocalizationHandle::load_expect(locale);
        let lang = handle.read();
        let face = &lang.fonts()["cyri"];
        let font = text::Font::from_bytes(RawFont::load(&face.asset_key).unwrap().cloned().0).unwrap();
        for logs in 1..=3 {
            let args = i18n::fluent_args! {
                "apply" => "Mouse 1", "locker" => "Left Ctrl", "ask" => logs,
                "paid" => logs, "bid" => logs, "last" => "-", "available" => 254,
                "timber" => 112, "stored" => 314, "missing" => 2, "intake" => 123,
                "middle" => 124, "batch" => "#93B46A57", "fitted" => "#93B46A57",
                "town" => 12345, "east" => 511, "south" => 498,
                "source" => "12345", "wheel_town" => "34567", "farm" => "56789",
                "level" => 128, "cart_east" => 512, "cart_south" => 512, "farms" => 123,
            };
            for suffix in [
                "pact-stop", "pact-banks",
                "depot-store-pair", "depot-donate-pair", "depot-pack-pair", "depot-packed-pair",
                "depot-stored-pair", "depot-donated-pair", "depot-missing-pair",
                "depot-public-boards", "depot-public-log", "depot-first-harvest", "depot-short-boards",
                "depot-short-logs", "depot-sell-boards", "depot-sell-log", "depot-requote",
                "depot-paid-logs", "depot-paid-boards", "market-locked", "market-repeat",
                "market-bid", "market-stock", "market-unfunded", "caravan-charter", "caravan-cancel",
                "market-mill", "market-haul", "market-refill", "caravan-mill", "caravan-wheel-out",
                "caravan-sealed", "caravan-home", "caravan-out", "caravan-boards",
                "caravan-blocked", "caravan-offer", "caravan-gap", "caravan-broken", "caravan-repair",
            ] {
                let key = format!("orun-{suffix}");
                let label = lang.get_msg_ctx(&key, &args);
                assert!(label != key && !label.contains('{'), "{locale} {key}");
                if matches!(suffix, "depot-sell-boards" | "depot-paid-logs" | "caravan-charter" | "caravan-mill") {
                    assert!(label.contains(&logs.to_string()), "{locale} {label}");
                    if locale == "en" {
                        let unit = if logs == 1 { "log" } else { "logs" };
                        assert!(label.contains(&format!("{logs} {unit}")), "{label}");
                    }
                }
                let action = suffix.starts_with("depot-sell") || suffix.ends_with("-pair")
                    || matches!(suffix, "depot-requote" | "caravan-charter" | "caravan-cancel" | "caravan-mill");
                let scale = text::f32_pt_to_scale(face.scale(if action { 14 } else { 13 }) as f32);
                for glyph in font.layout(&label, scale, text::rt::point(0., 0.)) {
                    assert_ne!(glyph.id().0, 0, "{locale} {label}");
                    if let Some(bounds) = glyph.pixel_bounding_box() {
                        assert!(bounds.max.x <= 430, "{locale} {label} {bounds:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_spring_key_never_teaches_a_strike_or_hides_a_turn_of_the_water() {
    use crate::ui::ice::RawFont;
    use common::assets::AssetExt;
    use conrod_core::text;

    let mut p = Pulse::default();
    assert_eq!(key_hint(p, true), "orun-key-rest");
    p.ms = BEAT_MS;
    assert_eq!(key_hint(p, false), "orun-key-third");
    assert_eq!(key_hint(p, true), "orun-key-ready");
    p.joint.exposed = true;
    assert_eq!(key_hint(p, true), "orun-key-third");
    p.ms = 2 * BEAT_MS;
    p.joint.rinsed = true;
    p.joint.next_vent = 1;
    assert_eq!(key_hint(p, false), "orun-key-surge");
    p.joint.flex = true;
    assert_eq!(key_hint(p, true), "orun-key-return");

    for locale in ["en", "zh-Hans"] {
        let mut handle = i18n::LocalizationHandle::load_expect(locale);
        handle.set_english_fallback(false);
        let lang = handle.read();
        let face = &lang.fonts()["cyri"];
        let font = text::Font::from_bytes(RawFont::load(&face.asset_key).unwrap().cloned().0).unwrap();
        let scale = text::f32_pt_to_scale(face.scale(14) as f32);
        for key in ["rest", "third", "ready", "surge", "return"] {
            let text = lang.try_msg(&format!("orun-key-{key}")).unwrap().into_owned();
            for glyph in font.layout(&text, scale, text::rt::point(0., 0.)) {
                assert_ne!(glyph.id().0, 0, "{locale} {text}");
                if let Some(b) = glyph.pixel_bounding_box() {
                    assert!(b.max.x < 380, "{locale} {text} {b:?}");
                }
            }
        }
    }
}
