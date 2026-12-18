//! The plate at G and its repeater over the bowl at A share one room clock.
use super::*;
use client::orun::pump;
use vek::Vec3;

fn instruction(p: Pulse, at: Option<Vec3<f32>>, host: bool) -> &'static str {
    if p.answered() {
        return "orun-ring-answer";
    }
    if p.sight.is_none() {
        let Some(d) = at else {
            return "orun-ring-climb";
        };
        if !host {
            return "orun-ring-watch";
        }
        if d.x.abs() > 0.5 {
            return if d.x > 0. {
                "orun-ring-west"
            } else {
                "orun-ring-east"
            };
        }
        if d.y.abs() > 1.5 {
            return if d.y > 0. {
                "orun-ring-south"
            } else {
                "orun-ring-north"
            };
        }
        if !pump::aligned(pump::ring() + d) {
            return "orun-ring-floor";
        }
        return "orun-ring-set";
    }
    if p.notes == 0 {
        "orun-ring-bowl"
    } else {
        "orun-ring-herbs"
    }
}

fn quad(shapes: &mut Shapes, x: f64, y: f64, w: f64, h: f64) {
    let [a, b, c, d] = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
    shapes.extend([Triangle([a, b, c]), Triangle([a, c, d])]);
}

// The roof stays on its old course. Once registered, the coast sits
// east of its engraving. The lid rises on each third beat.
fn engraving(p: Pulse, dx: f32, motion: bool, [x, y]: Point) -> [Shapes; 5] {
    let [mut sea, mut brass, mut ink, mut light, mut eye] = std::array::from_fn(|_| Vec::new());
    let shift = if p.sight.is_some() {
        0.
    } else {
        f64::from(dx.clamp(-4., 4.)) * 10.
    };
    let roof = x - 96. - shift;
    let old = x + 44.;
    let bearing = |ms| old + f64::from(pump::survey::marks(ms)) * 0.014;
    let coast = if p.sight.is_some() { bearing(p.ms) } else { old - shift };
    let phase = (p.ms % (3 * BEAT_MS)) as f64 / BEAT_MS as f64;
    let open = if !p.answered() {
        0.
    } else if !motion {
        1.
    } else {
        ((phase - 2.).clamp(0., 1.) * TAU / 2.).sin().sqrt()
    };
    let lift = 5. * open;
    quad(&mut sea, x - 181., y - 19., 362., 16.);
    for i in -12i32..=12 {
        let h = if i % 4 == 0 { 7. } else { 3. };
        quad(&mut brass, x + 14. * i as f64 - 1., y + 24. - h, 2., h);
    }
    for tick in [x - 96., old] {
        ink.push(Triangle([[tick - 5., y + 25.], [tick + 5., y + 25.], [
            tick,
            y + 17.,
        ]]));
        quad(&mut brass, tick - 1., y - 22., 2., 5.);
    }
    // Keep the witness mark on the rim, clear of the moving eye.
    if let Some(ms) = p.survey.sight_ms {
        let mark = bearing(ms);
        for dy in [-23., -17., -11.] {
            quad(&mut brass, mark - 1., y + dy, 2., 3.5);
        }
        brass.push(Triangle([[mark - 4., y + 25.], [mark + 4., y + 25.], [mark, y + 18.]]));
    }
    quad(&mut ink, roof - 15., y - 9., 30., 11.);
    ink.push(Triangle([[roof - 22., y + 1.], [roof + 22., y + 1.], [
        roof,
        y + 15.,
    ]]));
    quad(&mut ink, roof + 8., y + 3., 4., 9.);
    for d in [-10., 5.] {
        quad(&mut light, roof + d, y - 6., 5., 5.);
    }
    let mut previous: Option<Point> = None;
    for (u, h) in [
        (-56., -7.),
        (-37., 1.),
        (-27., 2.),
        (-14., 10.),
        (-6., 8.),
        (1., 15.),
        (9., 6.),
        (19., 8.),
        (27., 2.),
        (38., 1.),
        (46., -7.),
    ] {
        let v = [coast + u, y + h + lift];
        if let Some(last) = previous {
            let foot = [v[0], y - 8.];
            ink.extend([
                Triangle([last, [last[0], y - 8.], foot]),
                Triangle([last, foot, v]),
            ]);
        }
        previous = Some(v);
    }
    for (a, b, w) in [
        (-166., -14., 23.),
        (-106., -14., 38.),
        (-56., -10., 31.),
        (14., -16., 34.),
        (44., -11., 32.),
        (91., -14., 60.),
        (144., -9., 19.),
    ] {
        quad(&mut light, x + a, y + b, w, 1.5);
    }
    let centre = [coast + 4., y + lift];
    for i in 0..24 {
        let pt = |j: i32| {
            let a = TAU * f64::from(j) / 24.;
            [
                centre[0] + 12. * a.cos(),
                centre[1] + (0.75 + open * 5.) * a.sin(),
            ]
        };
        light.push(Triangle([centre, pt(i), pt(i + 1)]));
    }
    if open > 0.15 {
        disc(&mut eye, centre, 4.1 * open);
    }
    [sea, brass, ink, light, eye]
}

