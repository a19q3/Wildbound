use super::*;
use std::fs;

#[test]
fn native_birth() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(8)
        .build()
        .unwrap();
    let mut prior: Option<Reservoir> = None;
    for s in [
        Specimen::Orun.cross(Specimen::Iria, 0).unwrap(),
        Specimen::Orun.cross(Specimen::Iria, 1).unwrap(),
        Specimen::Control(0),
    ] {
        let dir =
            std::env::temp_dir().join(format!("wildbound-habitat-{:016x}", rand::random::<u64>()));
        let (sim, pin) = s.plan().fresh(&pool, &dir).unwrap();
        let h = Habitat::build(s, pin, &sim).unwrap();
        let pulse = h.pulse(None, None).unwrap();
        let cap = |site| {
            let stock = pulse.stock[&site];
            (stock.wet * 2).min(stock.forage).min(stock.shelter)
        };
        let pairs = h
            .corridors
            .keys()
            .filter(|id| {
                let [a, b] = id.0;
                cap(a) == 6 && cap(b) == 6 && h.patches[&a].seam != h.patches[&b].seam
            })
            .count();
        let bytes = h.archive().unwrap();
        println!(
            "{} springs {} active {} full {} paths {} pairs {} archive {}",
            s.name(),
            h.patches.len(),
            pulse.stock.keys().filter(|&&k| cap(k) > 0).count(),
            pulse.stock.keys().filter(|&&k| cap(k) == 6).count(),
            h.corridors.len(),
            pairs,
            bytes.len()
        );
        let restored = Habitat::reopen(s, pin, &bytes).unwrap();
        assert_eq!(restored.corridors, h.corridors);
        assert!(pairs > 0);
        assert_eq!(restored.patches, h.patches);
        assert_eq!(restored.archive().unwrap(), bytes);
        assert!(Habitat::reopen(Specimen::Iria, pin, &bytes).is_err());
        assert!(Habitat::reopen(s, [0; 32], &bytes).is_err());
        assert!(Habitat::reopen(s, pin, &bytes[1..]).is_err());
        let mut corrupt = bytes;
        corrupt[42] ^= 1;
        assert!(Habitat::reopen(s, pin, &corrupt).is_err());
        if let Some(mut old) = prior {
            assert!(h.pulse(None, Some((&mut old, 2, true))).is_err());
        }
        exclusive_parcels(&h);
        prior = Some(conservation(&h, &restored));
        fs::remove_dir_all(dir).unwrap();
    }
}

// Independently flood from each bank, visiting them in reverse order.
// Compare the winning source for every parcel with the multi-source totals.
fn exclusive_parcels(h: &Habitat) {
    let mut parcels = vec![(u8::MAX, Spring(0)); CELLS];
    for p in h.patches.values().rev() {
        let mut seen = std::collections::BTreeSet::from([p.bank]);
        let mut queue = VecDeque::from([(p.bank, 0)]);
        while let Some((i, n)) = queue.pop_front() {
            let owner = &mut parcels[i as usize];
            *owner = (*owner).min((n, p.spring));
            if n < RANGE {
                for j in adjacent(i) {
                    if h.step(i, j) && seen.insert(j) {
                        queue.push_back((j, n + 1));
                    }
                }
            }
        }
    }
    let mut totals = BTreeMap::new();
    for (i, (n, k)) in parcels.into_iter().enumerate() {
        if n <= RANGE {
            let c = h.survey.cells[i];
            let growth = u32::from(c.moisture) * (510 - u32::from(c.heat)) / 510;
            let v = totals.entry(k).or_insert((0, 0, 0));
            v.0 += 1;
            v.1 += growth * (510 - u32::from(c.cover)) / 510;
            v.2 += u32::from(c.cover).max(growth / 3);
        }
    }
    for p in h.patches.values() {
        assert_eq!(totals[&p.spring], (p.cells, p.edible, p.cover));
        assert_eq!(h.basin(p.spring.0), Some(p.basin));
        assert_eq!(h.seam(p.spring.0), p.seam);
    }
    let mut detours = 0;
    for (&link, route) in &h.corridors {
        let [a, b] = link.0.map(|k| h.patches[&k].bank);
        assert_eq!(route.path[0], a);
        assert_eq!(route.path.last(), Some(&b));
        assert!(route.path.len() <= 2 * RANGE as usize + 2);
        assert!(route.path.windows(2).all(|w| h.step(w[0], w[1])));
        assert!(h.path(link, Some(b)).is_none());
        let cut = route.path[route.path.len() / 2];
        if let Some(p) = h.path(link, Some(cut)) {
            assert_eq!((p[0], *p.last().unwrap()), (a, b));
            assert!(!p.contains(&cut) && p.windows(2).all(|w| h.step(w[0], w[1])));
            detours += 1;
        }
    }
    assert!(detours > 0);
}

