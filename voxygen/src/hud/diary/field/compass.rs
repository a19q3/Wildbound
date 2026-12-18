//! The roof registers the overlay. The dark ridge is live. Copper ink
//! belongs to the selected observation and never changes the itinerary.
use super::*;
use client::orun::{
    nell::{
        Pencil,
        vane::{Contact, Trace},
    },
    pump::{
        self, Pulse,
        survey::{METRES_PER_TOOTH, WATCH, marks},
    },
};
use common_net::msg::orun::voyage::{Chart, Port};
use conrod_core::widget::{Triangles, triangles::Triangle};

pub(super) struct Page<'a> {
    pub trace: Trace,
    pub pulse: Option<Pulse>,
    pub chart: &'a Chart,
    pub position: Option<Vec3<f32>>,
    pub fitted: bool,
    pub pinned: bool,
}

type Point = [f64; 2];
type Path = Vec<Triangle<Point>>;

fn drawing(
    ui: &mut UiCell<'_>,
    root: Id,
    ids: &[Id],
    now: Option<i32>,
    then: i32,
    awake: bool,
    passage: Option<common::orun::step::Direction>,
) {
    let paper = ids[0];
    Rectangle::fill_with([622., 218.], Color::Rgba(0.89, 0.86, 0.73, 1.))
        .top_left_with_margins_on(root, 112., 510.)
        .set(paper, ui);
    let Some(rect) = ui.rect_of(paper) else {
        return;
    };
    let at = |x, y| [rect.left() + x, rect.top() - y];
    let mut layers: [Path; 7] = Default::default();
    let [sea, hill, ink, moss, gilt, clay, trace] = &mut layers;
    let quad =
        |path: &mut Path, a, b, c, d| path.extend([Triangle([a, b, c]), Triangle([c, d, a])]);
    let block = |path: &mut Path, x, y, w, h| {
        quad(path, at(x, y), at(x + w, y), at(x + w, y + h), at(x, y + h))
    };
    let line = |path: &mut Path, a: Point, b: Point, w: f64| {
        let (x, y) = (b[0] - a[0], b[1] - a[1]);
        let f = 0.5 * w / x.hypot(y).max(0.01);
        let edge = |p: Point, k: f64| [p[0] + k * f * y, p[1] - k * f * x];
        quad(path, edge(a, 1.), edge(b, 1.), edge(b, -1.), edge(a, -1.));
    };
    block(sea, 0., 139., 622., 79.);
    for i in 0..23 {
        let x = 11. + ((149 * i) % 551) as f64;
        let y = 156. + ((67 * i) % 46) as f64;
        block(hill, x, y, 12. + (i % 4) as f64 * 9., 1.6);
    }
    for i in 0..=20 {
        let x = 31. + 28. * i as f64;
        block(ink, x, 12., 1.6, if i % 4 == 0 { 15. } else { 7. });
    }
    // Red roof and old notch on the fixed bank.
    hill.push(Triangle([at(0., 94.), at(188., 154.), at(0., 154.)]));
    block(hill, 0., 154., 136., 8.);
    block(ink, 54., 98., 66., 42.);
    block(gilt, 63., 112., 12., 16.);
    block(gilt, 97., 112., 12., 16.);
    clay.push(Triangle([at(36., 102.), at(87., 67.), at(137., 102.)]));
    block(clay, 107., 71., 9., 19.);
    line(ink, at(87., 33.), at(87., 60.), 1.8);
    for i in 0..3 {
        let x = 145. + 17. * i as f64;
        line(ink, at(x, 133.), at(x, 160.), 3.);
        block(ink, x - 4., 131., 8., 4.);
    }

    let ridge = [
        (-114., 145.),
        (-91., 125.),
        (-74., 119.),
        (-47., 71.),
        (-34., 79.),
        (-19., 53.),
        (-11., 47.),
        (7., 78.),
        (24., 87.),
        (38., 106.),
        (65., 112.),
        (78., 129.),
        (98., 143.),
    ];
    let tooth = |m: i32| 311. + 28. * f64::from(m) / 1000.;
    if let Some(live) = now {
        let x = tooth(live);
        for edge in ridge.windows(2) {
            let [(a, b), (c, d)] = [edge[0], edge[1]];
            quad(
                ink,
                at(x + a, b),
                at(x + c, d),
                at(x + c, 148.),
                at(x + a, 148.),
            );
            quad(
                moss,
                at(x + a, b),
                at(x + c, d),
                at(x + c, d + 9.),
                at(x + a, b + 11.),
            );
        }
        block(ink, x - 23., 38., 22., 21.);
        block(gilt, x - 17., 43., 10., 11.);
        for (dx, h) in [(-68., 91.), (-56., 87.), (35., 84.)] {
            block(ink, x + dx, h, 4., 26.);
            moss.push(Triangle([
                at(x + dx - 10., h + 10.),
                at(x + dx + 2., h - 9.),
                at(x + dx + 14., h + 10.),
            ]));
        }
        let lift = if awake { 32. } else { 0. };
        quad(
            ink,
            at(x + 51., 124.),
            at(x + 116., 120. - lift),
            at(x + 122., 139. - lift),
            at(x + 66., 148.),
        );
        line(
            gilt,
            at(x + 89., 129. - lift),
            at(x + 103., 128. - lift),
            if awake { 8. } else { 2. },
        );
        if awake {
            block(clay, x + 95., 125. - lift, 3., 7.);
        }
        block(gilt, x - 1., 12., 3., 18.);
        block(gilt, x - 10., 145., 31., 2.);
    }
    // The leading toes of Nell's rubbing show the actual crossing
    // direction. A missed prediction leaves this margin blank.
    if let Some(direction) = passage {
        let east = direction == common::orun::step::Direction::East;
        for (x, y, size) in [(44., 187., 1.), (90., 176., 0.88), (132., 190., 0.67)] {
            let point = |u: f64, v: f64| {
                let px = x + size * (u + v * 0.18);
                at(if east { px } else { 180. - px }, y + size * (v - u * 0.18))
            };
            for (u, v, a, b) in [
                (-4., 0., 8., 9.),
                (4., -10., 4., 3.),
                (10., -2., 5., 3.5),
                (7., 7., 4., 3.),
                (-13., 6., 1.5, 1.),
            ] {
                let edge = |i| {
                    let t = std::f64::consts::TAU * f64::from(i) / 10.;
                    point(u + a * t.cos(), v + b * t.sin())
                };
                for i in 0..10 {
                    clay.push(Triangle([point(u, v), edge(i), edge(i + 1)]));
                }
            }
        }
    }
    // A dashed outline remains distinguishable without colour.
    let x = tooth(then);
    for edge in ridge.windows(2) {
        let [(a, b), (c, d)] = [edge[0], edge[1]];
        let p = |t| at(x + a + (c - a) * t, b + (d - b) * t);
        for t in [0., 0.5] {
            line(trace, p(t), p(t + 0.36), 2.6);
        }
    }
    for j in 0..7 {
        block(trace, x - 1., 25. + j as f64 * 17., 2., 8.);
    }
    trace.push(Triangle([at(x - 6., 10.), at(x + 6., 10.), at(x, 20.)]));
    // Compass rose between fixed and moving land. Its needle follows the shift.
    let center = at(193., 75.);
    let arc = |r: f64, i: i32| {
        let a = std::f64::consts::TAU * f64::from(i) / 48.;
        at(193. + r * a.cos(), 75. + r * a.sin())
    };
    for j in 0..48 {
        line(ink, arc(37., j), arc(37., j + 1), 2.);
        if j % 3 == 0 {
            line(
                ink,
                arc(37., j),
                arc(if j % 12 == 0 { 28. } else { 33. }, j),
                1.5,
            );
        }
    }
    let angle = f64::from(now.unwrap_or(then) - then) * 0.0003;
    let needle = |r: f64| at(193. + r * angle.sin(), 75. - r * angle.cos());
    clay.push(Triangle([at(187., 75.), needle(31.), at(199., 75.)]));
    ink.push(Triangle([at(187., 75.), needle(-31.), at(199., 75.)]));
    line(gilt, center, needle(5.), 4.);
    let colours = [
        Color::Rgba(0.62, 0.79, 0.75, 1.),
        LEAF,
        INK,
        JADE,
        Color::Rgba(1., 0.78, 0.28, 1.),
        RUST,
        Color::Rgba(0.82, 0.36, 0.13, 1.),
    ];
    for ((path, c), id) in layers.into_iter().zip(colours).zip(&ids[1..]) {
        if !path.is_empty() {
            Triangles::single_color(c, path)
                .with_bounding_rect(rect)
                .graphics_for(paper)
                .set(*id, ui);
        }
    }
}

