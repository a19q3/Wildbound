use super::*;
use common::orun::{
    sill::Task,
    warning::{self, Cue, Cut, Knock},
};

fn task(t: &Trial, task: Task) -> Intent {
    Intent::TendSill {
        epoch: t.snapshot().epoch,
        event: t.room.0.as_ref().unwrap().pump.joint.events,
        task,
    }
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn the_fourth_beat_belongs_to_the_shell() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .unwrap()
            .starts_with("wildbound_test")
    );
    let mut wire = Wire::listen()?;
    let ids = std::array::from_fn(|_| Uuid::new_v4());
    let profile = common_net::msg::orun_profile(format!("warning-{}", ids[0]));
    let enter = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, ids[0], ids[1]);
    let mut t = enter(&mut wire)?;
    let mut w = Watchers::enter(&mut wire, &mut t, ids)?;
    let west = cell(340, 245);
    let mut frames = Vec::new();
    t.stand(false, west);
    let denied = Command {
        id: Uuid::new_v4(),
        expected: t.snapshot().revision,
        intent: task(&t, Task::Knock),
    };
    t.send(false, denied);
    t.ack(false, denied, HostOnly, false);
    t.stand(true, cell(347, 244));
    t.submit(true, task(&t, Task::Knock), OutOfReach);
    t.stand(true, cell(344, 244));
    t.submit(true, task(&t, Task::Knock), Obstructed);
    t.stand(true, west);
    t.submit(true, task(&t, Task::Groove), Stale);
    w.advance(&mut t, 3)?;
    let before = w.observe(&mut t);
    assert_eq!(before.joint.events, 0);
    assert_eq!(
        t.state.terrain().get(warning::post()).unwrap().kind(),
        common::terrain::BlockKind::Wood
    );
    for expected in [Knock::One, Knock::Two, Knock::Three, Knock::Fourth] {
        let cmd = t.submit(true, task(&t, Task::Knock), SillTended);
        replay(&mut t, true, cmd);
        let p = w.observe(&mut t);
        if expected == Knock::Two {
            frames.push((t.snapshot(), p));
        }
        assert_eq!(p.joint.trial.knock, expected);
        assert_eq!(p.joint.trial.cut, Cut::Uncut);
        w.advance_ms(&mut t, 1000)?;
    }
    // Open the gallery and remove both adjacent pillars. The same roof
    // now bears six units. A successful call can save it without backfill.
    t.stand(true, cell(347, 246));
    for i in [19, 7, 31, 18, 6, 30, 17, 5, 29] {
        t.submit(true, dig(i), Dug);
    }
    t.stand(true, cell(344, 246));
    for i in [SILL, 14, 26, 1, 3] {
        t.submit(true, dig(i), Dug);
    }
    let opening = t.snapshot().gallery;
    t.stand(true, west);
    w.advance(&mut t, 3)?;
    let loaded = w.observe(&mut t).joint;
    assert_eq!((loaded.load, loaded.flex, loaded.wash().vent), (6, true, 2));

    for cut in [Task::Strut, Task::Groove] {
        for _ in 0..3 {
            t.submit(true, task(&t, Task::Knock), SillTended);
            w.advance_ms(&mut t, 1000)?;
        }
        let waiting = w.observe(&mut t);
        assert_eq!(waiting.joint.trial.cue(waiting.ms), Cue::Quiet);
        t.submit(true, task(&t, cut), Stale);
        w.advance_ms(&mut t, 1050)?;
        let echo = w.observe(&mut t);
        assert_eq!(echo.joint.trial.cue(echo.ms), Cue::Answer);
        if cut == Task::Strut {
            frames.push((t.snapshot(), echo));
        }
        let old = task(&t, Task::Knock);
        t.submit(true, task(&t, cut), SillTended);
        t.submit(true, old, Stale);
        let fitted = w.observe(&mut t);
        assert_eq!(fitted.joint.load, if cut == Task::Strut { 5 } else { 6 });
        assert_eq!(
            fitted.joint.trial.cut,
            if cut == Task::Strut {
                Cut::Strut
            } else {
                Cut::Groove
            }
        );
        frames.push((t.snapshot(), fitted));
        if cut == Task::Strut {
            w.advance(&mut t, 12)?;
            let eased = w.observe(&mut t).joint;
            assert!(eased.recovered && !eased.flex && eased.irritation == 0);
        } else {
            assert_eq!(fitted.joint.wash().vent, 0);
            w.advance(&mut t, 8)?;
            let wet = w.observe(&mut t).joint;
            assert!(wet.flex);
            assert_eq!((wet.wash().through, wet.wash().vent), (2, 1));
            assert_eq!(wet.rinsed_units + wet.vented, wet.supplied);
        }
    }
    let s = t.snapshot();
    assert_eq!(s.gallery, opening);
    let final_trial = w.observe(&mut t).joint.trial;
    w.leave(&mut t);
    t.stop();
    let mut t = enter(&mut wire)?;
    let mut w = Watchers::enter(&mut wire, &mut t, ids)?;
    let saved = w.observe(&mut t);
    assert_eq!(saved.joint.trial, final_trial);
    assert_eq!(saved.joint.wash().vent, 1);
    assert_eq!(t.snapshot().gallery, opening);
    assert_eq!(t.snapshot().jug, s.jug);
    assert_eq!(t.snapshot().fill, s.fill);
    w.leave(&mut t);
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_WASH_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("post.ron"),
            ron::to_string(&frames)?,
        )?;
    }
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn listen_before_rescue_and_shore_the_gallery() -> Result<()> {
    use common::orun::sounding::{self, Head};
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let mut wire = Wire::listen()?;
    let ids = std::array::from_fn(|_| Uuid::new_v4());
    let profile = common_net::msg::orun_profile(format!("rack-{}", ids[0]));
    let enter = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, ids[0], ids[1]);
    let mut t = enter(&mut wire)?;
    t.submit(true, Intent::FellOrchardTree, Felled);
    let mut w = Watchers::enter(&mut wire, &mut t, ids)?;
    w.advance(&mut t, 3)?;
    let west = cell(340, 248);
    let mut frames = Vec::new();
    t.stand(false, west);
    let denied = Command {
        id: Uuid::new_v4(),
        expected: t.snapshot().revision,
        intent: task(&t, Task::Shore),
    };
    t.send(false, denied);
    t.ack(false, denied, HostOnly, false);
    t.stand(true, cell(344, 248));
    t.submit(true, task(&t, Task::Shore), Obstructed);
    t.stand(true, west);
    for high in [false, true] {
        assert_eq!(
            t.state
                .terrain()
                .get(sounding::timber(high))
                .unwrap()
                .kind(),
            common::terrain::BlockKind::Wood
        );
    }
    t.submit(true, task(&t, Task::TraceHead), Stale);
    t.submit(true, task(&t, Task::CastHead), NeedFill);
    frames.push((t.snapshot(), w.observe(&mut t)));
    t.stand(true, district::water::native(Vec3::new(122, 384, 24)));
    let soil = orun::world(Vec2::new(124, 383)).with_z(orun::SEA + 23);
    t.submit(true, work(soil, orun::work::Tile::Cut), Excavated);
    assert_eq!(t.snapshot().fill, 1);
    t.stand(true, west);
    let cast = t.submit(true, task(&t, Task::CastHead), SillTended);
    replay(&mut t, true, cast);
    assert_eq!(t.snapshot().fill, 0);
    assert_eq!(w.observe(&mut t).joint.trial.rack.head, Head::Cast);
    t.stand(true, cell(347, 246));
    for i in [19, 7, 31, 18, 6, 30, 17, 5, 29] {
        t.submit(true, dig(i), Dug);
    }
    t.stand(true, cell(344, 246));
    for i in [SILL, 14, 26, 1, 3] {
        t.submit(true, dig(i), Dug);
    }
    t.stand(true, west);
    w.advance(&mut t, 3)?;
    let p = w.observe(&mut t);
    assert_eq!(p.joint.load, 6);
    // The second fitting is still useful when the drummer already
    // reclaims one unit of overflow. Neither fitting supplies new water.
    t.stand(true, cell(340, 245));
    for _ in 0..3 {
        t.submit(true, task(&t, Task::Knock), SillTended);
        w.advance_ms(&mut t, 1000)?;
    }
    w.advance_ms(&mut t, 1050)?;
    t.submit(true, task(&t, Task::Groove), SillTended);
    t.stand(true, west);
    let cmd = t.submit(true, task(&t, Task::Shore), SillTended);
    replay(&mut t, true, cmd);
    assert_eq!(t.snapshot().logs, 0);
    let fitted = w.observe(&mut t);
    assert_eq!(fitted.joint.load, 5);
    assert_eq!(fitted.joint.trial.cut, Cut::Groove);
    assert_eq!(
        (fitted.joint.wash().through, fitted.joint.wash().vent),
        (2, 1)
    );
    // The brace takes weight immediately. The living joint still needs
    // circulation and three quiet cycles to release its defensive curl.
    assert!(fitted.joint.flex);
    w.advance(&mut t, 12)?;
    let eased = w.observe(&mut t);
    assert!(eased.joint.recovered && !eased.joint.flex && eased.joint.irritation == 0);
    frames.push((t.snapshot(), eased));
    w.leave(&mut t);
    t.stop();

    let mut t = enter(&mut wire)?;
    let mut w = Watchers::enter(&mut wire, &mut t, ids)?;
    w.advance(&mut t, 1)?;
    t.stand(true, west);
    let restored = w.observe(&mut t);
    assert_eq!(restored.joint.trial.rack, fitted.joint.trial.rack);
    assert_eq!(restored.joint.trial.cut, Cut::Groove);
    assert_eq!(
        (restored.joint.load, t.snapshot().logs, t.snapshot().fill),
        (5, 0, 0)
    );
    let cmd = t.submit(true, task(&t, Task::Unshore), SillTended);
    replay(&mut t, true, cmd);
    t.submit(true, task(&t, Task::Unshore), Stale);
    assert_eq!(t.snapshot().logs, 1);
    assert_eq!(w.observe(&mut t).joint.load, 6);
    w.leave(&mut t);
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_WASH_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("rack.ron"),
            ron::to_string(&frames)?,
        )?;
    }
    Ok(())
}
