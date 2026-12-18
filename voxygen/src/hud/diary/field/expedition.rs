//! The brass rail, inlet and diary all read the same campaign chart.
use super::*;
use common_net::msg::orun::voyage::{Branch, Chart, Intake, Port, SaltUse, Shore, Station, TRAIL_MS, Walk, Yield};

pub(super) struct Log<'a> {
    pub chart: &'a Chart,
    pub now: i64,
    pub location: Option<Vec3<f32>>,
    pub source: Option<String>,
}

impl Log<'_> {
    pub fn paint(
        &self,
        ui: &mut UiCell<'_>,
        root: Id,
        ids: &[Id],
        lang: &Localization,
        font: conrod_core::text::font::Id,
        found: usize,
    ) {
        let chart = self.chart;
        let away = chart.port == Port::Pelagos;
        let contact = chart
            .passage
            .as_ref()
            .map_or_else(|| chart.window(self.now).0, |t| t.encounter);
        let walk = if away {
            chart.walk()
        } else if chart.high_tide(contact) {
            Walk::Flooded
        } else {
            Walk::Dry
        };
        let ebb = if away {
            chart.intake() != Intake::Hidden
        } else {
            chart.ebb(contact)
        };
        let open = chart.passage.as_ref().is_none_or(|p| self.now < p.closes());
        let survey = chart.sounding;
        let turned = survey.is_some_and(|s| s.encounter == contact);
        let route = match walk {
            Walk::Flooded if chart.fish_run(contact) => "orun-log-run",
            Walk::Flooded => "orun-log-flood",
            Walk::Bridged => "orun-log-bridge",
            _ if ebb && turned => "orun-log-set",
            _ if ebb => "orun-log-ebb",
            _ => "orun-log-dry",
        };
        let shore = chart.shore(self.now);
        let jaw = chart.jaw(self.now);
        let next = if !away {
            "orun-log-home"
        } else if chart.sample.is_some() || !open {
            "orun-log-return"
        } else if matches!(shore, Some(Shore::Crossing(_) | Shore::East)) {
            "orun-log-read"
        } else if shore == Some(Shore::West) && !chart.flowing(self.now)
            && chart.passage.as_ref().is_some_and(|t| self.now + TRAIL_MS < t.closes())
        {
            "orun-log-trace"
        } else if shore == Some(Shore::Learned) && !chart.flowing(self.now) {
            "orun-log-pull"
        } else if !chart.flowing(self.now) {
            "orun-log-start"
        } else if ebb && !turned {
            "orun-log-fork"
        } else {
            "orun-log-bed"
        };

        // North up. The surveyed span is 24 metres. Use the same transform
        // for all posts and for the keeper's live position.
        let on_sheet = |p: Vec3<f32>| {
            let r = p - Station::Ferry.pos();
            (627. + 15. * f64::from(r.x), 372. - 10. * f64::from(r.y))
        };
        let mut shapes = ids[..42].iter().copied();
        let mut rect = |x, y, w, h, c| {
            Rectangle::fill_with([w, h], c)
                .top_left_with_margins_on(root, y, x)
                .set(shapes.next().unwrap(), ui);
        };
        let sea = Color::Rgba(0.78, 0.86, 0.80, 1.);
        let foam = Color::Rgba(0.87, 0.90, 0.80, 1.);
        let sun = Color::Rgba(0.98, 0.71, 0.18, 1.);
        let coral = Color::Rgba(0.84, 0.32, 0.16, 1.);
        rect(510., 128., 618., 285., sea);
        for x in [541., 1072.] {
            for i in 0..3 {
                rect(
                    x + if i == 1 { 9. } else { 0. },
                    284. + i as f64 * 9.,
                    24.,
                    3.,
                    foam,
                );
            }
        }
        rect(622., 190., 10., 186., INK);
        rect(627., 187., 360., 10., INK);
        if walk != Walk::Original {
            for x in [732., 957.] {
                rect(x - 4., 197., 8., 100., JADE);
            }
            rect(732., 288., 225., 9., JADE);
        }
        if walk == Walk::Flooded {
            rect(829., 182., 46., 20., sea);
            for x in [830., 847., 864.] {
                rect(x, 190., 9., 4., RUST);
            }
        } else if walk == Walk::Bridged {
            rect(829., 185., 46., 14., sun);
        }
        for (station, colour) in [
            (Station::Ferry, JADE),
            (
                Station::Latch,
                if chart.flowing(self.now) { JADE } else { coral },
            ),
            (
                Station::Nursery,
                if chart.sample.is_some() { JADE } else { sun },
            ),
            (Station::Intake, if turned { INK } else { RUST }),
        ] {
            if station == Station::Intake && !ebb {
                continue;
            }
            let (x, y) = on_sheet(station.pos());
            rect(x - 12., y - 12., 24., 24., PAPER);
            rect(x - 8., y - 8., 16., 16., colour);
        }
        if jaw.is_some() {
            let (x, y) = on_sheet(Station::Salt.pos());
            rect(x - 12., y - 10., 24., 14., INK);
            rect(x - 9., y - 7., 18., 8., if chart.salt.is_some_and(|m| m.encounter == contact) { JADE } else { PAPER });
        }
        let plum = Color::Rgba(0.33, 0.14, 0.44, 1.);
        if let Some(phase) = shore {
            let t = match phase {
                Shore::West => 0.,
                Shore::Crossing(ms) => ms as f64 / TRAIL_MS as f64,
                Shore::East | Shore::Learned => 1.,
            };
            let (x, y) = on_sheet(Station::Pier.pos());
            let (end, _) = on_sheet(Station::East.pos());
            rect(x - 3., y + 6., 6., 19., plum);
            rect(end - 3., y + 6., 6., 19., plum);
            if t > 0. {
                rect(x, y + 16., (end - x) * t, 4., plum);
            }
            let at = x + (end - x) * t;
            rect(at - 7., y + 11., 14., 14., plum);
            rect(at - 4., y + 14., 8., 8., sun);
        }
        // Hide the live marker outside this small survey, including while
        // waiting for destination prediction to move a returning character.
        if away && let Some(p) = self.location {
            let (x, y) = on_sheet(p);
            if (522.0..1116.).contains(&x) && (140.0..401.).contains(&y) {
                rect(x - 7., y - 7., 14., 14., INK);
                rect(x - 4., y - 4., 8., 8., conrod_core::color::WHITE);
            }
        }
        rect(510., 501., 618., 2., LEAF);
        rect(510., 637., 618., 2., LEAF);
        let mut words = ids[42..].iter().copied();
        let mut line = |x, y, w, size, color, s: &str| {
            Text::new(s)
                .w(w)
                .font_id(font)
                .font_size(size)
                .color(color)
                .top_left_with_margins_on(root, y, x)
                .set(words.next().unwrap(), ui);
        };
        line(
            52.,
            54.,
            390.,
            23,
            JADE,
            &format!("{}     {found} / 12", lang.get_msg("orun-field")),
        );
        line(
            510.,
            47.,
            606.,
            18,
            RUST,
            &format!(
                "PELAGOS    /    P{contact}     ·     {}",
                lang.get_msg("orun-log-room")
            ),
        );
        line(510., 78., 622., 28, INK, &lang.get_msg(route));
        line(555., 144., 190., 17, INK, &lang.get_msg("orun-log-orange"));
        line(935., 144., 178., 17, INK, &lang.get_msg("orun-log-yellow"));
        if walk == Walk::Flooded {
            line(818., 310., 130., 17, JADE, "42 m");
        } else {
            line(793., 155., 130., 17, JADE, "24 m");
        }
        line(646., 361., 160., 17, INK, &lang.get_msg("orun-log-ferry"));
        if ebb {
            line(765., 316., 258., 17, RUST, &lang.get_msg("orun-log-arches"));
        }
        if shore.is_some() {
            line(774., 228., 177., 17, plum, &lang.get_msg("orun-log-shell"));
            if let Some(p) = self.location {
                let target = if shore == Some(Shore::West) { Station::Pier } else { Station::East };
                line(774., 254., 177., 16, INK, &bearing(lang, target.pos() - p));
            }
        }
        if let Some(ink) = chart.ink && let Some(reading) = ink.reading {
            let record = format!(
                "P{} · {}s    /    #{:08x} + #{:08x}",
                ink.encounter, reading.active_ms / 1000, ink.west.as_fields().0, reading.east.as_fields().0,
            );
            let dimensions = i18n::fluent_args! {
                "span" => i32::from(reading.span), "drop" => i32::from(reading.drop)
            };
            line(779., 351., 340., 16, plum, &lang.get_msg_ctx("orun-log-line", &dimensions));
            line(779., 377., 340., 15, INK, &record);
        }
        if jaw.is_some() {
            line(663., 135., 171., 16, INK, &lang.get_msg("orun-salt-log"));
        }
        line(510., 429., 608., 19, INK, &lang.get_msg(next));
        line(510., 521., 610., 18, RUST, &lang.get_msg("orun-log-screen"));
        if let Some(s) = &self.source {
            line(510., 552., 610., 19, JADE, s);
            line(510., 583., 610., 17, INK, &lang.get_msg("orun-log-effect"));
        } else {
            line(510., 558., 610., 19, INK, &lang.get_msg("orun-log-missing"));
        }
        if let Some(mark) = chart.salt {
            let name = if mark.choice == SaltUse::Rinse { "orun-salt-log-rinse" } else { "orun-salt-log-study" };
            let stamp = format!("061   /   P{} · {}s    /    {}    /    #{:08x}", mark.encounter,
                mark.active_ms / 1000, lang.get_msg(name), mark.keeper.as_fields().0);
            line(510., 764., 610., 17, RUST, &stamp);
            let active = chart.passage.as_ref().is_some_and(|p| p.id == mark.voyage);
            let effect = if chart.lesson.is_some() { "orun-salt-log-home" }
                else if mark.choice == SaltUse::Rinse { "orun-salt-rinsed" }
                else if !active { "orun-salt-log-missed" }
                else if chart.sample.is_some() { "orun-salt-ready" }
                else { "orun-salt-cut" };
            line(510., 790., 610., 16, INK, &lang.get_msg(effect));
        } else if jaw.is_some() {
            line(510., 775., 610., 17, INK, &lang.get_msg("orun-salt-discover"));
        }
        line(510., 658., 610., 18, RUST, &lang.get_msg("orun-log-last"));
        if let Some(s) = survey {
            let key = if s.branch == Branch::Fish {
                "orun-log-fish"
            } else {
                "orun-log-draw"
            };
            let mark = format!(
                "P{} · {}s    /    {}    /    #{:08x}",
                s.encounter,
                s.active_ms / 1000,
                lang.get_msg(key),
                s.keeper.as_fields().0
            );
            line(510., 691., 610., 19, if turned { JADE } else { INK }, &mark);
            let effect = match s.result {
                Yield::Aboard => "orun-log-carry",
                Yield::Stored => "orun-log-stored",
                Yield::Shoal if chart.fish_run(contact) || turned => "orun-log-school",
                Yield::Shoal => "orun-log-past",
                Yield::Lost => "orun-log-lost",
            };
            line(510., 726., 610., 17, INK, &lang.get_msg(effect));
        } else {
            let clue = if ebb && open { "orun-log-ready" } else { "orun-log-unseen" };
            line(510., 696., 610., 18, INK, &lang.get_msg(clue));
        }
    }
}
