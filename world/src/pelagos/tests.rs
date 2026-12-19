use super::*;
use common_net::msg::orun::voyage::delta;

#[test]
fn two_ports_have_four_dry_berths_and_a_walkable_reed_path() {
    assert!(ready(Port::Orun));
    assert!(ready(Port::Pelagos));
    let mut map = std::collections::HashMap::new();
    for p in (0..=18)
        .map(|y| delta(0, y))
        .chain((0..=24).map(|x| delta(x, 18)))
    {
        let k = p.xy().as_::<i32>().wpos_to_cpos();
        let c = map.entry(k).or_insert_with(|| generate(k));
        let q = p.as_::<i32>() - k.cpos_to_wpos().with_z(0);
        assert!(c.get(q - Vec3::unit_z()).unwrap().is_solid());
        for z in 0..2 {
            assert_eq!(c.get(q + Vec3::unit_z() * z).unwrap().kind(), K::Air);
        }
    }
}

#[test]
fn reed_channel_survives_restream_on_either_side_of_the_chunk_seam() {
    for (flow, rescued) in [(false, false), (true, false), (true, true)] {
        let mut map = std::collections::HashMap::new();
        for (p, b) in channel(flow, rescued) {
            let k = p.xy().wpos_to_cpos();
            let c = map.entry(k).or_insert_with(|| {
                let mut c = generate(k);
                restore(k, &mut c, flow, rescued);
                c
            });
            assert_eq!(*c.get(p - k.cpos_to_wpos().with_z(0)).unwrap(), b);
        }
        assert_eq!(map.len(), 2);
    }
}

#[test]
fn high_water_changes_one_edge_and_a_raised_tread_shortens_the_dry_route() {
    use std::collections::{HashMap, HashSet, VecDeque};
    let pier = TreadPlan::pier();
    let mut lengths = vec![];
    for walk in [Walk::Original, Walk::Dry, Walk::Flooded, Walk::Bridged] {
        let mut map = HashMap::new();
        let mut edits = HashSet::new();
        for (p, b) in walk_cells(walk) {
            assert!(edits.insert(p));
            let k = p.xy().wpos_to_cpos();
            let chunk = map.entry(k).or_insert_with(|| {
                let mut c = generate(k);
                restore_walk(k, &mut c, walk);
                restore(k, &mut c, true, false);
                c
            });
            assert_eq!(*chunk.get(p - k.cpos_to_wpos().with_z(0)).unwrap(), b);
        }
        let start = delta(0, 18).as_::<i32>();
        let end = delta(24, 18).as_::<i32>();
        let mut q = VecDeque::from([(start, 0)]);
        let mut seen = HashSet::new();
        while let Some((p, n)) = q.pop_front() {
            if !seen.insert(p) {
                continue;
            }
            let k = p.xy().wpos_to_cpos();
            let Some(c) = map.get(&k) else { continue };
            let t = p - k.cpos_to_wpos().with_z(0);
            if !c.get(t - Vec3::unit_z()).unwrap().is_solid()
                || (0..=1).any(|z| c.get(t + Vec3::unit_z() * z).unwrap().kind() != K::Air)
            {
                continue;
            }
            if p == end {
                lengths.push(n);
                break;
            }
            for step in [
                Vec3::unit_x(),
                -Vec3::unit_x(),
                Vec3::unit_y(),
                -Vec3::unit_y(),
            ] {
                q.push_back((p + step, n + 1));
            }
        }
        let cells: Vec<_> = walk_cells(walk)
            .filter(|(p, _)| p.xy() == pier.xy())
            .collect();
        if walk == Walk::Bridged {
            assert_eq!(cells[0].1.kind(), K::Rock);
            assert_eq!(cells[1].1.kind(), K::Rock);
            assert_eq!(cells[2].1.kind(), K::Wood);
        }
        if walk == Walk::Flooded {
            assert_eq!(cells[1].1.kind(), K::Water);
            assert_eq!(cells[2].1.kind(), K::Air);
        }
    }
    assert_eq!(lengths, [24, 24, 42, 24]);
}

