use super::*;
use crate::ui::ice::RawFont;
use common::assets::AssetExt;
use conrod_core::{UiBuilder, render::PrimitiveKind, text::Font};
use image::{Rgb, RgbImage};

#[test]
fn test_ckb_uses_exact_shannons() {
    assert_eq!(ckb(1), "0.00000001");
    assert_eq!(ckb(1_000_000), "0.01");
    assert_eq!(ckb(100_000_000_000), "1000");
    assert_eq!(ckb(u64::MAX), "184467440737.09551615");
}

#[test]
#[ignore = "requires the private registry's journal-1.json"]
fn journal_sheet() {
    let source = std::path::PathBuf::from(std::env::var_os("WILDBOUND_JOURNAL_SAMPLE").unwrap());
    sheet(&source, View::Mine, false);
    render(&source, View::Mine, false, true);
}

#[test]
#[ignore = "requires both private registry sale cycles with desktop actions"]
fn order_sheets() {
    let source = std::path::PathBuf::from(std::env::var_os("WILDBOUND_JOURNAL_SAMPLE").unwrap());
    for cycle in 0..=1 {
        for (name, view) in [
            ("stable", View::Stable),
            ("market", View::Market),
            ("mine", View::Mine),
        ] {
            sheet(
                &source.with_file_name(format!("{name}-{cycle}.json")),
                view,
                true,
            );
        }
    }
}

#[test]
#[ignore = "requires the two-home JoyID channel review captures"]
fn matched_order_sheets() {
    let source = std::path::PathBuf::from(std::env::var_os("WILDBOUND_JOURNAL_SAMPLE").unwrap());
    for phase in ["deposit", "fund", "sale", "choose", "closing", "fee"] {
        for cycle in 0..=1 {
            for party in 0..=1 {
                let path = source.with_file_name(format!("{phase}-{cycle}-{party}.json"));
                if matches!(phase, "closing" | "fee") {
                    let order = source.with_file_name(format!("sale-{cycle}-1.json"));
                    let data: serde_json::Value =
                        serde_json::from_slice(&std::fs::read(order).unwrap()).unwrap();
                    if party == 0 || data["page"]["orders"][0]["disputed"] == true {
                        continue;
                    }
                }
                sheet(&path, View::Mine, true);
                if phase == "sale" {
                    render(&path, View::Mine, true, true);
                }
            }
        }
    }
}

