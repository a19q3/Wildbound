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
    assert!(matches!(wheel.notice, Some(common_net::msg::orun::pump::FarmNotice::Purchase {
        missing: 1, mill_pair: None, ..
    })));
    assert_eq!(resumed.river_saw, Some(common_net::msg::orun::pump::RiverSaw {
        notice: None, ..wheel
    }));
    assert!(wheel.speed(resumed.joint) > 0);
    advance(&mut t, people, 51)?;
    let book = t.room.0.as_ref().unwrap().pump.joint.restoration;
    assert_eq!(book.last.unwrap().start, injury);
    assert_eq!(
        book.lessons.count(),
        0,
        "paid clearing silted over before the rinse"
    );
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
    let mut frame = Survey {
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
                cover: rtsim::rule::orun::range::Cover::Open,
            })
            .to_vec(),
        seen: (1..=3).map(|id| Sighting { id, at, health: 1. }).collect(),
        ..Default::default()
    };
    frame.trace(|a, b| Some(a.distance(b).round() as u16));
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
    // The same three mouths on a dry first beat have only two places.
    // Let them eat on the wet bank before either resident diverts it.
    let mut already_dry = herd.clone();
    already_dry.advance(&frame);
    assert_eq!(already_dry.meals, 2);
    assert_eq!(already_dry.animals[2].goal, Goal::Migrate(high));
    herd = sample(&mut f, &mut t, Some(0))?;
    assert_eq!(herd.meals, 3);
    assert_eq!(sample(&mut f, &mut t, Some(0))?, herd);
    t.load(gallery::key());
    t.load(district::water::native(orun::BOARD).xy().wpos_to_cpos());
    t.stand(true, district::water::native(orun::SITES[3].1));
    t.submit(true, Intent::SetSluice { diverted: true }, Outcome::Opened);
    advance(&mut t, crew, 1)?;
    for beat in 1..7 {
        herd = sample(&mut f, &mut t, Some(beat))?;
        assert_eq!(herd.beat, beat + 1);
        assert_eq!(moisture(&herd), [2, 2, 2]);
    }
    assert_eq!(herd.meals, 3);
    assert_eq!(herd.animals[0].goal, Goal::Migrate(high));
    assert_eq!(herd.animals[1].goal, Goal::Migrate(high));
    assert_eq!(herd.animals[2].goal, Goal::Migrate(refuge));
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
    let (_store, driver, [alice, bob]) = super::super::barter::provision(&mut t)?;
    let alice = common::character::CharacterId(alice);
    let bob = common::character::CharacterId(bob);
    let player = f.resident.to_string();
    let earned = |s: &common::comp::SkillSet| {
        s.skill_groups()
            .find(|g| g.skill_group_kind == common::comp::skillset::SkillGroupKind::General)
            .unwrap()
            .earned_exp
    };
    let initial = earned(
        &t.room
            .keeper_scope()
            .unwrap()
            .open()?
            .1
            .load(&player, alice)?
            .0
            .skill_set,
    );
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
    t.submit(
        false,
        Intent::SetSluice { diverted: false },
        Outcome::Closed,
    );
    advance(&mut t, crew, 3)?;
    assert!(
        t.room
            .0
            .as_ref()
            .unwrap()
            .pump
            .joint
            .restoration
            .last
            .is_none()
    );
    drop(driver);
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
    let row = f.db.query_one(
        "SELECT keeper,xp_at IS NULL,activated FROM orun_rescue_grant WHERE campaign=$1",
        &[&f.profile.campaign],
    )?;
    assert_eq!(row.get::<_, i64>(0), alice.0);
    assert!(row.get::<_, bool>(1) && row.get::<_, bool>(2));
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    advance(&mut t, crew, 6)?;
    assert_eq!(t.room.0.as_ref().unwrap().pump.joint.restoration, book);
    let (_, mut reader) = t.room.keeper_scope().unwrap().open()?;
    let (saved, _) = reader.load(&player, alice)?;
    assert_eq!(earned(&saved.skill_set), initial + 25);
    assert_eq!(saved.skill_set.rescue_through, 1);
    assert_eq!(
        earned(&reader.load(&player, alice)?.0.skill_set),
        initial + 25
    );
    let page = reader.recognition(&player, alice, 1)?.unwrap().page;
    assert_eq!(page.service, common_net::msg::orun::pump::Service::Dredge);
    assert!(page.clay && (604_000_000..=604_800_000).contains(&page.remaining_ms));
    assert!(reader.recognition(&f.guest.to_string(), bob, 0)?.is_none());
    t.stop();
    let row = f.db.query_one(
        "SELECT h.incident,e.actor FROM orun_spring_restoration h
        JOIN orun_edits e ON e.campaign=h.campaign AND e.revision=h.dredge
        WHERE h.campaign=$1",
        &[&f.profile.campaign],
    )?;
    assert_eq!(row.get::<_, i64>(0), 1);
    assert_eq!(row.get::<_, String>(1), f.resident.to_string());
    Ok(())
}