pub(in crate::hud) fn stamp(ms: i64) -> String {
    let t = ms.rem_euclid(WATCH) / 1000;
    format!("W{:02} · {:02}:{:02}", ms / WATCH + 1, t / 60, t % 60)
}

impl Page<'_> {
    pub fn paint(
        &self,
        ui: &mut UiCell<'_>,
        root: Id,
        ids: &[Id],
        lang: &Localization,
        font: conrod_core::text::font::Id,
        found: usize,
    ) -> Option<Event> {
        let mut labels = ids[8..34].iter();
        let msg = |key: &str| lang.get_msg(key).into_owned();
        let mut line = |ui: &mut UiCell<'_>, x, y, w, size, c, text: &str| {
            Text::new(text)
                .w(w)
                .font_id(font)
                .font_size(size)
                .color(c)
                .top_left_with_margins_on(root, y, x)
                .set(*labels.next().unwrap(), ui);
        };
        let button = |ui: &mut UiCell<'_>, id, x, y, w, key: &str| {
            Button::new()
                .w_h(w, 41.)
                .border(0.)
                .color(JADE)
                .hover_color(INK)
                .label_color(PAPER)
                .label_font_size(18)
                .label_font_id(font)
                .label(&msg(key))
                .top_left_with_margins_on(root, y, x)
                .set(id, ui)
                .was_clicked()
        };
        line(
            ui,
            52.,
            54.,
            246.,
            23,
            JADE,
            &format!("{}     {found} / 12", msg("orun-field")),
        );
        line(ui, 510., 46., 420., 27, INK, &msg("orun-vane-title"));
        let Some(p) = self.pulse else {
            drawing(ui, root, &ids[..8], None, 0, false, None);
            line(ui, 510., 83., 620., 16, JADE, &msg("orun-vane-key"));
            line(ui, 510., 347., 620., 18, RUST, &msg("orun-vane-nell"));
            line(ui, 510., 396., 620., 19, JADE, &msg("orun-vane-wait"));
            return None;
        };
        let trace = if (self.fitted || self.trace == Trace::Stair) && self.trace.time(p).is_some() {
            self.trace
        } else {
            Trace::Nell
        };
        let t = trace.time(p);
        let print = p
            .joint
            .step
            .last
            .filter(|w| trace == Trace::Stair && w.crossed);
        // A footprint gives a date. Only a fitted vane can reconstruct the shore.
        let historic = if self.fitted { t.map_or(0, marks) } else { 0 };
        let current = marks(p.ms);
        let known = p.sight.is_some() || p.survey.wake.is_some();
        drawing(
            ui,
            root,
            &ids[..8],
            known.then_some(current),
            historic,
            p.answered(),
            print.map(|w| w.direction),
        );
        let memory = p.joint.memory;
        let [inside, outside] = p.colony.routes;
        if memory != Default::default() || inside != 0 || outside != 0 {
            let note = lang.get_msg_ctx("orun-body-memory", &i18n::fluent_args! {
                "trust" => memory.trust.to_string(),
                "support" => memory.support.to_string(),
                "water" => memory.intake.to_string(),
                "inside" => inside.to_string(),
                "outside" => outside.to_string(),
            });
            line(ui, 690., 294., 436., 15, INK, &note);
        }
        line(ui, 945., 50., 192., 19, JADE, &stamp(p.ms));
        let caption = if trace == Trace::Stair {
            match p.joint.step.habit.map(|h| (h.mornings, h.misses)) {
                Some((3, 1)) => "orun-step-miss",
                Some((3, _)) => "orun-step-early",
                _ => "orun-step-nell",
            }
        } else {
            "orun-vane-key"
        };
        line(ui, 510., 83., 622., 16, JADE, &msg(caption));
        let previous = match trace {
            Trace::Nell => msg("orun-vane-nell"),
            Trace::Ring => msg("orun-vane-roof"),
            Trace::Stair => msg(if print.is_some() {
                "orun-step-stamp"
            } else {
                "orun-step-dry"
            }),
            Trace::LastWatch => msg("orun-vane-old"),
            Trace::Wake => msg(if p.survey.wake.is_some_and(|w| w.from == Port::Mordane) {
                "orun-vane-ash"
            } else {
                "orun-vane-salt"
            }),
        };
        let date = t.map_or_else(String::new, |ms| format!("    {}", stamp(ms)));
        line(ui, 510., 347., 410., 18, RUST, &format!("{previous}{date}"));
        if trace == Trace::Stair && !self.fitted {
            let n = p.joint.step.habit.map_or(0, |h| h.mornings);
            line(
                ui,
                945.,
                347.,
                190.,
                18,
                JADE,
                &format!("{}  {n}/3", msg("orun-step-days")),
            );
        } else if known {
            let d = (current - historic) as f32 * METRES_PER_TOOTH / 1000.;
            let direction = if d.abs() < 0.05 {
                "orun-vane-still"
            } else if d > 0. {
                "orun-field-e"
            } else {
                "orun-field-w"
            };
            let read = format!("{}   {:.1} m", msg(direction), d.abs());
            line(ui, 945., 347., 190., 18, JADE, &read);
        }
        // An undated legacy entry still has a trustworthy edit number.
        let roof = match (p.sight, p.survey.sight_ms) {
            (Some(rev), Some(_)) if trace == Trace::Ring => {
                format!(
                    "{}  #{rev}   /   {:.1} m",
                    msg("orun-vane-live"),
                    current as f32 * METRES_PER_TOOTH / 1000.
                )
            },
            (Some(rev), Some(ms)) => {
                format!("{}   #{rev}   /   {}", msg("orun-vane-roof"), stamp(ms))
            },
            (Some(rev), None) => format!(
                "{}   #{rev}   /   {}",
                msg("orun-vane-roof"),
                msg("orun-vane-undated")
            ),
            _ => msg("orun-vane-unsighted"),
        };
        let bowl = if p.notes > 0 {
            "orun-vane-pulse"
        } else {
            "orun-vane-bowl-missing"
        };
        if trace == Trace::Stair {
            let b = p.joint.step.branch;
            let note = if b.taken == 0 {
                msg("orun-tee-nell")
            } else {
                lang.get_msg_ctx("orun-tee-log", &i18n::fluent_args! {
                    "delivered" => b.delivered.to_string(),
                    "lost" => b.overflow.to_string(),
                    "strokes" => b.strokes.to_string(),
                })
                .into_owned()
            };
            line(ui, 510., 381., 622., 17, INK, &note);
        } else {
            line(ui, 510., 381., 410., 17, INK, &roof);
            line(ui, 945., 381., 192., 17, INK, &msg(bowl));
        }
        let mut action = None;
        if self.fitted {
            let next = trace.next(p);
            if next != trace && button(ui, ids[34], 510., 422., 269., "orun-vane-switch") {
                action = Some(Event::View(FieldView::Compass(next)));
            }
            line(ui, 808., 433., 325., 17, JADE, &msg("orun-vane-fitted"));
        } else if p.can_fit_vane() {
            if button(ui, ids[35], 510., 422., 269., "orun-vane-fit") {
                action = Some(Event::Mark(Pencil::FitVane));
            }
            line(
                ui,
                798.,
                433.,
                337.,
                17,
                INK,
                &msg(if p.survey.wake.is_some() {
                    "orun-vane-return"
                } else {
                    "orun-vane-pair"
                }),
            );
        } else {
            line(ui, 510., 415., 624., 18, JADE, &msg("orun-vane-lesson"));
            if self.chart.port == Port::Orun
                && let Some(at) = self.position
            {
                let target = if p.sight.is_some() {
                    pump::trough()
                } else {
                    pump::ring()
                };
                line(
                    ui,
                    510.,
                    444.,
                    622.,
                    17,
                    INK,
                    &format!(
                        "{}    /    {}",
                        msg(if p.sight.is_some() {
                            "orun-vane-bowl-missing"
                        } else {
                            "orun-vane-ring-missing"
                        }),
                        bearing(lang, target - at)
                    ),
                );
            }
        }
        Rectangle::fill_with([622., 2.], LEAF)
            .top_left_with_margins_on(root, 485., 510.)
            .set(ids[36], ui);
        let contact = Contact::from_chart(self.chart, p.ms);
        let clock = lang.get_msg_ctx(contact.clock(self.chart, p.ms), &i18n::fluent_args! {
            "seconds"=>contact.seconds.to_string(), "next"=>contact.next.to_string()
        });
        let bound = match self.chart.passage.as_ref().map(|t| t.destination()) {
            Some(Port::Mordane) => "orun-vane-ash",
            Some(Port::Pelagos) => "orun-vane-salt",
            _ => "orun-vane-window",
        };
        let heading = format!("{}    /    {:02}", msg(bound), contact.number);
        line(ui, 510., 507., 620., 22, INK, &heading);
        line(
            ui,
            510.,
            543.,
            622.,
            18,
            if contact.warning { RUST } else { JADE },
            &clock,
        );
        if self.fitted {
            let heat = lang.get_msg_ctx("orun-vane-heat", &i18n::fluent_args! {
                "beat"=>common_net::msg::orun::voyage::furnace::beat(p.ms).to_string()
            });
            for (i, title, hint, c) in [
                (0, "orun-vane-salt", msg(contact.tide(self.chart)), JADE),
                (1, "orun-vane-ash", heat.into_owned(), RUST),
            ] {
                let y = 592. + i as f64 * 46.;
                line(ui, 510., y, 203., 19, c, &msg(title));
                line(ui, 718., y, 414., 17, INK, &hint);
            }
        } else {
            line(ui, 510., 590., 622., 18, INK, &msg("orun-vane-alternate"));
        }
        if let Some(at) = self.position {
            let (key, goal) = contact.target(self.chart, p.ms, self.fitted);
            line(
                ui,
                510.,
                688.,
                622.,
                19,
                JADE,
                &format!("{}     /     {}", msg(key), bearing(lang, goal.pos() - at)),
            );
        }
        if self.fitted {
            let key = if self.pinned {
                "orun-vane-fold"
            } else {
                "orun-vane-pin"
            };
            if button(ui, ids[37], 510., 740., 294., key) {
                action = Some(Event::TrackVane(!self.pinned));
            }
        } else if button(ui, ids[37], 510., 740., 294., "orun-watch-book") {
            action = Some(Event::View(FieldView::Catchment));
        }
        if button(ui, ids[38], 838., 740., 294., "orun-log-book") {
            action = Some(Event::View(FieldView::Expedition));
        }
        action
    }
}

