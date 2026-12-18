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
        t.send(true, cmd);
        replies(&mut t.room, &t.state, 10, cmd.id);
        t.sync();
        t.ack(true, cmd, SillTended, true);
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
