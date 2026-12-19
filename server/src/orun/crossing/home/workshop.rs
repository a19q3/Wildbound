//! Neither native client is the service administrator.
use super::*;
use crate::orun::crossing::joinery::{advance, prepare};
use Outcome::*;
use common::orun::{
    crew::{Order, Pause},
    work::{
        Tile::*,
        orders::{Action, Product, Request},
        plan::{self, Site, Span},
    },
};

fn point(x: i32, y: i32) -> Vec3<i32> { orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24) }
fn command(t: &Trial, order: Order) -> Intent {
    Intent::Crew {
        epoch: t.snapshot().epoch,
        order,
    }
}
fn saw(pos: Vec3<i32>, action: Action) -> Intent {
    Intent::Production(Request {
        pos,
        product: Product::Boards,
        action,
    })
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn two_residents_control_separate_jobs_and_revocation_stops_new_debits() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let id = &f.profile.campaign;
    let crew = [f.resident, f.guest];
    prepare(&mut t, crew, 0)?;
    let bench = point(124, 384);
    let flag = point(123, 385);
    let job = |t: &Trial| t.snapshot().yard.unwrap().job.unwrap();
    let order = |t: &Trial| {
        t.a.works
            .iter()
            .find_map(|p| p.cycle(bench))
            .unwrap()
            .order
            .unwrap()
    };
    t.stand(true, point(122, 385));
    t.stand(false, point(126, 384));
    t.submit(true, work(bench, Bench), Built);
    t.submit(true, saw(bench, Action::SetAside), HostOnly);
    t.submit(true, saw(bench, Action::RunSaw), HostOnly);
    t.submit(true, saw(bench, Action::KeepFour), Stocking);
    assert_eq!(order(&t).requested_by.unwrap().0, f.resident);
    assert_eq!(t.snapshot().logs, 1);
    t.submit(false, saw(bench, Action::Rush), HostOnly);
    t.submit(false, saw(bench, Action::Stop), HostOnly);
    t.submit(true, saw(bench, Action::Rush), PriorityChanged);
    f.db.execute("UPDATE wb_workshop SET timber=false WHERE campaign=$1", &[
        id,
    ])?;
    advance(&mut t, crew, 31)?;
    assert_eq!(order(&t).ready, 2);
    assert!(!order(&t).running);
    assert_eq!(t.snapshot().logs, 1);
    t.submit(false, saw(bench, Action::Collect), HostOnly);
    f.db.execute("UPDATE wb_workshop SET timber=true WHERE campaign=$1", &[
        id,
    ])?;
    advance(&mut t, crew, 1)?;
    assert!(order(&t).running);
    assert_eq!(t.snapshot().logs, 0);
    t.submit(false, saw(bench, Action::Collect), Collected);
    t.submit(true, saw(bench, Action::Stop), Stopped);
    advance(&mut t, crew, 31)?;
    assert_eq!(order(&t).ready, 2);
    t.submit(true, command(&t, Order::Pitch(point(121, 385))), HostOnly);
    t.order(true, Order::Pitch(flag));
    let principal = f.db.query_one(
        "SELECT principal::text FROM wb_assignment WHERE asset=$1::text::uuid AND world=$2",
        &[&t.snapshot().yard.unwrap().worker.to_string(), id],
    )?;
    assert_eq!(principal.get::<_, &str>(0), f.admin.to_string());
    t.submit(false, command(&t, Order::Grant(Some(f.guest))), HostOnly);
    let send = |rack| Order::Supply {
        rack,
        product: Product::Boards,
    };
    t.submit(true, command(&t, send(point(122, 384))), HostOnly);
    t.order(false, send(bench));
    t.submit(true, command(&t, Order::Cancel), HostOnly);
    t.submit(true, command(&t, Order::Adopt), HostOnly);
    for _ in 0..18 {
        t.step();
        if job(&t).carrying {
            break;
        }
    }
    let loaded = job(&t);
    assert!(loaded.carrying);
    assert_eq!(loaded.actor, f.guest);
    assert!(loaded.workshop.is_some());
    // Revoke before the next writer step, while the session still has
    // the old survey in memory. Cargo cannot be deposited or seized.
    f.db.execute("DELETE FROM wb_workshop WHERE campaign=$1", &[id])?;
    t.step();
    assert_eq!(job(&t).pause, Some(Pause::Permission));
    assert_eq!(job(&t).cursor, loaded.cursor);
    assert_eq!(t.snapshot().joinery.boards, Some(8));
    t.submit(false, command(&t, job(&t).recall()), HostOnly);
    f.db.execute("INSERT INTO wb_workshop VALUES($1,128,385,24,true)", &[id])?;
    for _ in 0..18 {
        t.step();
        if t.snapshot().yard.unwrap().job.is_none() {
            break;
        }
    }
    assert!(t.snapshot().yard.unwrap().job.is_none());
    assert_eq!(t.snapshot().joinery.boards, Some(10));
    t.order(false, Order::Pack);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn a_resident_assigns_a_drawing_and_another_cannot_recall_it() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let crew = [f.resident, f.guest];
    prepare(&mut t, crew, 0)?;
    let bench = point(124, 384);
    let flag = point(123, 385);
    let site = Site {
        anchor: point(125, 387),
        turn: 1,
    };
    t.stand(true, point(122, 385));
    t.stand(false, point(127, 385));
    t.submit(true, work(bench, Bench), Built);
    t.submit(true, saw(bench, Action::KeepFour), Stocking);
    advance(&mut t, crew, 31)?;
    advance(&mut t, crew, 31)?;
    t.order(true, Order::Pitch(flag));
    t.submit(
        true,
        Intent::Drawing(plan::Request::Span {
            site,
            design: Span {
                spacing: 1,
                ..Span::default()
            },
        }),
        PlanPinned,
    );
    t.order(false, Order::AssembleFromRacks);
    t.step();
    let pending = t.snapshot().yard.unwrap().job.unwrap();
    assert!(pending.carrying);
    assert_eq!(pending.actor, f.guest);
    t.submit(true, command(&t, Order::Cancel), HostOnly);
    let id = &f.profile.campaign;
    f.db.execute("UPDATE wb_workshop SET east=east-1 WHERE campaign=$1", &[
        id,
    ])?;
    advance(&mut t, crew, 1)?;
    t.step();
    assert_eq!(
        t.snapshot().yard.unwrap().job.unwrap().pause,
        Some(Pause::Permission)
    );
    f.db.execute("UPDATE wb_workshop SET east=east+1 WHERE campaign=$1", &[
        id,
    ])?;
    advance(&mut t, crew, 1)?;
    let mut picked = false;
    for _ in 0..250 {
        t.step();
        let Some(j) = t.snapshot().yard.unwrap().job else {
            break;
        };
        assert_eq!(j.id, pending.id);
        assert_eq!(j.pause, None, "{j:?}");
        picked |= j.carrying && j.freight.is_some();
    }
    assert!(picked && t.snapshot().yard.unwrap().job.is_none());
    assert_eq!(t.snapshot().joinery.boards, Some(1));
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn listed_world_runs_a_workshop_across_an_empty_night() -> Result<()> {
    use crate::orun::crossing::joinery::pulse;
    let (mut f, mut wire, mut t) = public_workshop()?;
    let crew = [f.resident, f.guest];
    prepare(&mut t, crew, 0)?;
    let bench = point(124, 384);
    t.stand(true, point(122, 385));
    t.stand(false, point(126, 384));
    t.submit(true, work(bench, Bench), Built);
    t.submit(true, saw(bench, Action::KeepFour), Stocking);
    t.order(true, Order::Pitch(point(123, 385)));
    t.order(false, Order::Supply {
        rack: bench,
        product: Product::Boards,
    });
    let before = t.snapshot();
    let start = t.room.0.as_ref().unwrap().pump.ms;
    let Trial {
        mut state,
        mut room,
        a,
        b,
    } = t;
    a.disconnect(&mut state);
    b.disconnect(&mut state);
    room.drain(&state, 12);
    assert!(room.0.as_ref().unwrap().present.is_empty());
    assert!(room.0.as_ref().unwrap().live());
    for seconds in [91, 31, 9 * 3600] {
        pulse(&mut room, &state, &[], seconds)?;
        sync(&mut room, &state, "active");
        assert_eq!(f.phase(), "active");
    }
    let session = room.0.as_ref().unwrap();
    assert!(session.pump.ms - start >= 9 * 3600 * 1000);
    assert_eq!(session.state.epoch, before.epoch);
    assert_eq!(session.state.logs, 0);
    assert_eq!(session.work_clock(bench).unwrap().order.unwrap().ready, 4);
    assert_eq!(session.state.joinery.boards, Some(6));
    assert!(session.connection.is_none() && session.present.is_empty());
    for _ in 0..40 {
        room.advance_dew(Duration::from_millis(180), false);
        room.advance_dew(Duration::from_millis(180), false);
        room.publish(&state, 22);
        wait_for("unobserved crew", || {
            room.drain(&state, 22);
            (!room.0.as_ref()?.crew_pending).then_some(())
        });
        state.apply_terrain_changes(|_, _| {});
        room.publish(&state, 22);
        if room.0.as_ref().unwrap().state.yard.unwrap().job.is_none() {
            break;
        }
    }
    let finished = room.0.as_ref().unwrap().state;
    assert!(finished.yard.unwrap().job.is_none(), "{:?}", finished.yard);
    assert_eq!(finished.joinery.boards, Some(10));
    let row = f.db.query_one(
        "SELECT r.state,r.grace_end IS NULL,h.generation, h.lease_until>clock_timestamp()
        FROM wb_home h JOIN orun_rooms r USING(campaign) WHERE campaign=$1",
        &[&f.profile.campaign],
    )?;
    assert_eq!(row.get::<_, &str>(0), "active");
    assert!(row.get::<_, bool>(1) && row.get::<_, bool>(3));
    assert_eq!(row.get::<_, i64>(2), before.epoch);
    let mut back = wire.join(&mut state, &room, f.resident, false)?;
    room.drain(&state, 25);
    pulse(&mut room, &state, &[f.resident], 1)?;
    sync(&mut room, &state, "active");
    back.synced(&room);
    assert_eq!(back.snapshot.unwrap().joinery.boards, Some(10));
    assert_eq!(back.snapshot.unwrap().epoch, before.epoch);
    room.stop(26);
    back.disconnect(&mut state);
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn adjacent_surveys_separate_drawings_and_each_debit_for_one_resident() -> Result<()> {
    let mut f = registered_workshop(&[])?;
    f.db.execute("INSERT INTO wb_workshop VALUES($1,128,396,24,true)", &[&f.profile.campaign])?;
    let mut wire = Wire::listen()?;
    let mut t = open_workshop(&mut f, &mut wire)?;
    let crew = [f.resident, f.guest];
    prepare(&mut t, crew, 0)?;
    let first = point(124, 390);
    let last = point(124, 391);
    t.stand(true, first + Vec3::unit_x());
    t.stand(false, last + Vec3::unit_x());
    for bench in [first, last] {
        t.submit(true, work(bench, Bench), Built);
    }
    // Each bench is legal. Neither grant covers the combined drawing.
    t.submit(true, Intent::Drawing(plan::Request::Trace { first, last }), HostOnly);
    assert!(t.snapshot().joinery.drawing.is_none());
    for bench in [first, last] {
        t.submit(true, saw(bench, Action::KeepFour), Stocking);
    }
    assert_eq!(t.snapshot().logs, 1);
    f.db.execute(
        "UPDATE wb_workshop SET timber=false WHERE campaign=$1 AND south=385",
        &[&f.profile.campaign],
    )?;
    advance(&mut t, crew, 31)?;
    t.sync();
    let order = |bench| t.a.works.iter().find_map(|p| p.cycle(bench)).unwrap().order.unwrap();
    let (north, south) = (order(first), order(last));
    assert_eq!((north.ready, north.running), (2, false));
    assert_eq!((south.ready, south.running), (0, true));
    assert_eq!(t.snapshot().logs, 0);
    t.submit(false, saw(first, Action::Collect), HostOnly);
    advance(&mut t, crew, 31)?;
    t.submit(false, saw(last, Action::Collect), Collected);
    t.stop();
    Ok(())
}