fn conservation(h: &Habitat, reopened: &Habitat) -> Reservoir {
    let rain = h.pulse(None, None).unwrap();
    // Account for each upstream withdrawal by tracing its own path to
    // the sea, independently of the pulse's traversal order.
    let mut used = vec![0u64; CELLS];
    for (&k, s) in &rain.stock {
        let mut next = h.survey.cells[k.0 as usize].next;
        while let Some(i) = next {
            used[i as usize] += u64::from(s.wet) * DRINK;
            next = h.survey.cells[i as usize].next;
        }
    }
    for (i, c) in h.survey.cells.iter().enumerate() {
        if let Some(j) = c.next {
            assert_eq!(
                h.catchments[i],
                Some(h.basin(j).unwrap_or(Basin(i as Cell)))
            );
        } else {
            assert_eq!(h.catchments[i], None);
        }
    }
    for (&k, p) in &h.patches {
        let i = usize::from(k.0);
        let water = h.drainage.flow[i] - used[i];
        assert_eq!(
            u64::from(rain.stock[&k].wet),
            (water / DRINK).min(u64::from(p.intake))
        );
    }
    let closed = h.patches.values().next().unwrap().seam;
    let bypass = h.pulse(Some(closed), None).unwrap();
    for (&k, p) in &h.patches {
        if p.seam == closed {
            assert_eq!(bypass.stock[&k].wet, 0);
        } else {
            assert!(bypass.stock[&k].wet >= rain.stock[&k].wet);
        }
    }
    let edge = h
        .drainage
        .outlets()
        .filter(|e| e.source_cm > e.receiving_cm)
        .max_by_key(|e| e.units - used[e.id])
        .unwrap();
    let input = edge.units - used[edge.id];
    assert!(input > 1);
    let mut gate = h.reservoir(edge.id as Cell, input / 2).unwrap();
    let filled = h.pulse(None, Some((&mut gate, 0, false))).unwrap();
    assert_eq!(
        (filled.inflow, filled.after, filled.discharge),
        (input, input / 2, input - input / 2)
    );
    let mut saved: Reservoir = serde_json::from_slice(&serde_json::to_vec(&gate).unwrap()).unwrap();
    assert!(reopened.pulse(None, Some((&mut saved, 0, true))).is_err());
    assert_eq!(saved, gate);
    let release = h.pulse(None, Some((&mut gate, 1, true))).unwrap();
    assert_eq!(
        release,
        reopened.pulse(None, Some((&mut saved, 1, true))).unwrap()
    );
    assert_eq!(saved, gate);
    assert_eq!(
        (release.before, release.after, release.discharge),
        (input / 2, 0, input + input / 2)
    );
    for p in [&rain, &bypass, &filled, &release] {
        assert_eq!(
            p.drawn,
            p.stock
                .values()
                .map(|s| u64::from(s.wet) * DRINK)
                .sum::<u64>()
        );
        assert_eq!(p.rain + p.before, p.sea + p.drawn + p.after);
    }
    gate
}
