use super::*;
use crate::orun::worker::Job;
use orun::work::{Cycle, Tile::*};

pub(super) fn advance(t: &mut Trial, crew: [Uuid; 2], seconds: u64) -> Result<()> {
    let r = t.room.0.as_mut().unwrap();
    r.scripted_pulse = true;
    r.pulse = r.pulse.max(Instant::now()) + Duration::from_secs(seconds);
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    r.jobs.send(Job::Heartbeat {
        feet: Default::default(),
        crew: crew.to_vec(),
        connection: r.connection,
        present: r.present.clone(),
        tick: 30 + r.pump.beat(),
        sent: r.pulse,
    })?;
    r.jobs.send(Job::Flush(tx))?;
    rx.recv_timeout(Duration::from_secs(5))?;
    t.room.drain(&t.state, 14);
    t.sync();
    Ok(())
}

fn cycle(t: &Trial, pos: Vec3<i32>) -> Cycle {
    let read = |peer: &Peer| peer.works.iter().find_map(|p| p.cycle(pos));
    assert_eq!(read(&t.a), read(&t.b));
    read(&t.a).expect("both peers received the station clock")
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn joinery_from_four_soil_six_logs_and_six_reeds_survives_a_wet_restart() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("join-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    for x in [124, 123] {
        for y in [382, 383] {
            t.stand(true, cell(122, y));
            t.submit(true, work(cell(x, y) - up, Cut), Outcome::Excavated);
        }
    }
    let tools = [
        (384, Coppice),
        (385, ReedBed),
        (386, SplitBlock),
        (387, Twister),
    ];
    for (y, tile) in tools {
        t.stand(true, cell(122, y));
        t.submit(true, work(cell(124, y), tile), Outcome::Built);
    }
    let logs = work(cell(124, 384), Coppice);
    let harvest = work(cell(124, 385), ReedBed);
    let split = work(cell(124, 386), SplitBlock);
    t.stand(true, cell(122, 384));
    t.submit(true, logs, Outcome::Working);
    assert_eq!(t.snapshot().fill, 0);
    for i in 0..3 {
        advance(&mut t, crew, 46)?;
        t.stand(true, cell(122, 384));
        t.submit(true, logs, Outcome::HarvestLogs);
        if i < 2 {
            t.stand(true, cell(122, 385));
            t.submit(true, harvest, Outcome::HarvestReeds);
            t.submit(true, harvest, Outcome::Working);
        }
    }
    assert_eq!(
        (t.snapshot().logs, t.snapshot().joinery.reeds),
        (6, Some(6))
    );
    t.stand(true, cell(122, 387));
    for _ in 0..3 {
        t.submit(true, work(cell(124, 387), Twister), Outcome::Twisted);
    }
    t.submit(true, work(cell(124, 387), Twister), Outcome::NeedReeds);
    t.stand(true, cell(122, 386));
    for _ in 0..4 {
        t.submit(true, split, Outcome::Sawing);
        t.submit(true, work(cell(124, 386), Cut), Outcome::CollectFirst);
        advance(&mut t, crew, 29)?;
        t.submit(true, split, Outcome::Working);
        advance(&mut t, crew, 1)?;
        t.submit(true, split, Outcome::BoardsReady);
    }
    for (y, _) in tools {
        t.stand(true, cell(122, y));
        t.submit(true, work(cell(124, y), Cut), Outcome::Reclaimed);
    }
    let s = t.snapshot();
    assert_eq!(
        (s.fill, s.logs, s.joinery.boards, s.joinery.cord),
        (4, 2, Some(8), Some(3))
    );
    let bench = cell(124, 385);
    for y in [387, 386] {
        t.stand(true, cell(122, y));
        for dz in [0, 1] {
            t.submit(true, work(cell(124, y) + up * dz, Post), Outcome::Built);
        }
    }
    for y in [386, 385] {
        t.stand(true, cell(122, y));
        t.submit(true, work(cell(124, y) + up * 2, Panel), Outcome::Built);
    }
    t.stand(true, cell(122, 385));
    t.submit(true, work(bench, Bench), Outcome::Built);
    for x in [123, 122] {
        t.stand(true, cell(x, 387));
        t.submit(true, work(cell(x, 385), Footing), Outcome::Founded);
        t.submit(true, work(cell(x, 385) + up, Deck), Outcome::Decked);
    }
    let s = t.snapshot();
    assert_eq!(
        (s.fill, s.logs, s.joinery.boards, s.joinery.cord),
        (0, 0, Some(0), Some(0))
    );
    assert!(!s.felled);
    // Fund a test run with the untouched orchard log.
    t.stand(
        true,
        orun::world(orun::TREE).with_z(orun::SEA + 24) + Vec3::unit_x(),
    );
    t.submit(true, Intent::FellOrchardTree, Outcome::Felled);
    t.stand(true, cell(124, 384));
    let run = work(bench, Bench);
    // A native obstruction on the open side blocks both the feed lane
    // and the turn. It has no row in the chalk ledger.
    let lane = cell(125, 385);
    let bank = *t.state.terrain().get(lane).unwrap();
    t.state.set_block(lane, Footing.block());
    t.state.apply_terrain_changes(|_, _| {});
    let inspection = |t: &Trial| {
        t.room.0.as_ref().unwrap().survey_benches(
            orun::work::Edit {
                pos: bench,
                tile: Bench,
            },
            &t.state.terrain(),
        )
    };
    assert_eq!(inspection(&t).get(&bench), Some(&false));
    t.state.set_block(lane, bank);
    t.state.apply_terrain_changes(|_, _| {});
    assert_eq!(inspection(&t).get(&bench), Some(&true));
    let paid = t.submit(true, run, Outcome::Sawing);
    let dry = cycle(&t, bench);
    assert_eq!(dry.left_ms(dry.at), 20_000);
    t.stand(true, cell(122, 386));
    t.submit(true, work(cell(123, 386) - up, Cut), Outcome::Excavated);
    assert_eq!(cycle(&t, bench), dry);
    t.stand(true, cell(124, 384));
    advance(&mut t, crew, 10)?;
    t.submit(true, work(bench + up * 2, Cut), Outcome::Reclaimed);
    let wet = cycle(&t, bench);
    assert!(!wet.sheltered);
    assert_eq!(wet.left_ms(wet.at), 15_000);
    t.stop();
    let mut t = start(&mut wire)?;
    assert_eq!(cycle(&t, bench), wet);
    t.stand(true, cell(124, 384));
    t.send(true, paid);
    replies(&mut t.room, &t.state, 10, paid.id);
    t.sync();
    t.ack(true, paid, Outcome::Sawing, true);
    assert_eq!(t.snapshot().logs, 0);
    t.submit(true, run, Outcome::Working);
    advance(&mut t, crew, 16)?;
    let collected = t.submit(true, run, Outcome::BoardsReady);
    t.send(true, collected);
    replies(&mut t.room, &t.state, 10, collected.id);
    t.sync();
    t.ack(true, collected, Outcome::BoardsReady, true);
    t.submit(true, run, Outcome::NeedTimber);
    assert_eq!(t.snapshot().joinery.boards, Some(3));
    let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
    let row = db.query_one(
        "SELECT sum(quantity)::bigint FROM orun_work_line
        WHERE campaign=$1 AND item='board'",
        &[&profile.campaign],
    )?;
    assert_eq!(row.get::<_, i64>(0), 3);
    t.stop();
    Ok(())
}
