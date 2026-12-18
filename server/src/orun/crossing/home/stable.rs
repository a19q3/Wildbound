//! Generate each individual through the real settlement ledger.
mod spore;
use super::*;
use common::orun::work::{Edit, Tile};
use common_net::msg::orun::{
    dew::{Action, Dew, Talk},
    nursery::Care,
};

fn open(f: &mut Home) -> Result<(Ledger, Snapshot)> {
    let instance = f.reserve()?;
    let (mut db, mut s) = Ledger::hosted(&f.dsn, &f.profile, f.admin, instance)?;
    s.epoch = db.heartbeat(true, 1)?.0;
    Ok((db, s))
}

pub(super) fn target(player: Uuid) -> Result<Home> {
    let mut b = Home::new()?;
    b.db.execute(
        "INSERT INTO wb_member VALUES($1,$2::text::uuid,3,'visitor')",
        &[&b.profile.campaign, &player.to_string()],
    )?;
    Ok(b)
}

pub(super) fn issue(
    db: &mut Ledger,
    s: Snapshot,
    d: Dew,
    owner: Uuid,
    individual: Uuid,
    care: Option<Care>,
) -> Result<(Snapshot, Dew)> {
    let talk = Talk {
        id: Uuid::new_v4(),
        individual,
        epoch: s.epoch,
        sequence: d.sequence,
        install: None,
        care,
    };
    db.handle_carrier(s, owner, talk, true)?
        .1
        .ok_or("declined".into())
}

pub(super) fn founder(a: &mut Home) -> Result<(Ledger, Snapshot, Dew)> {
    founder_as(a, a.guest)
}

fn founder_as(a: &mut Home, actor: Uuid) -> Result<(Ledger, Snapshot, Dew)> {
    let (mut db, mut s) = open(a)?;
    for intent in [
        Intent::FellOrchardTree,
        Intent::SetPlank { fitted: true },
        Intent::Work(Edit {
            pos: orun::world(vek::Vec2::new(124, 383)).with_z(163),
            tile: Tile::Cut,
        }),
    ] {
        s = db
            .execute(
                a.admin,
                s.epoch,
                Command {
                    id: Uuid::new_v4(),
                    expected: s.revision,
                    intent,
                },
                None,
            )?
            .0;
    }
    for _ in 0..1800 {
        let d;
        (s, d) = db.dew_tick(s, 0.1, false, None)?.unwrap();
        if d.action == Action::Offer {
            let (s, d) = issue(&mut db, s, d, actor, d.individual, None)?;
            assert_eq!(d.owner, Some(actor));
            return Ok((db, s, d));
        }
    }
    Err("missing offer".into())
}

pub(super) fn request(f: &mut Home, asset: Uuid, dest: &Home) -> Result<String> {
    let ticket = Uuid::new_v4().to_string();
    f.db.query_one(
        "INSERT INTO wb_transfer(ticket,asset,principal,expected,source,destination,status)
        SELECT $1::text::uuid,asset,principal,generation,world,$3,'queued' FROM wb_assignment
        WHERE asset=$2::text::uuid RETURNING ticket::text",
        &[&ticket, &asset.to_string(), &dest.profile.campaign],
    )?;
    Ok(ticket)
}

