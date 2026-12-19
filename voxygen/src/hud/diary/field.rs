//! Personal observations and live bearings for the local encounters.
use super::{Diary, Event, FieldView};
use client::orun::field::{PAGES, Page};
use conrod_core::{
    Borderable, Color, Colorable, Labelable, Positionable, Sizeable, UiCell, Widget,
    widget::{Button, Id, Rectangle, Text},
};
use i18n::Localization;
use vek::Vec3;

pub(in crate::hud) mod catchment;
mod expedition;
pub(in crate::hud) mod compass;
pub(in crate::hud) mod nell;

// Keep the two faces on distinct widget IDs. Conrod retains widget types
// as the keeper moves between the repair slip and the original inventory.
const WATCH: usize = 104;
const NELL: usize = WATCH + 72;
const VAULT: usize = 70 + 61;
const COMPASS: usize = NELL + 1 + VAULT + 13;
pub(super) const WIDGETS: usize = COMPASS + 40;
const INK: Color = Color::Rgba(0.11, 0.19, 0.19, 1.);
const JADE: Color = Color::Rgba(0.06, 0.34, 0.30, 1.);
const RUST: Color = Color::Rgba(0.57, 0.23, 0.11, 1.);
const PAPER: Color = Color::Rgba(0.96, 0.92, 0.81, 1.);
const LEAF: Color = Color::Rgba(0.79, 0.85, 0.73, 1.);

fn name(lang: &Localization, page: Page) -> String {
    lang.get_msg(&format!("orun-field-{}", page.number()))
        .into_owned()
}

fn bearing(lang: &Localization, d: Vec3<f32>) -> String {
    bearing_within(lang, d, 1.5)
}

fn bearing_within(lang: &Localization, d: Vec3<f32>, radius: f32) -> String {
    let flat = d.xy();
    if flat.magnitude() < radius {
        return lang.get_msg("orun-field-here").into_owned();
    }
    let heading = (flat.x.atan2(flat.y) / std::f32::consts::FRAC_PI_4).round() as i32;
    let wind = ["n", "ne", "e", "se", "s", "sw", "w", "nw"][heading.rem_euclid(8) as usize];
    format!(
        "{}  ·  {:.0} m",
        lang.get_msg(&format!("orun-field-{wind}")),
        flat.magnitude()
    )
}

pub(in crate::hud) fn pin(
    ui: &mut UiCell<'_>,
    ids: &crate::hud::Ids,
    fonts: &crate::hud::Fonts,
    lang: &Localization,
    page: Page,
    delta: Vec3<f32>,
) {
    let label = format!("{}   /   {}", name(lang, page), bearing(lang, delta));
    Rectangle::fill_with([288., 36.], PAPER)
        .top_left_with_margins_on(ui.window, 102., 22.)
        .set(ids.field_pin, ui);
    Text::new(&label)
        .font_id(fonts.cyri.conrod_id)
        .font_size(fonts.cyri.scale(15))
        .color(JADE)
        .middle_of(ids.field_pin)
        .graphics_for(ids.field_pin)
        .set(ids.field_distance, ui);
}

fn date(seconds: i64) -> String {
    chrono::DateTime::from_timestamp(seconds, 0)
        .map_or_else(|| "—".into(), |d| d.format("%Y-%m-%d  %H:%M").to_string())
}

pub(super) fn draw(ui: &mut UiCell<'_>, root: Id, ids: &[Id], diary: Diary<'_>) -> Option<Event> {
    let current = diary.show.diary_fields.selected;
    let pulse = diary.client.orun_pulse();
    Sheet {
        lang: diary.localized_strings,
        portrait: diary.field_look,
        font: diary.fonts.cyri.conrod_id,
        notes: diary.client.field_notes(),
        compass: match diary.show.diary_fields.view {
            FieldView::Compass(trace) => Some(compass::Page {
                trace,
                chart: diary.client.expedition_chart(),
                pulse,
                position: diary.client.position(),
                fitted: diary.client.sighting_vane(),
                pinned: diary.show.vane_pin,
            }),
            _ => None,
        },
        nell: matches!(diary.show.diary_fields.view, FieldView::Nell | FieldView::Rubbing | FieldView::Sunvault | FieldView::DryCopy).then(||
            diary.client.nell(diary.show.diary_fields.paw).map(|card|nell::Page {
                rubbings: diary.client.vault_rubbings(),
                card, paw: diary.show.diary_fields.paw, view: diary.show.diary_fields.view,
                draft: diary.show.diary_fields.draft.as_ref(),
            })).flatten(),
        home: diary.client.expedition_chart().port == common_net::msg::orun::voyage::Port::Orun,
        catchment: (diary.show.diary_fields.view == FieldView::Catchment).then(|| catchment::Reading {
            reed: diary.client.pressed_reed().map(|(r, on)| (r.clone(), on)),
            pulse,
            forecast: diary.client.night_plan(),
            position: diary.client.position(),
            home: diary.client.expedition_chart().port == common_net::msg::orun::voyage::Port::Orun,
        }),
        expedition: (diary.show.diary_fields.view == FieldView::Expedition).then(|| expedition::Log {
            chart: diary.client.expedition_chart(),
            pressure: pulse.is_some_and(|p| p.lift_ready()),
            signal: pulse.and_then(|p| p.refuge()),
            now: pulse.map_or(0, |p| p.ms),
            location: diary.client.position(),
            source: diary.client.reed_stamp(),
            kiln: diary.client.kiln().unwrap_or_default(),
        }),
        delta: diary.client.field_bearing(current),
        current,
        entry: diary.show.diary_fields.entry,
        pinned: diary.show.tracked == Some(current),
    }
    .paint(ui, root, ids)
}

