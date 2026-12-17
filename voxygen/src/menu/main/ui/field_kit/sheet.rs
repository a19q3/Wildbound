use super::{
    super::{Element, Fonts, Imgs, Message},
    ACTIONS, Action, Page,
};
use crate::ui::{
    field_kit::{FLOW, INK, LiquidGauge, PAPER},
    ice::{Defaults, IcedRenderer, Id, Primitive, Rotation},
};
use common::orun::jug::{RESERVE, ROWS};
use i18n::LocalizationGuard;
use iced::{
    Color, Event, Hasher, Layout, Length, Point, Rectangle, Widget, keyboard, layout, mouse,
};
use std::hash::Hash;
use vek::{Aabr, Rgba, Vec2};

const RUST: [u8; 3] = [147, 62, 36];
const TEAL: [u8; 3] = [25, 90, 86];
type Rect = [f32; 4];

impl Action {
    fn bounds(self) -> Rect {
        match self {
            Self::Advance => [623., 413., 344., 66.],
            Self::Route => [632., 272., 326., 45.],
            Self::Motion => [147., 511., 268., 39.],
            Self::Close => [980., 49., 46., 46.],
        }
    }
}

/// All drawing and pointer hits use the same transform in logical UI units.
struct Spread {
    x: f32,
    y: f32,
    scale: f32,
}

impl Spread {
    fn new(b: Rectangle) -> Self {
        let scale = (b.width / 1110.).min(b.height / 636.).min(1.1);
        Self {
            x: b.x + (b.width - 1080. * scale) / 2.,
            y: b.y + (b.height - 600. * scale) / 2.,
            scale,
        }
    }

    fn rect(&self, [x, y, w, h]: Rect) -> Rectangle {
        Rectangle {
            x: self.x + x * self.scale,
            y: self.y + y * self.scale,
            width: w * self.scale,
            height: h * self.scale,
        }
    }

    fn hit(&self, at: Point) -> Option<Action> {
        ACTIONS
            .into_iter()
            .find(|a| self.rect(a.bounds()).contains(at))
    }
}

struct Sheet<'a> {
    page: &'a mut Page,
    imgs: &'a Imgs,
    fonts: &'a Fonts,
    lang: LocalizationGuard,
}

impl Page {
    pub(in super::super) fn view<'a>(
        &'a mut self,
        imgs: &'a Imgs,
        fonts: &'a Fonts,
        lang: LocalizationGuard,
    ) -> Element<'a, Message> {
        Element::new(Sheet {
            page: self,
            imgs,
            fonts,
            lang,
        })
    }
}

struct Canvas<'a> {
    primitives: Vec<Primitive>,
    spread: Spread,
    renderer: &'a mut IcedRenderer,
    defaults: &'a Defaults,
    fonts: &'a Fonts,
}

fn color([r, g, b]: [u8; 3]) -> Color { Color::from_rgb8(r, g, b) }

