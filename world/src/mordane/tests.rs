use super::*;
use common::{
    comp::{Pos, Vel},
    vol::ReadVol,
};
use common_net::msg::orun::voyage::{Port, Station};

#[test]
fn walk_both_galleries_and_reload_the_face_across_chunk_boundaries() {
    assert!(crate::pelagos::ready(Port::Mordane));
    let mut chunks = std::collections::HashMap::new();
    for face in [
        Face::Crust,
        Face::Split,
        Face::Cut(Choice::Mine),
        Face::Cut(Choice::Vent),
        Face::Crust,
    ] {
        for (p, b) in face_cells(face) {
            let k = p.xy().wpos_to_cpos();
            assert!(contains(k) && !crate::pelagos::contains(k));
            let c = chunks.entry(k).or_insert_with(|| generate(k));
            restore(k, c, face);
            assert_eq!(c.get(p - k.cpos_to_wpos().with_z(0)).unwrap(), &b);
        }
        for (x, y) in (0..=16).map(|y| (0, y)).chain((-16..=16).map(|x| (x, 16))) {
            let p = cell(x, y, 2);
            let k = p.xy().wpos_to_cpos();
            let c = chunks.entry(k).or_insert_with(|| generate(k));
            let q = p - k.cpos_to_wpos().with_z(0);
            assert!(c.get(q - Vec3::unit_z()).unwrap().is_solid());
            for dz in 0..=2 {
                assert!(
                    c.get(q + Vec3::unit_z() * dz).unwrap().kind().is_air(),
                    "{p:?}"
                );
            }
        }
    }
    for station in [
        Station::Jetty,
        Station::Whistle,
        Station::Ore,
        Station::Vent,
    ] {
        let mut p = Pos(station.pos());
        assert!(!Port::Mordane.constrain(0, &mut p, &mut Vel(Vec3::zero())));
        assert!(Port::Pelagos.constrain(0, &mut p, &mut Vel(Vec3::zero())));
        assert_eq!(p.0, Port::Pelagos.landing(0));
        assert!(Port::Mordane.constrain(1, &mut p, &mut Vel(Vec3::zero())));
        assert_eq!(p.0, Port::Mordane.landing(1));
        assert!(Port::Orun.constrain(1, &mut p, &mut Vel(Vec3::zero())));
        assert_eq!(p.0, Port::Orun.landing(1));
    }
}