struct Sheet<'a> {
    lang: &'a Localization,
    portrait: Option<conrod_core::image::Id>,
    font: conrod_core::text::font::Id,
    notes: &'a [client::orun::field::Note],
    nell: Option<nell::Page<'a>>,
    home: bool,
    catchment: Option<catchment::Reading>,
    expedition: Option<expedition::Log<'a>>,
    compass: Option<compass::Page<'a>>,
    delta: Option<Vec3<f32>>,
    current: Page,
    entry: usize,
    pinned: bool,
}

impl Sheet<'_> {
    fn paint(&self, ui: &mut UiCell<'_>, root: Id, ids: &[Id]) -> Option<Event> {
        let Self {
            lang,
            portrait,
            ref nell,
            home,
            ref expedition,
            ref compass,
            ref catchment,
            font,
            notes,
            delta,
            current,
            entry,
            pinned,
        } = *self;
        let mut pool = ids.iter().copied();
        let mut id = || pool.next().unwrap();
        let mut out = None;
        let seen = |page| notes.iter().any(|n| n.sign.page() == page);
        let found = PAGES.iter().filter(|&&page| seen(page)).count();
        let records = notes
            .iter()
            .filter(|n| n.sign.page() == current)
            .collect::<Vec<_>>();
        let index = entry.min(records.len().saturating_sub(1));

        for (x, w, c) in [
            (24., 444., Color::Rgba(0.91, 0.87, 0.75, 1.)),
            (468., 704., PAPER),
        ] {
            Rectangle::fill_with([w, 784.], c)
                .top_left_with_margins_on(root, 22., x)
                .set(id(), ui);
        }
        let button = |ui: &mut UiCell<'_>, widget, x, y, w, label: &str, active, logged| {
            Button::new()
                .w_h(w, 46.)
                .border(0.)
                .color(if active {
                    JADE
                } else if logged {
                    LEAF
                } else {
                    PAPER
                })
                .hover_color(if active {
                    JADE
                } else {
                    Color::Rgba(0.76, 0.82, 0.71, 1.)
                })
                .label_color(if active { PAPER } else { INK })
                .label_font_size(19)
                .label_font_id(font)
                .label(label)
                .top_left_with_margins_on(root, y, x)
                .set(widget, ui)
                .was_clicked()
        };
        for (i, p) in PAGES.into_iter().enumerate() {
            let checked = seen(p);
            let row = format!("{}    {}", p.number(), name(lang, p));
            if button(
                ui,
                id(),
                48.,
                105. + 49. * i as f64,
                394.,
                &row,
                compass.is_none() && nell.is_none() && expedition.is_none() && catchment.is_none() && p == current,
                checked,
            ) {
                out = Some(Event::Inspect(p, 0));
            }
        }
        if home && button(ui, ids[NELL], 48., 744., 124., &lang.get_msg("orun-nell-tab"), nell.is_some(), true) {
            out = Some(Event::View(FieldView::Nell));
        }
        let title = lang.get_msg("orun-log-book");
        if button(ui, id(), if home {183.} else {48.}, 744., if home {124.} else {192.}, &title, expedition.is_some(), true) {
            out = Some(Event::View(FieldView::Expedition));
        }
        let title = lang.get_msg("orun-watch-book");
        if button(ui, id(), if home {318.} else {250.}, 744., if home {124.} else {192.}, &title, catchment.is_some(), true) {
            out = Some(Event::View(FieldView::Catchment));
        }
        if button(ui, ids[COMPASS], 304., 39., 138., &lang.get_msg("orun-vane-tab"), compass.is_some(), true) {
            out = Some(Event::View(FieldView::Compass(Default::default())));
        }
        if let Some(page) = compass {
            return page.paint(ui, root, &ids[COMPASS+1..], lang, font, found).or(out);
        }
        if let Some(page) = nell {
            return page.paint(ui,root,&ids[NELL+1..COMPASS],lang,font,found).or(out);
        }
        if let Some(reading) = catchment {
            reading.paint(ui, root, &ids[WATCH..NELL], lang, font, found);
            return out;
        }
        if let Some(log) = expedition {
            log.paint(ui, root, &ids[40..WATCH], lang, font, found);
            return out;
        }
        let label = lang.get_msg(if pinned {
            "orun-field-unpin"
        } else {
            "orun-field-pin"
        });
        if button(ui, id(), 511., 713., 300., &label, pinned, true) {
            out = Some(Event::Track((!pinned).then_some(current)));
        }
        // Conrod keeps the widget type for the life of its id, even on pages without
        // this button.
        let cycle_button = id();
        if records.len() > 1 {
            let cycle = format!(
                "{}    {} / {}",
                lang.get_msg("orun-field-next"),
                index + 1,
                records.len()
            );
            if button(ui, cycle_button, 830., 713., 298., &cycle, false, true) {
                out = Some(Event::Inspect(current, (index + 1) % records.len()));
            }
        }
        let picture = id();
        if let Some(art) = portrait {
            conrod_core::widget::Image::new(art)
                .w_h(160., 160.)
                .top_left_with_margins_on(root, 41., 958.)
                .set(picture, ui);
        }
        let mut line = |x, y, w, size, color, s: &str| {
            Text::new(s)
                .w(w)
                .font_id(font)
                .font_size(size)
                .color(color)
                .top_left_with_margins_on(root, y, x)
                .set(id(), ui);
        };
        line(
            52.,
            54.,
            246.,
            23,
            JADE,
            &format!("{}     {found} / {}", lang.get_msg("orun-field"), client::orun::field::PAGES.len()),
        );
        line(
            512.,
            59.,
            608.,
            19,
            RUST,
            &format!("{}     /     {}", if current == Page::Moltbag { "WILDBOUND" } else { "ORUN" }, current.number()),
        );
        line(512., 101., 608., 37, INK, &name(lang, current));
        let location = delta.map_or_else(
            || lang.get_msg(if current == Page::Moltbag { "orun-field-range" } else { "orun-field-home" }).into_owned(),
            |d| bearing(lang, d),
        );
        line(512., 165., 608., 21, JADE, &location);
        line(
            512.,
            222.,
            608.,
            20,
            INK,
            &lang.get_msg(&format!("orun-field-guide-{}", current.number())),
        );
        line(
            512.,
            379.,
            608.,
            20,
            RUST,
            &lang.get_msg("orun-field-observed"),
        );
        if let Some(note) = records.get(index) {
            let key = format!("orun-field-sign-{:?}", note.sign).to_ascii_lowercase();
            line(512., 423., 608., 22, INK, &lang.get_msg(&key));
            if current == Page::Moltbag {
                use client::orun::field::Sign;
                for (x, sign, key) in [
                    (512., Sign::Shed, "orun-field-cast"),
                    (710., Sign::Intervention, "orun-field-help"),
                    (908., Sign::Bond, "orun-field-pair"),
                ] {
                    let done = note.observed.contains(&sign);
                    let mark = if done { "[+]" } else { "[ ]" };
                    line(x, 464., 190., 18, if done { JADE } else { RUST },
                        &format!("{mark}  {}", lang.get_msg(key)));
                }
            }
            let who = note.individual.map_or_else(
                || lang.get_msg("orun-field-site").into_owned(),
                |u| format!("#{}", &u.simple().to_string()[..8]),
            );
            line(
                512.,
                505.,
                608.,
                19,
                JADE,
                &format!(
                    "{}   ·   {}  {}",
                    who,
                    lang.get_msg("orun-field-count"),
                    note.visits
                ),
            );
            for (y, key, stamp) in [
                (560., "orun-field-first", note.first),
                (599., "orun-field-last", note.last),
            ] {
                line(
                    512.,
                    y,
                    608.,
                    18,
                    INK,
                    &format!("{}    {}  UTC", lang.get_msg(key), date(stamp)),
                );
            }
        } else {
            line(
                512.,
                423.,
                608.,
                21,
                INK,
                &lang.get_msg("orun-field-unseen"),
            );
        }
        line(
            512.,
            660.,
            610.,
            16,
            JADE,
            &lang.get_msg("orun-field-private"),
        );
        out
    }
}

#[cfg(test)] mod tests;
