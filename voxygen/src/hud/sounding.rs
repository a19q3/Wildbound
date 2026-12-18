//! The service walk is legible even with sound off. North is up, west
//! is left. The two strokes at each step are boot and shoulder clearance.
use crate::audio::sfx::SfxEvent;
use client::{
    Client,
    orun::sounding::{Face, Strike},
};
use common::orun::{
    gallery, sill,
    sounding::{Head, Tone},
};
use conrod_core::{
    Color, Colorable, Positionable, UiCell, Widget,
    widget::{Rectangle, Text, Triangles, triangles::Triangle},
};
use std::time::{Duration, Instant};
use vek::Vec3;

#[derive(Default)]
pub(crate) struct Hammer {
    aim: Option<Strike>,
    last: Option<(Strike, Instant, usize)>,
}

impl super::Hud {
    pub(crate) fn aim_hammer(&mut self, client: &Client, hit: Option<Vec3<i32>>) {
        if self.chalk.is_some() || self.show.any_window_requires_cursor() || self.answer.active() {
            self.hammer = Hammer::default();
            return;
        }
        self.hammer.aim = hit.and_then(|pos| client.sound_target(pos, self.gallery_target));
        if let Some((old, at, _)) = self.hammer.last
            && (at.elapsed() >= Duration::from_secs(6)
                || client.sound_face(old.face) != Some(old)
                || self.hammer.aim.is_some_and(|now| now != old))
        {
            self.hammer.last = None;
        }
    }
}

impl Hammer {
    pub(super) fn timber(&self) -> Option<bool> {
        match self.aim?.face {
            Face::Practice => Some(true),
            Face::Support => Some(false),
            _ => None,
        }
    }

    pub(super) fn can_strike(&self) -> bool { self.aim.is_some() }

    pub(super) fn reading(&self) -> Option<Strike> { Some(self.last?.0) }

    pub(crate) fn strike(&mut self) -> bool {
        let Some(aim) = self.aim else { return false };
        if !self
            .last
            .is_some_and(|(_, at, _)| at.elapsed() < Duration::from_millis(480))
        {
            self.last = Some((aim, Instant::now(), 0));
        }
        true
    }

    pub(crate) fn listening(&self) -> bool {
        self.last
            .is_some_and(|(_, at, _)| at.elapsed() < Duration::from_millis(650))
    }

    pub(crate) fn note(&mut self) -> Option<(Vec3<f32>, SfxEvent)> {
        let elapsed = self.last?.1.elapsed();
        self.note_at(elapsed)
    }

    fn note_at(&mut self, elapsed: Duration) -> Option<(Vec3<f32>, SfxEvent)> {
        let (strike, _, next) = self.last.as_mut()?;
        let pattern = if strike.face == Face::Support {
            if strike.reading.after > sill::LIMIT {
                "ttt"
            } else {
                "tt"
            }
        } else if strike.face == Face::Practice {
            "th"
        } else {
            match strike.reading.tone {
                Tone::Hollow => "th",
                Tone::Living => "hh",
                Tone::Pillar => "ttt",
                Tone::Solid => "t",
                Tone::Open => "h",
            }
        };
        let step = usize::try_from(elapsed.as_millis() / 170).ok()?;
        if step < *next {
            return None;
        }
        let beat = *pattern.as_bytes().get(step)?;
        *next = step + 1;
        Some((
            strike.point(),
            if beat == b'h' {
                SfxEvent::OrunHollow
            } else {
                SfxEvent::OrunTap
            },
        ))
    }
}

