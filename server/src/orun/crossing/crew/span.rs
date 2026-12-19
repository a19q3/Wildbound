//! Tune a shared span to jump an excavation, then give it to Wedgeknuckle.
use super::*;
use crate::orun::crossing::joinery::advance;
use Outcome::*;
use Tile::*;
use common::orun::{
    crew::Ground,
    work::plan::{Request, Site, Span, bill},
};

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn change_the_spacing_to_clear_a_trench_and_finish_after_restart() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("span-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let stand = |t: &mut Trial| {
        t.stand(true, point(122, 385));
        t.stand(false, point(126, 385));
    };
    let capture = |t: &Trial| {
        let s = t.snapshot();
        for peer in [&t.a, &t.b] {
            assert_eq!(peer.snapshot.unwrap().joinery.drawing, s.joinery.drawing);
        }
        (
            s,
            t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>(),
        )
    };
    let up = Vec3::unit_z();
    let anchor = point(124, 386);
    let bank = point(124, 382);
    let pit = point(124, 383);
    let site = Site { anchor, turn: 1 };
    assert_ne!(anchor.xy().wpos_to_cpos(), bank.xy().wpos_to_cpos());
    let pin = |design| Intent::Drawing(Request::Span { site, design });
    let fit = |pos, tile| Intent::FitPart(Edit { pos, tile });
    let lift = Intent::Drawing(Request::Lift);
    let short = Span {
        footings: true,
        spacing: 2,
        ..Span::default()
    };
    let wide = Span {
        spacing: 3,
        ..short
    };

    t.material(3);
    let wood = point(124, 384);
    let split = point(124, 387);
    stand(&mut t);
    t.submit(true, work(wood, Coppice), Built);
    t.submit(true, work(split, SplitBlock), Built);
    advance(&mut t, crew, 46)?;
    t.submit(true, work(wood, Coppice), HarvestLogs);
    t.submit(true, work(wood, Cut), Reclaimed);
    t.stand(true, point(122, 387));
    for _ in 0..3 {
        t.submit(true, work(split, SplitBlock), Sawing);
        advance(&mut t, crew, 31)?;
        t.submit(true, work(split, SplitBlock), BoardsReady);
    }
    t.submit(true, work(split, Cut), Reclaimed);
    t.stand(true, point(122, 383));
    t.submit(true, work(pit - up, Cut), Excavated);
    stand(&mut t);
    assert_eq!(
        (t.snapshot().fill, t.snapshot().joinery.boards),
        (4, Some(6))
    );
    t.submit(false, pin(short), HostOnly);
    t.submit(
        true,
        pin(Span {
            spacing: 0,
            ..short
        }),
        PlanLimit,
    );
    t.submit(true, pin(short), PlanPinned);
    let mut frames = vec![capture(&t)];
    let original = t.snapshot().joinery.drawing.unwrap();
    assert_eq!(bill(original.edits(site)).fill, 6);
    t.submit(true, fit(pit, Footing), Bearing);
    t.submit(true, fit(anchor, Post), Built);
    t.submit(true, pin(wide), PlanActive);
    t.submit(true, lift, PlanLifted);
    let cmd = t.submit(true, pin(wide), PlanPinned);
    let d = t.snapshot().joinery.drawing.unwrap();
    assert_eq!(d.author, crew[0]);
    assert_eq!(d.span, Some(wide));
    assert_eq!(bill(d.edits(site)).fill, 4);
    assert_eq!(d.len(), 7);
    t.submit(true, fit(pit, Footing), Stale);
    t.submit(true, fit(anchor, Post), Stale);
    frames.push(capture(&t));
    t.stop();
    let mut t = start(&mut wire)?;
    stand(&mut t);
    assert_eq!(t.snapshot().joinery.drawing, Some(d));
    t.send(true, cmd);
    replies(&mut t.room, &t.state, 10, cmd.id);
    t.sync();
    t.ack(true, cmd, PlanPinned, true);
    t.order(true, Order::Pitch(point(121, 382)));
    t.order(true, Order::Assemble);
    assert_eq!(
        t.yard()
            .job
            .unwrap()
            .assembly
            .unwrap()
            .remaining
            .count_ones(),
        6
    );
    for _ in 0..180 {
        t.step();
        let Some(j) = t.yard().job else { break };
        let a = j.assembly.unwrap();
        assert_eq!(j.pause, None, "{:?}", t.yard());
        if j.carrying
            && j.taps == 1
            && matches!(
                (frames.len(), a.remaining.count_ones()),
                (2, 6) | (3, 4) | (4, 2)
            )
        {
            frames.push(capture(&t));
        }
    }
    assert!(t.yard().job.is_none(), "{:?}", t.yard());
    assert_eq!(
        (t.snapshot().fill, t.snapshot().joinery.boards),
        (0, Some(1))
    );
    frames.push(capture(&t));
    assert_eq!(frames.len(), 6);
    for peer in [&mut t.a, &mut t.b] {
        peer.refresh(&t.state);
        for e in d.edits(site) {
            assert_eq!(peer.view.get(e.pos).ok().copied(), Some(e.tile.block()));
        }
        assert_eq!(peer.view.get(pit - up).ok().copied(), Some(Block::empty()));
        let ground = Ground {
            drips: &[],
            grid: &peer.view,
            actors: &[],
        };
        for i in 0..5 {
            let p = anchor + Vec3::unit_y() * i + up * (1 + i.min(1));
            assert!(ground.stands(p), "{p:?}");
        }
    }
    t.submit(true, work(bank, Cut), Bearing);
    t.submit(true, lift, PlanLifted);
    let blocked = Site {
        anchor: point(123, 386),
        turn: 2,
    };
    t.submit(true, Intent::Drawing(Request::Pin(blocked)), Protected);
    let unloaded = Site {
        anchor: point(124, 387),
        turn: 0,
    };
    t.submit(true, Intent::Drawing(Request::Pin(unloaded)), Obstructed);
    let other = Site {
        anchor: point(123, 387),
        turn: 0,
    };
    t.submit(true, Intent::Drawing(Request::Pin(other)), PlanPinned);
    let reused = t.snapshot().joinery.drawing.unwrap();
    assert_eq!(reused.pin, Some(other));
    assert_eq!(reused.span, Some(wide));
    assert_eq!(reused.author, d.author);
    assert_eq!(
        (t.snapshot().fill, t.snapshot().joinery.boards),
        (0, Some(1))
    );
    // A nine-cell walk extends beyond the old tracing radius. The far
    // post is already paid, even though the pivot is eight cells away.
    t.submit(true, lift, PlanLifted);
    t.stand(true, point(122, 379));
    let long = Site {
        anchor: point(124, 378),
        turn: 3,
    };
    t.submit(
        true,
        Intent::Drawing(Request::Span {
            site: long,
            design: Span {
                length: 9,
                rise: 0,
                ..Span::default()
            },
        }),
        PlanPinned,
    );
    t.order(true, Order::Assemble);
    let a = t.yard().job.unwrap().assembly.unwrap();
    assert_eq!(a.remaining.count_ones(), 8);
    assert!(
        !a.parts(&t.snapshot().joinery.drawing.unwrap())
            .any(|(_, e)| e.pos == anchor)
    );
    t.order(true, Order::Cancel);
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_SPAN_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("span.ron"), ron::to_string(&frames)?)?;
    }
    Ok(())
}
