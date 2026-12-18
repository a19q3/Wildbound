//! Eight observed states from two keepers sharing a single courier.
use super::*;
use common_net::msg::orun::{
    pollen::{Bloom::*, Seed::*},
    wing::{self, Grove, Phase, TRUST},
};

#[test]
#[ignore = "requires Vulkan and a hosted south bell replay"]
fn photograph_bell() {
    let output = std::env::var_os("ORUN_WING_DIR").unwrap();
    let dir = Path::new(&output);
    let text = fs::read_to_string(dir.join("bell.ron"))
        .expect("Run wildbound/play wing with a disposable ORUN_TEST_DATABASE first");
    let groves: Vec<Grove> = ron::from_str(&text).unwrap();
    assert_eq!(groves.len(), 8);
    assert!(groves.iter().all(|g| g.valid()));
    assert!(matches!(groves[1].phase,Phase::Visit(Honey,t) if t>TRUST));
    assert!(matches!(groves[3].phase,Phase::Visit(Honey,t) if t<=TRUST));
    assert_eq!(groves[5].courier.unwrap().pollen, Some(Honey));
    assert_eq!(groves[7].courier.unwrap().pollen, Some(Marsh));
    let focus = wing::root(Bell);
    let bell = Vec3::unit_z() * 1.08;
    let sun = wing::root(Sun) - focus + bell;
    let violet = wing::root(Wild) - focus + bell;
    let close = Vec3::new(0.64, -2.18, 0.64);
    let arc = Vec3::new(0.8, -3.7, 1.17);
    let in_flight = |i: usize| {
        crate::scene::dewgullet::Pollinator::grove_shadows(groves[i])
            .last()
            .unwrap()
            .0 - focus
            + Vec3::unit_z() * 0.34
    };
    let shots = [
        ("01-bell", bell, close),
        ("02-fold", sun, close),
        ("03-away", in_flight(2), arc),
        ("04-open", sun, close),
        ("05-bond", in_flight(4), arc),
        ("06-honey", bell, close),
        ("07-violet", violet, close),
        ("08-marsh", bell, close),
    ];
    let views = shots.map(|(name, look, offset)| (name, 0, false, look + offset, look, None));
    study(
        dir,
        focus.xy().as_::<i32>().wpos_to_cpos(),
        focus,
        &views,
        Subjects {
            groves: &groves,
            ..Default::default()
        },
    );
    fs::write(
        dir.join("index.html"),
        include_str!("../../../../../../wildbound/foundry/pairs.html")
            .replace("@title@", "The south bell")
            .replace("@place@", "Orun · Pump House")
            .replace("@ids@", "003 · Pleatwing")
            .replace(
                "@pages@",
                include_str!("../../../../../../wildbound/foundry/wing.js"),
            )
            .replace("@source@", "Hosted encounter replay"),
    )
    .unwrap();
}
