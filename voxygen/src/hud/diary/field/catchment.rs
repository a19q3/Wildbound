//! A bearing and two possible responses to the same measurement the room sees.
use super::*;
use common::orun::{
    jug, sill,
    watch::{Cause, Notice},
};
use common_net::msg::orun::{pump::{self, FarmNotice}, terrace::Spot};

fn site(cause: Cause) -> (&'static str, Vec3<f32>) {
    match cause {
        Cause::Ridge => ("ridge", sill::ridge_target()),
        Cause::Wash => ("wash", sill::brush_target()),
        Cause::Bank => ("bank", pump::plate()),
        Cause::Bed => ("bed", jug::bed()),
        Cause::Hood => ("hood", Spot::Hood.feet()),
    }
}

pub(in crate::hud) fn hint(
    ui: &mut UiCell<'_>,
    ids: &crate::hud::Ids,
    fonts: &crate::hud::Fonts,
    lang: &Localization,
    n: Notice,
    pos: Vec3<f32>,
    key: &str,
) {
    let (site, target) = site(n.cause);
    let label = format!(
        "[{key}]   {}   {}   /   {}",
        lang.get_msg(&format!("orun-watch-{site}")),
        n.remaining,
        bearing(lang, target - pos)
    );
    Rectangle::fill_with([354., 36.], PAPER)
        .top_left_with_margins_on(ui.window, 102., 18.)
        .set(ids.field_pin, ui);
    Text::new(&label)
        .font_id(fonts.cyri.conrod_id)
        .font_size(fonts.cyri.scale(15))
        .color(RUST)
        .middle_of(ids.field_pin)
        .graphics_for(ids.field_pin)
        .set(ids.field_distance, ui);
}

pub(super) struct Reading {
    pub reed: Option<(pump::Reed, bool)>,
    pub pulse: Option<pump::Pulse>,
    pub forecast: Option<client::orun::NightPlan>,
    pub position: Option<Vec3<f32>>,
    pub home: bool,
}

