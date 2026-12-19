//! Build a shed, then keep the paid approach and bench through a material
//! change.
use super::*;
use crate::orun::crossing::joinery::prepare;
use Outcome::*;
use Tile::*;
use common::orun::work::{
    Bill,
    plan::{self, Landing, Request, Site, Supplies},
};

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn rebuild_the_landing_around_a_paid_bench() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("landing-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let up = Vec3::unit_z();
    let bench = point(124, 385);
    let site = Site {
        anchor: bench,
        turn: 0,
    };
    let pin = |design| Intent::Drawing(Request::Landing { site, design });
    let fit = |pos, tile| Intent::FitPart(Edit { pos, tile });
    let timber = Landing {
        mirror: true,
        ..Landing::default()
    };
    let stone = Landing {
        masonry: true,
        ..timber
    };
    let stand = |t: &mut Trial| {
        t.stand(true, point(122, 386));
        t.stand(false, point(126, 387));
    };
    let capture = |t: &Trial| {
        let s = t.snapshot();
        let sheet = s.joinery.drawing.unwrap();
        for peer in [&t.a, &t.b] {
            assert_eq!(peer.snapshot.unwrap().joinery.drawing, Some(sheet));
        }
        (
            s,
            t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>(),
        )
    };
    let dry = |t: &Trial| {
        let survey = t.room.0.as_ref().unwrap().survey_stations(
            Edit {
                pos: bench,
                tile: Bench,
            },
            &t.state.terrain(),
        );
        assert_eq!(survey.get(&bench), Some(&true));
    };

    // Draft from an empty store. The projection spends nothing and does
    // not prevent the temporary tools from working on the same site.
    stand(&mut t);
    t.submit(false, pin(timber), HostOnly);
    t.submit(
        true,
        pin(Landing {
            length: 6,
            ..timber
        }),
        PlanLimit,
    );
    t.submit(true, pin(timber), PlanPinned);
    let mut frames = vec![capture(&t)];
    let sheet = t.snapshot().joinery.drawing.unwrap();
    let full = plan::bill(sheet.edits(site));
    let q = Supplies::for_parts(full, Bill::available(t.snapshot(), false));
    assert_eq!(q.gather, Bill {
        fill: 4,
        logs: 6,
        reeds: 6,
        ..Bill::default()
    });
    t.submit(true, pin(stone), PlanActive);
    prepare(&mut t, crew, 0)?;
    stand(&mut t);
    assert_eq!(Bill::available(t.snapshot(), false), full);
    t.order(true, Order::Pitch(point(121, 385)));
    t.order(true, Order::Assemble);
    t.step();
    let paid = t.yard().job.unwrap();
    assert!(paid.carrying);
    let held = paid.assembly.unwrap().load.unwrap();
    assert_eq!(held, Post);
    assert_eq!(t.snapshot().joinery.boards, Some(7));
    t.submit(true, Intent::Drawing(Request::Lift), Reserved);
    t.stop();
    let mut t = start(&mut wire)?;
    stand(&mut t);
    assert_eq!(t.snapshot().joinery.drawing, Some(sheet));
    assert_eq!(t.yard().job.unwrap().assembly, paid.assembly);
    frames.push(capture(&t));
    let mut roof_face = None;
    for _ in 0..270 {
        let j = t.yard().job.unwrap();
        let a = j.assembly.unwrap();
        if a.load == Some(Panel) && j.taps > 0 && roof_face.is_none() {
            frames.push(capture(&t));
            roof_face = Some((t.yard().feet, j.target));
        }
        if a.parts(&sheet).all(|(_, e)| e.tile == Panel) && !j.carrying {
            break;
        }
        assert_eq!(j.pause, None, "{:?}", t.yard());
        t.step();
    }
    let remaining = t.yard().job.unwrap().assembly.unwrap().remaining;
    assert_eq!(remaining.count_ones(), 1);
    let step = point(123, 385);
    assert_eq!(roof_face, Some((step + up, bench + up * 2)));
    frames.push(capture(&t));
    let base = point(124, 386);
    let far = point(124, 387);
    // The first footing made an elevated work face before its deck
    // went on. Only the roof over the posts still needs a keeper.
    t.submit(true, fit(base + up * 2, Panel), Built);
    for _ in 0..30 {
        if t.yard().job.is_none() {
            break;
        }
        t.step();
    }
    assert!(t.yard().job.is_none());
    // Walk around the completed deck to the open side of the bench.
    t.stand(true, point(124, 384));
    t.submit(true, fit(bench, Bench), Built);
    stand(&mut t);
    assert_eq!(Bill::available(t.snapshot(), false), Bill::default());
    assert!(!t.snapshot().felled);
    dry(&t);
    frames.push(capture(&t));

    // Keep the bench and both deck cells. Lift only the plan and replace
    // the two stacks, reusing the first new footing as a machine pad.
    t.submit(true, Intent::Drawing(Request::Lift), PlanLifted);
    for p in [
        bench + up * 2,
        base + up * 2,
        base + up,
        far + up,
        base,
        far,
    ] {
        t.stand(true, p.with_z(bench.z) + Vec3::unit_x());
        t.submit(true, work(p, Cut), Reclaimed);
    }
    let cmd = t.submit(true, pin(stone), PlanPinned);
    let after = t.snapshot().joinery.drawing.unwrap();
    let missing = plan::bill(
        after
            .edits(site)
            .filter(|e| !t.a.works.iter().flat_map(|p| p.edits()).any(|x| x == *e)),
    );
    assert_eq!(missing, Bill::new(4, 0, 2, 2));
    assert_eq!(
        Supplies::for_parts(missing, Bill::available(t.snapshot(), false))
            .gather
            .fill,
        6
    );
    t.submit(true, fit(bench, Bench), Stale);
    frames.push(capture(&t));
    t.gather_soil(6);
    t.stand(true, point(125, 386));
    t.submit(true, fit(base, Footing), Founded);
    t.submit(true, work(base + up, Press), Built);
    t.submit(true, work(base + up, Press), Pressed);
    t.submit(true, work(base + up, Cut), Reclaimed);
    t.submit(true, work(base + up, Splitter), Built);
    t.submit(true, work(base + up, Splitter), SplitTiles);
    t.submit(true, work(base + up, Cut), Reclaimed);
    t.stand(true, point(125, 387));
    t.submit(true, fit(far, Footing), Founded);
    for p in [base, far] {
        t.stand(true, p + Vec3::unit_x());
        t.submit(true, fit(p + up, Pier), Built);
    }
    for p in [base, bench] {
        t.stand(true, p + Vec3::unit_x());
        t.submit(true, fit(p + up * 2, Roof), Built);
    }
    t.stop();
    let mut t = start(&mut wire)?;
    stand(&mut t);
    t.retry(cmd, PlanPinned, cmd.expected + 1);
    assert_eq!(t.snapshot().joinery.drawing, Some(after));
    assert_eq!(Bill::available(t.snapshot(), false), Bill {
        boards: 6,
        cord: 2,
        ..Bill::new(0, 0, 1, 1)
    });
    dry(&t);
    for peer in [&mut t.a, &mut t.b] {
        peer.refresh(&t.state);
        for e in after.edits(site) {
            assert_eq!(peer.view.get(e.pos).ok().copied(), Some(e.tile.block()));
        }
    }
    frames.push(capture(&t));
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_LANDING_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("landing.ron"), ron::to_string(&frames)?)?;
    }
    Ok(())
}
