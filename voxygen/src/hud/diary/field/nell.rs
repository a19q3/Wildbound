//! A loose maintenance slip. The keeper can ignore it or come back to it.
use super::{Event, FieldView, INK, JADE, LEAF, PAPER, RUST, bearing_within};
use client::orun::nell::{Card, Pencil, STOPS, Stop, TITLE_AT, rinse::Print};
use common::uuid::Uuid;
use conrod_core::{
    Borderable, Color, Colorable, Labelable, Positionable, Sizeable, UiCell, Widget,
    widget::{Button, Id, Rectangle, Text, TextEdit},
};
use i18n::Localization;
mod wax;
pub(in crate::hud) use wax::nozzle;

// A new keeper starts a metre from the wheel, outside its 0.78 m trigger.
// Keep the last step on the slip even when a species pin would say "here".
pub(super) fn bearing(lang: &Localization, delta: vek::Vec3<f32>) -> String {
    bearing_within(lang, delta, 0.70)
}

pub(super) struct Page<'a> {
    pub card: Card<'a>,
    pub rubbings: [bool; 4],
    pub paw: usize,
    pub view: FieldView,
    pub draft: Option<&'a (Uuid, String)>,
}

impl Page<'_> {
    pub(super) fn paint(
        &self,
        ui: &mut UiCell<'_>,
        root: Id,
        ids: &[Id],
        lang: &Localization,
        font: conrod_core::text::font::Id,
        found: usize,
    ) -> Option<Event> {
        let mut out = None;
        let card = &self.card;
        let label = |key: &str| lang.get_msg(&format!("orun-nell-{key}")).into_owned();
        let text = |ui: &mut UiCell<'_>, i: usize, x, y, w, size, color, s: &str| {
            Text::new(s)
                .w(w)
                .font_size(size)
                .font_id(font)
                .color(color)
                .top_left_with_margins_on(root, y, x)
                .set(ids[i], ui);
        };
        let button = |ui: &mut UiCell<'_>, i: usize, x, y, w, key| {
            Button::new()
                .w_h(w, 37.)
                .border(0.)
                .color(JADE)
                .label_color(PAPER)
                .label_font_size(17)
                .label_font_id(font)
                .label(&label(key))
                .top_left_with_margins_on(root, y, x)
                .set(ids[i], ui)
                .was_clicked()
        };
        text(
            ui,
            0,
            52.,
            54.,
            246.,
            23,
            JADE,
            &format!("{}     {found} / {}", lang.get_msg("orun-field"), client::orun::field::PAGES.len()),
        );
        if button(
            ui,
            68,
            942.,
            40.,
            192.,
            if self.view != FieldView::Nell {
                "back"
            } else if card.rubbing.print == Print::Dry {
                "wax"
            } else {
                "beads"
            },
        ) {
            out = Some(Event::View(if self.view == FieldView::Nell {
                FieldView::Rubbing
            } else {
                FieldView::Nell
            }));
        }
        if self.view == FieldView::Sunvault {
            use client::orun::nell::vault::MARKS;
            let count = self.rubbings.iter().filter(|&&found| found).count();
            let title = format!("{}    {count} / 4", lang.get_msg("orun-vault-title"));
            text(ui, 1, 504., 46., 411., 25, JADE, &title);
            for (i, mark) in MARKS.into_iter().enumerate() {
                let y = 120. + i as f64 * 137.;
                let root_key = format!("orun-vault-{}", mark.name());
                let head = format!("0{}    {}", i + 1, lang.get_msg(&root_key));
                let (key, dye) = if self.rubbings[i] {
                    (format!("{root_key}-note"), JADE)
                } else {
                    (format!("orun-vault-next-{}", mark.name()), RUST)
                };
                let row = super::VAULT + i * 3;
                Rectangle::fill_with([620., 2.], LEAF)
                    .top_left_with_margins_on(root, y - 14., 504.)
                    .set(ids[row], ui);
                text(ui, row + 1, 505., y, 616., 20, dye, &head);
                text(ui, row + 2, 505., y + 34., 616., 18, INK, &lang.get_msg(&key));
            }
            if count == MARKS.len() {
                text(ui, super::VAULT + 12, 505., 693., 616., 20, RUST, &lang.get_msg("orun-vault-next-end"));
            }
            return out;
        }
        if self.view == FieldView::Nell && button(ui, 69, 788., 40., 142., "vault") {
            out = Some(Event::View(FieldView::Sunvault));
        }
        if self.view != FieldView::Nell {
            let original = self.view == FieldView::DryCopy;
            if card.rubbing.print != Print::Dry
                && button(
                    ui,
                    69,
                    788.,
                    40.,
                    144.,
                    if original { "copy-wet" } else { "copy-dry" },
                )
            {
                out = Some(Event::View(if original {
                    FieldView::Rubbing
                } else {
                    FieldView::DryCopy
                }));
            }
            return wax::paint(ui, root, &ids[70..super::VAULT], lang, font, card, original).or(out);
        }
        text(ui, 1, 504., 46., 267., 25, JADE, &label("list"));
        text(ui, 2, 504., 89., 624., 18, INK, &label("note"));
        Rectangle::fill_with([634., 91.], LEAF)
            .top_left_with_margins_on(root, 145., 501.)
            .set(ids[3], ui);
        text(ui, 4, 518., 158., 242., 18, JADE, &label("pump"));
        // Six uneven prints on the original card, regardless of who took the animals
        // home.
        for (i, dy) in [2., -3., 4., -1., 3., -4.].into_iter().enumerate() {
            for (j, (x, y, w)) in [(0., 0., 10.), (-4., -7., 4.), (2., -10., 4.), (8., -8., 4.)]
                .into_iter()
                .enumerate()
            {
                let dye = if i % 3 == 1 { RUST } else { JADE };
                Rectangle::fill_with([w, w], dye)
                    .top_left_with_margins_on(root, 207. + dy + y, 524. + i as f64 * 30. + x)
                    .set(ids[5 + i * 4 + j], ui);
            }
        }
        if let Some((id, saved)) = card.runner {
            if !saved.is_empty() {
                Rectangle::fill_with([116., 2.], RUST)
                    .top_left_with_margins_on(root, 168., 517.)
                    .set(ids[29], ui);
            }
            let name = self
                .draft
                .filter(|(who, _)| id == *who)
                .map_or(saved, |(_, s)| s);
            let line = if card.count > 1 {
                format!(
                    "{}   {}/{}",
                    label("names"),
                    self.paw % card.count + 1,
                    card.count
                )
            } else {
                label("name")
            };
            text(ui, 30, 738., 154., 385., 16, JADE, &line);
            Rectangle::fill_with([252., 35.], PAPER)
                .top_left_with_margins_on(root, 185., 738.)
                .set(ids[31], ui);
            if let Some(name) = TextEdit::new(name)
                .w_h(236., 24.)
                .middle_of(ids[31])
                .font_id(font)
                .font_size(16)
                .color(INK)
                .set(ids[32], ui)
                && client::orun::nell::fits(&name)
            {
                out = Some(Event::Edit(id, name));
            }
            if button(ui, 33, 998., 184., 119., "write") {
                out = Some(Event::Mark(Pencil::Name(id, name.to_owned())));
            }
            if card.count > 1 && button(ui, 34, 635., 152., 92., "next") {
                out = Some(Event::Paw((self.paw + 1) % card.count));
            }
        } else {
            text(ui, 35, 737., 164., 375., 17, INK, &label("paws"));
        }
        for (i, stop) in STOPS.into_iter().enumerate() {
            let row = card.lines[i];
            let top = 256. + i as f64 * 67.;
            let here = Some(stop) == card.next;
            let color = if row.done {
                JADE
            } else if here {
                RUST
            } else {
                INK
            };
            let tick = if row.done {
                "[x]"
            } else if here {
                ">"
            } else {
                "[  ]"
            };
            let title = if card.stamp.is_some() && stop == client::orun::nell::Stop::Garden {
                // Two small violet imprints match the signature on the quay.
                for (index, dy) in [4., -2.].into_iter().enumerate() {
                    for (toe, (dx, y, w)) in
                        [(0., 0., 8.), (5., -5., 4.), (9., 0., 4.), (5., 6., 4.)]
                            .into_iter()
                            .enumerate()
                    {
                        Rectangle::fill_with([w, w], Color::Rgba(0.46, 0.24, 0.61, 1.))
                            .top_left_with_margins_on(
                                root,
                                top + 7. + dy + y,
                                864. + 26. * index as f64 + dx,
                            )
                            .set(ids[60 + index * 4 + toe], ui);
                    }
                }
                label("brush")
            } else if let (Stop::Arch, Some(founder)) = (stop, card.founder) {
                lang.get_msg_ctx(
                    "orun-nell-arch-first",
                    &i18n::fluent_args! { "keeper" => founder.byline() },
                ).into_owned()
            } else {
                label(&format!("row-{i}"))
            };
            text(
                ui,
                36 + i * 3,
                507.,
                top,
                448.,
                19,
                color,
                &format!("{tick}    {title}"),
            );
            text(
                ui,
                37 + i * 3,
                970.,
                top,
                179.,
                17,
                color,
                &bearing(lang, row.delta),
            );
            let clue = match (stop, &card.carpenter) {
                (Stop::Arch, Some(credit)) if let Some(seal) = credit.mill => lang.get_msg_ctx(
                    "orun-nell-mill-credit",
                    &i18n::fluent_args! {
                        "keeper" => credit.byline(),
                        "town" => seal.from.to_string(),
                        "lot" => crate::hud::util::lot_mark(seal.lot),
                        "origin" => seal.origin.to_string(),
                        "deliveries" => seal.deliveries.to_string(),
                        "revision" => credit.revision.to_string(),
                    },
                ).into_owned(),
                (Stop::Arch, Some(credit)) => lang.get_msg_ctx(
                    "orun-nell-carpenter",
                    &i18n::fluent_args! {
                        "keeper" => credit.byline(),
                        "revision" => credit.revision.to_string(),
                    },
                ).into_owned(),
                _ => label(row.clue),
            };
            text(
                ui,
                38 + i * 3,
                536.,
                top + 26.,
                605.,
                16,
                INK,
                &clue,
            );
        }
        let footer = if card.answered {
            "quote"
        } else if card.guest {
            "guest"
        } else {
            "margin"
        };
        text(ui, 54, 505., 671., 626., 19, RUST, &label(footer));
        if card.answered {
            text(ui, 57, 505., 703., 624., 16, JADE, &label("face"));
        }
        if let Some(stamp) = card.stamp
            && !card.answered
        {
            let pin = if let Some(lead) = card.lead {
                format!(
                    "{}   /   {}",
                    label("pin"),
                    lang.get_msg(&format!("keeper-gift-{}", lead as u8))
                )
            } else {
                label("free")
            };
            let origin = lang
                .get_msg(&format!("keeper-origin-{}", stamp.entry.origin as u8))
                .into_owned();
            text(
                ui,
                59,
                505.,
                706.,
                624.,
                16,
                JADE,
                &format!("{origin}     ·     {pin}"),
            );
            if button(ui, 58, 800., 740., 330., "turn") {
                out = Some(Event::Mark(Pencil::TurnLead));
            }
        }
        if !card.heard
            && button(
                ui,
                55,
                505.,
                740.,
                283.,
                if card.quiet { "show" } else { "hide" },
            )
        {
            out = Some(Event::Mark(Pencil::Quiet(!card.quiet)));
        }
        if card.answered
            && button(
                ui,
                56,
                800.,
                740.,
                330.,
                if card.heard { "again" } else { "listen" },
            )
        {
            out = Some(Event::Listen);
        }
        out
    }
}

