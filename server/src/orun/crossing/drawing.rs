//! A free projection and three independently paid physical edits.
use super::*;
use Outcome::*;
use orun::work::{
    Edit,
    Tile::*,
    plan::{Request, Site, bill},
};

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn two_peers_rebuild_a_rotated_press_over_a_chunk_seam() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("drawing-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    let first = cell(124, 385);
    let last = cell(124, 386) + up;
    let anchor = cell(124, 384);
    let base = cell(124, 383);
    assert_ne!(anchor.xy().wpos_to_cpos(), base.xy().wpos_to_cpos());
    let fit = |pos, tile| Intent::FitPart(Edit { pos, tile });
    let trace = Intent::Drawing(Request::Trace { first, last });
    let site = Site { anchor, turn: 2 };
    let drawing = |t: &Trial| {
        let d = t.snapshot().joinery.drawing.unwrap();
        for peer in [&t.a, &t.b] {
            assert_eq!(peer.snapshot.unwrap().joinery.drawing, Some(d));
        }
        d
    };
    t.material(6);
    t.stand(true, cell(122, 385));
    t.stand(false, cell(126, 385));
    t.submit(true, trace, PlanEmpty);
    t.submit(true, work(first, Footing), Founded);
    t.submit(true, work(last - up, Footing), Founded);
    t.submit(true, work(last, Press), Built);
    t.submit(false, trace, HostOnly);
    t.submit(true, trace, PlanSaved);
    let capture = |t: &Trial| {
        (
            t.snapshot(),
            t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>(),
        )
    };
    let mut frames = vec![capture(&t)];
    let d = drawing(&t);
    assert_eq!(d.author, crew[0]);
    assert_eq!(d.len(), 3);
    assert!(d.pin.is_none());
    assert_eq!(bill(d.edits(site)).fill, 6);
    t.submit(
        true,
        Intent::Drawing(Request::Pin(Site { turn: 4, ..site })),
        Stale,
    );
    let pin = t.submit(true, Intent::Drawing(Request::Pin(site)), PlanPinned);
    assert_eq!(drawing(&t).pin, Some(site));
    assert_eq!(t.snapshot().fill, 0);
    assert_eq!(t.state.get_block(anchor), Some(Block::empty()));
    frames.push(capture(&t));
    t.submit(true, trace, PlanActive);
    t.submit(false, Intent::Drawing(Request::Lift), HostOnly);
    t.submit(true, fit(anchor, Footing), NeedFill);
    t.submit(true, fit(base + up, Press), NeedBase);
    t.submit(true, work(last, Cut), Reclaimed);
    t.submit(true, fit(base, Deck), Stale);
    t.submit(true, fit(anchor, Footing), Founded);
    assert_eq!(t.snapshot().fill, 0);
    t.stop();

    let mut t = start(&mut wire)?;
    t.stand(true, cell(122, 385));
    assert_eq!(drawing(&t).pin, Some(site));
    t.send(true, pin);
    replies(&mut t.room, &t.state, 10, pin.id);
    t.sync();
    t.ack(true, pin, PlanPinned, true);
    t.submit(true, fit(anchor, Footing), Stale);
    t.submit(true, work(last - up, Cut), Reclaimed);
    t.submit(true, work(first, Cut), Reclaimed);
    t.stand(true, cell(122, 383));
    frames.push(capture(&t));
    t.submit(true, fit(base, Footing), Founded);
    frames.push(capture(&t));
    let paid = t.submit(true, fit(base + up, Press), Built);
    assert_eq!(t.snapshot().fill, 0);
    frames.push(capture(&t));
    // A fresh duplicate must not operate the installed press.
    t.submit(true, fit(base + up, Press), Stale);
    t.submit(true, Intent::Drawing(Request::Lift), PlanLifted);
    assert_eq!(drawing(&t), d);
    t.send(true, paid);
    replies(&mut t.room, &t.state, 10, paid.id);
    t.sync();
    t.ack(true, paid, Built, true);
    for peer in [&mut t.a, &mut t.b] {
        peer.refresh(&t.state);
        for e in d.edits(site) {
            assert_eq!(peer.view.get(e.pos).ok().copied(), Some(e.tile.block()));
        }
    }
    assert_eq!((t.snapshot().fill, t.snapshot().bricks), (0, None));
    t.submit(true, work(base + up, Cut), Reclaimed);
    assert_eq!(t.snapshot().fill, 2);
    t.submit(true, fit(base + up, Press), Stale);
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_DRAWING_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("drawing.ron"), ron::to_string(&frames)?)?;
    }
    Ok(())
}
