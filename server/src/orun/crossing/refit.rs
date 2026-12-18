//! Two live peers, two terrain chunks and an unchanged loaded beam.
use super::*;
use Outcome::*;
use orun::work::{Edit, Refit, Tile::*};

fn frame(t: &Trial) -> (Snapshot, Vec<Edit>) {
    (
        t.snapshot(),
        t.a.works.iter().flat_map(|p| p.edits()).collect(),
    )
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn replace_a_loaded_column_across_the_seam_and_reuse_a_tread_after_restart() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("refit-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    let base = cell(124, 384);
    let post = base + up;
    let beam = cell(124, 383) + up;
    let end = cell(124, 382) + up;
    let swap = |pos, from, tile| {
        Intent::Refit(Refit {
            from,
            edit: Edit { pos, tile },
        })
    };
    assert_ne!(post.xy().wpos_to_cpos(), beam.xy().wpos_to_cpos());
    t.material(6);
    t.stand(false, cell(126, 384));
    let press = cell(124, 387);
    t.stand(true, cell(122, 387));
    t.submit(true, work(press, Footing), Founded);
    t.submit(true, work(press + up, Press), Built);
    t.submit(true, swap(press, Footing, Fill), Bearing);
    t.submit(true, work(press + up, Press), Pressed);
    t.submit(true, work(press + up, Cut), Reclaimed);
    t.submit(true, work(press, Cut), Reclaimed);
    t.stand(true, cell(122, 385));
    let grove = cell(124, 385);
    let saw = cell(124, 386);
    t.submit(true, work(grove, Coppice), Built);
    t.submit(true, work(saw, SplitBlock), Built);
    joinery::advance(&mut t, crew, 46)?;
    t.submit(true, work(grove, Coppice), HarvestLogs);
    for _ in 0..2 {
        t.submit(true, work(saw, SplitBlock), Sawing);
        joinery::advance(&mut t, crew, 31)?;
        t.submit(true, work(saw, SplitBlock), BoardsReady);
    }
    for p in [grove, saw] {
        t.submit(true, work(p, Cut), Reclaimed);
    }
    let stand = |t: &mut Trial| {
        t.stand(true, cell(122, 383));
        t.stand(false, cell(126, 384));
    };
    stand(&mut t);
    t.submit(true, work(base, Footing), Founded);
    t.submit(true, work(end - up, Footing), Founded);
    t.submit(true, work(post, Post), Built);
    t.submit(true, work(beam, Beam), Built);
    t.submit(true, work(end, Floor), Built);
    assert_eq!(t.snapshot().joinery.boards, Some(0));
    let upgrade = swap(post, Post, Pier);
    let before = t.snapshot();
    t.submit(false, upgrade, HostOnly);
    t.submit(true, work(post, Cut), Bearing);
    t.submit(true, swap(post, Lintel, Pier), Stale);
    t.submit(true, swap(post, Post, Kiln), Stale);
    t.submit(true, swap(beam, Beam, Post), Bearing);
    t.stand(false, post + up);
    t.submit(true, upgrade, WorkOccupied);
    stand(&mut t);
    assert_eq!(t.snapshot(), before);
    let mut frames = vec![frame(&t)];
    let paid = t.submit(true, upgrade, Refitted);
    assert_eq!(t.snapshot().revision, before.revision + 1);
    assert_eq!(
        (t.snapshot().bricks, t.snapshot().joinery.boards),
        (Some(3), Some(1))
    );
    frames.push(frame(&t));
    let revision = t.snapshot().revision;
    t.submit(true, swap(base, Footing, Fill), Bearing);
    assert_eq!(t.snapshot().revision, revision);
    frames.push(frame(&t));
    t.submit(true, work(post + up, Roof), NeedShingle);
    t.stop();
    let mut t = start(&mut wire)?;
    stand(&mut t);
    let reply = |t: &mut Trial, c: Command, result, replay| {
        t.send(true, c);
        replies(&mut t.room, &t.state, 10, c.id);
        t.sync();
        t.ack(true, c, result, replay);
    };
    reply(&mut t, paid, Refitted, true);
    reply(
        &mut t,
        Command {
            intent: swap(post, Pier, Post),
            ..paid
        },
        IdConflict,
        false,
    );
    reply(
        &mut t,
        Command {
            id: Uuid::new_v4(),
            intent: swap(post, Pier, Post),
            ..paid
        },
        Stale,
        false,
    );
    assert_eq!(
        (t.snapshot().bricks, t.snapshot().joinery.boards),
        (Some(3), Some(1))
    );
    for peer in [&mut t.a, &mut t.b] {
        peer.refresh(&t.state);
        for (p, tile) in [(post, Pier), (beam, Beam), (end, Floor)] {
            assert_eq!(peer.view.get(p).ok().copied(), Some(tile.block()));
        }
    }
    t.submit(true, swap(post, Pier, Post), Refitted);
    let previous = t.snapshot();
    frames.push(frame(&t));
    t.submit(true, swap(end, Floor, Stair), Refitted);
    frames.push(frame(&t));
    assert_eq!(t.snapshot().revision, previous.revision + 1);
    assert_eq!(t.snapshot().joinery.boards, Some(0));
    assert_eq!(t.snapshot().bricks, Some(4));
    t.submit(true, swap(end, Stair, Floor), Refitted);
    t.submit(true, upgrade, Refitted);
    t.submit(true, swap(beam, Beam, Lintel), NeedSpan);
    t.submit(true, work(beam, Cut), Bearing);
    let review = |t: &Trial, pos| {
        let (_, parts) = frame(t);
        orun::work::salvage::Review::survey(pos, |q| {
            parts.iter().find(|e| e.pos == q).map(|e| e.tile)
        })
        .unwrap()
    };
    let take = |pos, tile| Intent::Reclaim(Edit { pos, tile });
    let order = review(&t, post);
    assert_eq!(order.parts.iter().map(|e| e.tile).collect::<Vec<_>>(), [
        Floor, Beam, Pier
    ]);
    let shore = beam - up;
    assert!(order.shores.contains(&Edit {
        pos: shore,
        tile: Post
    }));
    let mut salvage = vec![frame(&t)];
    t.submit(true, take(post, Pier), Bearing);
    t.submit(false, take(end, Floor), HostOnly);
    t.submit(true, take(end, Stair), Stale);
    t.submit(true, take(shore, Post), Stale);
    t.submit(true, take(end, Cut), Stale);
    assert_eq!(frame(&t), salvage[0]);
    let old = Command {
        id: Uuid::new_v4(),
        expected: t.snapshot().revision,
        intent: take(end, Floor),
    };
    t.submit(true, work(shore, Post), Built);
    assert_eq!(t.snapshot().joinery.boards, Some(0));
    assert_eq!(review(&t, post).parts.len(), 1);
    salvage.push(frame(&t));
    reply(&mut t, old, Stale, false);
    let taken = t.submit(true, take(post, Pier), Reclaimed);
    assert_eq!(t.snapshot().bricks, Some(4));
    salvage.push(frame(&t));
    t.stop();
    let mut t = start(&mut wire)?;
    stand(&mut t);
    reply(&mut t, taken, Reclaimed, true);
    reply(
        &mut t,
        Command {
            intent: take(post, Post),
            ..taken
        },
        IdConflict,
        false,
    );
    assert_eq!(t.snapshot().bricks, Some(4));
    for peer in [&mut t.a, &mut t.b] {
        peer.refresh(&t.state);
        for (p, tile) in [(post, Cut), (shore, Post), (beam, Beam), (end, Floor)] {
            assert_eq!(peer.view.get(p).ok().copied(), Some(tile.block()));
        }
    }
    t.submit(true, take(shore, Post), Bearing);
    t.submit(true, work(post, Pier), Built);
    // This post now has a beam directly overhead with an independent seat.
    t.submit(true, take(shore, Post), Reclaimed);
    assert_eq!(t.snapshot().joinery.boards, Some(1));
    assert_eq!(review(&t, post).parts, order.parts);
    for part in order.parts {
        let before = t.snapshot().revision;
        t.submit(true, Intent::Reclaim(part), Reclaimed);
        assert_eq!(t.snapshot().revision, before + 1);
        salvage.push(frame(&t));
    }
    assert_eq!(
        (t.snapshot().bricks, t.snapshot().joinery.boards),
        (Some(4), Some(4))
    );
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_REFIT_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("salvage.ron"),
            ron::to_string(&salvage)?,
        )?;
        std::fs::write(
            std::path::Path::new(&dir).join("refit.ron"),
            ron::to_string(&frames)?,
        )?;
    }
    Ok(())
}