#[test]
#[ignore = "requires ORUN_TEST_DATABASE"]
fn visitor_recalls_work_once_even_after_expulsion() -> Result<()> {
    let mut a = Home::new()?;
    let mut b = target(a.guest)?;
    let (mut db, mut s, mut d) = founder(&mut a)?;
    let day = d.individual;
    (s, d) = issue(&mut db, s, d, a.guest, day, None)?;
    assert!(d.working);
    for _ in 0..4500 {
        (s, d) = db.dew_tick(s, 0.1, false, None)?.unwrap();
        if d.pouch == 2 {
            break;
        }
    }
    assert_eq!(d.pouch, 2);
    db.close(2)?;
    let src = &a.profile.campaign.clone();
    let stale: String =
        a.db.query_one("SELECT dew FROM orun_rooms WHERE campaign=$1", &[src])?
            .get(0);
    a.db.execute(
        "DELETE FROM wb_member WHERE campaign=$1 AND player=$2::text::uuid",
        &[src, &a.guest.to_string()],
    )?;
    let ticket = request(&mut a, day, &b)?;
    let (mut from, _) = open(&mut a)?;
    let (after, wild) = from.move_pulse()?.unwrap();
    assert_ne!(wild.individual, day);
    assert_eq!(wild.owner, None);
    assert_eq!(after.jug, s.jug);
    assert!(from.move_pulse()?.is_none());
    from.close(2)?;
    let (mut to, _) = open(&mut b)?;
    let (arrived, d) = to.move_pulse()?.unwrap();
    assert_eq!(
        (d.individual, d.owner, d.working, d.pouch),
        (day, Some(a.guest), false, 0)
    );
    assert!(issue(&mut to, arrived, d, b.admin, day, None).is_err());
    assert!(to.move_pulse()?.is_none());
    to.close(2)?;
    let (mut restored, s) = open(&mut b)?;
    assert_eq!(
        restored.dew_tick(s, 0., false, None)?.unwrap().1.individual,
        day
    );
    let r = b.db.query_one(
        "SELECT status,water_returned,world,principal::text,issuer FROM wb_transfer
        JOIN wb_assignment USING(asset,principal) JOIN wb_origin USING(asset) WHERE \
         ticket=$1::text::uuid",
        &[&ticket],
    )?;
    assert_eq!(r.get::<_, &str>(0), "delivered");
    assert_eq!(r.get::<_, i16>(1), 2);
    assert_eq!(r.get::<_, &str>(2), b.profile.campaign);
    assert_eq!(r.get::<_, &str>(3), a.guest.to_string());
    assert_eq!(r.get::<_, &str>(4), src);
    a.db.execute("UPDATE orun_rooms SET dew=$2 WHERE campaign=$1", &[
        src, &stale,
    ])?;
    assert!(open(&mut a).is_err());
    println!(
        "guest kept ownership after removal, two units returned once, retired source image refused"
    );
    Ok(())
}

pub(super) fn clutch(a: &mut Home, actor: Uuid) -> Result<(Ledger, Uuid, Uuid)> {
    let (mut db, mut s, mut d) = founder_as(a, actor)?;
    let day = d.individual;
    let mist = d.family.unwrap().veilmist;
    (s, d) = issue(&mut db, s, d, actor, day, Some(Care::Harvest))?;
    (s, _) = issue(&mut db, s, d, actor, mist, Some(Care::Shade))?;
    (s, d) = db.dew_tick(s, 0.1, true, None)?.unwrap();
    (s, d) = issue(&mut db, s, d, actor, mist, Some(Care::Bond))?;
    let (_, egg) = issue(&mut db, s, d, actor, day, Some(Care::Pair([day, mist])))?;
    let job = egg.family.unwrap().egg.unwrap().job;
    Ok((db, day, job))
}

#[test]
#[ignore = "requires ORUN_TEST_DATABASE and the 90-second hatch"]
fn family_reservations_survive_sleep_and_a_child_moves_independently() -> Result<()> {
    let mut a = Home::new()?;
    let mut b = target(a.guest)?;
    let actor = a.guest;
    let (mut db, day, job) = clutch(&mut a, actor)?;
    request(&mut a, day, &b)?;
    assert!(db.move_pulse()?.is_none());
    db.close(2)?;
    let r = a.db.query_one(
        "SELECT count(*) FROM wb_assignment WHERE world=$1 AND purpose='incubation'",
        &[&a.profile.campaign],
    )?;
    assert_eq!(r.get::<_, i64>(0), 3);
    std::thread::sleep(std::time::Duration::from_secs(91));
    let (mut db, s) = open(&mut a)?;
    let (s, d) = db.dew_tick(s, 0., true, None)?.unwrap();
    let birth = d.family.unwrap().child.unwrap().birth;
    assert_eq!(birth.egg.job, job);
    issue(&mut db, s, d, a.guest, birth.id, Some(Care::Teach))?;
    request(&mut a, birth.id, &b)?;
    assert!(db.move_pulse()?.unwrap().1.family.unwrap().child.is_none());
    let (mut to, _) = open(&mut b)?;
    let (s, d) = to.move_pulse()?.unwrap();
    assert!(d.family.unwrap().valid_for(&d));
    let child = d.family.unwrap().child.unwrap();
    assert_eq!(child.birth, birth);
    assert!(child.taught && !child.assigned);
    assert!(issue(&mut to, s, d, b.admin, birth.id, Some(Care::Teach)).is_err());
    issue(&mut to, s, d, a.guest, birth.id, Some(Care::Teach))?;
    to.close(2)?;
    let (mut to, s) = open(&mut b)?;
    assert!(
        to.dew_tick(s, 0., false, None)?
            .unwrap()
            .1
            .family
            .unwrap()
            .child
            .unwrap()
            .assigned
    );
    let mut s = to
        .execute(
            b.admin,
            s.epoch,
            Command {
                id: Uuid::new_v4(),
                expected: s.revision,
                intent: Intent::FellOrchardTree,
            },
            None,
        )?
        .0;
    s = to
        .execute(
            b.admin,
            s.epoch,
            Command {
                id: Uuid::new_v4(),
                expected: s.revision,
                intent: Intent::SetPlank { fitted: true },
            },
            None,
        )?
        .0;
    for _ in 0..2400 {
        let d;
        (s, d) = to.dew_tick(s, 0.1, true, None)?.unwrap();
        if s.jug.watered == 2 {
            assert!(d.owner.is_none());
            assert_eq!(d.family.unwrap().child.unwrap().action, Action::Home);
            break;
        }
    }
    assert_eq!(s.jug.watered, 2);
    // There is no day keeper in the receiving home. Credit the night
    // worker's owner on the actual delivery, even across a transfer.
    let pour = b.db.query_one(
        "SELECT actor FROM orun_edits WHERE campaign=$1 AND resource='orun.001.pour'",
        &[&b.profile.campaign],
    )?;
    assert_eq!(pour.get::<_, &str>(0), a.guest.to_string());
    let row = a.db.query_one(
        "SELECT purpose FROM wb_assignment WHERE asset=$1::text::uuid",
        &[&job.to_string()],
    )?;
    assert_eq!(row.get::<_, &str>(0), "hatched");
    println!(
        "two parents reserved through sleep, egg spent once, trained child resumed away from both \
         parents"
    );
    Ok(())
}

