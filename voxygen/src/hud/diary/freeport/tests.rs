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
    let page = serde_json::from_slice::<Page>(&std::fs::read(&source).unwrap())
        .unwrap()
        .checked(View::Mine, None)
        .unwrap();
    let selected = page
        .orders
        .iter()
        .position(|o| o.status == Status::Sold && o.role == Role::Buyer)
        .unwrap();
    assert_eq!(page.orders[selected].revision, 7);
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
        view: View::Mine,
        selected,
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
            journal.paint(&mut paper)
        };
        assert!(draw(&mut ui).is_none());
        // Rasterise the same Conrod primitives at the native diary size.
        let mut image = RgbImage::new(1198, 838);
        let mut stream = ui.draw();
        let mut strings = 0;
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
                    strings += 1;
                    let [r, g, b, _] = color.to_byte_fsa();
                    for glyph in text.positioned_glyphs(1.) {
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
        assert!(strings >= 26);
        drop(stream);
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
        image
            .save(source.with_extension(format!("{locale}.png")))
            .unwrap();
    }
}