fn labels(s: Strike) -> (&'static str, &'static str) {
    let name = match s.face {
        Face::Practice if s.rack.head == Head::Bare => "orun-sound-rubbing",
        Face::Practice => "orun-sound-bell",
        Face::Support if s.rack.shored => "orun-sound-removing",
        Face::Support => "orun-sound-adding",
        Face::Rock(_) => match s.reading.tone {
            Tone::Hollow => "orun-sound-hollow",
            Tone::Living => "orun-sound-living",
            Tone::Pillar => "orun-sound-pillar",
            Tone::Solid => "orun-sound-solid",
            Tone::Open => "orun-sound-open",
        },
    };
    let tip = match s.face {
        Face::Support if s.reading.after > sill::LIMIT => "orun-sound-hold",
        Face::Support if s.reading.load == s.reading.after => "orun-sound-shared",
        Face::Support if s.rack.shored => "orun-sound-spare",
        Face::Support => "orun-sound-ease",
        _ if s.reading.after > sill::LIMIT => "orun-sound-warn",
        Face::Rock(sill::SILL) if s.reading.tone == Tone::Living => "orun-sound-bypass",
        _ if s.reading.clearance == 15 => "orun-sound-clear",
        _ => "orun-sound-walk",
    };
    (name, tip)
}

