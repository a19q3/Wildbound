//! Post-admission clock recovery with actual room and ownership locks.
use super::*;
use crate::orun::ledger::dew::away::Sun;
use common::resources::TimeOfDay;

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn away_wakes_retry_one_shift_under_the_original_cap() -> Result<()> {
    let mut home = Home::new()?;
    let (mut db, s, d) = stable::founder(&mut home)?;
    let (s, d) = stable::issue(&mut db, s, d, home.guest, d.individual, None)?;
    assert!(d.working);
    db.observe(Some(Sun::sample(TimeOfDay(8. * 3600.), 48.)));
    db.close(2)?;
    drop(db);
    let id = home.profile.campaign.clone();
    let mut tx = home.db.transaction()?;
    let (absence, start, cutoff) = crate::orun::ledger::dew::away::age(&mut tx, &id, 12 * 3600)?;
    tx.commit()?;
    assert_eq!(cutoff - start, 28_800_000);
    let first = home.reserve()?;
    // A conflicting companion claim fails at the final family checkpoint,
    // after the production deltas and cursor have been written in the transaction.
    assert_eq!(
        home.db.execute(
            "UPDATE wb_assignment SET epoch=epoch+100 WHERE world=$1
        AND purpose='work'",
            &[&id]
        )?,
        1
    );
    assert!(Ledger::hosted(&home.dsn, &home.profile, home.admin, first).is_err());
    let untouched = home.db.query_one(
        "SELECT revision,cursor_ms,
        (SELECT count(*) FROM orun_absence_events WHERE campaign=$1)
        FROM orun_rooms JOIN orun_absences USING(campaign) WHERE campaign=$1 AND NOT returned",
        &[&id],
    )?;
    assert_eq!(
        (
            untouched.get::<_, i64>(0),
            untouched.get::<_, i64>(1),
            untouched.get::<_, i64>(2)
        ),
        (s.revision, start, 0)
    );
    home.db.execute(
        "UPDATE wb_assignment SET epoch=epoch-100 WHERE world=$1 AND purpose='work'",
        &[&id],
    )?;
    let (mut background, completed) = Ledger::hosted(&home.dsn, &home.profile, home.admin, first)?;
    assert_eq!(background.heartbeat(false, 1)?.1, Phase::Suspended);
    let (after, pet) = background.resumed_garden()?;
    assert_eq!(after, completed);
    assert_eq!(pet.owner, Some(home.guest));
    let deliveries = i64::from(pet.deliveries - d.deliveries);
    assert!(deliveries > 0);
    let audit = home.db.query_one(
        "SELECT count(*),max(e.due_ms),bool_and(e.due_ms BETWEEN $3 AND $4),
        count(*) FILTER(WHERE resource='orun.001.pour' AND actor=$5),
        count(DISTINCT command_id) FROM orun_absence_events e JOIN orun_edits \
         USING(campaign,revision)
        WHERE campaign=$1 AND absence=$2",
        &[&id, &absence, &start, &cutoff, &home.guest.to_string()],
    )?;
    let events: i64 = audit.get(0);
    assert_eq!(events, after.revision - s.revision);
    assert_eq!(events, audit.get::<_, i64>(4));
    assert_eq!(deliveries, audit.get::<_, i64>(3));
    assert!(audit.get::<_, bool>(2));
    assert!(audit.get::<_, i64>(1) > start + 7 * 3_600_000);
    if let Some(dir) = std::env::var_os("ORUN_AWAY_DIR") {
        let rows = home.db.query(
            "SELECT due_ms-$3,revision,resource,command_id FROM orun_absence_events
             JOIN orun_edits USING(campaign,revision)
             WHERE campaign=$1 AND absence=$2 ORDER BY revision",
            &[&id, &absence, &start],
        )?;
        let receipts = rows
            .iter()
            .map(|r| {
                json!({
                    "elapsed_ms":r.get::<_,i64>(0), "revision":r.get::<_,i64>(1),
                    "resource":r.get::<_,&str>(2), "event":r.get::<_,&str>(3)
                })
            })
            .collect::<Vec<_>>();
        let path = std::path::Path::new(&dir);
        std::fs::create_dir_all(path)?;
        std::fs::write(
            path.join("shift.json"),
            serde_json::to_vec_pretty(&json!({
                "absence_hours":12, "credited_ms":cutoff-start, "deliveries":deliveries,
                "before":s.jug, "after":after.jug, "receipts":receipts
            }))?,
        )?;
    }
    background.close(1)?;
    drop(background);
    // A second background worker and finally the authorised resident.
    for returning in [false, true] {
        let instance = home.reserve()?;
        let (mut db, resumed) = Ledger::hosted(&home.dsn, &home.profile, home.admin, instance)?;
        assert_eq!(resumed.revision, after.revision);
        db.heartbeat(returning, 1)?;
        let (state, current) = db.resumed_garden()?;
        assert_eq!(state.jug, after.jug);
        assert_eq!(current, pet);
        let row = home.db.query_one(
            "SELECT absence,cutoff_ms,cursor_ms,returned
            FROM orun_absences WHERE campaign=$1",
            &[&id],
        )?;
        assert_eq!(row.get::<_, &str>(0), absence);
        assert_eq!(row.get::<_, i64>(1), cutoff);
        assert!(row.get::<_, i64>(2) >= start + 43_200_000);
        assert_eq!(row.get::<_, bool>(3), returning);
        db.close(2)?;
    }
    println!(
        "12 h asleep, 8 h credited, {deliveries} deliveries and {events} receipts across rollback \
         and 3 wakes"
    );
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn away_crash_uses_the_last_heartbeat_at_89_and_91_seconds() -> Result<()> {
    for seconds in [89_i64, 91] {
        let mut f = Home::new()?;
        let (mut db, s, d) = stable::founder(&mut f)?;
        let (s, _) = stable::issue(&mut db, s, d, f.guest, d.individual, None)?;
        db.heartbeat(true, 2)?;
        let publisher = db.publisher;
        drop(db);
        let id = &f.profile.campaign;
        f.db.execute(
            "UPDATE orun_rooms SET heartbeat=now()-$2::bigint*interval '1 second' WHERE \
             campaign=$1",
            &[id, &seconds],
        )?;
        let (mut db, recovered) = Ledger::recover(&f.dsn, &f.profile, f.admin, publisher)?;
        assert_eq!(recovered.revision, s.revision);
        let (_, phase) = db.heartbeat(false, 3)?;
        if seconds == 89 {
            assert!(matches!(phase, Phase::Grace(_)));
            assert_eq!(db.heartbeat(true, 4)?.1, Phase::Active);
        } else {
            assert_eq!(phase, Phase::Suspended);
        }
        let row = f.db.query_one(
            "SELECT suspended_ms-start_ms,cutoff_ms-suspended_ms,cursor_ms-start_ms,
            returned FROM orun_absences WHERE campaign=$1",
            &[id],
        )?;
        assert_eq!(row.get::<_, i64>(0), 90_000);
        assert_eq!(row.get::<_, i64>(1), 28_800_000);
        assert!(row.get::<_, i64>(2) >= seconds * 1000);
        assert_eq!(row.get::<_, bool>(3), seconds == 89);
        assert_eq!(db.resumed_garden()?.1.dry_in, 210 - seconds as u16);
        db.close(5)?;
    }
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn away_resident_sees_the_resumed_sky_and_garden_before_play() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, s, d) = stable::founder(&mut h)?;
    assert_eq!(s.jug.watered, 2);
    db.close(2)?;
    let mut wire = Wire::listen()?;
    for dusk in [false, true] {
        let instance = h.reserve()?;
        let mut state = State::server(
            State::pools(GameMode::Server),
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(0)),
            |_| {},
        );
        state.ecs_mut().register::<Client>();
        state.ecs_mut().register::<Presence>();
        crate::events::register_event_busses(state.ecs_mut());
        let mut room = Room::hosted(h.profile.clone(), instance, h.dsn.clone()).unwrap();
        regenerate(&mut state, &room);
        let mut resident = wire.join(&mut state, &room, h.resident, false)?;
        sync(&mut room, &state, "active");
        resident.synced(&room);
        let live = room.0.as_ref().unwrap();
        let pet = live.dew.unwrap();
        assert_eq!(pet.individual, d.individual);
        assert_eq!(pet.owner, Some(h.guest));
        assert_eq!(pet.sleeping, dusk);
        if dusk {
            let now = state.ecs().read_resource::<TimeOfDay>();
            assert!(now.day_period().is_dark());
            assert!(now.0 >= 19. * 3600.);
            assert_eq!(live.state.jug.watered, 0);
            assert_eq!(resident.snapshot.unwrap().jug, live.state.jug);
        } else {
            assert_eq!(live.state.jug.watered, 2);
            room.advance_garden(
                Duration::from_millis(100),
                TimeOfDay(19. * 3600. - 60.),
                48.,
            );
        }
        room.stop(5);
        resident.disconnect(&mut state);
        if !dusk {
            let mut tx = h.db.transaction()?;
            crate::orun::ledger::dew::away::age(&mut tx, &h.profile.campaign, 180)?;
            tx.commit()?;
        }
    }
    Ok(())
}
