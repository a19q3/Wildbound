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
