//! The brass rail, inlet and diary all read the same campaign chart.
use super::*;
use common_net::msg::orun::voyage::refuge::{self, Signal};
use common_net::msg::orun::voyage::{Branch, Chart, Intake, Port, SaltUse, Shore, Station, TRAIL_MS, Walk, Yield};

pub(super) struct Log<'a> {
    pub chart: &'a Chart,
    pub signal: Option<Signal>,
    pub pressure: bool,
    pub now: i64,
    pub location: Option<Vec3<f32>>,
    pub source: Option<String>,
    pub kiln: common_net::msg::orun::temper::Kiln,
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
        if chart.passage.as_ref().is_some_and(|t| t.destination() == Port::Mordane) {
            self.furnace(ui, root, ids, lang, font, found, contact);
            return;
        }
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
        let span = chart.installed_span();
        let route = match walk {
            Walk::Bridged if span.is_some() => "orun-cross-north",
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
            match self.signal {
                Some(Signal::High) => "orun-log-loft",
                Some(Signal::Low) => "orun-log-low",
                None => "orun-log-home",
            }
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
        } else if let Some(c) = span {
            // The southern ink trail and the original gap stay open.
            let x = 852. - 15. * f64::from(c.length / 2);
            let width = 15. * f64::from(c.length + c.source.rise);
            rect(829., 182., 46., 20., sea);
            rect(x - 8., 177., width, 10., sun);
            for edge in [x - 12., x + width - 13.] {
                rect(edge, 177., 10., 19., sun);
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
        if let Some(run) = &chart.relay {
            let (x, y) = on_sheet(run.position(self.now));
            rect(x - 9., y - 9., 18., 18., INK);
            rect(x - 6., y - 6., 12., 12., Color::Rgba(0.25, 0.83, 0.96, 1.));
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
            246.,
            23,
            JADE,
            &format!("{}     {found} / {}", lang.get_msg("orun-field"), client::orun::field::PAGES.len()),
        );
        line(
            510.,
            47.,
            606.,
            18,
            RUST,
            &if !away && self.signal.is_some() {
                format!("PELAGOS    /    P{contact}")
            } else {
                format!("PELAGOS    /    P{contact}     ·     {}", lang.get_msg("orun-log-room"))
            },
        );
        if !away && let Some(signal) = self.signal && let Some(p) = self.location {
            let (key, colour, destination) = match signal {
                Signal::High => ("orun-refuge-high", JADE, refuge::landing()),
                Signal::Low => ("orun-refuge-rail", RUST, Port::Orun.berth()),
            };
            let label = format!("{}    /    {}", lang.get_msg(key), bearing(lang, destination - p));
            line(774., 47., 354., 16, colour, &label);
        }
        line(510., 78., 622., 28, INK, &lang.get_msg(route));
        line(555., 144., 190., 17, INK, &lang.get_msg("orun-log-orange"));
        line(935., 144., 178., 17, INK, &lang.get_msg("orun-log-yellow"));
        if walk == Walk::Flooded {
            line(818., 310., 130., 17, JADE, "42 m");
        } else if span.is_some() {
            line(793., 151., 130., 17, JADE, "26 m");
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
        if let Some((label, eta)) = client::orun::VoyageCard::relay_status(chart, self.now) {
            let args = i18n::fluent_args! {
                "relay" => eta,
                "flow" => (chart.latch_until.unwrap_or(self.now) - self.now + 999).max(0) / 1000,
            };
            let status = lang.get_msg_ctx(label, &args);
            let colour = if chart.sample.is_none() && chart.pour_due().is_none() { RUST } else { JADE };
            line(510., 429., 608., 18, colour, &status);
        } else {
            line(510., 429., 608., 19, INK, &lang.get_msg(next));
        }
        let tide = self.tide_note(lang);
        if let Some(label) = &tide {
            line(510., 461., 610., 17, if self.pressure { JADE } else { RUST }, label);
        } else if chart.relay.is_some() {
            line(510., 461., 610., 17, INK, &lang.get_msg("orun-relay-key"));
        }
        if let Some(key) = self.tool_key() {
            let note = tide.is_some() || chart.relay.is_some();
            line(510., if note { 482. } else { 473. }, 610., 16, JADE, &lang.get_msg(key));
        }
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
        if let Some(record) = self.smith_record(lang) {
            line(510., 618., 610., 17, JADE, &record);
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

impl Log<'_> {
    fn smith_record(&self, lang: &Localization) -> Option<String> {
        if let Some(s) = self.kiln.smith {
            let key = if s.aboard.is_some() { "orun-temper-aboard" }
                else if self.kiln.spare { "orun-temper-ready-log" }
                else { "orun-temper-log" };
            Some(lang.get_msg_ctx(key, &i18n::fluent_args!{"count"=>s.forged.to_string()}).into_owned())
        } else {
            self.kiln.spare.then(|| lang.get_msg("orun-temper-stock").into_owned())
        }
    }

    fn tide_note(&self, lang: &Localization) -> Option<String> {
        use common_net::msg::orun::voyage::tide::Tide;
        if self.chart.port != Port::Orun || self.chart.first.is_none() {
            return None;
        }
        let key = match self.chart.tide(self.now) {
            Tide::Low => {
                let seconds = (self.chart.window(self.now).1 - self.now + 999) / 1000;
                return Some(lang.get_msg_ctx("orun-quay-low", &i18n::fluent_args! {
                    "seconds" => seconds
                }).into_owned());
            },
            Tide::Falling(_) => "orun-quay-falling",
            _ if !self.pressure => "orun-quay-spill",
            Tide::High => "orun-quay-crest",
            Tide::Rising(_) => "orun-quay-rising",
        };
        Some(lang.get_msg(key).into_owned())
    }

    fn tool_key(&self) -> Option<&'static str> {
        match (self.chart.tools.collar, self.chart.tools.timing) {
            (true,true) => Some("orun-kiln-both"),
            (true,false) => Some("orun-kiln-collar"),
            (false,true) => Some("orun-kiln-learned"),
            _ => None,
        }
    }

    fn furnace(
        &self, ui: &mut UiCell<'_>, root: Id, ids: &[Id], lang: &Localization,
        font: conrod_core::text::font::Id, found: usize, contact: i64,
    ) {
        use common_net::msg::orun::voyage::furnace::{self, Choice, Face};
        let chart = self.chart;
        let trip = chart.passage.as_ref().unwrap();
        let beat = furnace::beat(self.now);
        let face = chart.face();
        let next = match face {
            _ if chart.port == Port::Orun => "orun-kiln-arrive",
            _ if self.now >= trip.closes() => "orun-kiln-back",
            Face::Crust => "orun-kiln-fork-log",
            Face::Split => "orun-kiln-trade",
            Face::Cut(_) if chart.strike.is_some_and(|s| s.voyage != trip.id) => "orun-kiln-spent",
            Face::Cut(Choice::Mine) => "orun-kiln-amber",
            Face::Cut(Choice::Vent) => "orun-kiln-blue",
        };
        let point = |p: Vec3<f32>| {
            let r = p - Station::Jetty.pos();
            (819. + 14. * f64::from(r.x), 364. - 9. * f64::from(r.y))
        };
        let mut shapes = ids[..42].iter().copied();
        let mut rect = |x, y, w, h, c| {
            Rectangle::fill_with([w,h],c).top_left_with_margins_on(root,y,x)
                .set(shapes.next().unwrap(),ui);
        };
        let clay = Color::Rgba(0.91,0.80,0.66,1.);
        let gold = Color::Rgba(0.96,0.62,0.16,1.);
        rect(510.,128.,618.,285.,clay);
        rect(815.,220.,8.,145.,INK);
        rect(595.,216.,448.,8.,INK);
        for i in 0..3 {
            rect(692.+i as f64*26.,316.-i as f64*8.,16.,22.+i as f64*8.,
                if beat == i+1 { JADE } else { PAPER });
        }
        for (station,color) in [
            (Station::Vent,JADE), (Station::Whistle,if face==Face::Crust { RUST } else { INK }),
            (Station::Ore,gold), (Station::Jetty,INK),
        ] {
            let (x,y) = point(station.pos());
            let picked = matches!((face, station), (Face::Cut(Choice::Vent),Station::Vent)
                | (Face::Cut(Choice::Mine),Station::Ore));
            if picked { rect(x-20.,y-20.,40.,40.,INK); }
            rect(x-15.,y-15.,30.,30.,PAPER);
            rect(x-10.,y-10.,20.,20.,color);
        }
        if chart.port == Port::Mordane && let Some(p) = self.location {
            let (x,y) = point(p);
            if (522.0..1116.).contains(&x) && (140.0..401.).contains(&y) {
                rect(x-7., y-7.,14.,14.,INK);
                rect(x-4., y-4.,8.,8.,conrod_core::color::WHITE);
            }
        }
        rect(510.,501.,618.,2.,LEAF);
        rect(510.,685.,618.,2.,LEAF);
        let mut words = ids[42..].iter().copied();
        let mut line = |x,y,w,size,color,s:&str| {
            Text::new(s).w(w).font_id(font).font_size(size).color(color)
                .top_left_with_margins_on(root,y,x).set(words.next().unwrap(),ui);
        };
        line(52.,54.,246.,23,JADE,&format!("{}     {found} / {}", lang.get_msg("orun-field"), client::orun::field::PAGES.len()));
        line(510.,47.,606.,18,RUST,&format!("{}    /    M{contact}", lang.get_msg("orun-kiln-title")));
        line(510.,78.,622.,28,INK,&lang.get_msg("orun-kiln-caves"));
        if let Some(label) = self.tide_note(lang) {
            line(510.,114.,610.,17,if self.pressure { JADE } else { RUST },&label);
        }
        for (x,key) in [(539.,"orun-kiln-west"),(760.,"orun-kiln-middle"),(986.,"orun-kiln-east")] {
            line(x,158.,140.,17,INK,&lang.get_msg(key));
        }
        for x in [682.,907.] { line(x,241.,80.,17,INK,"16 m"); }
        line(842.,354.,185.,17,INK,&lang.get_msg("orun-log-ferry"));
        line(510.,429.,610.,19,INK,&lang.get_msg(next));
        let hint = if chart.port == Port::Orun { "orun-kiln-road" }
            else if matches!(face, Face::Cut(_)) || self.now >= trip.closes() { "orun-kiln-back" }
            else if face == Face::Crust { "orun-kiln-follow" }
            else if self.kiln.taken || self.kiln.smith.is_some() { "orun-temper-empty" }
            else { "orun-kiln-count" };
        line(510.,472.,610.,17,JADE,&lang.get_msg_ctx(hint,&i18n::fluent_args!{"beat"=>beat}));
        line(510.,525.,610.,18,RUST,&lang.get_msg("orun-kiln-options"));
        line(510.,569.,610.,18,JADE,&lang.get_msg("orun-kiln-west-log"));
        line(510.,622.,610.,18,INK,&lang.get_msg("orun-kiln-east-log"));
        if let Some(record) = self.smith_record(lang) {
            line(510.,665.,610.,17,JADE,&record);
        } else if !self.kiln.taken {
            line(510.,665.,610.,17,JADE,&lang.get_msg("orun-temper-pot"));
        }
        line(510.,710.,610.,17,JADE,&lang.get_msg(self.tool_key().unwrap_or("orun-kiln-none")));
        if let Some(s) = chart.strike && let Some(f) = s.finish {
            let site = if f.choice == Choice::Vent { "orun-kiln-west" } else { "orun-kiln-east" };
            line(510.,758.,610.,17,RUST,&format!("M{}    /    {}    /    #{:08x} + #{:08x}",
                s.encounter,lang.get_msg(site),s.keeper.as_fields().0,f.keeper.as_fields().0));
        }
    }
}