pub(in crate::hud) fn pin(
    ui: &mut UiCell<'_>,
    ids: &crate::hud::Ids,
    fonts: &crate::hud::Fonts,
    lang: &Localization,
    chart: &Chart,
    now: i64,
    pos: Vec3<f32>,
) {
    let contact = Contact::from_chart(chart, now);
    let (key, goal) = contact.target(chart, now, true);
    let label = format!(
        "{}   /   {}",
        lang.get_msg(key),
        bearing(lang, goal.pos() - pos)
    );
    Rectangle::fill_with([322., 36.], PAPER)
        .top_left_with_margins_on(ui.window, 102., 18.)
        .set(ids.field_pin, ui);
    Text::new(&label)
        .font_id(fonts.cyri.conrod_id)
        .font_size(fonts.cyri.scale(16))
        .color(if contact.warning { RUST } else { JADE })
        .middle_of(ids.field_pin)
        .graphics_for(ids.field_pin)
        .set(ids.field_distance, ui);
}

pub(in crate::hud) fn step(
    ui: &mut UiCell<'_>,
    ids: &crate::hud::Ids,
    fonts: &crate::hud::Fonts,
    lang: &Localization,
    p: Pulse,
    controls: Option<(String, String, bool)>,
) {
    use common::orun::step::{
        Flow,
        branch::{Setting, State},
    };
    let flow = p.door_flow();
    let key = match flow {
        Flow::Waiting if p.joint.step.last.is_some_and(|w| w.early) => "orun-step-empty",
        Flow::Waiting => "orun-step-pause",
        Flow::Release => "orun-step-release",
        Flow::Backwater => "orun-step-over",
        _ if p.stage != pump::Stage::Running => "orun-step-stop",
        _ if p.plate.tilted() => "orun-step-over",
        _ if p.joint.flex || p.joint.irritation >= 3 => "orun-step-tense",
        Flow::Crest => "orun-step-crest",
        Flow::Low if p.joint.step.last.is_some_and(|w| w.crest > p.beat()) => "orun-step-ready",
        Flow::Low if p.joint.step.last.is_some_and(|w| p.beat() < w.crest + 5) => "orun-step-rest",
        Flow::Low => "orun-step-try",
    };
    let label = format!("{} / 3    {}", p.beat() % 3 + 1, lang.get_msg(key));
    let b = p.joint.step.branch;
    let fitted = b.setting != Setting::Bare;
    let height = 36. + 26. * f64::from(fitted) + 26. * f64::from(controls.is_some());
    Rectangle::fill_with([444., height], PAPER)
        .top_left_with_margins_on(ui.window, 102., 18.)
        .set(ids.field_pin, ui);
    if fitted {
        let mode = lang.get_msg(if b.setting == Setting::Low {
            "orun-tee-low"
        } else {
            "orun-tee-high"
        });
        let hint = match b.state {
            State::Idle => "orun-tee-idle",
            State::NeedSpring => "orun-tee-spring",
            State::NeedTank => "orun-tee-tank",
            State::NeedSocket => "orun-tee-socket",
            State::Reserved => "orun-tee-jug",
            State::Full => "orun-tee-full",
            State::Stalled => "orun-tee-drive",
            State::Ready => "orun-tee-ready",
            State::Spent => "orun-tee-spent",
            State::Received => "orun-tee-paid",
            State::Overflow => "orun-tee-out",
            State::Moving if b.driving(p.beat()) => "orun-tee-wheel",
            State::Moving => "orun-tee-flow",
        };
        let reading = if let Some(r) = b.last.filter(|_| b.state == State::Moving) {
            format!(
                "{}    {}    {} m   /   {} s",
                mode,
                lang.get_msg(hint),
                r.sink.metres(),
                (r.arrival() - p.beat()).max(0)
            )
        } else {
            format!("{}    /    {}", mode, lang.get_msg(hint))
        };
        Text::new(&reading)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(15))
            .color(INK)
            .top_left_with_margins_on(ids.field_pin, 34., 14.)
            .graphics_for(ids.field_pin)
            .set(ids.branch_reading, ui);
    }
    if let Some((key, sneak, soil)) = controls {
        let prompt = if b.state == State::Moving {
            lang.get_msg("orun-tee-warning").into_owned()
        } else if fitted {
            format!(
                "{}  {}      {} + {}  {}",
                key,
                lang.get_msg("orun-tee-turn"),
                sneak,
                key,
                lang.get_msg("orun-tee-pack")
            )
        } else if soil {
            format!("{} + {}  {}", sneak, key, lang.get_msg("orun-tee-fit"))
        } else {
            lang.get_msg("orun-tee-soil").into_owned()
        };
        Text::new(&prompt)
            .font_id(fonts.cyri.conrod_id)
            .font_size(fonts.cyri.scale(15))
            .color(JADE)
            .top_left_with_margins_on(ids.field_pin, height - 28., 14.)
            .graphics_for(ids.field_pin)
            .set(ids.branch_handle, ui);
    }
    Text::new(&label)
        .font_id(fonts.cyri.conrod_id)
        .font_size(fonts.cyri.scale(16))
        .color(if flow.wet() { RUST } else { JADE })
        .top_left_with_margins_on(ids.field_pin, 8., 14.)
        .graphics_for(ids.field_pin)
        .set(ids.field_distance, ui);
}