fn clean_again(t: &mut Trial, crew: [Uuid; 2], helper: bool) -> Result<()> {
    if t.snapshot().gallery == 0 {
        divert(t);
    } else {
        t.stand(false, district::water::native(orun::SITES[3].1));
        t.submit(false, Intent::SetSluice { diverted: true }, Outcome::Opened);
    }
    advance(t, crew, 30)?;
    let j = t.room.0.as_ref().unwrap().pump.joint;
    assert!(j.restoration.open.is_some());
    work_face(t, helper, 344);
    t.submit(
        helper,
        Intent::ClearSill {
            epoch: t.snapshot().epoch,
            event: j.events,
            mineral: j.mineral,
        },
        Outcome::SillCleared,
    );
    t.stand(false, district::water::native(orun::SITES[3].1));
    t.submit(
        false,
        Intent::SetSluice { diverted: false },
        Outcome::Closed,
    );
    advance(t, crew, 60)?;
    assert!(
        t.room
            .0
            .as_ref()
            .unwrap()
            .pump
            .joint
            .restoration
            .open
            .is_none()
    );
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and native TCP"]
fn a_private_reed_survives_an_older_save_and_only_its_keeper_can_spend_the_clay() -> Result<()> {
    use crate::persistence::character_loader::CharacterUpdaterMessage;
    use common::{
        character::{CharacterId, register::Application},
        comp::{self, skillset::SkillGroupKind},
    };
    let (f, _wire, mut t) = setup_towns(3)?;
    let crew = [f.resident, f.guest];
    let (_store, mut d, [alice, _]) = super::super::barter::provision(&mut t)?;
    let alice = CharacterId(alice);
    let account = f.resident.to_string();
    let (mut writer, mut reader) = t.room.keeper_scope().unwrap().open()?;
    let (old, _) = reader.load(&account, alice)?;
    let xp = |s: &comp::SkillSet| {
        s.skill_groups()
            .find(|g| g.skill_group_kind == SkillGroupKind::General)
            .unwrap()
            .earned_exp
    };
    let before = xp(&old.skill_set);
    clean_again(&mut t, crew, true)?;
    let page = wait_for("personal thanks", || {
        t.room.handle_reeds(t.state.ecs(), &mut d.updater);
        while let Some(msg) = t.a.game.try_recv::<ServerGeneral>().unwrap() {
            if let ServerGeneral::OrunReed(p) = msg {
                return Some(p);
            }
        }
        None
    });
    assert_eq!(
        (page.keeper, page.incident, page.xp, page.clay),
        (alice.0, 1, 25, true)
    );
    while let Some(msg) = t.b.game.try_recv::<ServerGeneral>().unwrap() {
        assert!(!matches!(msg, ServerGeneral::OrunReed(_)));
    }
    {
        let sets = t.state.ecs().read_storage::<comp::SkillSet>();
        let live = sets.get(t.a.entity).unwrap();
        assert_eq!((live.rescue_through, xp(live)), (1, before + 25));
    }
    d.updater.batch_update(std::iter::once((
        alice,
        old.skill_set,
        old.inventory,
        old.pets,
        old.waypoint,
        old.active_abilities,
        old.map_marker,
    )));
    assert!(matches!(
        wait_for("older save", || d.updater.messages().next()),
        CharacterUpdaterMessage::DatabaseBatchCompletion {
            committed: true,
            ..
        }
    ));
    assert_eq!(xp(&reader.load(&account, alice)?.0.skill_set), before + 25);
    let other = writer
        .create(&account, Application {
            request: Uuid::new_v4(),
            name: "Birch".into(),
            body: comp::humanoid::Body::random_with(
                &mut rand::rng(),
                &comp::humanoid::Species::Human,
            ),
            entry: Default::default(),
        })?
        .0;
    assert!(reader.recognition(&account, other, 0)?.is_none());
    t.stand(
        true,
        orun::world(Vec2::new(340, 248)).with_z(orun::SEA + 42),
    );
    let cast = Intent::TendSill {
        epoch: t.snapshot().epoch,
        event: t.room.0.as_ref().unwrap().pump.joint.events,
        task: orun::sill::Task::CastHead,
    };
    let swap = |t: &Trial, k| {
        t.state
            .ecs()
            .write_storage::<Presence>()
            .get_mut(t.a.entity)
            .unwrap()
            .kind = PresenceKind::Character(k)
    };
    let stock = t.snapshot().fill;
    assert!(stock > 0);
    swap(&t, other);
    t.submit(true, cast, Outcome::NeedFill);
    swap(&t, alice);
    let cmd = t.submit(true, cast, Outcome::SillTended);
    t.send(true, cmd);
    replies(&mut t.room, &t.state, 10, cmd.id);
    t.sync();
    t.ack(true, cmd, Outcome::SillTended, true);
    assert_eq!(t.snapshot().fill, stock);
    assert!(!reader.recognition(&account, alice, 1)?.unwrap().page.clay);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and native TCP"]
fn self_repair_never_pays_and_a_second_rescue_does_not_renew_the_week() -> Result<()> {
    let (mut f, _wire, mut t) = setup_towns(3)?;
    let crew = [f.resident, f.guest];
    let (_store, _d, [alice, _]) = super::super::barter::provision(&mut t)?;
    let alice = common::character::CharacterId(alice);
    let account = f.resident.to_string();
    let (_, mut reader) = t.room.keeper_scope().unwrap().open()?;
    clean_again(&mut t, crew, false)?;
    let clock = |f: &mut Home| -> Result<(String, String, String)> {
        let r = f.db.query_one(
            "SELECT grant_id::text,starts::text,expires::text,
            extract(epoch FROM expires-starts)::bigint FROM orun_response WHERE campaign=$1",
            &[&f.profile.campaign],
        )?;
        assert_eq!(r.get::<_, i64>(3), 604800);
        Ok((r.get(0), r.get(1), r.get(2)))
    };
    assert!(
        f.db.query("SELECT 1 FROM orun_rescue_grant WHERE campaign=$1", &[&f
            .profile
            .campaign])?
            .is_empty()
    );
    clean_again(&mut t, crew, true)?;
    let first = clock(&mut f)?;
    clean_again(&mut t, crew, true)?;
    assert_eq!(clock(&mut f)?, first);
    f.db.execute(
        "UPDATE orun_response SET starts=starts-interval '8 days',
        expires=expires-interval '8 days' WHERE campaign=$1",
        &[&f.profile.campaign],
    )?;
    let late = reader.recognition(&account, alice, 0)?.unwrap();
    assert_eq!(late.credit, [(2, 25), (3, 25)]);
    assert_eq!(
        (late.page.incident, late.page.clay, late.page.remaining_ms),
        (3, true, 0)
    );
    clean_again(&mut t, crew, true)?;
    assert_ne!(clock(&mut f)?.0, first.0);
    let fresh = reader.recognition(&account, alice, 3)?.unwrap();
    assert_eq!(fresh.credit, [(4, 25)]);
    assert!(fresh.page.remaining_ms > 604_000_000);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and native TCP"]
fn an_earlier_prop_beats_a_later_siphon_but_both_survive_in_the_public_report() -> Result<()> {
    use common_net::msg::orun::pump::Service;
    for brace in [false, true] {
        let (mut f, mut wire, mut t) = setup_towns(3)?;
        let crew = [f.resident, f.guest];
        let (_store, _d, [alice, _]) = super::super::barter::provision(&mut t)?;
        let (_, mut reader) = t.room.keeper_scope().unwrap().open()?;
        divert(&mut t);
        let edit = |index, dig| Intent::Gallery(gallery::Edit { index, dig });
        if brace {
            work_face(&mut t, false, 344);
            for i in [1, 3] {
                t.submit(false, edit(i, true), Outcome::Dug);
            }
        }
        advance(&mut t, crew, 30)?;
        t.stand(false, district::water::native(orun::SITES[3].1));
        if brace {
            work_face(&mut t, true, 347);
            t.submit(true, edit(1, false), Outcome::Backfilled);
        }
        t.submit(
            false,
            Intent::SetSluice { diverted: false },
            Outcome::Closed,
        );
        work_face(&mut t, true, 344);
        let event = t.room.0.as_ref().unwrap().pump.joint.events;
        t.submit(
            true,
            Intent::TendSill {
                epoch: t.snapshot().epoch,
                event,
                task: orun::sill::Task::Prime,
            },
            Outcome::SillTended,
        );
        let prime = t.snapshot().revision;
        advance(&mut t, crew, 60)?;
        let report = t
            .room
            .0
            .as_ref()
            .unwrap()
            .pump
            .joint
            .restoration
            .last
            .unwrap();
        assert_eq!(report.work.siphon, prime);
        assert_eq!(report.work.support > 0, brace);
        let receipt = reader
            .recognition(
                &f.resident.to_string(),
                common::character::CharacterId(alice),
                0,
            )?
            .unwrap();
        assert_eq!(receipt.credit, [(1, 25)]);
        assert_eq!(
            receipt.page.service,
            if brace {
                Service::Support
            } else {
                Service::Siphon
            }
        );
        assert_eq!(t.room.0.as_ref().unwrap().pump.refuge(), None);
        if brace {
            use common_net::msg::orun::voyage::refuge::Signal;
            clean_again(&mut t, crew, true)?;
            assert_eq!(t.room.0.as_ref().unwrap().pump.refuge(), Some(Signal::High));
            drop(_d);
            t.stop();
            t = open_workshop(&mut f, &mut wire)?;
            advance(&mut t, crew, 6)?;
            assert_eq!(t.room.0.as_ref().unwrap().pump.refuge(), Some(Signal::High));
            super::super::voyage::shared_board(&mut t, &crew)?;
            for (action, keeper) in [("fill", f.guest), ("brace", f.resident)] {
                let row = f.db.query_one(
                    "SELECT actor FROM orun_edits WHERE campaign=$1 AND resource=$2",
                    &[&f.profile.campaign, &format!("orun.a.pump.{action}")],
                )?;
                assert_eq!(row.get::<_, &str>(0), keeper.to_string());
            }
        }
        t.stop();
    }
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and native TCP"]
fn clay_seals_a_second_leak_after_priming_and_replays_without_shared_spending() -> Result<()> {
    use common::orun::sill::{Seal, Task};
    let (f, _wire, mut t) = setup_towns(3)?;
    let crew = [f.resident, f.guest];
    let (_store, _d, [alice, _]) = super::super::barter::provision(&mut t)?;
    let (_, mut reader) = t.room.keeper_scope().unwrap().open()?;
    let account = f.resident.to_string();
    let alice = common::character::CharacterId(alice);
    clean_again(&mut t, crew, true)?;
    let gate = |t: &mut Trial, diverted| {
        t.stand(false, district::water::native(orun::SITES[3].1));
        t.submit(
            false,
            Intent::SetSluice { diverted },
            if diverted {
                Outcome::Opened
            } else {
                Outcome::Closed
            },
        );
    };
    let joint = |t: &Trial| t.room.0.as_ref().unwrap().pump.joint;
    let task = |t: &Trial, task| Intent::TendSill {
        epoch: t.snapshot().epoch,
        event: joint(t).events,
        task,
    };
    gate(&mut t, true);
    advance(&mut t, crew, 30)?;
    gate(&mut t, false);
    work_face(&mut t, true, 344);
    t.submit(true, task(&t, Task::Patch), Outcome::Stale);
    t.submit(true, task(&t, Task::Prime), Outcome::SillTended);
    advance(&mut t, crew, 3)?;
    assert!(joint(&t).bank.needs_patch(joint(&t).wash()));
    work_face(&mut t, false, 344);
    t.submit(false, task(&t, Task::Patch), Outcome::NeedFill);
    assert!(reader.recognition(&account, alice, 0)?.unwrap().page.clay);
    let stock = t.snapshot().fill;
    let cmd = t.submit(true, task(&t, Task::Patch), Outcome::SillTended);
    t.send(true, cmd);
    replies(&mut t.room, &t.state, 10, cmd.id);
    t.sync();
    t.ack(true, cmd, Outcome::SillTended, true);
    assert_eq!(joint(&t).bank.seal, Seal::Wet(4));
    assert_eq!(t.snapshot().fill, stock);
    assert!(!reader.recognition(&account, alice, 1)?.unwrap().page.clay);
    // Let the last impression nearly wash out, then save it. Capture
    // only public terrain and pulse data, never the private grant.
    let frame = |t: &Trial| (t.snapshot(), t.room.0.as_ref().unwrap().pump);
    let mut samples = vec![frame(&t)];
    for left in [3, 2, 1] {
        advance(&mut t, crew, 3)?;
        assert_eq!(joint(&t).bank.seal, Seal::Wet(left));
        samples.push(frame(&t));
    }
    gate(&mut t, true);
    for stage in [Seal::Drying, Seal::Set] {
        advance(&mut t, crew, 3)?;
        assert_eq!(joint(&t).bank.seal, stage);
        samples.push(frame(&t));
    }
    if let Some(root) = std::env::var_os("ORUN_WASH_DIR") {
        let dir = std::path::Path::new(&root);
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join("clay.ron"), ron::to_string(&samples)?)?;
    }
    t.stop();
    Ok(())
}