#[test]
fn intake_changes_both_banks_and_leaves_the_blue_walk_dry() {
    use std::collections::{HashMap, HashSet};
    let start = intake_cells(Intake::Hidden).collect::<Vec<_>>();
    let mut map = HashMap::new();
    let path: HashSet<_> = walk_cells(Walk::Dry).map(|(p, _)| p).collect();
    for mode in [
        Intake::Exposed,
        Intake::Set(Branch::Fish),
        Intake::Set(Branch::Draw),
        Intake::Hidden,
    ] {
        let dynamic = intake_cells(mode).collect::<Vec<_>>();
        assert_eq!(start.len(), dynamic.len());
        for ((a, _), (p, b)) in start.iter().zip(dynamic) {
            assert_eq!(p, *a);
            assert!(!path.contains(&p));
            let k = p.xy().wpos_to_cpos();
            let chunk = map.entry(k).or_insert_with(|| generate(k));
            chunk.set(p - k.cpos_to_wpos().with_z(0), b).unwrap();
        }
        assert_eq!(map.len(), 2);
        for (&k, cached) in &map {
            let mut fresh = generate(k);
            restore_intake(k, &mut fresh, mode);
            for &(p, original) in &start {
                if p.xy().wpos_to_cpos() == k {
                    let q = p - k.cpos_to_wpos().with_z(0);
                    let b = *fresh.get(q).unwrap();
                    assert_eq!(b, *cached.get(q).unwrap());
                    if mode == Intake::Hidden {
                        assert_eq!(b, original);
                    }
                }
            }
            restore_walk(k, &mut fresh, Walk::Dry);
            for x in 7..=22 {
                let p = delta(x, 8).as_::<i32>();
                if p.xy().wpos_to_cpos() == k {
                    let q = p - k.cpos_to_wpos().with_z(0);
                    assert!(fresh.get(q - Vec3::unit_z()).unwrap().is_solid());
                    assert!(
                        (0..3).all(|z| fresh.get(q + Vec3::unit_z() * z).unwrap().kind() == K::Air)
                    );
                }
            }
        }
        for (x, branch) in [(12, Branch::Fish), (16, Branch::Draw)] {
            let p = delta(x, 4).as_::<i32>();
            let k = p.xy().wpos_to_cpos();
            assert_eq!(
                map[&k].get(p - k.cpos_to_wpos().with_z(0)).unwrap().kind() == K::Water,
                mode == Intake::Set(branch)
            );
        }
    }
}

#[test]
fn every_exported_span_rests_on_the_bed_and_steps_down_to_the_other_bank() {
    use common::{
        orun::work::{Tile, plan::Span},
        uuid::Uuid,
    };
    use std::collections::HashMap;
    let wet: HashMap<_, _> = walk_cells(Walk::Flooded).collect();
    let mid = Crossing::centre();
    let up = Vec3::unit_z();
    let mut seen = 0;
    for length in Span::MIN..=Span::MAX {
        for rise in 0..=Span::MAX_RISE {
            for spacing in 1..=Span::MAX_SPACING {
                for footings in [false, true] {
                    if footings && rise == 0 {
                        continue;
                    }
                    let source = Span {
                        length,
                        rise,
                        spacing,
                        footings,
                    };
                    let crossing = Crossing {
                        author: Uuid::from_u128(1),
                        source,
                        length,
                    };
                    let layout = crossing.layout().unwrap();
                    assert!((1..=3).contains(&layout.legs));
                    let mut remaining = layout.bill;
                    let mut installed = HashMap::new();
                    let mut surface = HashMap::new();
                    let raised: HashMap<_, _> =
                        crossing_cells(Walk::Bridged, Some(crossing)).collect();
                    assert_eq!(wet.len(), raised.len());
                    assert_eq!(
                        raised
                            .iter()
                            .filter(|&(p, b)| wet.get(p) != Some(b))
                            .count(),
                        layout.parts.len()
                    );
                    for e in layout.parts {
                        let p = e.pos;
                        assert_eq!(raised[&p], e.tile.block());
                        assert_eq!(p.y, mid.y);
                        assert!(!wet[&p].is_solid());
                        if matches!(e.tile, Tile::Post | Tile::Footing)
                            && !installed.contains_key(&(p - up))
                        {
                            if p.z == SEA - 1 {
                                let key = p.xy().wpos_to_cpos();
                                assert!(
                                    generate(key)
                                        .get(p - up - key.cpos_to_wpos().with_z(0))
                                        .unwrap()
                                        .is_solid()
                                );
                            } else {
                                assert!(wet[&(p - up)].is_solid());
                            }
                        }
                        let (_, delta) = e
                            .quote(remaining, None, |q| installed.get(&q).copied())
                            .unwrap();
                        remaining.fill += delta.fill;
                        remaining.boards += delta.boards;
                        assert!(installed.insert(p, e.tile).is_none());
                        let z = surface.entry(p.x).or_insert(SEA - 2);
                        *z = (*z).max(p.z);
                    }
                    let mut last = SEA + 1;
                    for x in mid.x - 4..=mid.x + 6 {
                        let z = *surface.get(&x).unwrap_or(&(SEA + 1));
                        assert!((z - last).abs() <= 1);
                        assert!(raised[&Vec3::new(x, mid.y, z)].is_solid());
                        last = z;
                    }
                    assert!(last <= SEA + 2);
                    assert_eq!((remaining.boards, remaining.fill), (0, 0));
                    seen += 1;
                }
            }
        }
    }
    assert_eq!(seen, 105);
}