pub(in crate::hud) fn vault(
    ui: &mut UiCell<'_>,
    ids: &crate::hud::Ids,
    fonts: &crate::hud::Fonts,
    lang: &Localization,
    reading: client::orun::nell::vault::Reading,
) {
    let root = format!("orun-vault-{}", reading.mark.name());
    let title = format!(
        "{}   /   {}     {} / 4",
        lang.get_msg("orun-vault-title"),
        lang.get_msg(&root),
        reading.count,
    );
    let text = lang.get_msg(&format!("{root}-note"));
    let turn = lang.get_msg(&format!("orun-vault-next-{}", reading.next.map_or("end", |m| m.name())));
    Rectangle::fill_with([426., 128.], PAPER)
        .top_left_with_margins_on(ui.window, 142., 18.)
        .set(ids.field_pin, ui);
    for (id, y, s, color) in [
        (ids.field_distance, 9., title.as_str(), RUST),
        (ids.nell_clue, 34., text.as_ref(), INK),
        (ids.vault_next, 88., turn.as_ref(), JADE),
    ] {
        Text::new(s)
            .w(396.)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(15))
            .color(color)
            .top_left_with_margins_on(ids.field_pin, y, 15.)
            .graphics_for(ids.field_pin)
            .set(id, ui);
    }
}