pub(super) fn draw(
    ui: &mut UiCell<'_>,
    ids: &super::Ids,
    font: conrod_core::text::font::Id,
    size: u32,
    i18n: &i18n::Localization,
    s: Strike,
) {
    let paper = ids.sound_sheet;
    Rectangle::fill([428., 88.])
        .rgba(0.96, 0.90, 0.74, 0.98)
        .down_from(ids.dew_back, 5.)
        .set(paper, ui);
    let Some(rect) = ui.rect_of(paper) else {
        return;
    };
    let [x, y] = rect.xy();
    let ink = Color::Rgba(0.13, 0.20, 0.20, 1.);
    let teal = Color::Rgba(0.02, 0.42, 0.37, 1.);
    let red = Color::Rgba(0.65, 0.20, 0.09, 1.);
    let mut marks = [Vec::new(), Vec::new(), Vec::new()];
    let mut bar = |k: usize, a, b, w, h| {
        let p = [a, b];
        let q = [a + w, b];
        let r = [a + w, b + h];
        let t = [a, b + h];
        marks[k].extend([Triangle([p, q, t]), Triangle([t, q, r])]);
    };
    for i in 0..12u8 {
        let a = x - 200. + f64::from(i % 4) * 21.;
        let b = y + 17. - f64::from(i / 4) * 21.;
        for z in 0..2 {
            let free = gallery::is_open(s.mask, i + 12 * z);
            let k = if free {
                1
            } else if i == sill::SILL {
                2
            } else {
                0
            };
            bar(
                k,
                a + if free { 5. } else { 0. },
                b + f64::from(z) * 8.,
                if free { 6. } else { 16. },
                6.,
            );
        }
        if matches!(s.face, Face::Rock(index) if index % 12 == i) {
            bar(2, a - 2., b - 4., 20., 3.);
        } else if (4..8).contains(&i) {
            bar(1, a, b - 4., 16., 2.);
        }
    }
    for ((id, color), shape) in [
        (ids.sound_rock, ink),
        (ids.sound_walk, teal),
        (ids.sound_here, red),
    ]
    .into_iter()
    .zip(marks)
    {
        if !shape.is_empty() {
            Triangles::single_color(color, shape)
                .with_bounding_rect(rect)
                .graphics_for(paper)
                .set(id, ui);
        }
    }
    let (name, tip) = labels(s);
    let r = s.reading;
    let dye = if r.after > sill::LIMIT || s.face == Face::Rock(sill::SILL) {
        red
    } else {
        teal
    };
    let args = i18n::fluent_args! {
        "load" => i32::from(r.load), "after" => i32::from(r.after), "limit" => i32::from(sill::LIMIT),
        "clear" => r.clearance.count_ones() as i32
    };
    let meter = if s.face == Face::Practice {
        "orun-sound-level"
    } else {
        "orun-sound-meter"
    };
    for (id, key, color, top) in [
        (ids.sound_name, name, dye, 9.),
        (ids.sound_load, meter, ink, 33.),
        (ids.sound_tip, tip, ink, 57.),
    ] {
        Text::new(&i18n.get_msg_ctx(key, &args))
            .font_id(font)
            .font_size(size)
            .color(color)
            .top_left_with_margins_on(paper, top, 110.)
            .graphics_for(paper)
            .set(id, ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::orun::warning::Trial;

    #[test]
    fn tapping_is_contextual_and_does_not_replay_skipped_notes() {
        let mut hammer = Hammer::default();
        assert!(!hammer.strike());
        let mut trial = Trial::default();
        trial.rack.head = Head::Cast;
        for (i, notes) in [(2, "hh"), (1, "ttt"), (19, "th"), (8, "t")] {
            hammer.aim = Strike::new(1, 0, trial, Face::Rock(i));
            hammer.last = None;
            assert!(hammer.strike());
            let mut heard = String::new();
            for ms in [0, 10, 170, 170, 200, 340, 500, 600] {
                if let Some((point, note)) = hammer.note_at(Duration::from_millis(ms)) {
                    assert_eq!(point, hammer.reading().unwrap().point());
                    heard.push(match note {
                        SfxEvent::OrunTap => 't',
                        SfxEvent::OrunHollow => 'h',
                        _ => unreachable!(),
                    });
                }
            }
            assert_eq!(heard, notes);
        }
        hammer.last = None;
        assert!(hammer.strike());
        assert!(hammer.note_at(Duration::from_secs(1)).is_none());
    }

    #[test]
    fn two_language_rubbings_fit_below_the_live_clutch_warning() {
        use crate::ui::ice::RawFont;
        use common::assets::AssetExt;
        use conrod_core::{UiBuilder, text::Font};
        for locale in ["en", "zh-Hans"] {
            let handle = i18n::LocalizationHandle::load_expect(locale);
            let lang = handle.read();
            let metadata = &lang.fonts()["cyri"];
            let raw = RawFont::load(&metadata.asset_key).unwrap().cloned();
            let mut ui = UiBuilder::new([1198., 720.]).build();
            let font = ui.fonts.insert(Font::from_bytes(raw.0).unwrap());
            let ids = super::super::Ids::new(ui.widget_id_generator());
            for (face, mask, head, shored) in [
                (Face::Practice, 0, Head::Bare, false),
                (Face::Practice, 0, Head::Cast, false),
                (Face::Rock(2), 0, Head::Traced, false),
                (Face::Rock(3), 6, Head::Cast, false),
                (Face::Rock(8), 0, Head::Cast, false),
                (Face::Rock(7), 0, Head::Cast, false),
                (Face::Rock(7), 15 << 4 | 15 << 16, Head::Cast, true),
                (Face::Support, 14, Head::Cast, false),
                (Face::Support, 14, Head::Cast, true),
                (Face::Support, 0, Head::Bare, true),
            ] {
                let mut trial = Trial::default();
                trial.rack.head = head;
                trial.rack.shored = shored;
                let s = Strike::new(1, mask, trial, face).unwrap();
                let ui = &mut ui.set_widgets();
                Rectangle::fill([428., 120.])
                    .top_left_with_margins_on(ui.window, 182., 18.)
                    .set(ids.dew_back, ui);
                draw(ui, &ids, font, metadata.scale(14), &lang, s);
                let sheet = ui.rect_of(ids.sound_sheet).unwrap();
                assert!(sheet.top() < ui.rect_of(ids.dew_back).unwrap().bottom());
                for id in [ids.sound_name, ids.sound_load, ids.sound_tip] {
                    let text = ui.rect_of(id).unwrap();
                    assert!(
                        text.right() <= sheet.right()
                            && text.h() < 24.
                            && text.bottom() >= sheet.bottom(),
                        "{locale} {:?} {text:?} {sheet:?}",
                        labels(s)
                    );
                }
            }
        }
    }
}