#[test]
#[ignore = "requires ORUN_TEST_DATABASE"]
fn recheck_generation_at_departure_and_membership_at_arrival() -> Result<()> {
    let mut a = Home::new()?;
    let mut b = target(a.guest)?;
    let (mut db, s, d) = founder(&mut a)?;
    let first = request(&mut a, d.individual, &b)?;
    issue(&mut db, s, d, a.guest, d.individual, None)?;
    assert!(db.move_pulse()?.is_none());
    let row = a.db.query_one(
        "SELECT status,reason,purpose FROM wb_transfer JOIN wb_assignment USING(asset)
        WHERE ticket=$1::text::uuid",
        &[&first],
    )?;
    assert_eq!(row.get::<_, &str>(0), "rejected");
    assert_eq!(row.get::<_, &str>(1), "stale");
    assert_eq!(row.get::<_, &str>(2), "work");
    let next = request(&mut a, d.individual, &b)?;
    assert!(db.move_pulse()?.is_some());
    b.db.execute(
        "DELETE FROM wb_member WHERE campaign=$1 AND player=$2::text::uuid",
        &[&b.profile.campaign, &a.guest.to_string()],
    )?;
    let (mut to, _) = open(&mut b)?;
    assert!(to.move_pulse()?.is_none());
    let row = b.db.query_one(
        "SELECT status,reason,purpose,world FROM wb_transfer JOIN wb_assignment USING(asset)
        WHERE ticket=$1::text::uuid",
        &[&next],
    )?;
    assert_eq!(row.get::<_, &str>(0), "stable");
    assert_eq!(row.get::<_, &str>(1), "membership");
    assert_eq!(row.get::<_, &str>(2), "stable");
    assert_eq!(row.get::<_, Option<&str>>(3), None);
    Ok(())
}

#[test]
#[ignore = "requires ORUN_TEST_DATABASE"]
fn construction_has_one_host_claim_across_a_restart() -> Result<()> {
    use common::orun::crew::Order;
    let mut a = Home::new()?;
    let (mut db, mut s, _) = founder(&mut a)?;
    let point = |x, y| orun::world(vek::Vec2::new(x, y)).with_z(orun::SEA + 24);
    for intent in [
        Intent::Work(Edit {
            pos: point(124, 384) - vek::Vec3::unit_z(),
            tile: Tile::Cut,
        }),
        Intent::Crew {
            epoch: s.epoch,
            order: Order::Pitch(point(121, 382)),
        },
        Intent::Crew {
            epoch: s.epoch,
            order: Order::Brace(point(124, 385)),
        },
    ] {
        s = db
            .execute(
                a.admin,
                s.epoch,
                Command {
                    id: Uuid::new_v4(),
                    expected: s.revision,
                    intent,
                },
                None,
            )?
            .0;
    }
    let yard = s.yard.unwrap();
    assert!(yard.job.is_some());
    db.close(2)?;
    let (_, restored) = open(&mut a)?;
    let r = a.db.query_one(
        "SELECT principal::text,epoch,purpose FROM wb_assignment WHERE asset=$1::text::uuid",
        &[&yard.worker.to_string()],
    )?;
    assert_eq!(r.get::<_, &str>(0), a.admin.to_string());
    assert_eq!(r.get::<_, i64>(1), restored.epoch);
    assert_eq!(r.get::<_, &str>(2), "construction");
    Ok(())
}