pub(in crate::hud) fn draw(
    ui: &mut UiCell<'_>,
    ids: &super::super::Ids,
    fonts: &super::super::Fonts,
    lang: &i18n::Localization,
    p: Pulse,
    motion: bool,
    host: bool,
    at: Option<Vec3<f32>>,
    key: &str,
) {
    plate(
        ui,
        ids,
        fonts.cyri.conrod_id,
        |size| fonts.cyri.scale(size),
        lang,
        p,
        motion,
        host,
        at,
        key,
    )
}

fn plate(
    ui: &mut UiCell<'_>,
    ids: &super::super::Ids,
    font: conrod_core::text::font::Id,
    scale: impl Fn(u32) -> u32,
    lang: &i18n::Localization,
    p: Pulse,
    motion: bool,
    host: bool,
    at: Option<Vec3<f32>>,
    key: &str,
) {
    let anchor = ids.sight_paper;
    let ink = Color::Rgba(0.08, 0.23, 0.24, 1.);
    let copper = Color::Rgba(0.60, 0.25, 0.12, 1.);
    let sea = Color::Rgba(0.36, 0.72, 0.69, 1.);
    let highlight = Color::Rgba(1., 0.90, 0.51, 1.);
    Rectangle::fill([392., 142.])
        .rgba(0.97, 0.93, 0.82, 0.98)
        .mid_top_with_margin_on(ui.window, if at.is_some() { 24. } else { 235. })
        .set(anchor, ui);
    let Some(rect) = ui.rect_of(anchor) else {
        return;
    };
    let [x, y] = rect.xy();
    let plates = engraving(p, at.map_or(0., |d| d.x), motion, [x, y + 12.]);
    for ((id, colour), shapes) in [
        (ids.sight_sea, sea),
        (ids.sight_brass, copper),
        (ids.sight_ink, ink),
        (ids.sight_light, highlight),
        (ids.sight_eye, ink),
    ]
    .into_iter()
    .zip(plates)
    {
        if !shapes.is_empty() {
            Triangles::single_color(colour, shapes)
                .with_bounding_rect(rect)
                .graphics_for(anchor)
                .set(id, ui);
        }
    }
    let title = if p.answered() {
        "orun-ring-heart"
    } else if p.sight.is_some() {
        "orun-ring-drift"
    } else {
        "orun-ring-title"
    };
    let teeth = |ms| format!("{:.1}", f64::from(pump::survey::marks(ms)) / 1000.);
    let detail = if let (Some(_), Some(ms)) = (at, p.survey.sight_ms) {
        lang.get_msg_ctx("orun-vane-view", &i18n::fluent_args! {
            "when" => crate::hud::diary::field::compass::stamp(ms),
            "before" => teeth(ms),
            "teeth" => teeth(p.ms)
        })
    } else if p.answered() {
        lang.get_msg("orun-ring-passage")
    } else if p.sight.is_some() {
        lang.get_msg_ctx("orun-ring-line", &i18n::fluent_args! { "teeth" => teeth(p.ms) })
    } else if at.is_none() {
        lang.get_msg("orun-ring-location")
    } else {
        lang.get_msg("orun-ring-mark")
    };
    let prompt = lang.get_msg_ctx(instruction(p, at, host), &i18n::fluent_args! {"key" => key});
    for (id, line, top, size, colour) in [
        (ids.sight_title, lang.get_msg(title), 8., 16, ink),
        (ids.sight_action, prompt, 91., 15, copper),
        (ids.sight_note, detail, 116., 13, ink),
    ] {
        Text::new(&line)
            .font_id(font)
            .font_size(scale(size))
            .color(colour)
            .mid_top_with_margin_on(anchor, top)
            .graphics_for(anchor)
            .set(id, ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::ice::RawFont;
    use common::assets::AssetExt;
    use conrod_core::{UiBuilder, render::PrimitiveKind, text::Font};

    #[test]
    fn the_eye_follows_the_third_beat_only_after_the_three_observations() {
        let mut p = Pulse {
            ms: 2500,
            sight: Some(1),
            notes: 1,
            ..Pulse::default()
        };
        assert!(engraving(p, 0., true, [0.; 2])[4].is_empty());
        p.irrigated = true;
        for i in 0..9 {
            p.ms = i * BEAT_MS + BEAT_MS / 2;
            assert_eq!(!engraving(p, 0., true, [0.; 2])[4].is_empty(), i % 3 == 2);
            assert!(!engraving(p, 0., false, [0.; 2])[4].is_empty());
        }
        assert_eq!(
            instruction(Pulse::default(), Some(Vec3::unit_x()), true),
            "orun-ring-west"
        );
        assert_eq!(
            instruction(Pulse::default(), Some(-Vec3::<f32>::unit_x()), true),
            "orun-ring-east"
        );
    }

    #[test]
    fn only_a_dated_sighting_leaves_a_fixed_mark_as_the_coast_moves() {
        let mut p = Pulse { sight: Some(1), ..Pulse::default() };
        let plate = |p| engraving(p, 0., false, [0.; 2]);
        let undated = plate(p);
        p.survey.sight_ms = Some(0);
        let first = plate(p);
        p.ms = pump::survey::WATCH;
        let later = plate(p);
        assert!(first[1].len() > undated[1].len());
        let notch = |layers: &[Shapes; 5]| layers[1].last().unwrap().0[2][0];
        assert_eq!(notch(&first), 44. + 3. * 14.);
        assert_eq!(notch(&later), notch(&first));
        assert_ne!(first[2].last().unwrap().0, later[2].last().unwrap().0);
    }

    #[test]
    fn both_plates_keep_the_roof_and_all_three_lines_on_the_paper() {
        for locale in ["en", "zh-Hans"] {
            let handle = i18n::LocalizationHandle::load_expect(locale);
            let lang = handle.read();
            let raw = RawFont::load(&lang.fonts()["cyri"].asset_key)
                .unwrap()
                .cloned();
            let mut ui = UiBuilder::new([1024., 768.]).build();
            let font = ui.fonts.insert(Font::from_bytes(raw.0).unwrap());
            let ids = super::super::super::Ids::new(ui.widget_id_generator());
            for bits in 0..16 {
                let p = Pulse {
                    ms: if bits & 8 != 0 { pump::survey::WATCH } else { 2500 },
                    survey: pump::survey::Survey {
                        sight_ms: (bits & 9 == 9).then_some(0),
                        ..Default::default()
                    },
                    sight: (bits & 1 != 0).then_some(22),
                    notes: (bits >> 1) & 1,
                    irrigated: bits & 4 != 0,
                    ..Pulse::default()
                };
                for at in [
                    None,
                    Some(Vec3::zero()),
                    Some(Vec3::new(6., 0., 0.)),
                    Some(-Vec3::<f32>::unit_y() * 3.),
                ] {
                    plate(
                        &mut ui.set_widgets(),
                        &ids,
                        font,
                        |s| s,
                        &lang,
                        p,
                        true,
                        true,
                        at,
                        "E",
                    );
                    let rect = ui.rect_of(ids.sight_paper).unwrap();
                    let mut labels = 0;
                    let mut stream = ui.draw();
                    while let Some(shape) = stream.next() {
                        match shape.kind {
                            PrimitiveKind::Text { text, .. } => {
                                labels += 1;
                                for g in text.positioned_glyphs(1.) {
                                    assert_ne!(g.id().0, 0);
                                    if let Some(bb) = g.pixel_bounding_box() {
                                        assert!(
                                            bb.min.x >= 318 && bb.max.x <= 706,
                                            "{locale} {bits} {at:?} {bb:?}"
                                        );
                                    }
                                }
                            },
                            PrimitiveKind::TrianglesSingleColor { triangles, .. } => {
                                for t in triangles {
                                    for [x, y] in t.0 {
                                        assert!(x >= rect.left() && x <= rect.right());
                                        assert!(y >= rect.bottom() && y <= rect.top());
                                    }
                                }
                            },
                            _ => {},
                        }
                    }
                    assert_eq!(labels, 3);
                }
            }
        }
    }
}
