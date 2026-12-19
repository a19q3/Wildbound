//! Follow a paid settlement lot through a roof change and a new writer.
use super::*;
use crate::orun::crossing::joinery::prepare;
use common::orun::work::{Cycle, Tile};

pub(super) fn clock(db: &mut Pg, id: &str) -> Result<Cycle> {
    let row = db.query_one(
        "SELECT cycle::text FROM orun_mill_cut WHERE campaign=$1",
        &[&id],
    )?;
    Ok(serde_json::from_str(row.get(0))?)
}

// Advance only the stored checkpoint. Never change the rate or the work left.
pub(super) fn elapsed(f: &mut Home, ms: i64) -> Result<()> {
    assert_eq!(elapse(&mut f.db, &f.profile.campaign, ms)?, 1);
    Ok(())
}

pub(super) fn elapse(db: &mut Pg, id: &str, ms: i64) -> Result<u64> {
    Ok(db.execute(
        "UPDATE orun_mill_cut SET \
         cycle=jsonb_set(cycle,'{at}',to_jsonb((cycle->>'at')::bigint-$2::bigint))
         WHERE campaign=$1 AND cycle IS NOT NULL",
        &[&id, &ms],
    )?)
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and loopback TCP"]
fn a_registered_bench_keeps_partial_work_when_neighbours_repair_and_reopen_the_roof() -> Result<()>
{
    let (mut f, mut wire, mut t) = public_workshop()?;
    let crew = [f.resident, f.guest];
    prepare(&mut t, crew, 0)?;
    let post = point(386);
    let p = point(387);
    let up = Vec3::unit_z();
    let panel = p + up * 2;
    let side = Vec3::unit_x() * 2;
    t.stand(false, p + side);
    t.stand(true, post - side);
    t.submit(true, work(post, Tile::Post), Outcome::Built);
    t.submit(true, work(post + up, Tile::Post), Outcome::Built);
    t.submit(true, work(p, Bench), Outcome::Built);
    f.db.execute(
        "INSERT INTO orun_mill_site(campaign,town,x,y,z,contribution)
        VALUES($1,1,$2,$3,$4,true)",
        &[&f.profile.campaign, &p.x, &p.y, &p.z],
    )?;
    f.db.execute(
        "INSERT INTO orun_mill_bin(campaign,town,allowance) VALUES($1,1,1)",
        &[&f.profile.campaign],
    )?;
    let bench = inspect(387, false);
    let stock = accept(bench, quote(&mut t, true, bench), Stock);
    let funded = run(&mut t, true, stock, Status::Stocked).quote.unwrap();
    let order = accept(bench, funded, Cut);
    let dry = run(&mut t, true, order, Status::Started).quote.unwrap();
    assert!(!dry.stamp.sheltered);
    assert_eq!(clock(&mut f.db, &f.profile.campaign)?.units, 60_000);
    assert_eq!(
        quote(&mut t, false, inspect(387, true)).rack,
        Rack::Reserved
    );
    let baseline = t.snapshot().logs;
    elapsed(&mut f, 9000)?;
    let first = clock(&mut f.db, &f.profile.campaign)?;
    t.stand(false, p + side);
    t.submit(false, work(panel, Tile::Panel), Outcome::Built);
    let covered = clock(&mut f.db, &f.profile.campaign)?;
    assert!(covered.sheltered);
    assert_eq!(covered, first.advance(covered.at, true));
    assert!(covered.units > 0 && covered.units <= 42000);
    let q = quote(&mut t, true, bench);
    assert!(q.stamp.sheltered && q.stamp.revision > dry.stamp.revision);
    assert!(matches!(q.rack, Rack::Cutting(1..=14000)));
    elapsed(&mut f, 3000)?;
    let second = clock(&mut f.db, &f.profile.campaign)?;
    t.stand(false, p + side);
    t.submit(false, work(panel, Tile::Cut), Outcome::Reclaimed);
    let open = clock(&mut f.db, &f.profile.campaign)?;
    assert_eq!(open, second.advance(open.at, false));
    assert!(open.units > 0 && open.units <= 33000);
    // The old quote cannot survive a change back to the same geometry.
    run(&mut t, true, accept(bench, dry, Collect), Status::Changed);
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    assert_eq!(clock(&mut f.db, &f.profile.campaign)?, open);
    elapsed(&mut f, 31000)?;
    let ready = quote(&mut t, false, bench);
    assert_eq!(ready.rack, Rack::Ready);
    let collect = accept(bench, ready, Collect);
    let paid = run(&mut t, false, collect, Status::Delivered)
        .quote
        .unwrap();
    assert_eq!((paid.logs, paid.boards), (0, 2));
    assert!(run(&mut t, false, collect, Status::Delivered).replay);
    assert_eq!(t.snapshot().logs, baseline);
    t.stop();
    Ok(())
}
