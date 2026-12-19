use super::*;
use crate::ui::ice::RawFont;
use common::assets::AssetExt;
use conrod_core::{
    UiBuilder,
    event::Input,
    input::{Button as Mouse, Motion, MouseButton},
    render::PrimitiveKind,
    text::Font,
};
use image::{Rgb, RgbImage};

#[test]
fn bilingual_pages_click_through_and_show_real_glyphs() {
    let notes = serde_json::from_str::<Vec<client::orun::field::Note>>(r#"[
        {"observed":["Shed","Intervention","Bond"],"sign":"Bond","individual":"884991bd-9052-4877-a19e-7a19eb4bfa23","first":1797500000,"last":1797590000,"visits":3,"revision":23},
        {"observed":["Open"],"sign":"Open","individual":"a315feea-093a-4b17-9acc-f462fde03dea","first":1797500000,"last":1797590000,"visits":3,"revision":25},
        {"observed":["Cross"],"sign":"Cross","individual":null,"first":1797500000,"last":1797580000,"visits":2,"revision":20},
        {"observed":["Whistle"],"sign":"Whistle","individual":"b8de736e-545b-4501-9471-ee7e8a9aac12","first":1797500000,"last":1797500000,"visits":1,"revision":2}
    ]"#).unwrap();
    for locale in ["en", "zh-Hans"] {
        let handle = i18n::LocalizationHandle::load_expect(locale);
        let lang = handle.read();
        let delta = common_net::msg::orun::spray::mark() - common::orun::feet(common::orun::SITES[0].1);
        assert_eq!(nell::bearing(&lang,delta),format!("{}  ·  1 m",lang.get_msg("orun-field-s")));
        assert_eq!(nell::bearing(&lang,Vec3::zero()),lang.get_msg("orun-field-here"));
        let raw = RawFont::load(&lang.fonts()["cyri"].asset_key)
            .unwrap()
            .cloned();
        let mut ui = UiBuilder::new([1198., 838.]).build();
        let font = ui.fonts.insert(Font::from_bytes(raw.0).unwrap());
        let ids: Vec<_> = (0..WIDGETS)
            .map(|_| ui.widget_id_generator().next())
            .collect();
        let mut map = conrod_core::image::Map::new();
        let art = map.insert(());
        use common_net::msg::orun::voyage::{
            self, Branch, Chart, Passage, Port, Site, Sounding, Walk, Yield,
        };
        for (i, current) in PAGES.into_iter().chain([Page::Pleatwing; 53]).enumerate() {
            let mode = i.saturating_sub(PAGES.len() - 1);
            let turn = mode == 44;
            let vault = mode == 53;
            let mode = if vault { 17 } else { mode };
            let bulletin = mode.checked_sub(45);
            let mode = if turn { 11 } else if bulletin.is_some() { 6 } else { mode };
            let encounter = [1, 1, 3, 4, 4, 5][mode.min(5)];
            let mut chart = Chart::default();
            if (2..=5).contains(&mode) {
                let case = common::uuid::Uuid::new_v4();
                chart.first_landing = Some(1);
                chart.port = Port::Pelagos;
                chart.passage = Some(Passage {
                    id: case,
                    encounter,
                    opens: 0,
                    flooded: encounter == 4,
                    span: None,
                    deck: None,
                    crew: vec![],
                    packages: [[0; 32], voyage::package()],
                });
                chart.sounding = (mode >= 3).then_some(Sounding {
                    voyage: case,
                    encounter: 3,
                    active_ms: 3_077_015,
                    keeper: "b8de736e-545b-4501-9471-ee7e8a9aac12".parse().unwrap(),
                    branch: if mode == 5 {
                        Branch::Draw
                    } else {
                        Branch::Fish
                    },
                    result: if mode == 5 {
                        Yield::Stored
                    } else {
                        Yield::Shoal
                    },
                });
                chart.latch_until = Some(5000);
                if mode == 2 {
                    chart.latch_until = Some(voyage::FLOW);
                    chart.passage.as_mut().unwrap().crew.push(voyage::Seat {
                        keeper: common::uuid::Uuid::from_u128(1),
                        kit: Some(voyage::Kit::Sling(common::uuid::Uuid::from_u128(2))),
                        cargo: Some(case),
                    });
                    chart.relay = Some(voyage::relay::Relay {
                        started: 0, opened: 0, delivered: None,
                        feet: (2..=22).map(|x| Vec3::new(x, 17, 2)).collect(),
                    });
                }
                if matches!(mode, 3 | 4) {
                    chart.latch_until = None;
                    chart.ink = Some(voyage::Ink {
                        voyage: case,
                        encounter,
                        west: chart.sounding.unwrap().keeper,
                        start_ms: 4000,
                        reading: (mode == 4).then_some(voyage::Reading {
                            east: "23f2409a-545b-4501-9471-ee7e8a9aac12".parse().unwrap(),
                            active_ms: 12100,
                            revision: 61,
                            span: voyage::SHORE_SPAN,
                            drop: voyage::SHORE_DROP,
                        }),
                    });
                }
                if mode >= 3 {
                    chart.salt = Some(voyage::SaltMark {
                        keeper: chart.sounding.unwrap().keeper, voyage: case, encounter,
                        active_ms: 3800, revision: 42, choice: voyage::SaltUse::Study,
                    });
                }
                if mode == 4 {
                    chart.site = Site::Installed;
                    let span = voyage::Crossing {
                        author: chart.sounding.unwrap().keeper,
                        source: common::orun::work::plan::Span { length: 9, rise: 2, spacing: 2, footings: true },
                        length: 5,
                    };
                    chart.passage.as_mut().unwrap().span = Some(span);
                    assert_eq!(chart.installed_span(), Some(span));
                    assert_eq!(chart.walk(), Walk::Bridged);
                }
            }
            if (15..=16).contains(&mode) || mode == 31 {
                use voyage::furnace::{self, Choice, Finish, Strike};
                let keeper = "b8de736e-545b-4501-9471-ee7e8a9aac12".parse().unwrap();
                chart.port = Port::Mordane;
                chart.passage = Some(Passage {
                    id: keeper, encounter, opens: 0, flooded: false, span: None, deck: None, crew: vec![],
                    packages: [[0; 32], furnace::package()],
                });
                chart.strike = Some(Strike {
                    voyage: keeper, encounter, keeper, active_ms: 1120, revision: 41,
                    finish: (mode == 16).then_some(Finish {
                        keeper, choice: Choice::Vent, revision: 42, active_ms: 2190,
                    }),
                });
                chart.tools.collar = true;
            }
            if mode >= 42 {
                chart.first = Some(100);
                chart.tools.collar = true;
            }
            if (28..=30).contains(&mode) {
                chart.first=Some(100_000);
                chart.first_landing=Some(1);
            }
            let portrait = crate::scene::field_portrait(current);
            let mut ink = 0;
            for (x, y, c) in portrait.enumerate_pixels() {
                if c[3] > 0 {
                    assert!(
                        x > 0 && y > 0 && x < 159 && y < 159,
                        "{current:?} clipped at {x},{y}"
                    );
                    ink += 1;
                }
            }
            assert!(ink > 800, "{current:?} only covers {ink} pixels");
            let sheet = Sheet {
                lang: &lang,
                portrait: Some(art),
                font,
                current,
                notes: &notes,
                home: mode != 31,
                compass: (25..=34).contains(&mode).then(|| {
                    use client::orun::{nell::vane::Trace, pump::{Pulse, survey::{Survey, Wake, WATCH}}};
                    let trace=match mode {
                        28 => Trace::Ring, 29 => Trace::Wake, 30 => Trace::LastWatch, 33 | 34 => Trace::Stair, _ => Trace::Nell,
                    };
                    let mut p=Pulse {
                        ms: if mode==31 { 1_215_000 } else { WATCH + 61_000 },
                        sight: (mode>=26 && mode!=27).then_some(93),
                        notes: i32::from(mode>=28),
                        irrigated:mode>=28,
                        survey:Survey {
                            sight_ms: (mode>=28).then_some(17_000),
                            wake: (mode>=27).then_some(Wake { ms:810_000, revision:98,
                                from:Port::Pelagos,encounter:1 }),
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    if mode==26 { p.notes=1; }
                    if mode == 34 {
                        p = Pulse { ms: 124_000, ..Default::default() };
                    }
                    if matches!(mode, 33 | 34) {
                        use common::orun::step::{Direction, Feet};
                        let dir = if mode == 33 { Direction::West } else { Direction::East };
                        p.joint.step.observe(121, 2, true, Feet {
                            paused: Some(dir), crossed: Some(dir), load: 2, ..Default::default()
                        });
                    }
                    compass::Page {
                        pinned:mode==30,fitted:(28..=33).contains(&mode),trace,chart:&chart,pulse:(mode!=32).then_some(p),
                        position: Some(if mode == 31 {
                            Port::Mordane.berth()
                        } else {
                            common::orun::feet(common::orun::SITES[0].1)
                        }),
                    }
                }),
                nell: (17..=24).contains(&mode).then(|| {
                    use client::orun::nell::{
                        Card, Ink, Stop,
                        rinse::{Print, Rubbing, Trail},
                    };
                    nell::Page {
                        rubbings: [true; 4],
                        view: match mode {
                            _ if vault => FieldView::Sunvault,
                            24 => FieldView::DryCopy,
                            21..=23 => FieldView::Rubbing,
                            _ => FieldView::Nell,
                        },
                        card: Card {
                            founder: (mode == 17).then(|| common::orun::ArchCredit::new(
                                common::uuid::Uuid::nil(), 22, Some("Mariner"),
                            )),
                            carpenter: matches!(mode, 17 | 21).then(|| {
                                let mut credit = common::orun::ArchCredit::new(
                                    common::uuid::Uuid::nil(), 437, Some("Mariner"),
                                );
                                credit.mill = (mode == 17).then(|| common::orun::crew::caravan::Waybill {
                                    dispatch: common::uuid::Uuid::from_u128(32),
                                    lot: common::uuid::Uuid::from_u128(0xc08efa21 << 96),
                                    origin: 1, saw: Some(2), from: 2, deliveries: 2,
                                });
                                credit
                            }),
                            rubbing: Rubbing {
                                print: match mode {
                                    22 => Print::Rinse,
                                    23 | 24 => Print::Runner,
                                    _ => Print::Dry,
                                },
                                long: mode == 23,
                                stops: match mode {
                                    22 => 1,
                                    23 => 3,
                                    _ => 0,
                                },
                                ..Default::default()
                            },
                            trails: ["key", "whistle", "petal", "knocks", "pulse"].map(|clue| {
                                Ink {
                                    clue,
                                    delta: Vec3::new(-189., 134., 0.),
                                    done: false,
                                }
                            }),
                            guide: match mode {
                                21 => Some(Trail::Bench),
                                23 => Some(Trail::Paw),
                                _ => None,
                            },
                            lines: ["hand", "step", "fill", "flower", "pulse", "roof"].map(
                                |clue| Ink {
                                    clue,
                                    delta: Vec3::new(-189., 134., 0.),
                                    done: mode >= 19,
                                },
                            ),
                            next: (mode < 19).then_some(Stop::Wheel),
                            stamp: (mode != 18).then_some(common::character::register::Stamp {
                                entry: Default::default(),
                                request: common::uuid::Uuid::nil(),
                                starter: true,
                            }),
                            lead: Some(common::character::register::Keepsake::Book),
                            answered: mode >= 19,
                            heard: mode == 20,
                            quiet: false,
                            guest: mode == 18,
                            runner: (mode != 17).then_some((common::uuid::Uuid::nil(), "Pepper")),
                            count: if mode == 18 { 3 } else { 1 },
                        },
                        paw: 0,
                        draft: None,
                    }
                }),
                catchment: ((6..=14).contains(&mode) || (35..=41).contains(&mode)).then(|| {
                    use common::orun::watch::{Cause::*, Notice, Recovery, Watch};
                    let (cause, initial, remaining) = match mode {
                        7 => (Ridge, 1, 1),
                        8 => (Wash, 3, 2),
                        9 => (Bank, 6, 4),
                        10 => (Bed, 2, 1),
                        _ => (Hood, 1, 1),
                    };
                    let n = Notice { cause, number: 24, revision: 814, opened_ms: 147000, initial, remaining };
                    let last = Recovery {
                        notice: Notice { cause: Bed, number: 23, revision: 809, opened_ms: 96000,
                            initial: 2, remaining: 0 },
                        revision: 811,
                        observed_ms: 139000,
                    };
                    catchment::Reading {
                        reed: (mode >= 40).then(|| (client::orun::pump::Reed {
                            keeper: 12345, incident: 1024, service: client::orun::pump::Service::Dredge,
                            date: "2026-12-19".into(), xp: 25, clay: mode == 40,
                            remaining_ms: if mode == 40 { 604800000 } else { 0 },
                        }, mode == 40)),
                        pulse: (mode != 13).then_some(client::orun::pump::Pulse {
                            joint: {
                                use common::orun::sill::recovery::{Incident, Outcome, Work};
                                let mut j = common_net::msg::orun::pump::Joint::default();
                                if let Some(i) = bulletin {
                                    j.rinsed = i < 3;
                                    j.rinsed_units = if i >= 3 { 3 } else { 12 };
                                    j.mineral = if i == 2 { 4 } else { 0 };
                                }
                                if mode >= 35 {
                                    let start = Incident {
                                        number: 1024, revision: 817, supplied: 90, through: 0,
                                        load: 6, mineral: 1, irritation: 6, dry: true, injured: mode != 38,
                                    };
                                    j.exposed = true;
                                    j.rinsed = mode != 39;
                                    j.load = 3;
                                    if mode == 35 || mode == 38 {
                                        j.restoration.open = Some(start);
                                        j.flex = start.injured;
                                        j.irritation = 6;
                                    } else {
                                        let work = if mode == 37 { Work::default() }
                                            else { Work { support: 818, dredge: 819, siphon: 821 } };
                                        j.restoration.last = Some(Outcome {
                                            start, revision: 821, supplied: 141, work, new_marks: work.count(),
                                        });
                                        j.restoration.lessons = work;
                                    }
                                }
                                j
                            },
                            river_saw: (6..=12).contains(&mode).then(|| {
                                use common::orun::crew::caravan::{Gap, Leg, Run, Trail};
                                let farm = Vec3::new(1148, 1149, 164);
                                let intake = farm + Vec3::unit_y() * 34;
                                common_net::msg::orun::pump::RiverSaw {
                                    hand: bulletin.filter(|&i| (4..=5).contains(&i)).map(|i| common_net::msg::orun::pump::HandDrive {
                                        quarter: 3,
                                        seconds: if i == 4 { 23 } else { 15 },
                                        sheltered: i == 5,
                                    }),
                                    pos: farm + Vec3::unit_y() * 13,
                                    outfall: farm,
                                    end: if bulletin.is_some_and(|i| i == 1 || i == 2 || i >= 4) { None } else { Some(12) },
                                    notice: bulletin.map(|i| {
                                        use common::orun::crew::caravan::Price;
                                        use common_net::msg::orun::pump::FarmNotice;
                                        if i == 0 { FarmNotice::Collect }
                                        else if i >= 6 {
                                            FarmNotice::Restock {
                                                fitted: common::uuid::Uuid::from_u128(0x93b46a57 << 96),
                                                price: if i == 6 { Price::Three } else { Price::One },
                                                missing: if i == 6 { 0 } else { 2 },
                                            }
                                        }
                                        else if i >= 4 { FarmNotice::HandSaw }
                                        else {
                                            FarmNotice::Purchase {
                                                price: [Price::One, Price::One, Price::Two, Price::Three][i],
                                                missing: if i == 2 { 2 } else { 0 },
                                                mill_pair: (i != 3).then_some(common::uuid::Uuid::from_u128(0x93b46a57 << 96)),
                                            }
                                        }
                                    }),
                                    road: (mode == 10).then(|| {
                                        let cells = (1..=6).rev().map(|i| farm + Vec3::unit_y() * i).collect::<Vec<_>>();
                                        common_net::msg::orun::pump::PackRoad::from_path(&cells).unwrap()
                                    }),
                                    caravan: (mode != 6).then(|| Run {
                                        order: common::uuid::Uuid::new_v4(),
                                        carrier: common::uuid::Uuid::new_v4(),
                                        actor: common::uuid::Uuid::new_v4(),
                                        farm,
                                        pickup: if mode == 7 { farm + Vec3::unit_y() * 13 } else { intake },
                                        from_wheel: mode == 7,
                                        boards: common::uuid::Uuid::from_u128(0x93b46a57 << 96),
                                        price: if mode == 7 { common::orun::crew::caravan::Price::One }
                                            else { common::orun::crew::caravan::Price::Three },
                                        feet: (mode != 7).then_some(farm + Vec3::unit_y() * 6),
                                        leg: match mode {
                                            9 | 11 => Leg::Boards,
                                            10 => Leg::Recall,
                                            _ => Leg::Payment,
                                        },
                                        cursor: if mode == 7 { 0 } else { 6 },
                                        axis: if mode == 7 { common::orun::crew::LoadAxis::Free } else { common::orun::crew::LoadAxis::Y },
                                        surveyed: 810,
                                        trail: match mode {
                                            9 => Trail::Broken,
                                            11 if turn => Trail::Turn(farm + Vec3::unit_y() * 9 + Vec3::unit_z() * 2),
                                            11 => Trail::Occupied,
                                            8 | 12 => Trail::Gap(Gap {
                                                pos: farm + Vec3::unit_y() * 19,
                                                damage: 811,
                                                log: (mode == 12).then(common::uuid::Uuid::new_v4),
                                            }),
                                            _ => Trail::Clear,
                                        },
                                    }),
                                }
                            }),
                            watch: Watch {
                                current: ((7..=12).contains(&mode) || mode == 41).then_some(n),
                                last: (mode != 6).then_some(last),
                            },
                            sight: (mode == 14).then_some(154),
                            notes: i32::from(mode == 14),
                            irrigated: mode == 14,
                            ..Default::default()
                        }),
                        home: mode != 12,
                        forecast: Some(client::orun::NightPlan {
                            rows: 1,
                            draw: (mode == 10).then_some(0),
                            store: (mode == 10).then_some(2),
                        }),
                        position: Some(common::orun::feet(common::orun::SITES[0].1)),
                    }
                }),
                expedition: ((1..=5).contains(&mode) || (15..=16).contains(&mode) || mode >= 42).then(|| expedition::Log {
                    pressure: mode == 42,
                    signal: match mode {
                        42 => Some(voyage::refuge::Signal::High),
                        43 => Some(voyage::refuge::Signal::Low),
                        _ => None,
                    },
                    chart: &chart,
                    kiln: {
                        use common_net::msg::orun::temper::{Kiln, Smith};
                        let mut kiln = Kiln::default();
                        if mode == 16 || mode == 3 {
                            let id = chart.passage.as_ref().unwrap().id;
                            kiln.taken = true;
                            kiln.smith = Some(Smith {
                                id, keeper: id, forged: if mode == 3 { 12 } else { 0 },
                                aboard: (mode == 16).then_some(id),
                            });
                            kiln.spare = mode == 3;
                        }
                        kiln
                    },
                    now: match mode { 2 => 13000, 3 => 8000, 4 => 13000, 15 | 16 => 2310, _ => 123 },
                    location: Some(if mode >= 42 { voyage::refuge::landing() + Vec3::new(5820., -4960., 0.) } else if mode >= 15 { voyage::furnace::furnace(-9, 16) } else { voyage::delta(9, 8) }),
                    source: (mode >= 2).then(|| "P1 · 102s · #9acc08a2".to_owned()),
                }),
                delta: Some(Vec3::new(15., -14., 0.)),
                entry: 0,
                pinned: false,
            };
            let draw = |ui: &mut conrod_core::Ui| {
                let ui = &mut ui.set_widgets();
                sheet.paint(ui, ui.window, &ids)
            };
            assert!(draw(&mut ui).is_none());
            let mut image = RgbImage::new(1198, 838);
            let mut stream = ui.draw();
            let mut labels = 0;
            while let Some(p) = stream.next() {
                match p.kind {
                    PrimitiveKind::Image { .. } => {
                        let left = (599. + p.rect.left()) as u32;
                        let top = (419. - p.rect.top()) as u32;
                        for (x, y, c) in portrait.enumerate_pixels() {
                            let dst = image.get_pixel_mut(left + x, top + y);
                            let a = f32::from(c[3]) / 255.;
                            for (d, v) in dst.0.iter_mut().zip(c.0) {
                                *d = (a * f32::from(v) + (1. - a) * f32::from(*d)) as u8;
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
                    PrimitiveKind::TrianglesSingleColor { color, triangles } => {
                        // The wax circles are triangle fans. Sample their covered pixels
                        // so the offline diary proof includes the same seals as the HUD.
                        let c = Rgb([color.0, color.1, color.2].map(|v| (v * 255.) as u8));
                        for t in triangles {
                            let p = t.0.map(|[x, y]| [599. + x, 419. - y]);
                            let edges = [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])];
                            let bounds = |dim: usize| {
                                let v = p.map(|pt| pt[dim]);
                                v.into_iter().fold(f64::INFINITY, f64::min) as u32
                                    ..v.into_iter().fold(f64::NEG_INFINITY, f64::max).ceil() as u32
                            };
                            for y in bounds(1) {
                                for x in bounds(0) {
                                    let sides = edges.map(|([a, b], [c, d])| {
                                        (c - a) * (y as f64 + 0.5 - b)
                                            - (d - b) * (x as f64 + 0.5 - a)
                                    });
                                    if sides.iter().all(|s| *s >= 0.)
                                        || sides.iter().all(|s| *s <= 0.)
                                    {
                                        image.put_pixel(x, y, c);
                                    }
                                }
                            }
                        }
                    },
                    PrimitiveKind::Text { color, text, .. } => {
                        labels += 1;
                        let [r, g, b, _] = color.to_byte_fsa();
                        for glyph in text.positioned_glyphs(1.) {
                            assert_ne!(glyph.id().0, 0, "{locale} {current:?} {:?}", p.rect);
                            if let Some(bb) = glyph.pixel_bounding_box() {
                                assert!(
                                    bb.min.x >= 0
                                        && bb.min.y >= 0
                                        && bb.max.x <= 1198
                                        && bb.max.y <= 838
                                );
                                if (35..=41).contains(&mode) && p.rect.left() > -95. && p.rect.left() < 0.
                                    && (p.rect.top() - 348.).abs() < 1. {
                                    assert!(bb.max.x < 791 && bb.max.y < 104, "{locale} refuge bearing {mode}");
                                }
                                if mode >= 42 && p.rect.left() > 162. && p.rect.top() > 342. {
                                    assert!(bb.max.x < 1135 && bb.max.y < 78, "{locale} refuge label {mode}");
                                }
                                if (bulletin.is_some() || (35..=41).contains(&mode))
                                    && p.rect.left() > -100. && p.rect.top() < -210. {
                                    assert!(bb.max.x < 1140 && bb.max.y < 775, "{locale} Spring Cut footer {mode}");
                                }
                                if (6..=16).contains(&mode) && p.rect.left() > 180. && p.rect.top() > 328. {
                                    assert!(bb.max.y < 108 && bb.max.x < 1172,
                                        "{locale} water forecast outside header");
                                }
                                if mode == 0 && (419. - p.rect.top() - 222.).abs() < 1. {
                                    assert!(
                                        bb.max.y < 374,
                                        "{locale} {current:?} guide overlaps notes"
                                    );
                                }
                                glyph.draw(|x, y, a| {
                                    let dst = image
                                        .get_pixel_mut(bb.min.x as u32 + x, bb.min.y as u32 + y);
                                    for (d, v) in dst.0.iter_mut().zip([r, g, b]) {
                                        *d = (a * f32::from(v) + (1. - a) * f32::from(*d)) as u8;
                                    }
                                });
                            }
                        }
                    },
                    _ => {},
                }
            }
            drop(stream);
            assert!(labels >= 20, "{locale} {mode} {labels}");
            if locale == "en"
                && let Some(dir) = std::env::var_os("ORUN_FIELD_DIR")
            {
                std::fs::create_dir_all(&dir).unwrap();
                if current == Page::Moltbag {
                    image.save(std::path::Path::new(&dir).join("055-page.png")).unwrap();
                }
                portrait
                    .save(std::path::Path::new(&dir).join(format!("{}.png", current.number())))
                    .unwrap();
            }
            if mode > 0 {
                if let Some(dir) = std::env::var_os("ORUN_FIELD_DIR") {
                    image
                        .save(std::path::Path::new(&dir).join(format!("{}-{mode}-{locale}.png", if vault { "vault" } else if let Some(i) = bulletin { ["ready", "offer", "short", "rush", "hand-open", "hand-dry", "refill", "refill-short"][i] } else if turn {"watch-turn"} else if mode>=42 {"log"} else if mode>=35 {"watch"} else if mode>=25 {"vane"} else if mode>=17 {"nell"} else if (6..=14).contains(&mode) { "watch" } else { "log" })))
                        .unwrap();
                }
            }
            if (17..=34).contains(&mode) {
                let mut click = |x: f64, y: f64| {
                    ui.handle_event(Input::Motion(Motion::MouseCursor { x: x - 599., y: 419. - y }));
                    ui.handle_event(Input::Press(Mouse::Mouse(MouseButton::Left)));
                    ui.handle_event(Input::Release(Mouse::Mouse(MouseButton::Left)));
                    draw(&mut ui)
                };
                use client::orun::nell::Pencil;
                if mode >= 25 {
                    use client::orun::nell::vane::Trace;
                    let press = click(606.,440.);
                    match mode {
                        26|27 => assert!(matches!(press,Some(Event::Mark(Pencil::FitVane)))),
                        28 => assert!(matches!(press,Some(Event::View(FieldView::Compass(Trace::Wake))))),
                        29 => assert!(matches!(press,Some(Event::View(FieldView::Compass(Trace::LastWatch))))),
                        30 | 33 => assert!(matches!(press,Some(Event::View(FieldView::Compass(Trace::Nell))))),
                        31 => assert!(matches!(press,Some(Event::View(FieldView::Compass(Trace::Ring))))),
                        _ => assert!(press.is_none()),
                    }
                    if mode!=32 {
                        assert!(matches!(click(997.,762.),Some(Event::View(FieldView::Expedition))));
                        if (28..=33).contains(&mode) {
                            assert!(matches!(click(643.,762.),Some(Event::TrackVane(on)) if on==(mode!=30)));
                        } else {
                            assert!(matches!(click(643.,762.),Some(Event::View(FieldView::Catchment))));
                        }
                    }
                    continue;
                }
                if vault {
                    assert!(matches!(click(1030., 53.), Some(Event::View(FieldView::Nell))));
                    continue;
                }
                if mode == 17 {
                    assert!(matches!(click(854., 53.), Some(Event::View(FieldView::Sunvault))));
                }
                assert!(
                    matches!(click(1030., 53.),Some(Event::View(view)) if view == if mode<21 {FieldView::Rubbing} else {FieldView::Nell})
                );
                if mode >= 21 {
                    use client::orun::nell::rinse::Trail;
                    if mode >= 22 {
                        assert!(
                            matches!(click(854.,53.),Some(Event::View(view)) if view == if mode==24 { FieldView::Rubbing } else { FieldView::DryCopy })
                        );
                    }
                    assert!(
                        matches!(click(954.,747.),Some(Event::Mark(Pencil::LongRinse(long))) if long==(mode!=23))
                    );
                    assert!(
                        matches!(click(595.,747.),Some(Event::Mark(Pencil::Pin(pin))) if pin==(mode!=21).then_some(Trail::Bench))
                    );
                    assert_eq!(
                        matches!(
                            click(1032., 588.),
                            Some(Event::Mark(Pencil::Pin(Some(Trail::Bowl))))
                        ),
                        mode == 23
                    );
                    for (i, trail) in [Trail::Hub, Trail::Petal, Trail::Paw]
                        .into_iter()
                        .enumerate()
                    {
                        let result = click(1052., 178. + 134. * i as f64);
                        if mode == 21 || mode == 24 {
                            assert!(result.is_none());
                        } else {
                            assert!(
                                matches!(result,Some(Event::Mark(Pencil::Pin(pin))) if pin==(mode!=23 || i!=2).then_some(trail))
                            );
                        }
                    }
                    continue;
                }
                assert_eq!(
                    matches!(click(590., 754.), Some(Event::Mark(Pencil::Quiet(true)))),
                    mode < 20
                );
                assert_eq!(
                    matches!(click(880., 755.), Some(Event::Mark(Pencil::TurnLead))),
                    mode == 17
                );
                if mode == 18 {
                    assert!(matches!(click(675., 170.), Some(Event::Paw(1))));
                    assert!(
                        matches!(click(1050., 205.), Some(Event::Mark(Pencil::Name(_, s))) if s == "Pepper")
                    );
                }
                assert_eq!(matches!(click(880., 755.), Some(Event::Listen)), mode >= 19);
            }
            if current == Page::Pleatwing && mode == 0 {
                if let Some(dir) = std::env::var_os("ORUN_FIELD_DIR") {
                    std::fs::create_dir_all(&dir).unwrap();
                    image
                        .save(std::path::Path::new(&dir).join(format!("field-{locale}.png")))
                        .unwrap();
                }
                let mut click = |x: f64, y: f64| {
                    ui.handle_event(Input::Motion(Motion::MouseCursor {
                        x: x - 599.,
                        y: 419. - y,
                    }));
                    ui.handle_event(Input::Press(Mouse::Mouse(MouseButton::Left)));
                    ui.handle_event(Input::Release(Mouse::Mouse(MouseButton::Left)));
                    draw(&mut ui)
                };
                assert!(matches!(
                    click(645., 734.),
                    Some(Event::Track(Some(Page::Pleatwing)))
                ));
                assert!(matches!(
                    click(950., 734.),
                    Some(Event::Inspect(Page::Pleatwing, 1))
                ));
                assert!(matches!(click(376.,63.),Some(Event::View(FieldView::Compass(_)))));
                assert!(matches!(click(106., 762.), Some(Event::View(FieldView::Nell))));
                assert!(matches!(click(224., 762.), Some(Event::View(FieldView::Expedition))));
                assert!(matches!(click(332., 762.), Some(Event::View(FieldView::Catchment))));
                assert!(matches!(
                    click(224., 126.),
                    Some(Event::Inspect(Page::Dewgullet, 0))
                ));
            }
        }
    }
}
