//! Two residents build and link three working plots. No site, stock,
//! caravan or water right is inserted by the test fixture.
use super::*;
use common_net::msg::orun::mill::{Bank, RiverBoard, RiverChange};

mod district;

const INTAKE: i32 = 384;
const MILL: i32 = 386;
const FARM: i32 = 388;
const BANKS: [i32; 3] = [INTAKE, MILL, FARM];

fn tree(y: i32) -> Request {
    Request {
        pos: point(y - 1),
        ..inspect(y, true)
    }
}

fn board(q: Quote) -> RiverBoard { q.grove.unwrap().river.unwrap() }

fn propose(t: &mut Trial, a: bool, y: i32, role: Option<Bank>) -> Request {
    let req = tree(y);
    let q = quote(t, a, req);
    let change = board(q).change(q.town, role).unwrap();
    accept(req, q, SignRiver(change))
}

fn plots() -> Result<(Home, Wire, Trial)> {
    let (f, w, mut t) = public_workshop()?;
    crate::orun::crossing::joinery::prepare(&mut t, [f.resident, f.guest], 0)?;
    // Repack the soil removed for the joiner's first two boards.
    t.stand(true, point(INTAKE - 1) + Vec3::unit_x());
    t.submit(
        true,
        work(point(INTAKE - 1) - Vec3::unit_z(), Tile::Fill),
        Outcome::Packed,
    );
    for y in BANKS {
        let a = y != MILL;
        let bench = point(y);
        let req = tree(y);
        t.stand(a, bench - Vec3::unit_x());
        t.submit(a, work(bench, Tile::Bench), Outcome::Built);
        t.stand(a, req.pos + Vec3::unit_x());
        t.submit(a, work(req.pos, Tile::Coppice), Outcome::Built);
        let offer = quote(&mut t, a, req);
        assert_eq!(offer.grove.unwrap().bench, bench);
        let q = run(&mut t, a, accept(req, offer, Register), Status::Registered)
            .quote
            .unwrap();
        assert_eq!(
            (q.town, q.logs, q.boards, q.allowance),
            ((y - INTAKE) / 2 + 1, 0, 0, 0)
        );
        assert_eq!(board(q), RiverBoard::default());
    }
    Ok((f, w, t))
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and two TCP peers"]
fn a_resident_route_carries_a_harvest_and_protects_the_paid_cut_and_caravan() -> Result<()> {
    let (mut f, mut wire, mut t) = plots()?;
    let up = propose(&mut t, true, INTAKE, Some(Bank::Intake));
    let stale = propose(&mut t, false, MILL, Some(Bank::Wheel));
    run(&mut t, true, up, Status::RiverSigned);
    assert!(run(&mut t, true, up, Status::RiverSigned).replay);
    run(&mut t, false, stale, Status::Changed);
    let wheel = propose(&mut t, false, MILL, Some(Bank::Wheel));
    run(&mut t, false, wheel, Status::RiverSigned);
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    let farm = propose(&mut t, true, FARM, Some(Bank::Farm));
    let response = run(&mut t, true, farm, Status::RiverOpened).quote.unwrap();
    let live = board(response);
    assert!(live.live && !live.pinned);
    assert_eq!(live.banks.map(|s| s.unwrap().town), [1, 2, 3]);
    assert!(run(&mut t, true, farm, Status::RiverOpened).replay);
    let leave = propose(&mut t, true, INTAKE, None);
    // Age the growth clock alone. Residents harvest the six physical logs.
    assert_eq!(
        f.db.execute(
            "UPDATE orun_timber_plot SET ready_at=clock_timestamp()-interval '1 second' WHERE \
             campaign=$1",
            &[&f.profile.campaign]
        )?,
        3
    );
    for y in BANKS {
        let req = Request {
            private: false,
            ..tree(y)
        };
        let q = quote(&mut t, false, req);
        assert_eq!(q.logs, 0);
        let pick = accept(req, q, Harvest);
        let stock = run(&mut t, false, pick, Status::Harvested).quote.unwrap();
        assert_eq!(stock.logs, 2);
        assert_eq!(stock.allowance, 0);
    }
    run(&mut t, true, leave, Status::Changed);
    let mid = inspect(MILL, false);
    let low = inspect(FARM, false);
    let leave = propose(&mut t, true, INTAKE, None);
    let q = quote(&mut t, false, mid);
    assert!(q.reach.unwrap().wheel);
    run(&mut t, false, accept(mid, q, RiverCut), Status::Flowing);
    run(&mut t, true, leave, Status::RiverPinned);
    advance(&mut t, [f.resident, f.guest], 60)?;
    let done = quote(&mut t, true, mid);
    assert_eq!(done.rack, Rack::Ready);
    run(&mut t, true, accept(mid, done, Collect), Status::Delivered);
    let leave = propose(&mut t, true, INTAKE, None);
    let bid = quote(&mut t, false, low);
    let charter = accept(low, bid, Charter(bid.reach.unwrap().offer.unwrap()));
    run(&mut t, false, charter, Status::Chartered);
    run(&mut t, true, leave, Status::RiverPinned);
    travel(&f, &mut t, |r| r.is_none())?;
    let received = quote(&mut t, true, low);
    assert_eq!((received.logs, received.boards), (1, 2));
    let paid = quote(&mut t, false, mid);
    assert_eq!((paid.logs, paid.boards), (2, 0));
    let before = lots(&mut f)?;
    let close = propose(&mut t, false, MILL, None);
    run(&mut t, false, close, Status::RiverClosed);
    assert!(run(&mut t, false, close, Status::RiverClosed).replay);
    assert!(quote(&mut t, true, mid).reach.is_none());
    assert_eq!(
        board(quote(&mut t, true, tree(INTAKE))),
        RiverBoard::default()
    );
    assert_eq!(before, lots(&mut f)?);
    assert!(run(&mut t, true, farm, Status::RiverOpened).replay);
    advance(&mut t, [f.resident, f.guest], 1)?;
    assert!(t.room.0.as_ref().unwrap().pump.river_saw.is_none());
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and two TCP peers"]
fn a_river_draft_obeys_its_signers_grant_and_expiry() -> Result<()> {
    let (mut f, _wire, mut t) = plots()?;
    let req = tree(INTAKE);
    let q = quote(&mut t, false, req);
    let forged = SignRiver(board(q).change(q.town, Some(Bank::Wheel)).unwrap());
    run(&mut t, false, accept(req, q, forged), Status::Closed);
    let public = Request {
        private: false,
        ..req
    };
    let q = quote(&mut t, true, public);
    run(&mut t, true, accept(public, q, forged), Status::Closed);
    let offer = propose(&mut t, true, INTAKE, Some(Bank::Intake));
    run(&mut t, true, offer, Status::RiverSigned);
    let already = quote(&mut t, true, req);
    let occupied = SignRiver(RiverChange {
        before: board(already).banks.map(|b| b.map(|s| s.receipt)),
        sign: Some(Bank::Wheel),
    });
    run(
        &mut t,
        true,
        accept(req, already, occupied),
        Status::Changed,
    );
    let old = propose(&mut t, false, MILL, Some(Bank::Wheel));
    let withdraw = propose(&mut t, true, INTAKE, None);
    run(&mut t, true, withdraw, Status::RiverWithdrew);
    let replace = propose(&mut t, true, INTAKE, Some(Bank::Intake));
    run(&mut t, true, replace, Status::RiverSigned);
    run(&mut t, false, old, Status::Changed);
    let late = propose(&mut t, false, MILL, Some(Bank::Wheel));
    let id = &f.profile.campaign;
    f.db.execute(
        "UPDATE orun_spring_signature SET expires_at=clock_timestamp()-interval '1 second' WHERE \
         campaign=$1",
        &[id],
    )?;
    run(&mut t, false, late, Status::Changed);
    let fresh = propose(&mut t, false, MILL, Some(Bank::Wheel));
    run(&mut t, false, fresh, Status::RiverSigned);
    let next = propose(&mut t, true, FARM, Some(Bank::Farm));
    f.db.execute("UPDATE wb_workshop SET timber=false WHERE campaign=$1", &[
        id,
    ])?;
    f.db.execute("UPDATE wb_workshop SET timber=true WHERE campaign=$1", &[
        id,
    ])?;
    run(&mut t, true, next, Status::Changed);
    assert_eq!(
        board(quote(&mut t, false, tree(MILL))),
        RiverBoard::default()
    );
    assert!(lots(&mut f)?.is_empty());
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and two TCP peers"]
fn only_one_offer_takes_the_wheel_and_no_offer_replaces_an_operator_route() -> Result<()> {
    let (mut f, _wire, mut t) = plots()?;
    let a = propose(&mut t, true, INTAKE, Some(Bank::Wheel));
    let b = propose(&mut t, false, MILL, Some(Bank::Wheel));
    send(&mut t, true, a);
    send(&mut t, false, b);
    let first = read(&mut t, true, a).result;
    let second = read(&mut t, false, b).result;
    let (actor, station) = match (first, second) {
        (Status::RiverSigned, Status::Changed) => (true, INTAKE),
        (Status::Changed, Status::RiverSigned) => (false, MILL),
        other => panic!("unexpected results {other:?}"),
    };
    assert!(run(&mut t, true, a, first).replay);
    assert!(run(&mut t, false, b, second).replay);
    let q = quote(&mut t, true, tree(FARM));
    assert_eq!(board(q).banks.iter().flatten().count(), 1);
    let leave = propose(&mut t, actor, station, None);
    run(&mut t, actor, leave, Status::RiverWithdrew);
    let stale = propose(&mut t, true, FARM, Some(Bank::Farm));
    // A listed world can already have an operator-provided water right.
    f.db.execute(
        "INSERT INTO orun_spring_route(campaign,intake,mill,farms,wheel,outfall)
         SELECT m.campaign,1,2,3,m.site,b.site FROM orun_mill_site m
         JOIN orun_mill_site b USING(campaign) WHERE m.campaign=$1 AND m.town=2 AND b.town=3",
        &[&f.profile.campaign],
    )?;
    run(&mut t, true, stale, Status::Closed);
    let q = quote(&mut t, false, tree(MILL));
    assert!(q.grove.unwrap().river.is_none() && q.reach.unwrap().wheel);
    assert_eq!(
        f.db.query_one(
            "SELECT COUNT(*) FROM orun_spring_signature WHERE campaign=$1",
            &[&f.profile.campaign]
        )?
        .get::<_, i64>(0),
        0
    );
    t.stop();
    Ok(())
}
