//! A room can recover the reading independently of the keeper who made it.
use super::*;
use common_net::msg::orun::{dew::Talk, nursery::Care, voyage::SaltUse::*};

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn one_scrape_per_tide_and_only_the_studied_cutting_unlocks_a_daylight_draw() -> Result<()> {
    let mut h = Home::new()?;
    let a = h.admin;
    let (mut db, mut s, d) = stable::founder(&mut h)?;
    let call = |db: &mut Ledger, s: &mut Snapshot, now, action| op(db, s, &[a], a, now, action);
    let mut now = Instant::now();
    for action in [Open, Pack(Kit::Pot)] {
        assert!(call(&mut db, &mut s, now, action)?);
    }
    now += Duration::from_secs(61);
    db.heartbeat_at(true, 2, now)?;
    assert!(call(&mut db, &mut s, now, Depart)?);
    assert!(!call(&mut db, &mut s, now, Scrape(Study))?);
    assert!(call(&mut db, &mut s, now, Latch)?);
    let end = db.chart.latch_until.unwrap();
    assert!(!call(
        &mut db,
        &mut s,
        now + Duration::from_secs(46),
        Scrape(Rinse)
    )?);
    db.interrupt_settlement = true;
    assert!(call(&mut db, &mut s, now, Scrape(Study)).is_err());
    assert!(db.chart.salt.is_none());
    assert!(call(&mut db, &mut s, now, Scrape(Rinse))?);
    assert_eq!(db.chart.latch_until, Some(end + voyage::RINSE_MS));
    assert!(!call(&mut db, &mut s, now, Scrape(Study))?);
    now += Duration::from_secs(55);
    db.heartbeat_at(true, 3, now)?;
    for action in [Sample, Return] {
        assert!(call(&mut db, &mut s, now, action)?);
    }
    assert!(db.chart.filter && db.chart.lesson.is_none());
    materials(&mut db, &mut s, a)?;
    let sail = |db: &mut Ledger, s: &mut Snapshot, at| -> Result<()> {
        for action in [Open, Pack(Kit::Pot), Depart, Latch] {
            assert!(call(db, s, at, action)?);
        }
        Ok(())
    };
    // A second boat cannot claim the same cake. An abandoned study cannot
    // borrow a cutting from either the previous or a later voyage.
    sail(&mut db, &mut s, now)?;
    assert!(!call(&mut db, &mut s, now, Scrape(Rinse))?);
    assert!(call(&mut db, &mut s, now, Return)?);
    for i in 1..=2 {
        now += Duration::from_millis(voyage::INTERVAL as u64);
        db.heartbeat_at(true, 3 + i, now)?;
        sail(&mut db, &mut s, now)?;
        assert!(call(&mut db, &mut s, now, Scrape(Study))?);
        assert_eq!(db.chart.lesson, None);
        if i == 1 {
            assert!(call(&mut db, &mut s, now, Return)?);
            assert_eq!(db.chart.lesson, None);
        }
    }
    let mark = db.chart.salt.unwrap();
    db.close(6)?;
    drop(db);
    let (mut db, mut s) = resume(&mut h)?;
    assert_eq!(db.chart.salt, Some(mark));
    let now = Instant::now();
    assert!(call(&mut db, &mut s, now, Sample)?);
    db.interrupt_settlement = true;
    assert!(call(&mut db, &mut s, now, Return).is_err());
    assert!(db.chart.lesson.is_none());
    assert!(call(&mut db, &mut s, now, Return)?);
    assert_eq!(db.chart.lesson, Some(mark));
    assert_eq!(db.chart.screen.unwrap().encounter, 1);
    assert_eq!(mark.encounter, 3);
    let tap = |s: Snapshot, sequence, install: bool| Talk {
        id: Uuid::new_v4(),
        individual: d.individual,
        sequence,
        epoch: s.epoch,
        install: install.then_some(true),
        care: (!install).then_some(Care::Skim),
    };
    let kit = tap(s, db.resumed_garden()?.1.sequence, true);
    s = db.handle_carrier(s, a, kit, true)?.1.unwrap().0;
    let divert = |db: &mut Ledger, s: Snapshot, diverted| -> Result<Snapshot> {
        Ok(db
            .execute(
                a,
                s.epoch,
                Command {
                    id: Uuid::new_v4(),
                    expected: s.revision,
                    intent: Intent::SetSluice { diverted },
                },
                None,
            )?
            .0)
    };
    s = divert(&mut db, s, true)?;
    let early = tap(s, db.resumed_garden()?.1.sequence, false);
    assert!(db.handle_carrier(s, a, early, true)?.1.is_none());
    let (s, night) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    assert_eq!(
        (s.jug.watered, night.cistern, night.crust),
        (2, Some(0), true)
    );
    assert!(
        db.handle_carrier(s, a, tap(s, night.sequence, false), true)?
            .1
            .is_none()
    );
    db.close(7)?;
    drop(db);
    let (mut db, s) = resume(&mut h)?;
    assert_eq!(db.chart.lesson, Some(mark));
    let (s, day) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    assert!(day.crust);
    let inlet = (s, day);
    let s = divert(&mut db, s, false)?;
    assert!(
        db.handle_carrier(s, a, tap(s, day.sequence, false), true)?
            .1
            .is_none()
    );
    let s = divert(&mut db, s, true)?;
    let skim = tap(s, db.resumed_garden()?.1.sequence, false);
    assert!(db.handle_carrier(s, h.guest, skim, true)?.1.is_none());
    let (s, clean) = db.handle_carrier(s, a, skim, true)?.1.unwrap();
    assert_eq!((clean.cistern, clean.crust), (Some(1), false));
    assert!(db.handle_carrier(s, a, skim, false)?.0.replay);
    assert!(
        db.handle_carrier(s, a, tap(s, clean.sequence, false), true)?
            .1
            .is_none()
    );
    db.close(8)?;
    drop(db);
    let (mut db, s) = resume(&mut h)?;
    let clean = db.resumed_garden()?.1;
    assert_eq!((clean.cistern, clean.crust), (Some(1), false));
    let saved = (s, clean);
    let (s, dry) = db.dew_tick(s, 300., false, None)?.unwrap();
    let release = Talk {
        care: Some(Care::Release {
            stored: 1,
            watered: 0,
        }),
        ..tap(s, dry.sequence, false)
    };
    let (after, empty) = db.handle_carrier(s, a, release, true)?.1.unwrap();
    assert_eq!((after.jug.watered, empty.cistern), (1, Some(0)));
    assert!(
        db.handle_carrier(after, a, tap(after, empty.sequence, false), true)?
            .1
            .is_none()
    );
    db.close(9)?;
    if let Some(dir) = std::env::var_os("ORUN_VOYAGE_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("inlet.ron"),
            ron::to_string(&[inlet, saved])?,
        )?;
    }
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn an_ink_manifest_can_read_the_eastern_pull_but_keeps_its_original_ecology() -> Result<()> {
    let mut h = Home::new()?;
    let a = h.admin;
    let (mut db, mut s, _) = stable::founder(&mut h)?;
    let at = second_contact(&mut db, &mut s, a)?;
    for action in [Open, Pack(Kit::Pot), Depart, FollowInk] {
        assert!(op(&mut db, &mut s, &[a], a, at, action)?);
    }
    let mut old = db.chart.clone();
    db.close(4)?;
    drop(db);
    let trip = old.passage.as_mut().unwrap();
    trip.packages[1] = voyage::INK;
    h.db.execute(
        "UPDATE orun_passages SET manifest=$2 WHERE campaign=$1 AND voyage=$3",
        &[
            &h.profile.campaign,
            &serde_json::to_string(&trip)?,
            &trip.id.to_string(),
        ],
    )?;
    let mut data = serde_json::to_value(old)?;
    for key in ["salt", "lesson"] {
        data.as_object_mut().unwrap().remove(key);
    }
    h.db.execute("UPDATE orun_rooms SET chart=$2 WHERE campaign=$1", &[
        &h.profile.campaign,
        &data.to_string(),
    ])?;
    let (mut db, mut s) = resume(&mut h)?;
    let now = Instant::now() + Duration::from_secs(9);
    db.heartbeat_at(true, 5, now)?;
    for action in [ReadInk, EastLatch] {
        assert!(op(&mut db, &mut s, &[a], a, now, action)?);
    }
    assert!(!op(&mut db, &mut s, &[a], a, now, Scrape(Study))?);
    assert!(op(&mut db, &mut s, &[a], a, now, Sample)?);
    assert!(op(&mut db, &mut s, &[a], a, now, Return)?);
    assert!(db.chart.ink.unwrap().reading.is_some() && db.chart.lesson.is_none());
    db.close(6)
}