#[test]
fn a_sling_follows_the_loaded_deck_and_can_change_course_between_strides() {
    use common::{orun::work::plan::Span, uuid::Uuid};
    use common_net::msg::orun::voyage::{
        self, Chart, Kit, Passage, Seat, Site,
        relay::{Relay, STEP_MS},
    };
    let id = Uuid::from_u128(1);
    let mut chart = Chart {
        port: Port::Pelagos,
        latch_until: Some(voyage::FLOW),
        passage: Some(Passage {
            id,
            encounter: 1,
            opens: 0,
            packages: [[0; 32], voyage::package()],
            crew: vec![Seat {
                keeper: id,
                kit: Some(Kit::Sling(Uuid::from_u128(2))),
                cargo: Some(Uuid::from_u128(3)),
            }],
            flooded: false,
            deck: None,
            span: None,
        }),
        ..Chart::default()
    };
    let trace = |chart: &Chart| {
        let feet = relay::route(chart, 0).unwrap();
        let mut chunks = std::collections::HashMap::new();
        for foot in &feet {
            let p = voyage::relay::foothold(*foot).as_::<i32>();
            assert_eq!(p, (CENTRE + foot.xy().as_::<i32>()).with_z(SEA + i32::from(foot.z)));
            let key = p.xy().wpos_to_cpos();
            let chunk = chunks.entry(key).or_insert_with(|| {
                let mut chunk = generate(key);
                restore_crossing(key, &mut chunk, chart.walk(), chart.installed_span());
                chunk
            });
            let local = p - key.cpos_to_wpos().with_z(0);
            assert!(chunk.get(local - Vec3::unit_z()).unwrap().is_solid());
            for z in 0..2 {
                assert_eq!(
                    chunk.get(local + Vec3::unit_z() * z).unwrap().kind(),
                    K::Air
                );
            }
        }
        let run = Relay {
            started: 0,
            opened: 0,
            feet,
            delivered: None,
        };
        assert!(relay::valid(chart, &run, 0));
        run
    };
    assert_eq!(trace(&chart).due(), 27_500);
    chart.passage.as_mut().unwrap().flooded = true;
    let detour = trace(&chart);
    assert!(detour.south());
    assert_eq!(detour.due(), 47_500);
    chart.site = Site::Installed;
    chart.passage.as_mut().unwrap().deck = Some(TreadPlan {
        author: id,
        revision: 1,
        version: 1,
    });
    let short = trace(&chart);
    assert_eq!(short.due(), 30_000);
    let now = 4260;
    let p = detour.position(now);
    chart.relay = Some(detour);
    let feet = relay::route(&chart, now).unwrap();
    assert_eq!(feet, short.feet);
    chart.relay.as_mut().unwrap().feet = feet;
    assert_eq!(chart.relay.as_ref().unwrap().position(now), p);
    let first = short.feet.iter().position(|f| f.x == 14).unwrap() as i64 * STEP_MS;
    chart.site = Site::Salvaged;
    assert!(relay::route(&chart, first - 1).is_none());
    assert!(relay::route(&chart, first + 2 * STEP_MS).is_none());
    assert!(!relay::valid(&chart, &short, first));
    assert!(relay::valid(&chart, &short, first + 3 * STEP_MS));
    let revised = relay::route(&chart, now).unwrap();
    assert_eq!(revised, relay::route(&chart, now).unwrap());
    assert!(revised.len() > short.feet.len());
    chart.relay = None;
    chart.site = Site::Installed;
    let t = chart.passage.as_mut().unwrap();
    t.deck = None;
    t.span = Some(Crossing {
        author: id,
        source: Span {
            length: Span::MAX,
            rise: Span::MAX_RISE,
            spacing: 2,
            footings: true,
        },
        length: Span::MAX,
    });
    let stairs = trace(&chart);
    assert!(stairs.feet.iter().any(|f| f.z > 2));
    assert!(!stairs.south());
    assert!(stairs.due() < voyage::FLOW);
}