pub(in crate::hud) fn hint(
    ui: &mut UiCell<'_>,
    ids: &crate::hud::Ids,
    fonts: &crate::hud::Fonts,
    lang: &Localization,
    card: &Card<'_>,
    key: &str,
) {
    let (head, clue) = if let Some(pin) = card.guide {
        let row = card.trails[pin as usize];
        (
            format!(
                "{}   /   {}",
                lang.get_msg(&format!("orun-nell-wax-{}", pin as usize)),
                bearing(lang, row.delta)
            ),
            lang.get_msg(&format!("orun-nell-{}", row.clue))
                .into_owned(),
        )
    } else if let Some(s) = card.next {
        let i = s as usize;
        let line = card.lines[i];
        (
            format!(
                "{}    /    {}",
                lang.get_msg(&format!("orun-nell-row-{i}")),
                bearing(lang, line.delta)
            ),
            lang.get_msg(&format!("orun-nell-{}", line.clue)).into_owned(),
        )
    } else {
        (
            lang.get_msg("orun-nell-last").into_owned(),
            lang.get_msg("orun-nell-read").into_owned(),
        )
    };
    let head = format!("[{key}]  {}   ·   {head}", lang.get_msg("orun-nell-tab"));
    Rectangle::fill_with([376., 74.], PAPER)
        .top_left_with_margins_on(ui.window, 102., 18.)
        .set(ids.field_pin, ui);
    for (id, y, s, color) in [
        (ids.field_distance, 8., head, RUST),
        (ids.nell_clue, 31., clue, INK),
    ] {
        Text::new(&s)
            .w(350.)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(15))
            .color(color)
            .top_left_with_margins_on(ids.field_pin, y, 13.)
            .graphics_for(ids.field_pin)
            .set(id, ui);
    }
}

