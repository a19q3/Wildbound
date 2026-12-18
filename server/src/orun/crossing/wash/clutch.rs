//! A wild clutch is shared across all four clients. Visitors can help
//! without acquiring a construction grant or spending common stock.
use super::*;
use common::orun::{
    clutch::{FLOOD, HATCH, Nest, Route},
    sill::Task,
};

fn submit(t: &mut Trial, host: bool, task: Task, expect: Outcome) -> Command {
    t.submit(
        host,
        Intent::TendSill {
            epoch: t.snapshot().epoch,
            event: t.room.0.as_ref().unwrap().pump.joint.events,
            task,
        },
        expect,
    )
}

fn expose(t: &mut Trial) {
    t.stand(true, cell(347, 246));
    for i in [19, 7, 31, 18, 6, 30, 17, 5, 29] {
        t.submit(true, dig(i), Dug);
    }
    t.stand(true, cell(344, 246));
    for i in [SILL, 14, 26] {
        t.submit(true, dig(i), Dug);
    }
}

fn open(t: &mut Trial) {
    t.stand(true, district::water::native(orun::SITES[3].1));
    t.submit(true, Intent::SetSluice { diverted: true }, Opened);
    assert_eq!(t.snapshot().crop_flow, 2);
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn a_visitor_saves_the_clutch_or_the_host_builds_a_flume() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let mut wire = Wire::listen()?;
    let mut frames = Vec::new();
    let west = cell(340, 245);
    let high = cell(343, 244) + Vec3::unit_z() * 4;
    for timber in [false, true] {
        let ids = std::array::from_fn(|_| Uuid::new_v4());
        let profile = common_net::msg::orun_profile(format!("eggs-{}", ids[0]));
        let enter = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, ids[0], ids[1]);
        let mut t = enter(&mut wire)?;
        if timber {
            t.submit(true, Intent::FellOrchardTree, Felled);
        }
        let mut w = Watchers::enter(&mut wire, &mut t, ids)?;
        w.advance(&mut t, 3)?;
        let original = t.snapshot();
        t.stand(true, west);
        if timber {
            t.room.assign_tread(ids[0], common_net::msg::OrunTread {
                epoch: original.epoch,
                expected: original.revision,
                builder: Some(ids[1]),
            });
            w.advance(&mut t, 1)?;
            assert_eq!(t.room.0.as_ref().unwrap().builder, Some(ids[1]));
        }
        // A reserved log and an empty store must both leave the timber
        // and the two sockets untouched.
        submit(&mut t, true, Task::FitFlume, NeedTimber);
        t.stand(true, cell(340, 248));
        submit(&mut t, true, Task::Shore, NeedTimber);
        assert_eq!(t.snapshot().logs, original.logs);
        let joint = w.observe(&mut t).joint;
        assert!(!joint.trial.rack.shored && !joint.clutch.flume);
        if timber {
            t.stand(true, west);
            t.room.assign_tread(ids[0], common_net::msg::OrunTread {
                epoch: t.snapshot().epoch,
                expected: t.snapshot().revision,
                builder: None,
            });
            w.advance(&mut t, 1)?;
            let build = submit(&mut t, true, Task::FitFlume, SillTended);
            replay(&mut t, true, build);
            assert_eq!(t.snapshot().logs, 0);
            expose(&mut t);
            open(&mut t);
            w.advance(&mut t, 1)?;
            let flume = w.observe(&mut t);
            assert_eq!(flume.joint.clutch.line, 0);
            assert!(flume.joint.clutch.flume);
            frames.push((t.snapshot(), flume));
            w.advance(&mut t, u64::from(HATCH - 1))?;
            assert_eq!(
                w.observe(&mut t).joint.clutch.nest,
                Nest::Family(Route::Timber)
            );
        } else {
            expose(&mut t);
            open(&mut t);
            w.advance(&mut t, 8)?;
            let rising = w.observe(&mut t);
            assert_eq!(rising.joint.clutch.line, 8);
            frames.push((t.snapshot(), rising));
            w.advance(&mut t, u64::from(FLOOD - 8))?;
            let empty = w.observe(&mut t);
            assert_eq!(empty.joint.clutch.nest, Nest::Empty);
            frames.push((t.snapshot(), empty));
            t.submit(true, Intent::SetSluice { diverted: false }, Closed);
            w.advance(&mut t, 20)?;
            let returned = w.observe(&mut t).joint.clutch;
            assert!(returned.fled && returned.nest == Nest::Low && returned.line == 0);
            t.stand(false, west);
            let lift = submit(&mut t, false, Task::LiftEggs, SillTended);
            replay(&mut t, false, lift);
            t.stand(true, west);
            submit(&mut t, true, Task::LiftEggs, Stale);
            t.stand(true, high);
            submit(&mut t, true, Task::NestEggs, Stale);
            t.stand(false, cell(341, 244));
            submit(&mut t, false, Task::NestEggs, Obstructed);
            open(&mut t);
            w.advance(&mut t, 4)?;
            let held = w.observe(&mut t).joint.clutch;
            assert!(matches!(held.nest,Nest::Held{keeper,..} if keeper==ids[1]));
            assert!(t.state.remove_chunk(gallery::key()));
            w.leave(&mut t);
            t.stop();
            t = enter(&mut wire)?;
            w = Watchers::enter(&mut wire, &mut t, ids)?;
            assert_eq!(w.observe(&mut t).joint.clutch, held);
            // Advance the scripted publisher beyond the real connection
            // and chunk load time before measuring three full cycles.
            w.advance(&mut t, 3)?;
            t.stand(false, high);
            let settle = submit(&mut t, false, Task::NestEggs, SillTended);
            replay(&mut t, false, settle);
            let roof = w.observe(&mut t);
            assert_eq!(roof.joint.clutch.nest, Nest::High);
            frames.push((t.snapshot(), roof));
            w.advance(&mut t, u64::from(HATCH - 1))?;
            assert_eq!(w.observe(&mut t).joint.clutch.nest, Nest::High);
            w.advance(&mut t, 1)?;
            let family = w.observe(&mut t);
            assert_eq!(family.joint.clutch.nest, Nest::Family(Route::Roof));
            frames.push((t.snapshot(), family));
        }
        w.leave(&mut t);
        t.stop();
        let mut t = enter(&mut wire)?;
        let mut w = Watchers::enter(&mut wire, &mut t, ids)?;
        assert!(w.observe(&mut t).joint.clutch.taught());
        t.stand(true, west);
        if timber {
            let pack = submit(&mut t, true, Task::PackFlume, SillTended);
            replay(&mut t, true, pack);
            submit(&mut t, true, Task::PackFlume, Stale);
        }
        assert_eq!(t.snapshot().logs, original.logs);
        assert_eq!(t.snapshot().jug, original.jug);
        assert_eq!(t.snapshot().fill, original.fill);
        assert_eq!(t.snapshot().crop_flow, 2);
        // The lesson applies to later cuts. First give the original wound
        // time to heal so the nine-point cap cannot hide another injury.
        t.stand(true, district::water::native(orun::SITES[3].1));
        t.submit(true, Intent::SetSluice { diverted: false }, Closed);
        w.advance(&mut t, 20)?;
        // Expose the edge for a clear backfill ray from outside the chamber.
        t.stand(true, cell(344, 246));
        t.submit(true, dig(3), Dug);
        t.stand(true, cell(347, 246));
        t.submit(
            true,
            Intent::Gallery(gallery::Edit {
                index: SILL,
                dig: false,
            }),
            Backfilled,
        );
        let marked = w.observe(&mut t);
        assert!(!marked.joint.exposed && marked.joint.irritation == 0);
        if timber {
            frames.push((t.snapshot(), marked));
        }
        t.stand(true, cell(344, 246));
        t.submit(true, dig(SILL), Dug);
        let second = w.observe(&mut t);
        assert!(second.joint.exposed && second.joint.irritation == 0);
        assert_eq!(second.joint.last_warning, marked.joint.last_warning);
        t.stand(true, cell(340, 248));
        let fill = t.snapshot().fill;
        submit(&mut t, true, Task::CastHead, Stale);
        let trace = submit(&mut t, true, Task::TraceHead, SillTended);
        replay(&mut t, true, trace);
        assert_eq!(w.observe(&mut t).joint.trial.rack.head, orun::sounding::Head::Traced);
        assert_eq!(t.snapshot().fill, fill);
        w.leave(&mut t);
        t.stop();
    }
    if let Some(dir) = std::env::var_os("ORUN_WASH_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("clutch.ron"),
            ron::to_string(&frames)?,
        )?;
    }
    Ok(())
}
