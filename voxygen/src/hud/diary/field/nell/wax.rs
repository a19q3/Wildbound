//! Nell's old inventory turns into a map when the sizing gets wet.
use super::*;
use client::orun::nell::rinse::{Jet, Trail};
use common_net::msg::orun::spray::Impact;
use conrod_core::widget::Circle;

const VIOLET: Color = Color::Rgba(0.48, 0.27, 0.56, 1.);
const BRASS: Color = Color::Rgba(0.84, 0.61, 0.31, 1.);
const WATER: Color = Color::Rgba(0.18, 0.63, 0.68, 1.);

pub(super) fn paint(
    ui: &mut UiCell<'_>,
    root: Id,
    ids: &[Id],
    lang: &Localization,
    font: conrod_core::text::font::Id,
    card: &Card<'_>,
    original: bool,
) -> Option<Event> {
    let label = |key: &str| lang.get_msg(&format!("orun-nell-{key}")).into_owned();
    let text = |ui: &mut UiCell<'_>, i: usize, x, y, w, size, color, s: &str| {
        Text::new(s)
            .w(w)
            .font_id(font)
            .font_size(size)
            .color(color)
            .top_left_with_margins_on(root, y, x)
            .set(ids[i], ui);
    };
    let pick = |ui: &mut UiCell<'_>, i: usize, x, y, w, key, active| {
        Button::new()
            .w_h(w, 38.)
            .border(0.)
            .color(if active { RUST } else { JADE })
            .label_color(PAPER)
            .label_font_id(font)
            .label_font_size(16)
            .label(&label(key))
            .top_left_with_margins_on(root, y, x)
            .set(ids[i], ui)
            .was_clicked()
    };
    let rubbing = card.rubbing;
    let wet = rubbing.print != Print::Dry && !original;
    let mut out = None;
    text(ui, 0, 505., 46., 276., 23, JADE, &label("inventory"));
    let note = match if original { Print::Dry } else { rubbing.print } {
        Print::Dry => "dry",
        Print::Rinse => "rinsed",
        Print::Runner => "turned",
    };
    text(ui, 1, 505., 94., 624., 18, INK, &label(note));
    for (i, pin) in [Trail::Hub, Trail::Petal, Trail::Paw]
        .into_iter()
        .enumerate()
    {
        let n = 2 + i * 18;
        let top = 162. + i as f64 * 134.;
        let center = top + 54.;
        let ink = [RUST, VIOLET, JADE][i];
        let selected = card.guide == Some(pin);
        let row = card.trails[pin as usize];
        let dot = |ui: &mut UiCell<'_>, j: usize, dx: f64, dy: f64, r: f64, c| {
            Circle::fill_with(r, c)
                .top_left_with_margins_on(root, center + dy - r, 560. + dx - r)
                .set(ids[n + j], ui);
        };
        dot(ui, 0, 0., 0., 47., if wet { ink } else { BRASS });
        dot(ui, 1, 0., 0., 44., PAPER);
        dot(ui, 2, 0., 0., 39., if wet { ink } else { LEAF });
        if wet {
            match pin {
                Trail::Hub => {
                    for k in 0..6 {
                        let a = k as f64 * std::f64::consts::PI / 3.;
                        dot(ui, 3 + k, 22. * a.cos(), 22. * a.sin(), 8., PAPER);
                    }
                    dot(ui, 9, 0., 0., 11., BRASS);
                    dot(ui, 10, 0., 0., 6., PAPER);
                },
                Trail::Petal => {
                    for k in 0..5 {
                        let a = k as f64 * std::f64::consts::TAU / 5. - 1.24;
                        dot(ui, 3 + k, 17. * a.cos(), 17. * a.sin(), 11., PAPER);
                    }
                    dot(ui, 8, 0., 0., 9., BRASS);
                },
                Trail::Paw => {
                    for (k, (x, y, r)) in [
                        (-7., 9., 11.),
                        (7., 9., 11.),
                        (0., 1., 10.),
                        (-20., -10., 6.),
                        (-6., -20., 7.),
                        (11., -18., 7.),
                        (22., -5., 5.),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        dot(ui, 3 + k, x, y, r, PAPER);
                    }
                },
                Trail::Bench | Trail::Bowl => unreachable!(),
            }
            dot(ui, 11, 34., 29., 7., WATER);
            dot(ui, 12, 32., 26., 2., PAPER);
            dot(ui, 13, 46., 19., 3., WATER);
        }
        let title = if wet {
            format!(
                "{}   /   {}",
                label(&format!("wax-{}", i + 1)),
                bearing(lang, row.delta)
            )
        } else {
            label(&format!("blank-{i}"))
        };
        text(
            ui,
            n + 14,
            633.,
            top + 4.,
            343.,
            20,
            if wet { ink } else { RUST },
            &title,
        );
        text(
            ui,
            n + 15,
            633.,
            top + 45.,
            495.,
            17,
            INK,
            &label(if wet {
                row.clue
            } else {
                ["rim", "dust", "dents"][i]
            }),
        );
        if wet
            && pick(
                ui,
                n + 16,
                994.,
                top,
                138.,
                if selected { "unpin" } else { "follow" },
                selected,
            )
        {
            out = Some(Event::Mark(Pencil::Pin((!selected).then_some(pin))));
        }
        Rectangle::fill_with([623., 2.], LEAF)
            .top_left_with_margins_on(root, top + 117., 505.)
            .set(ids[n + 17], ui);
    }
    let pinned = card.guide == Some(Trail::Bench);
    let title = format!(
        "{}   /   {}",
        label("nozzle"),
        bearing(lang, card.trails[0].delta)
    );
    text(ui, 56, 505., 577., 430., 21, JADE, &title);
    if wet && rubbing.stops >= 3 {
        let selected = card.guide == Some(Trail::Bowl);
        text(ui, 57, 505., 620., 621., 17, INK, &label("spoons"));
        if pick(
            ui,
            60,
            943.,
            569.,
            189.,
            if selected { "unpin" } else { "to-bowl" },
            selected,
        ) {
            out = Some(Event::Mark(Pencil::Pin((!selected).then_some(Trail::Bowl))));
        }
    } else {
        text(
            ui,
            57,
            505.,
            620.,
            621.,
            17,
            INK,
            &label(if wet && rubbing.stops > 0 {
                "again-wax"
            } else {
                "practice"
            }),
        );
    }
    if pick(
        ui,
        58,
        505.,
        729.,
        291.,
        if pinned { "unpin" } else { "find" },
        pinned,
    ) {
        out = Some(Event::Mark(Pencil::Pin((!pinned).then_some(Trail::Bench))));
    }
    if pick(
        ui,
        59,
        810.,
        729.,
        323.,
        if rubbing.long { "shorten" } else { "lengthen" },
        false,
    ) {
        out = Some(Event::Mark(Pencil::LongRinse(!rubbing.long)));
    }
    out
}