fn sheet(source: &std::path::Path, view: View, actions: bool) {
    render(source, view, actions, false);
}
fn render(source: &std::path::Path, view: View, actions: bool, history: bool) {
    render_sheet(source, view, actions, history, false);
}
fn render_sheet(source: &std::path::Path, view: View, actions: bool, history: bool, later: bool) {
    let data: serde_json::Value = serde_json::from_slice(&std::fs::read(source).unwrap()).unwrap();
    let page = serde_json::from_value::<Page>(data.get("page").unwrap_or(&data).clone())
        .unwrap()
        .checked(view, None)
        .unwrap();
    assert_eq!(page.actions, actions);
    let selected = page
        .orders
        .iter()
        .position(|o| {
            if actions {
                o.channel.is_some()
                    || o.wallet.is_some()
                    || matches!(o.status, Status::Ready | Status::Open | Status::Held)
            } else {
                o.status == Status::Sold && o.role == Role::Buyer
            }
        })
        .unwrap();
    let row = &page.orders[selected];
    if !actions {
        assert_eq!(
            row.revision,
            row.history.as_ref().unwrap().training.len() as u64 + 3
        );
    }
    let split = history && row.work.as_ref().is_some_and(|w| w.len() > 3);
    if split && !later {
        render_sheet(source, view, actions, history, true);
    }
    let hosted = row.work.is_some();
    let time = row.held_until.unwrap_or(row.expires).saturating_sub(500);
    let picking = row.candidates(Selection::default()).is_some();
    let closing = row.wallet.as_ref().is_some_and(|w| w.closing());
    let seller = row.role == Role::Seller;
    let holding = row.wallet.is_some() && !picking;
    if !picking {
        assert_eq!(row.operation(time).is_some(), actions);
    }
    let portrait = crate::scene::dewgullet_portrait(page.orders[selected].look);
    for (x, y, pixel) in portrait.enumerate_pixels() {
        if pixel[3] > 0 {
            assert!(
                x > 0 && y > 0 && x < 159 && y < 159,
                "cropped portrait at {x}, {y}"
            );
        }
    }
    let mut map = conrod_core::image::Map::new();
    let portraits = [map.insert(()); 4];
    let journal = Journal {
        page: Some(page),
        view,
        actions,
        selected,
        history,
        later,
        ..Default::default()
    };
    for locale in ["en", "zh-Hans"] {
        let lang = i18n::LocalizationHandle::load_expect(locale);
        let lang = lang.read();
        let mut ui = UiBuilder::new([1198., 838.]).build();
        let raw = RawFont::load(&lang.fonts()["cyri"].asset_key)
            .unwrap()
            .cloned();
        let font = ui.fonts.insert(Font::from_bytes(raw.0).unwrap());
        let ids: Vec<_> = (0..WIDGETS)
            .map(|_| ui.widget_id_generator().next())
            .collect();
        let frame_time = std::cell::Cell::new(time);
        let draw = |ui: &mut conrod_core::Ui| {
            let ui = &mut ui.set_widgets();
            let mut paper = Paper {
                root: ui.window,
                ids: ids.iter(),
                lang: &lang,
                font,
                portraits: &portraits,
                ui,
            };
            journal.paint(&mut paper, frame_time.get())
        };
        assert!(draw(&mut ui).is_none());
        // Rasterise the same Conrod primitives at the native diary size.
        let mut image = RgbImage::new(1198, 838);
        let mut stream = ui.draw();
        let mut strings = Vec::new();
        while let Some(p) = stream.next() {
            match p.kind {
                PrimitiveKind::Image { .. } => {
                    let left = (599. + p.rect.left()) as u32;
                    let top = (419. - p.rect.top()) as u32;
                    for (x, y, c) in portrait.enumerate_pixels() {
                        let dst = image.get_pixel_mut(left + x, top + y);
                        let a = f32::from(c[3]) / 255.;
                        for (d, c) in dst.0.iter_mut().zip(c.0) {
                            *d = (a * f32::from(c) + (1. - a) * f32::from(*d)) as u8;
                        }
                    }
                },
                PrimitiveKind::Rectangle { color } => {
                    let [r, g, b, _] = color.to_byte_fsa();
                    for y in (419. - p.rect.top()) as u32..(419. - p.rect.bottom()) as u32 {
                        for x in (599. + p.rect.left()) as u32..(599. + p.rect.right()) as u32 {
                            image.put_pixel(x, y, Rgb([r, g, b]));
                        }
                    }
                },
                PrimitiveKind::Text { color, text, .. } => {
                    let glyphs = text.positioned_glyphs(1.);
                    if view == View::Mine
                        && (picking
                            || journal.page.as_ref().unwrap().orders[selected]
                                .channel
                                .is_some())
                    {
                        assert!(
                            glyphs.iter().all(|g| g.id().0 != 0),
                            "missing glyph in {locale} at {:?}",
                            p.rect
                        );
                    }
                    strings.push(glyphs.iter().map(|g| g.id()).collect::<Vec<_>>());
                    let [r, g, b, _] = color.to_byte_fsa();
                    for glyph in glyphs {
                        if let Some(bb) = glyph.pixel_bounding_box() {
                            assert!(
                                bb.min.x >= 0
                                    && bb.min.y >= 0
                                    && bb.max.x <= 1198
                                    && bb.max.y <= 838
                            );
                            glyph.draw(|x, y, a| {
                                let dst =
                                    image.get_pixel_mut(bb.min.x as u32 + x, bb.min.y as u32 + y);
                                for (d, c) in dst.0.iter_mut().zip([r, g, b]) {
                                    *d = (a * f32::from(c) + (1. - a) * f32::from(*d)) as u8;
                                }
                            });
                        }
                    }
                },
                _ => {},
            }
        }
        drop(stream);
        let matched = journal.page.as_ref().unwrap().orders[selected]
            .channel
            .as_ref();
        let expected = if let Some(c) = matched {
            match c.phase {
                Phase::Deposit => "orun-fp-sign-deposit",
                Phase::Fund => "orun-fp-sign-fund",
                Phase::Sale => "orun-fp-sign-sale",
                Phase::Fee => "orun-fp-sign-fee",
            }
        } else {
            match view {
                View::Stable => "orun-fp-list",
                View::Market => "orun-fp-hold",
                View::Mine if holding => "orun-fp-cancel-short",
                View::Mine if actions => "orun-fp-cancel",
                View::Mine => "orun-fp-receipt",
            }
        };
        let pair = if matched.is_some() {
            ["orun-fp-your-deposit", "orun-fp-your-payout"]
        } else {
            ["orun-fp-fund", "orun-fp-close"]
        };
        let labels = if picking {
            vec![
                "orun-fp-choose",
                "orun-fp-no-spend",
                if closing {
                    "orun-fp-closing-cell"
                } else {
                    "orun-fp-funding-cells"
                },
            ]
        } else if history {
            let source = if hosted {
                "orun-fp-receipts"
            } else {
                "orun-fp-evidence"
            };
            vec![
                source,
                if split && !later {
                    "orun-fp-next"
                } else {
                    "orun-fp-transfer"
                },
                "orun-fp-log",
            ]
        } else {
            vec![expected, "orun-fp-price", pair[0], pair[1]]
        };
        for key in labels {
            let label = lang.get_msg(key);
            assert_ne!(label, key);
            let face = ui.fonts.get(font).unwrap();
            let ids = label
                .chars()
                .map(|ch| face.glyph(ch).id())
                .collect::<Vec<_>>();
            assert!(strings.contains(&ids), "missing {key} in {locale}");
        }
        if !actions && !history {
            assert!(strings.len() >= 26);
        }
        // Click through the text covering a row, then the tab controls.
        use conrod_core::{
            event::Input,
            input::{Button as Mouse, Motion, MouseButton},
        };
        let mut click = |x: f64, y: f64| {
            ui.handle_event(Input::Motion(Motion::MouseCursor {
                x: x - 599.,
                y: 419. - y,
            }));
            ui.handle_event(Input::Press(Mouse::Mouse(MouseButton::Left)));
            ui.handle_event(Input::Release(Mouse::Mouse(MouseButton::Left)));
            draw(&mut ui)
        };
        for i in 0..journal.page.as_ref().unwrap().orders.len() {
            assert!(matches!(click(114.,174.+95.*i as f64),Some(Action::Select(n)) if n==i));
        }
        assert!(matches!(click(662., 61.), Some(Action::Tab(View::Market))));
        assert!(matches!(click(866., 61.), Some(Action::Tab(View::Mine))));
        assert!(matches!(click(1050., 61.), Some(Action::Refresh)));
        if split {
            assert!(matches!(click(1038., 740.), Some(Action::MoreWork)));
        }
        if actions {
            assert!(matches!(click(462., 61.), Some(Action::Tab(View::Stable))));
            if picking {
                assert!(matches!(click(841., 740.), Some(Action::Choose)));
                assert!(matches!(click(621., 740.), Some(Action::Refresh)));
                if seller {
                    assert!(matches!(click(1010., 510.), Some(Action::Cycle(true))));
                }
            } else if history {
                assert!(matches!(click(841., 740.), Some(Action::History)));
            } else {
                if holding {
                    assert!(matches!(click(621., 740.), Some(Action::Pick)));
                }
                assert!(matches!(click(841., 740.), Some(Action::Review)));
                if matched.is_some_and(|c| c.delivery.is_some()) {
                    assert!(matches!(click(621., 740.), Some(Action::History)));
                }
            }
            if view != View::Stable && matched.is_none() && !closing {
                frame_time.set(time + 500);
                assert!(click(841., 740.).is_none());
            }
        } else if history {
            assert!(matches!(click(841., 740.), Some(Action::History)));
        } else {
            assert!(matches!(click(1020., 672.), Some(Action::History)));
            assert!(click(841., 740.).is_none());
        }
        image
            .save(source.with_extension(if later {
                format!("later.{locale}.png")
            } else if history {
                format!("history.{locale}.png")
            } else {
                format!("{locale}.png")
            }))
            .unwrap();
    }
}