impl Canvas<'_> {
    fn fill(&mut self, rect: Rect, rgb: [u8; 3]) {
        self.primitives.push(Primitive::Rectangle {
            bounds: self.spread.rect(rect),
            linear_color: color(rgb).into_linear().into(),
        });
    }

    fn picture(&mut self, id: Id, bounds: Rectangle, source_rect: Option<Aabr<f32>>) {
        self.primitives.push(Primitive::Image {
            handle: (id, Rotation::None),
            bounds,
            source_rect,
            color: Rgba::new(255, 255, 255, 255),
        });
    }

    // Both materials use a 128 px square tile with a 32 px fixed rim.
    fn panel(&mut self, tile: Id, [x, y, w, h]: Rect) {
        let edge = 16_f32.min(h * 0.45).min(w * 0.45);
        let xs = [x, x + edge, x + w - edge, x + w];
        let ys = [y, y + edge, y + h - edge, y + h];
        let uv = [0., 32., 96., 128.];
        for i in 0..3 {
            for j in 0..3 {
                let rect = [xs[i], ys[j], xs[i + 1] - xs[i], ys[j + 1] - ys[j]];
                self.picture(
                    tile,
                    self.spread.rect(rect),
                    Some(Aabr {
                        min: Vec2::new(uv[i], uv[j]),
                        max: Vec2::new(uv[i + 1], uv[j + 1]),
                    }),
                );
            }
        }
    }

    fn text(&mut self, label: &str, cx: f32, cy: f32, width: f32, size: u16, rgb: [u8; 3]) {
        let bounds = self.spread.rect([cx - width / 2., cy - 32., width, 64.]);
        let font = if size >= 32 {
            &self.fonts.alkhemi
        } else {
            &self.fonts.cyri
        };
        let mut px = (self.spread.scale * f32::from(font.scale(size)))
            .round()
            .max(1.) as u16;
        let (w, _) =
            iced::text::Renderer::measure(self.renderer, label, px, font.id, iced::Size::INFINITY);
        if w > bounds.width {
            px = (f32::from(px) * bounds.width / w).floor().max(1.) as u16;
        }
        self.primitives.push(
            iced::text::Renderer::draw(
                self.renderer,
                self.defaults,
                bounds,
                label,
                px,
                font.id,
                Some(color(rgb)),
                iced::HorizontalAlignment::Center,
                iced::VerticalAlignment::Center,
            )
            .0,
        );
    }

    fn gauge(&mut self, gauge: LiquidGauge) {
        let h = gauge.fraction() * 116.;
        if h > 0. {
            self.fill([258., 379. - h, 44., h], FLOW);
            self.fill([258., 379. - h, 44., 3.], [225, 255, 244]);
            self.fill([260., 383. - h, 4., h - 4.], [157, 243, 224]);
        }
        for i in 0..=gauge.capacity {
            self.fill(
                [
                    287.,
                    376. - 112. * f32::from(i) / f32::from(gauge.capacity.max(1)),
                    15.,
                    3.,
                ],
                PAPER,
            );
            self.fill(
                [
                    288.,
                    377. - 112. * f32::from(i) / f32::from(gauge.capacity.max(1)),
                    14.,
                    2.,
                ],
                INK,
            );
        }
        self.text(
            &format!("{} / {}", gauge.value, gauge.capacity),
            280.,
            461.,
            135.,
            34,
            INK,
        );
    }

    fn button(&mut self, sheet: &Sheet<'_>, action: Action, label: &str) {
        let page = &sheet.page;
        let [x, y, w, h] = action.bounds();
        let active = action == page.focus;
        let pressed = page.pressed == Some(action) || (active && page.held);
        let release = page
            .released
            .filter(|(a, _)| *a == action)
            .map(|(_, t)| t.elapsed().as_secs_f32())
            .unwrap_or(1.);
        let focus = page
            .focused
            .map(|t| (t.elapsed().as_secs_f32() / 0.1).min(1.))
            .unwrap_or(1.);
        let (scale, lift) = if page.still {
            (1., 0.)
        } else if pressed {
            let t = page
                .press_start
                .map(|t| (t.elapsed().as_secs_f32() / 0.065).min(1.))
                .unwrap_or(1.);
            (1. - 0.06 * t, -2. * t)
        } else if release < 0.18 {
            let t = release / 0.18;
            let spring = if t < 0.33 {
                0.94 + 0.10 * t / 0.33
            } else {
                1.04 - 0.04 * (t - 0.33) / 0.67
            };
            (spring, 0.)
        } else if active {
            (1. + 0.03 * focus, 2. * focus)
        } else {
            (1., 0.)
        };
        let dy = y + (1. - scale) * h / 2. - lift;
        let dx = x + (1. - scale) * w / 2.;
        if active {
            // The focus mark never moves with the glaze.
            for side in [x - 16., x + w + 10.] {
                self.fill([side, y + 3., 6., h - 6.], INK);
                self.fill([side + 2., y + 6., 2., h - 12.], PAPER);
            }
        }
        let main = action == Action::Advance;
        self.panel(
            if main {
                sheet.imgs.ceramic
            } else {
                sheet.imgs.paper
            },
            [dx, dy, w * scale, h * scale],
        );
        self.text(
            label,
            x + w / 2.,
            y + h / 2. - lift - 1.,
            (w - 20.) * scale,
            if main {
                26
            } else if action == Action::Close {
                30
            } else {
                20
            },
            if main { PAPER } else { INK },
        );
    }
}