pub(in crate::hud) fn nozzle(
    ui: &mut UiCell<'_>,
    ids: &crate::hud::Ids,
    fonts: &crate::hud::Fonts,
    lang: &Localization,
    jet: Option<Jet>,
    rattle: bool,
    key: String,
    book: String,
) {
    let (prompt, footer) = match jet {
        None => ("prime", "safe"),
        Some(j) => match j.impact {
            Some(Impact::Reverse) if rattle => ("clink", "read-wax"),
            Some(Impact::Reverse) => ("wet", "read-wax"),
            Some(Impact::Boots) => ("socks", "retry"),
            Some(_) => ("wide", "retry"),
            None if j.aligned => ("hold", "safe"),
            None => ("move", "aim"),
        },
    };
    let paper = ids.orchard_paper;
    Rectangle::fill_with([430., 115.], PAPER)
        .top_right_with_margins_on(ui.window, 66., 24.)
        .set(paper, ui);
    let args = i18n::fluent_args! {"key"=>key,"book"=>book,
    "seconds"=>i32::from(jet.map_or(0,|j|j.remaining.div_ceil(30)))};
    for (id, name, top, size, color) in [
        (ids.orchard_stock, "nozzle", 12., 17, JADE),
        (ids.orchard_prompt, prompt, 45., 16, RUST),
        (ids.orchard_feedback, footer, 79., 14, INK),
    ] {
        let s = lang.get_msg_ctx(&format!("orun-nell-{name}"), &args);
        Text::new(&s)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(size))
            .color(color)
            .mid_top_with_margin_on(paper, top)
            .graphics_for(paper)
            .set(id, ui);
    }
}