impl Reading {
    pub(super) fn paint(
        &self,
        ui: &mut UiCell<'_>,
        root: Id,
        ids: &[Id],
        lang: &Localization,
        font: conrod_core::text::font::Id,
        found: usize,
    ) {
        let live = self.pulse.filter(|_| self.home);
        let alarm = live.and_then(|p| p.watch.current);
        let care = live.map(|p| p.joint)
            .filter(|j| j.restoration.open.is_some() || crate::scene::spring_call(*j));
        let bulletin = live.filter(|_| care.is_none()).and_then(|p| {
            let saw = p.river_saw?;
            Some((saw, saw.notice?, p.joint.wash().through))
        });
        let mut rects = ids[..48].iter().copied();
        let mut rect = |x, y, w, h, color| {
            Rectangle::fill_with([w, h], color)
                .top_left_with_margins_on(root, y, x)
                .set(rects.next().unwrap(), ui);
        };
        rect(510., 108., 618., 2., LEAF);
        rect(510., 626., 618., 2., LEAF);
        if let Some(n) = alarm {
            let slots = n.initial.max(n.remaining).clamp(1, 6);
            let width = 626. / f64::from(slots);
            for i in 0..slots {
                rect(
                    510. + f64::from(i) * width,
                    263.,
                    width - 8.,
                    10.,
                    if i < n.remaining { RUST } else { LEAF },
                );
            }
            rect(510., 371., 4., 94., JADE);
            rect(510., 496., 4., 74., RUST);
        }
        if let Some((_, active)) = &self.reed {
            // A section through the spring with the three ribs above the return flow.
            let stamp = if *active && self.home { JADE } else { RUST };
            rect(510., 578., 43., 41., stamp);
            for (x, y, w, h) in [
                (5., 20., 6., 4.), (9., 13., 5., 8.), (13., 9., 6., 4.),
                (18., 6., 8., 4.), (25., 9., 6., 4.), (30., 13., 5., 8.),
                (34., 20., 5., 4.), (16., 16., 3., 6.), (21., 13., 3., 9.),
                (26., 16., 3., 6.), (5., 28., 10., 3.), (15., 31., 10., 3.),
                (25., 28., 12., 3.),
            ] {
                rect(510. + x, 578. + y, w, h, PAPER);
            }
            // A pressed reed to the right of the impression.
            rect(565., 586., 2., 32., JADE);
            rect(563., 577., 6., 14., RUST);
            for i in 0..6 {
                let d = f64::from(i) * 2.;
                rect(566. + d, 611. - d, 3., 4., JADE);
            }
        }
        if let Some((_, _, flow)) = bulletin {
            for i in 0..3 {
                rect(1016. + f64::from(i) * 39., 657., 34., 8., if i < flow { JADE } else { LEAF });
            }
        }
        let mut words = ids[48..].iter().copied();
        let mut line = |x, y, width, size, color, s: &str| {
            Text::new(s)
                .w(width)
                .font_id(font)
                .font_size(size)
                .color(color)
                .top_left_with_margins_on(root, y, x)
                .set(words.next().unwrap(), ui);
        };
        let msg = |key: &str| lang.get_msg(&format!("orun-watch-{key}")).into_owned();
        line(
            52.,
            54.,
            246.,
            23,
            JADE,
            &format!("{}     {found} / {}", lang.get_msg("orun-field"), client::orun::field::PAGES.len()),
        );
        if let Some(signal) = live.and_then(|p| p.refuge()) {
            use common_net::msg::orun::voyage::refuge::{self, Signal};
            let (key, ink) = match signal {
                Signal::High => ("orun-refuge-high", JADE),
                Signal::Low => ("orun-refuge-low", RUST),
            };
            let mut label = lang.get_msg(key).into_owned();
            if let Some(p) = self.position {
                label.push_str("  /  ");
                label.push_str(&bearing(lang, refuge::landing() - p));
            }
            line(510., 41., 279., 20, JADE, &msg("heading"));
            line(510., 71., 274., 14, ink, &label);
        } else {
            line(510., 55., 279., 21, JADE, &msg("heading"));
        }
        if let Some(plan) = self.forecast.filter(|_| live.is_some()) {
            line(
                800.,
                41.,
                334.,
                18,
                INK,
                &format!("{}   {} / 2", msg("night"), plan.rows),
            );
            let mut changes = Vec::new();
            for (key, value) in [("draw", plan.draw), ("store", plan.store)] {
                if let Some(n) = value {
                    changes.push(format!("{}  {n}/2", msg(key)));
                }
            }
            let detail = if changes.is_empty() {
                msg("passive")
            } else {
                changes.join("   ·   ")
            };
            line(800., 71., 334., 15, JADE, &detail);
        }
        if let Some(n) = alarm {
            let (key, target) = site(n.cause);
            let direction = self
                .position
                .map_or_else(String::new, |p| bearing(lang, target - p));
            line(
                510.,
                132.,
                618.,
                32,
                INK,
                &format!("{}    #{}", msg(key), n.number),
            );
            line(
                510.,
                185.,
                618.,
                20,
                JADE,
                &format!("{}     {}", msg(&format!("{key}-site")), direction),
            );
            line(
                510.,
                227.,
                618.,
                19,
                RUST,
                &format!(
                    "{}    {}      /      {}    {}",
                    msg("first"),
                    n.initial,
                    msg("now"),
                    n.remaining
                ),
            );
            line(510., 296., 618., 19, INK, &msg(&format!("{key}-cause")));
            for (y, color, path) in [(370., JADE, "a"), (495., RUST, "b")] {
                let choice = format!("{key}-{path}");
                line(532., y, 594., 21, color, &msg(&choice));
                line(
                    532.,
                    y + 34.,
                    594.,
                    18,
                    INK,
                    &msg(&format!("{choice}-detail")),
                );
            }
        } else {
            if let Some(j) = care {
                let wash = j.wash();
                let readings = lang.get_msg_ctx("orun-sill-meter", &i18n::fluent_args! {
                    "load" => i32::from(j.load), "peak" => i32::from(j.last_warning),
                    "wash" => i32::from(wash.through), "vent" => i32::from(wash.vent),
                });
                line(510., 149., 618., 30, RUST, &msg("tend"));
                line(510., 224., 618., 20, JADE, &readings);
            } else {
                let key = match live {
                    None if !self.home => "away",
                    None => "wait",
                    Some(p) => match p.river_saw {
                        Some(s) if s.caravan.is_some() => "mill-road",
                        Some(s) => match s.notice {
                            Some(FarmNotice::Restock { .. }) => "mill-refill",
                            Some(FarmNotice::HandSaw) => "mill-hand",
                            Some(FarmNotice::Collect) => "mill-finished",
                            Some(FarmNotice::Purchase { mill_pair: None, .. }) => "mill-urgent",
                            Some(FarmNotice::Purchase { .. }) => "mill-trade",
                            None => "quiet",
                        },
                        None => "quiet",
                    },
                };
                line(510., 149., 618., 30, INK, &msg(key));
                line(510., 224., 618., 20, JADE, &msg(&format!("{key}-detail")));
            }
            if let Some(pulse) = live {
                let direction = |target| self.position.map_or_else(String::new, |p| bearing(lang, target - p));
                let steps = [
                    ("roof", pump::ring(), pulse.sight.is_some()),
                    ("bowl", pump::trough(), pulse.notes > 0),
                    ("herbs", jug::bed(), pulse.irrigated),
                ];
                let found = steps.iter().filter(|(_, _, seen)| *seen).count();
                line(510., 309., 618., 22, RUST,
                    &format!("{}    {found} / 3", lang.get_msg("orun-ring-heart")));
                for (i, (clue, target, seen)) in steps.into_iter().enumerate() {
                    let y = 361. + 49. * i as f64;
                    line(510., y, 417., 18, INK, &msg(clue));
                    let status = if seen { msg("recorded") } else { direction(target) };
                    line(947., y, 181., 18, if seen { JADE } else { RUST }, &status);
                }
                let tip = if pulse.answered() {
                    let berth = common_net::msg::orun::voyage::Port::Orun.berth();
                    format!("{}    {}", lang.get_msg("orun-ring-passage"), direction(berth))
                } else {
                    msg("sequence")
                };
                line(510., 534., 618., 18, JADE, &tip);
            } else {
                line(510., 384., 618., 22, RUST, &msg("tip"));
                line(510., 432., 618., 19, INK, &msg("tip-detail"));
            }
        }
        if let Some((r, active)) = &self.reed {
            let work = match r.service {
                pump::Service::Dredge => "dredge",
                pump::Service::Support => "support",
                pump::Service::Siphon => "siphon",
            };
            let state = if !active { "reed-quiet" } else if self.home { "reed-live" } else { "reed-away" };
            let impression = lang.get_msg_ctx("orun-watch-reed", &i18n::fluent_args! {
                "keeper" => r.keeper.to_string(), "date" => r.date.as_str(),
                "xp" => r.xp.to_string(), "work" => msg(work), "number" => r.incident.to_string(),
            });
            line(590., 579., 538., 16, INK, &impression);
            let stock = if r.clay { "reed-clay" } else { "reed-spent" };
            line(590., 601., 538., 16, JADE, &format!("{}     /     {}", msg(state), msg(stock)));
        }
        // Keep the live water alarm and both remedies visible. Use the
        // recovery footer for bearings only while a shipment is open.
        if let Some((run, road)) = live.and_then(|p| {
            let saw = p.river_saw?;
            Some((saw.caravan?, saw.road))
        }) {
            use common::orun::crew::{caravan::{Leg, Trail}, centre};
            let direction = |cell| {
                self.position
                    .map_or_else(String::new, |p| bearing(lang, centre(cell) - p))
            };
            let stage = match run.leg {
                Leg::Payment if run.feet.is_none() => "loading",
                Leg::Payment if run.from_wheel => "wheel-logs",
                Leg::Payment => "logs",
                Leg::Boards => "boards",
                Leg::Recall => "recall",
            };
            let head = match run.trail {
                Trail::Clear => "animal",
                Trail::Occupied => "blocked",
                Trail::Broken => "broken",
                Trail::Turn(_) => "turn",
                Trail::Gap(gap) if gap.log.is_some() => "repair",
                Trail::Gap(_) => "gap",
            };
            let at = direction(run.mark());
            let to = direction(run.destination());
            let heading = format!("{}    {}    {}", msg(&format!("pack-{head}")), at,
                crate::hud::util::lot_mark(run.boards));
            let target = if run.leg == Leg::Payment {
                if run.from_wheel { "pack-mill" } else { "pack-intake" }
            } else {
                "pack-farm"
            };
            let address = match run.trail {
                Trail::Gap(gap) if gap.log.is_some() => msg("pack-terms"),
                Trail::Turn(p) => lang.get_msg_ctx("orun-watch-pack-clearance",
                    &i18n::fluent_args! { "height" => p.z - common::orun::SEA }).into_owned(),
                Trail::Clear if let Some(path) = road => {
                    let distance = lang.get_msg_ctx("orun-watch-pack-steps",
                        &i18n::fluent_args! { "steps" => i64::from(path.steps()) });
                    format!("{}    {}    {}", msg(target), to, distance)
                },
                _ => format!("{}    {}", msg(target), to),
            };
            line(
                510.,
                651.,
                618.,
                18,
                if run.trail != Trail::Clear { RUST } else { JADE },
                &heading,
            );
            let load = lang.get_msg_ctx(&format!("orun-watch-pack-{stage}"),
                &i18n::fluent_args! { "bid" => i32::from(run.price.logs()) });
            line(510., 691., 618., 23, INK, &load);
            line(510., 737., 618., 18, JADE, &address);
            return;
        }
        // Leave urgent recovery instructions in place. Once the joint is
        // stable again, show the next actual handoff and its bearing.
        if let Some((saw, notice, flow)) = bulletin {
            let (place, destination, title, instruction) = match notice {
                FarmNotice::HandSaw => {
                    let left = saw.hand.map_or(0, |d| i32::from(d.seconds));
                    let title = lang.get_msg_ctx("orun-watch-mill-hand-time",
                        &i18n::fluent_args! { "seconds" => left }).into_owned();
                    let hint = if saw.hand.is_some_and(|d| d.sheltered) {
                        "mill-hand-dry"
                    } else {
                        "mill-hand-open"
                    };
                    ("pack-mill", saw.pos, title, msg(hint))
                },
                FarmNotice::Collect => (
                    "pack-mill", saw.pos, msg("mill-ready"), msg("mill-collect"),
                ),
                FarmNotice::Purchase { price, missing, .. } | FarmNotice::Restock { price, missing, .. } => {
                    let (headline, lot) = match notice {
                        FarmNotice::Restock { fitted, .. } => ("mill-fitted", Some(fitted)),
                        FarmNotice::Purchase { mill_pair: Some(pair), .. } => ("mill-sale", Some(pair)),
                        _ => ("mill-stopped", None),
                    };
                    let batch = lot.map(crate::hud::util::lot_mark).unwrap_or_default();
                    let args = i18n::fluent_args! {
                        "price" => i32::from(price.logs()), "batch" => batch.as_str(),
                        "missing" => i32::from(missing),
                    };
                    let action = if missing > 0 { "mill-short" } else { "mill-supply" };
                    let note = |s: &str| lang.get_msg_ctx(&format!("orun-watch-{s}"), &args).into_owned();
                    ("pack-farm", saw.outfall, note(headline), note(action))
                },
            };
            let to = self.position.map_or_else(String::new, |p| {
                bearing(lang, common::orun::crew::centre(destination) - p)
            });
            let heading = format!("{}    {}", msg(place), to);
            let gauge = format!("{}  {flow}/3", msg("mill-flow"));
            line(510., 651., 386., 18, JADE, &heading);
            line(906., 651., 111., 18, if flow == 0 { RUST } else { JADE }, &gauge);
            line(510., 691., 618., 23, INK, &title);
            line(510., 737., 618., 18, JADE, &instruction);
            return;
        }
        let bank = live.and_then(|p| Some((p.river_saw?.outfall, p.joint.wash().through)));
        let label = if let Some((outfall, rate)) = bank {
            let to = self.position.map_or_else(String::new, |p| {
                bearing(lang, common::orun::crew::centre(outfall) - p)
            });
            format!("{}  {rate}/3   {to}", msg("outfall"))
        } else if care.is_some() {
            msg("wash-site")
        } else {
            msg("last")
        };
        line(510., 651., 618., 18, JADE, &label);
        if let Some(p) = live {
            let j = p.joint;
            let book = j.restoration;
            if crate::scene::spring_call(j) {
                line(510., 691., 618., 23, RUST, &msg("early"));
                let hint = if j.load > sill::LIMIT { "prop" } else { "gate" };
                let target = if hint == "gate" { common::orun::feet(common::orun::BOARD) } else { sill::brush_target() };
                let to = self.position.map_or_else(String::new, |pos| bearing(lang, target - pos));
                line(510., 737., 618., 18, INK, &format!("{}    {}", msg(hint), to));
                return;
            }
            if let Some(start) = book.open {
                let task = match j {
                    j if j.load > sill::LIMIT => "prop",
                    j if j.exposed && j.mineral >= 4 => "brush",
                    j if !j.rinsed => "gate",
                    j if j.flex && j.wash().vent > 0 && j.exposed && j.bank.siphon == sill::Siphon::Empty => "prime",
                    _ => "hold",
                };
                let title = if start.injured { "injury" } else { "prevent" };
                let progress = format!("#{}    {}    {}/3", start.number, msg(title), j.wash().through);
                line(510., 691., 618., 23, RUST, &progress);
                line(510., 737., 618., 18, INK, &msg(task));
                return;
            }
            if let Some(done) = book.last
                && p.watch.last.is_none_or(|r| r.notice.cause == Cause::Wash || r.revision <= done.revision)
            {
                let title = if done.start.injured { "healed" } else { "avoided" };
                let heading = format!("#{}    {}    {} {}/3", done.start.number, msg(title), msg("marks"), book.lessons.count());
                line(510., 691., 618., 22, INK, &heading);
                let mut causes = Vec::new();
                let work = done.work;
                for (revision, key) in [(work.support, "support"), (work.dredge, "dredge"), (work.siphon, "siphon")] {
                    if revision > 0 { causes.push(msg(key)); }
                }
                if causes.is_empty() { causes.push(msg("natural")); }
                if done.new_marks > 0 { causes.push(msg("learned")); }
                line(510., 737., 618., 18, JADE, &causes.join("   /   "));
                return;
            }
        }
        if let Some(r) = self.pulse.and_then(|p| p.watch.last) {
            let n = r.notice;
            let seconds = (r.observed_ms - n.opened_ms).max(0) / 1000;
            line(
                510.,
                691.,
                618.,
                23,
                INK,
                &format!(
                    "#{}    {}",
                    n.number,
                    msg(&format!("{}-clear", site(n.cause).0))
                ),
            );
            line(
                510.,
                737.,
                618.,
                18,
                JADE,
                &format!(
                    "{}  {}     ·     {}  {:02}:{:02}",
                    msg("first"),
                    n.initial,
                    msg("elapsed"),
                    seconds / 60,
                    seconds % 60
                ),
            );
        } else if let Some((_, rate)) = bank {
            let hint = if rate == 0 { "dry" } else { "wet" };
            line(510., 700., 618., 19, INK, &msg(&format!("outfall-{hint}")));
        } else {
            line(510., 700., 618., 19, INK, &msg("none"));
        }
    }
}