impl Widget<Message, IcedRenderer> for Sheet<'_> {
    fn width(&self) -> Length { Length::Fill }

    fn height(&self) -> Length { Length::Fill }

    fn layout(&self, _: &IcedRenderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn hash_layout(&self, state: &mut Hasher) {
        struct Marker;
        std::any::TypeId::of::<Marker>().hash(state);
    }

    fn on_event(
        &mut self,
        event: Event,
        layout: Layout<'_>,
        at: Point,
        _: &IcedRenderer,
        _: &mut dyn iced::Clipboard,
        _: &mut Vec<Message>,
    ) -> iced::event::Status {
        match event {
            Event::Mouse(e) => {
                let point = if let mouse::Event::CursorMoved { position } = e {
                    position
                } else {
                    at
                };
                self.page
                    .pointer(e, Spread::new(layout.bounds()).hit(point));
            },
            Event::Keyboard(keyboard::Event::KeyPressed { key_code, .. }) => {
                self.page.key(key_code, true)
            },
            Event::Keyboard(keyboard::Event::KeyReleased { key_code, .. }) => {
                self.page.key(key_code, false)
            },
            Event::Window(iced::window::Event::Unfocused) => self.page.cancel(),
            _ => return iced::event::Status::Ignored,
        }
        iced::event::Status::Captured
    }

    fn draw(
        &self,
        renderer: &mut IcedRenderer,
        defaults: &Defaults,
        layout: Layout<'_>,
        at: Point,
        _: &Rectangle,
    ) -> (Primitive, mouse::Interaction) {
        let bounds = layout.bounds();
        let mut c = Canvas {
            primitives: Vec::with_capacity(80),
            spread: Spread::new(bounds),
            renderer,
            defaults,
            fonts: self.fonts,
        };
        c.picture(self.imgs.bg, bounds, None);
        c.primitives.push(Primitive::Rectangle {
            bounds,
            linear_color: Color::from_rgba(0.02, 0.10, 0.11, 0.74)
                .into_linear()
                .into(),
        });
        c.picture(
            self.imgs.journal,
            c.spread.rect([0., 0., 1080., 600.]),
            None,
        );
        let msg = |key| self.lang.get_msg(key);
        let jug = self.page.samples.jug();
        c.text(&msg("orun-kit-series"), 280., 79., 316., 21, TEAL);
        c.gauge(LiquidGauge::new(jug.carried, ROWS));
        c.text(&msg("orun-kit"), 795., 90., 342., 42, INK);
        for (x, key, n, max) in [
            (650., "orun-kit-pool", jug.remaining(), RESERVE),
            (795., "orun-kit-flask", jug.carried, ROWS),
            (940., "orun-kit-beds", jug.watered, ROWS),
        ] {
            c.text(&msg(key), x, 206., 130., 19, TEAL);
            c.text(&format!("{n} / {max}"), x, 234., 124., 25, INK);
        }
        let (verb, note) = if jug.watered == ROWS {
            (
                "orun-kit-restart",
                if jug.spilled > 0 {
                    "orun-kit-twice"
                } else {
                    "orun-kit-once"
                },
            )
        } else if jug.carried == 0 {
            (
                "orun-kit-fill",
                if jug.spilled > 0 {
                    "orun-kit-spill"
                } else {
                    "orun-kit-start"
                },
            )
        } else {
            (
                "orun-kit-pour",
                if jug.carried < ROWS {
                    "orun-kit-last"
                } else if self.page.repaired {
                    "orun-kit-safe"
                } else {
                    "orun-kit-risk"
                },
            )
        };
        c.text(&msg(note), 795., 348., 421., 21, INK);
        c.text(
            &self.lang.get_msg_ctx(
                "orun-kit-loss",
                &i18n::fluent_args! {"loss"=>i32::from(jug.spilled)},
            ),
            795.,
            381.,
            399.,
            19,
            RUST,
        );
        c.button(self, Action::Advance, &msg(verb));
        c.button(
            self,
            Action::Route,
            &msg(if self.page.repaired {
                "orun-kit-repaired"
            } else {
                "orun-kit-broken"
            }),
        );
        c.button(
            self,
            Action::Motion,
            &msg(if self.page.still {
                "orun-kit-still"
            } else {
                "orun-kit-motion"
            }),
        );
        c.button(self, Action::Close, "X");
        c.text(&msg("orun-kit-keys"), 795., 506., 424., 18, TEAL);
        c.text(&msg("orun-kit-practice"), 795., 532., 413., 17, RUST);
        let interaction = if c.spread.hit(at).is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        };
        (
            Primitive::Group {
                primitives: c.primitives,
            },
            interaction,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        settings::{Button, ControllerSettings},
        window::MenuInput,
    };
    use gilrs::Button as Pad;
    use iced::keyboard::KeyCode;

    fn pad(settings: &ControllerSettings, page: &mut Page, button: Pad, down: bool) {
        let actions = settings
            .get_associated_game_menu_inputs(&Button::Simple(button))
            .unwrap();
        for &action in actions {
            page.input(action, down);
        }
    }

    fn input_area(scale: f32) -> Spread {
        let scale = scale * 1.2; // The menu's IcedUi multiplier.
        Spread::new(Rectangle {
            x: 0.,
            y: 0.,
            width: 1920. / scale,
            height: 1080. / scale,
        })
    }

    #[test]
    fn fifty_rapid_actions_per_device_and_scale() {
        let bindings = ControllerSettings::default();
        for scale in [1., 1.5] {
            let spread = input_area(scale);
            let target = spread.rect(Action::Advance.bounds());
            let at = Point::new(target.x + 1., target.y + 1.);
            for still in [false, true] {
                for device in ["mouse", "keyboard", "controller"] {
                    let mut page = Page {
                        still,
                        ..Page::default()
                    };
                    for i in 1..=50 {
                        match device {
                            "mouse" => {
                                page.pointer(
                                    mouse::Event::ButtonPressed(mouse::Button::Left),
                                    spread.hit(at),
                                );
                                page.pointer(
                                    mouse::Event::ButtonReleased(mouse::Button::Left),
                                    spread.hit(at),
                                );
                            },
                            "keyboard" => {
                                page.key(KeyCode::Enter, true);
                                page.key(KeyCode::Enter, true);
                                page.key(KeyCode::Enter, false);
                            },
                            _ => {
                                pad(&bindings, &mut page, Pad::South, true);
                                pad(&bindings, &mut page, Pad::South, true);
                                pad(&bindings, &mut page, Pad::South, false);
                            },
                        }
                        assert_eq!(page.actions, i);
                        let jug = page.samples.jug();
                        let state = (jug.remaining(), jug.carried, jug.watered, jug.spilled);
                        assert_eq!(
                            state,
                            [
                                (3, 0, 0, 0),
                                (1, 2, 0, 0),
                                (1, 0, 1, 1),
                                (0, 1, 1, 1),
                                (0, 0, 2, 1)
                            ][i as usize % 5]
                        );
                        assert_eq!(page.samples.count(super::super::POOL), jug.remaining());
                    }
                }
            }
        }
    }

    #[test]
    fn repaired_crossing_and_cancelled_presses() {
        let mut page = Page::default();
        let bindings = ControllerSettings::default();
        assert!(
            bindings
                .get_associated_game_menu_inputs(&Button::Simple(Pad::North))
                .unwrap()
                .contains(&MenuInput::LocalFocus)
        );
        pad(&bindings, &mut page, Pad::DPadDown, true);
        pad(&bindings, &mut page, Pad::South, true);
        pad(&bindings, &mut page, Pad::South, false);
        pad(&bindings, &mut page, Pad::DPadUp, true);
        assert!(page.repaired);
        page.pointer(
            mouse::Event::ButtonPressed(mouse::Button::Left),
            Some(Action::Advance),
        );
        page.pointer(mouse::Event::ButtonReleased(mouse::Button::Left), None);
        page.pointer(
            mouse::Event::ButtonPressed(mouse::Button::Left),
            Some(Action::Advance),
        );
        page.cancel();
        page.pointer(
            mouse::Event::ButtonReleased(mouse::Button::Left),
            Some(Action::Advance),
        );
        assert_eq!(page.actions, 0);
        for _ in 0..2 {
            page.key(KeyCode::Space, true);
            page.key(KeyCode::Space, false);
        }
        assert_eq!(page.samples.jug().watered, ROWS);
        assert_eq!(page.samples.jug().spilled, 0);
        assert_eq!(page.samples.jug().remaining(), 1);
        pad(&bindings, &mut page, Pad::East, true);
        page.input(MenuInput::Apply, true);
        assert!(page.close);
        assert_eq!(page.actions, 2);
    }

    #[test]
    fn clamped_gauge_and_fixed_targets() {
        assert_eq!(LiquidGauge::new(-1, 2).fraction(), 0.);
        assert_eq!(LiquidGauge::new(1, 2).fraction(), 0.5);
        assert_eq!(LiquidGauge::new(3, 2).fraction(), 1.);
        assert_eq!(LiquidGauge::new(1, 0).fraction(), 0.);
        for scale in [1., 1.5] {
            let spread = input_area(scale);
            for a in ACTIONS {
                let b = spread.rect(a.bounds());
                assert_eq!(spread.hit(Point::new(b.x + 1., b.y + 1.)), Some(a));
                assert_eq!(
                    spread.hit(Point::new(b.x + b.width - 1., b.y + b.height - 1.)),
                    Some(a)
                );
            }
        }
    }
}
