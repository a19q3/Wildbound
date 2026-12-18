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
