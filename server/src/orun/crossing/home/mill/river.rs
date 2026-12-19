//! One excavation, one stopped saw and one real payment from the farms.
use super::*;
use crate::orun::crossing::joinery::advance;
use common::orun::{gallery, sill::SILL};
use common_net::msg::orun::mill::WHEEL_UNITS;

fn bank(t: &mut Trial, actor: bool) { t.stand(actor, point(385) - Vec3::unit_x() * 2); }

fn work_face(t: &mut Trial, actor: bool, x: i32) {
    t.stand(actor, orun::world(Vec2::new(x, 246)).with_z(orun::SEA + 42));
}

pub(super) fn divert(t: &mut Trial) {
    t.load(gallery::key());
    t.load(district::water::native(orun::BOARD).xy().wpos_to_cpos());
    work_face(t, false, 347);
    for i in [19, 7, 31, 18, 6, 30, 17, 5, 29, SILL, 14, 26] {
        if i == SILL {
            work_face(t, false, 344)
        }
        t.submit(
            false,
            Intent::Gallery(gallery::Edit {
                index: i,
                dig: true,
            }),
            Outcome::Dug,
        );
    }
    t.stand(false, district::water::native(orun::SITES[3].1));
    t.submit(false, Intent::SetSluice { diverted: true }, Outcome::Opened);
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and native TCP"]
fn spring_cut_stops_a_paid_wheel_and_one_farm_log_pays_one_dredger() -> Result<()> {
    let (mut f, mut wire, mut t) = setup_towns(3)?;
    let id = &f.profile.campaign;
    let people = [f.resident, f.guest];
    f.db.execute(
        "INSERT INTO orun_mill_bin(campaign,town,allowance) VALUES($1,3,1)",
        &[id],
    )?;
    f.db.execute(
        "INSERT INTO orun_spring_route(campaign,intake,mill,farms,wheel,outfall)
        SELECT m.campaign,1,m.town,b.town,m.site,b.site FROM orun_mill_site m
        JOIN orun_mill_site b USING(campaign) WHERE m.campaign=$1 AND m.town=2 AND b.town=3",
        &[id],
    )?;
    let top = inspect(384, false);
    let mid = inspect(385, false);
    let low = inspect(386, false);
    bank(&mut t, true);
    for bench in [mid, low] {
        let stock = accept(bench, quote(&mut t, true, bench), Stock);
        run(&mut t, true, stock, Status::Stocked);
    }
    t.sync();
    let before = t.snapshot();
    let lot: String =
        f.db.query_one(
            "SELECT lot::text FROM orun_mill_lot
        WHERE campaign=$1 AND town=3 AND NOT boards",
            &[id],
        )?
        .get(0);
    let q = quote(&mut t, true, mid);
    let g = q.reach.unwrap();
    assert!(g.wheel && g.through == 3);
    let start = accept(mid, q, RiverCut);
    run(&mut t, true, start, Status::Flowing);
    assert!(run(&mut t, true, start, Status::Flowing).replay);
    assert_eq!(
        f.db.execute("DELETE FROM orun_spring_route WHERE campaign=$1", &[id])
            .unwrap_err()
            .code(),
        Some(&postgres::error::SqlState::FOREIGN_KEY_VIOLATION)
    );
    assert_eq!(quote(&mut t, true, mid).rack, Rack::River(WHEEL_UNITS));
    let ready = accept(mid, quote(&mut t, true, mid), Collect);
    run(&mut t, true, ready, Status::Working);

    divert(&mut t);
    advance(&mut t, people, 18)?;
    let pulse = t.room.0.as_ref().unwrap().pump;
    let wheel = pulse.river_saw.unwrap();
    assert_eq!(wheel.pos, mid.pos);
    assert!(wheel.end.is_some());
    assert_eq!(wheel.speed(pulse.joint), 0);
    let injury = pulse.joint.restoration.open.unwrap();
    assert!(injury.injured && injury.dry && injury.through == 0);
    let mut reports = Vec::new();
    for station in [top, mid, low] {
        let r = quote(&mut t, true, station).reach.unwrap();
        assert!(r.bounty && r.through == 0 && r.mineral >= 4, "{r:?}");
        reports.push(r.remaining);
    }
    assert_eq!(reports, [WHEEL_UNITS; 3]);
    // Even a stale or manipulated wall clock cannot finish this order.
    f.db.execute(
        "UPDATE orun_mill_cut SET ready_at=now()-interval '1 hour' WHERE campaign=$1",
        &[id],
    )?;
    let unpaid = accept(mid, quote(&mut t, true, mid), Collect);
    run(&mut t, true, unpaid, Status::Working);
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    let id = &f.profile.campaign;
    t.load(gallery::key());
    t.load(district::water::native(orun::BOARD).xy().wpos_to_cpos());
    bank(&mut t, true);
    assert_eq!(quote(&mut t, true, mid).rack, Rack::River(WHEEL_UNITS));
    work_face(&mut t, false, 344);
    let joint = t.room.0.as_ref().unwrap().pump.joint;
    assert_eq!(joint.restoration.open, Some(injury));
    let clear = Intent::ClearSill {
        epoch: t.snapshot().epoch,
        event: joint.events,
        mineral: joint.mineral,
    };
    let paid = t.submit(false, clear, Outcome::SillPaid);
    t.send(false, paid);
    replies(&mut t.room, &t.state, 10, paid.id);
    t.sync();
    t.ack(false, paid, Outcome::SillPaid, true);
    advance(&mut t, people, 18)?;
    assert!(!quote(&mut t, true, top).reach.unwrap().bounty);
    assert_eq!(quote(&mut t, true, low).logs, 0);
    let row = f.db.query_one(
        "SELECT keeper::text,town FROM orun_mill_lot WHERE campaign=$1 AND lot=$2::text::uuid",
        &[id, &lot],
    )?;
    assert_eq!(row.get::<_, String>(0), f.guest.to_string());
    assert_eq!(row.get::<_, i32>(1), 3);
    t.stand(false, district::water::native(orun::SITES[3].1));
    t.submit(
        false,
        Intent::SetSluice { diverted: false },
        Outcome::Closed,
    );
    advance(&mut t, people, 3)?;
    // The opening acquired another six layers while dry. The first
    // rinse still meets a flexed joint and four layers of scale.
    let first = t.room.0.as_ref().unwrap().pump;
    assert_eq!((first.joint.mineral, wheel.speed(first.joint)), (4, 0));
    advance(&mut t, people, 6)?;
    let resumed = t.room.0.as_ref().unwrap().pump;
    assert_eq!(resumed.river_saw, Some(wheel));
    assert!(wheel.speed(resumed.joint) > 0);
    advance(&mut t, people, 51)?;
    let book = t.room.0.as_ref().unwrap().pump.joint.restoration;
    assert_eq!(book.last.unwrap().start, injury);
    assert_eq!(book.lessons.count(), 0, "paid clearing silted over before the rinse");
    assert_eq!(book.open, None);
    let finish = quote(&mut t, true, mid);
    assert_eq!(finish.rack, Rack::Ready);
    let collect = accept(mid, finish, Collect);
    run(&mut t, true, collect, Status::Delivered);
    assert!(run(&mut t, true, collect, Status::Delivered).replay);
    let done = quote(&mut t, true, mid);
    assert_eq!((done.logs, done.boards), (0, 2));
    assert_eq!(before.logs, t.snapshot().logs);
    assert_eq!(before.tank, t.snapshot().tank);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and native TCP"]
fn a_farm_bank_loses_the_rinse_and_regrows_after_the_sluice_returns() -> Result<()> {
    use crate::orun::{range::Batch, worker::Job};
    use common_net::msg::orun::voyage::Port;
    use rtsim::rule::orun::range::{Goal, Herd, Patch, Sighting, Survey, Visitor};
    let (mut f, mut wire, mut t) = setup_towns(3)?;
    let crew = [f.resident, f.guest];
    f.db.execute(
        "INSERT INTO orun_spring_route(campaign,intake,mill,farms,wheel,outfall)
        SELECT m.campaign,1,m.town,b.town,m.site,b.site FROM orun_mill_site m
        JOIN orun_mill_site b USING(campaign) WHERE m.campaign=$1 AND m.town=2 AND b.town=3",
        &[&f.profile.campaign],
    )?;
    advance(&mut t, crew, 1)?;
    let pump = t.room.0.as_ref().unwrap().pump;
    let saw = pump.river_saw.unwrap();
    assert_eq!(saw.outfall, point(386));
    assert_eq!((saw.speed(pump.joint), pump.joint.wash().through), (0, 3));
    let at = orun::crew::centre(saw.outfall) - Vec3::new(8., 8., 0.);
    let refuge = at - Vec3::unit_x() * 24.;
    let high = at - Vec3::unit_y() * 10. + Vec3::unit_z();
    let sector = at.xy().map(|v| (v as i32).div_euclid(96));
    // A controlled terrain survey keeps food, weather and observers fixed.
    // Three grazers empty the bank on their first observed meal.
    let frame = Survey {
        visitors: vec![Visitor {
            id: f.resident,
            at: refuge,
            quiet: true,
        }],
        patches: [at, refuge, high]
            .map(|at| Patch {
                at,
                food: 3,
                moisture: 2,
                shelter: 5,
                rain: false,
            })
            .to_vec(),
        seen: (1..=3).map(|id| Sighting { id, at, health: 1. }).collect(),
        ..Default::default()
    };
    let sample = |f: &mut Home, t: &mut Trial, cursor: Option<u64>| -> Result<Herd> {
        let session = t.room.0.as_ref().unwrap();
        session.jobs.send(Job::Range(session.state.epoch, Batch {
            port: Port::Orun,
            sent: Instant::now(),
            frames: vec![(sector, cursor, frame.clone())],
        }))?;
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        session.jobs.send(Job::Flush(tx))?;
        rx.recv_timeout(Duration::from_secs(5))?;
        t.room.drain(&t.state, 14);
        let r = f.db.query_one(
            "SELECT herd FROM orun_range WHERE campaign=$1 AND sector=$2",
            &[
                &f.profile.campaign,
                &format!("Orun.{}.{}", sector.x, sector.y),
            ],
        )?;
        Ok(serde_json::from_str(r.get(0))?)
    };
    let mut herd = sample(&mut f, &mut t, None)?;
    let moisture = |h: &Herd| h.beds.iter().map(|p| p.moisture).collect::<Vec<_>>();
    assert_eq!(moisture(&herd), [5, 2, 2]);
    t.load(gallery::key());
    t.load(district::water::native(orun::BOARD).xy().wpos_to_cpos());
    t.stand(true, district::water::native(orun::SITES[3].1));
    t.submit(true, Intent::SetSluice { diverted: true }, Outcome::Opened);
    advance(&mut t, crew, 1)?;
    for beat in 0..7 {
        herd = sample(&mut f, &mut t, Some(beat))?;
        assert_eq!(herd.beat, beat + 1);
        assert_eq!(moisture(&herd), [2, 2, 2]);
    }
    assert_eq!(herd.meals, 3);
    assert_eq!(herd.animals[0].goal, Goal::Migrate(high));
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    assert_eq!(sample(&mut f, &mut t, None)?, herd);
    t.load(gallery::key());
    t.load(district::water::native(orun::BOARD).xy().wpos_to_cpos());
    t.stand(false, district::water::native(orun::SITES[3].1));
    t.submit(
        false,
        Intent::SetSluice { diverted: false },
        Outcome::Closed,
    );
    advance(&mut t, crew, 1)?;
    let wet = sample(&mut f, &mut t, Some(7))?;
    let mut dry = herd.clone();
    dry.advance(&frame);
    assert_eq!(moisture(&wet), [5, 2, 2]);
    assert_eq!(wet.animals[0].id, dry.animals[0].id);
    assert_eq!(dry.animals[0].goal, Goal::Migrate(high));
    assert_eq!(wet.animals[0].goal, Goal::Linger);
    assert_eq!(sample(&mut f, &mut t, Some(7))?, wet);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and native TCP"]
fn clearing_that_carries_water_leaves_one_public_record_across_restarts() -> Result<()> {
    let (mut f, mut wire, mut t) = setup_towns(3)?;
    let crew = [f.resident, f.guest];
    divert(&mut t);
    advance(&mut t, crew, 18)?;
    let joint = t.room.0.as_ref().unwrap().pump.joint;
    let injury = joint.restoration.open.unwrap();
    work_face(&mut t, true, 344);
    let clear = Intent::ClearSill {
        epoch: t.snapshot().epoch,
        event: joint.events,
        mineral: joint.mineral,
    };
    t.submit(true, clear, Outcome::SillCleared);
    let work = t.snapshot().revision;
    t.stand(false, district::water::native(orun::SITES[3].1));
    t.submit(false, Intent::SetSluice { diverted: false }, Outcome::Closed);
    advance(&mut t, crew, 3)?;
    assert!(t.room.0.as_ref().unwrap().pump.joint.restoration.last.is_none());
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    advance(&mut t, crew, 57)?;
    let book = t.room.0.as_ref().unwrap().pump.joint.restoration;
    let report = book.last.unwrap();
    assert_eq!(report.start, injury);
    assert_eq!(report.work.dredge, work);
    assert_eq!(report.new_marks, 1);
    assert_eq!(book.lessons, report.work);
    assert!(book.open.is_none());
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    advance(&mut t, crew, 6)?;
    assert_eq!(t.room.0.as_ref().unwrap().pump.joint.restoration, book);
    t.stop();
    let row = f.db.query_one("SELECT h.incident,e.actor FROM orun_spring_restoration h
        JOIN orun_edits e ON e.campaign=h.campaign AND e.revision=h.dredge
        WHERE h.campaign=$1", &[&f.profile.campaign])?;
    assert_eq!(row.get::<_, i64>(0), 1);
    assert_eq!(row.get::<_, String>(1), f.resident.to_string());
    Ok(())
}
