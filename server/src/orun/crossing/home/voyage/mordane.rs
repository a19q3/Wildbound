use super::*;
mod temper;
use voyage::furnace::{self, Choice::*, Face, Tools};

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn two_peers_share_the_seam_and_carry_a_collar_home() -> Result<()> { sockets(2, Some(Mine)) }

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn both_peers_see_the_guest_bond_at_the_live_vent_and_disembark() -> Result<()> {
    sockets(2, Some(Vent))
}

// Make the active clock deterministic even if the OS deschedules the writer.
fn beat(db: &mut Ledger, tick: i64, now: Instant, n: i64) -> Result<Instant> {
    db.heartbeat_at(true, tick, now)?;
    let ms = db.pump.ms;
    let at = now + Duration::from_millis(((n - 1) * 1000 - ms).rem_euclid(3000) as u64);
    db.heartbeat_at(true, tick, at)?;
    assert_eq!(furnace::beat(db.pump.ms), n);
    Ok(at)
}

fn expose(db: &mut Ledger, s: &mut Snapshot, host: Uuid, expected: u8) -> Result<()> {
    let cmd = Command {
        id: Uuid::new_v4(),
        expected: s.revision,
        intent: Intent::Gallery(orun::gallery::Edit {
            index: orun::sill::SILL,
            dig: true,
        }),
    };
    let (after, ack) = db.execute(host, s.epoch, cmd, None)?;
    assert_eq!(ack.outcome, orun::Outcome::Dug);
    assert!(db.pump.joint.exposed);
    assert_eq!(db.pump.joint.irritation, expected);
    assert!(db.execute(host, s.epoch, cmd, None)?.1.replay);
    assert_eq!(db.pump.joint.irritation, expected);
    *s = after;
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn the_vent_survives_a_missed_packet_and_a_new_publisher() -> Result<()> {
    let mut h = Home::new()?;
    let (a, b) = (h.admin, h.guest);
    let crew = [a, b];
    let (mut db, mut s, d) = stable::founder(&mut h)?;
    let now = Instant::now();
    assert!(!op(&mut db, &mut s, &crew, b, now, OpenMordane)?);
    for (who, action) in [
        (a, OpenMordane),
        (a, Pack(Kit::Pot)),
        (b, Pack(Kit::Sling(d.individual))),
    ] {
        assert!(op(&mut db, &mut s, &crew, who, now, action)?);
    }
    let at = beat(&mut db, 2, now + Duration::from_secs(61), 1)?;
    assert!(op(&mut db, &mut s, &crew, a, at, Depart)?);
    assert_eq!(db.chart.port, Port::Mordane);
    assert_eq!(s.fill, 0);
    for action in [Latch, Sample, FitDeck(true), Finish(Mine), FollowInk] {
        assert!(!op(&mut db, &mut s, &crew, a, at, action)?);
    }
    assert!(op(&mut db, &mut s, &crew, a, at, Chip)?);
    assert!(!op(&mut db, &mut s, &crew, b, at, Finish(Vent))?);
    db.close(3)?;
    drop(db);
    let (mut db, mut s) = resume(&mut h)?;
    assert_eq!(db.chart.face(), Face::Split);
    let at = beat(&mut db, 2, Instant::now(), 3)?;
    db.interrupt_settlement = true;
    assert!(op(&mut db, &mut s, &crew, b, at, Finish(Vent)).is_err());
    assert_eq!(db.chart.face(), Face::Split);
    assert!(op(&mut db, &mut s, &crew, b, at, Finish(Vent))?);
    assert_eq!(db.chart.face(), Face::Cut(Vent));
    assert!(!op(&mut db, &mut s, &crew, a, at, Finish(Mine))?);
    assert_eq!(db.chart.tools, Tools::default());
    let trip = db.chart.passage.clone().unwrap();
    let gap = at + Duration::from_millis((trip.closes() - db.pump.ms) as u64);
    db.heartbeat_at(true, 3, gap)?;
    assert!(!op(&mut db, &mut s, &crew, a, gap, Return)?);
    db.close(4)?;
    drop(db);
    let (mut db, mut s) = resume(&mut h)?;
    assert_eq!(db.chart.face(), Face::Cut(Vent));
    let packet = beat(&mut db, 2, Instant::now() + Duration::from_secs(31), 3)?;
    db.interrupt_settlement = true;
    assert!(op(&mut db, &mut s, &[b], b, packet, Return).is_err());
    assert_eq!(db.chart.tools, Tools::default());
    assert!(db.pump.survey.wake.is_none());
    assert!(op(&mut db, &mut s, &[b], b, packet, Return)?);
    assert_eq!(db.pump.survey.wake.unwrap().from, Port::Mordane);
    assert!(db.pump.can_fit_vane());
    assert_eq!(db.chart.tools, Tools {
        timing: true,
        collar: false
    });
    assert_eq!(db.chart.first_landing, None);
    assert!(!db.chart.filter && db.chart.screen.is_none());
    let row = h.db.query_one(
        "SELECT sample_case FROM orun_passages WHERE voyage=$1 AND origin='mordane'",
        &[&trip.id.to_string()],
    )?;
    assert_eq!(
        row.get::<_, String>(0),
        trip.seat(b).unwrap().cargo.unwrap().to_string()
    );
    expose(&mut db, &mut s, a, 0)?;
    db.close(3)?;
    drop(db);
    let (mut db, _) = resume(&mut h)?;
    assert!(db.chart.tools.timing && db.pump.joint.exposed);
    db.close(2)?;
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn one_seam_per_contact_does_not_spend_the_first_delta_tide() -> Result<()> {
    let mut h = Home::new()?;
    let a = h.admin;
    let (mut db, mut s, _) = stable::founder(&mut h)?;
    let call = |db: &mut Ledger, s: &mut Snapshot, now, action| op(db, s, &[a], a, now, action);
    let start = Instant::now();
    assert!(call(&mut db, &mut s, start, OpenMordane)?);
    assert!(call(&mut db, &mut s, start, Pack(Kit::Pot))?);
    let at = beat(&mut db, 2, start + Duration::from_secs(61), 1)?;
    for action in [Depart, Chip, Finish(Mine), Return] {
        assert!(call(&mut db, &mut s, at, action)?);
    }
    assert_eq!(db.chart.tools, Tools {
        collar: true,
        timing: false
    });
    materials(&mut db, &mut s, a)?;
    for action in [OpenMordane, Pack(Kit::Pot), Depart] {
        assert!(call(&mut db, &mut s, at, action)?);
    }
    assert_eq!(db.chart.face(), Face::Cut(Mine));
    assert!(!call(&mut db, &mut s, at, Chip)?);
    assert!(call(&mut db, &mut s, at, Return)?);
    let at = beat(
        &mut db,
        3,
        at + Duration::from_millis(voyage::INTERVAL as u64),
        2,
    )?;
    for action in [Open, Pack(Kit::Pot), Depart] {
        assert!(call(&mut db, &mut s, at, action)?);
    }
    assert_eq!(db.chart.first_landing, Some(2));
    assert_eq!(db.chart.walk(), Walk::Dry);
    assert!(!call(&mut db, &mut s, at, Chip)?);
    for action in [Latch, Sample, Return] {
        assert!(call(&mut db, &mut s, at, action)?);
    }
    // Disembark at the alternate shore during this contact, then take
    // the remaining soil back to the vent on a fresh contact.
    let at = beat(
        &mut db,
        4,
        at + Duration::from_millis(voyage::INTERVAL as u64),
        3,
    )?;
    for action in [
        OpenMordane,
        Pack(Kit::Pot),
        Depart,
        Chip,
        Finish(Vent),
        Return,
    ] {
        assert!(call(&mut db, &mut s, at, action)?);
    }
    assert_eq!(db.chart.tools.shock(db.pump.ms), 0);
    beat(&mut db, 5, at + Duration::from_secs(1), 1)?;
    expose(&mut db, &mut s, a, 2)?;
    db.close(6)?;
    drop(db);
    let (mut db, _) = resume(&mut h)?;
    assert!(db.chart.filter && db.chart.tools.collar && db.chart.tools.timing);
    db.close(2)?;
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn a_vent_commit_between_heartbeats_outlives_a_writer_loss() -> Result<()> {
    let mut h = Home::new()?;
    let a = h.admin;
    let (mut db, mut s, _) = stable::founder(&mut h)?;
    let start = Instant::now();
    for action in [OpenMordane, Pack(Kit::Pot)] {
        assert!(op(&mut db, &mut s, &[a], a, start, action)?);
    }
    let at = beat(&mut db, 2, start + Duration::from_secs(61), 1)?;
    for action in [Depart, Chip] {
        assert!(op(&mut db, &mut s, &[a], a, at, action)?);
    }
    let third = at + Duration::from_millis(5250);
    assert!(op(&mut db, &mut s, &[a], a, third, Finish(Vent))?);
    let mark = db.chart.strike.unwrap();
    drop(db);
    h.db.execute(
        "UPDATE wb_home SET lease_until=clock_timestamp()-interval '1 second' WHERE campaign=$1",
        &[&h.profile.campaign],
    )?;
    let (mut db, mut s) = resume(&mut h)?;
    assert_eq!(db.chart.strike, Some(mark));
    assert!(db.pump.ms >= mark.finish.unwrap().active_ms);
    let at = Instant::now();
    assert!(op(&mut db, &mut s, &[a], a, at, Return)?);
    assert!(db.chart.tools.timing);
    db.close(2)?;
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn a_protocol_36_crossing_keeps_the_salt_lesson_after_the_upgrade() -> Result<()> {
    let mut h = Home::new()?;
    let a = h.admin;
    let (mut db, mut s, _) = stable::founder(&mut h)?;
    let now = Instant::now();
    for action in [Open, Pack(Kit::Pot)] {
        assert!(op(&mut db, &mut s, &[a], a, now, action)?);
    }
    let at = now + Duration::from_secs(61);
    db.heartbeat_at(true, 2, at)?;
    for action in [Depart, Latch] {
        assert!(op(&mut db, &mut s, &[a], a, at, action)?);
    }
    let mut chart = db.chart.clone();
    db.close(3)?;
    drop(db);
    let trip = chart.passage.as_mut().unwrap();
    trip.packages[1] = voyage::SALT;
    h.db.execute(
        "UPDATE orun_passages SET manifest=$2 WHERE campaign=$1 AND voyage=$3",
        &[
            &h.profile.campaign,
            &serde_json::to_string(&trip)?,
            &trip.id.to_string(),
        ],
    )?;
    let mut saved = serde_json::to_value(chart)?;
    for key in ["strike", "tools"] {
        saved.as_object_mut().unwrap().remove(key);
    }
    h.db.execute("UPDATE orun_rooms SET chart=$2 WHERE campaign=$1", &[
        &h.profile.campaign,
        &saved.to_string(),
    ])?;
    let (mut db, mut s) = resume(&mut h)?;
    let now = Instant::now();
    assert_eq!(db.chart.at(Station::Salt.pos()), Some(Station::Salt));
    for action in [Scrape(voyage::SaltUse::Study), Sample, Return] {
        assert!(op(&mut db, &mut s, &[a], a, now, action)?);
    }
    assert!(db.chart.lesson.is_some() && db.chart.filter);
    assert_eq!(db.chart.tools, Tools::default());
    db.close(2)
}