// The fourth tap comes from across the water. Never collapse missing frames
// into simultaneous taps, or let a menu consume the silence before the reply.
#[derive(Default)]
pub(in crate::hud) struct Answer {
    pub(in crate::hud) elapsed: Option<f32>,
    count: usize,
    pub(in crate::hud) cue: Option<usize>,
}
impl Answer {
    pub(in crate::hud) fn start(&mut self) {
        *self = Self {
            elapsed: Some(0.),
            ..Self::default()
        };
    }

    pub(in crate::hud) fn active(&self) -> bool { self.elapsed.is_some() }

    pub(in crate::hud) fn advance(&mut self, dt: f32) -> bool {
        self.cue = None;
        let Some(t) = &mut self.elapsed else {
            return false;
        };
        *t += dt.clamp(0., 0.2);
        if [1.6, 2.45, 3.3, 5.9]
            .get(self.count)
            .is_some_and(|at| *t >= *at)
        {
            self.count += 1;
            self.cue = Some(self.count);
        }
        if *t >= 11.7 {
            self.elapsed = None;
            return true;
        }
        false
    }

    pub(in crate::hud) fn draw(
        &self,
        ui: &mut UiCell<'_>,
        ids: &crate::hud::Ids,
        fonts: &crate::hud::Fonts,
        lang: &Localization,
    ) {
        let Some(t) = self.elapsed else {
            return;
        };
        let (s, alpha, size) = if t < 4.9 {
            (
                lang.get_msg("orun-nell-quote").into_owned(),
                (t * 2.).min((4.9 - t) * 2.),
                23,
            )
        } else if t < TITLE_AT {
            if self.count < 4 {
                return;
            }
            (lang.get_msg("orun-nell-fourth").into_owned(), 1., 20)
        } else {
            (
                "W I L D B O U N D".into(),
                ((t - TITLE_AT) * 1.6).min(11.7 - t),
                43,
            )
        };
        let a = alpha.clamp(0., 1.);
        for (id, y, color) in [
            (ids.nell_shadow, -82., Color::Rgba(0.03, 0.09, 0.10, a)),
            (ids.nell_word, -80., Color::Rgba(1., 0.97, 0.85, a)),
        ] {
            Text::new(&s)
                .font_id(fonts.cyri.conrod_id)
                .font_size(fonts.cyri.scale(size))
                .color(color)
                .middle_of(ui.window)
                .y_relative_to(ui.window, y)
                .set(id, ui);
        }
    }
}

#[test]
fn fourth_knock_precedes_title_even_after_a_stall() {
    let mut scene = Answer::default();
    scene.start();
    let mut beats = vec![];
    for _ in 0..70 {
        if scene.advance(5.) {
            break;
        }
        if let Some(n) = scene.cue {
            beats.push(n);
            assert!(scene.elapsed.unwrap() < TITLE_AT);
        }
    }
    assert_eq!(beats, [1, 2, 3, 4]);
    assert!(!scene.active());
    assert!(!scene.advance(10.));
}
