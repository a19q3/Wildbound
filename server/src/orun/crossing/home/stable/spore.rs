//! Invoked in a private schema by the development chain exercise.
use super::*;

#[test]
#[ignore = "run via wildbound/play spore-registry"]
fn registry_round_trip() -> Result<()> {
    let Ok(phase) = std::env::var("WILDBOUND_PAIR_PHASE") else {
        return Ok(());
    };
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    let schema = std::env::var("WILDBOUND_PAIR_SCHEMA")?;
    let mut db = Pg::connect(&dsn, NoTls)?;
    db.query_one(
        "SELECT 1 WHERE current_database() ~ '^wildbound_test_' AND current_schema()::text=$1
         AND current_schema() ~ '^pair_[a-f0-9]{32}$'",
        &[&schema],
    )?;
    if phase == "hatch" {
        let mut a = Home::new()?;
        let mut b = target(a.admin)?;
        a.db.execute(
            "INSERT INTO wb_member(campaign,player,seat,role)
             VALUES($1,$2::text::uuid,3,'visitor')",
            &[&a.profile.campaign, &b.admin.to_string()],
        )?;
        // Both homes have a passable route, a garden and a day animal.
        let buyer = b.admin;
        let (mut garden, _, _) = founder_as(&mut b, buyer)?;
        garden.close(2)?;
        let seller = a.admin;
        let (mut room, _, _) = clutch(&mut a, seller)?;
        let parents = room.resumed_garden()?.1;
        assert!(parents.family.unwrap().egg.is_some());
        room.close(2)?;
        std::thread::sleep(std::time::Duration::from_secs(91));
        let (mut room, _) = open(&mut a)?;
        let (s, d) = room.resumed_garden()?;
        let young = d.family.unwrap().child.unwrap();
        assert!(!young.taught && young.keeper == seller && young.birth.nocturnal());
        if std::env::var_os("WILDBOUND_PAIR_SALE").is_some() {
            // Train before listing. No work is permitted while reserved.
            let (s, trained) = night_round(&mut room, s, d, seller)?;
            // Harvest before sleeping. The beds can dry while the pair is
            // away, and the returning worker needs a pod to start a trip.
            issue(
                &mut room,
                s,
                trained,
                seller,
                trained.individual,
                Some(Care::Harvest),
            )?;
            save_frames("hatch", &[parents, d, trained])?;
            return deposit(&mut a, room, young.birth.id);
        }
        let born = d;
        let (s, d) = issue(&mut room, s, d, seller, young.birth.id, Some(Care::Teach))?;
        let (_, taught) = issue(&mut room, s, d, seller, young.birth.id, Some(Care::Rest))?;
        assert!(taught.family.unwrap().child.unwrap().taught);
        save_frames("hatch", &[parents, born, d, taught])?;
        return deposit(&mut a, room, young.birth.id);
    }
    let row = db.query_one(
        "SELECT h.campaign,h.administrator::text,m.player::text,b.birth,a.principal::text,
                buyer.administrator::text,source.campaign=h.campaign
         FROM wb_transfer t JOIN wb_home h ON t.destination=h.campaign
         JOIN wb_member m ON m.campaign=h.campaign
         JOIN wb_assignment a ON a.asset=t.asset AND a.principal=t.principal
         JOIN wb_origin o ON o.asset=a.asset JOIN orun_births b ON b.individual=a.asset::text
         JOIN wb_home source ON source.campaign=o.issuer JOIN wb_home buyer ON \
         buyer.campaign<>o.issuer
         WHERE m.role='resident' AND o.spore IS NOT NULL AND a.purpose='travel'
         AND t.status='transit' AND a.receipt=t.ticket::text",
        &[],
    )?;
    let birth: common_net::msg::orun::nursery::Birth = serde_json::from_str(row.get(3))?;
    let mut a = Home {
        db,
        dsn,
        profile: common_net::msg::orun_profile(row.get(0)),
        admin: row.get::<_, &str>(1).parse()?,
        resident: row.get::<_, &str>(2).parse()?,
        guest: birth.owner,
    };
    let buyer: Uuid = row.get::<_, &str>(5).parse()?;
    let resale = std::env::var("WILDBOUND_PAIR_CYCLE").as_deref() == Ok("1");
    let shifts = std::env::var("WILDBOUND_RESALE_SHIFTS")
        .unwrap_or_else(|_| "2".into())
        .parse::<u32>()?;
    assert!((1..=4).contains(&shifts));
    let (keeper, former) = match phase.as_str() {
        "retire" => (birth.owner, buyer),
        "purchase" | "rest" if resale => (birth.owner, buyer),
        "purchase" | "rest" => (buyer, birth.owner),
        _ => return Err("unknown delivery".into()),
    };
    assert_eq!(row.get::<_, bool>(6), keeper == birth.owner);
    if phase == "purchase" {
        reject_old_save(&mut a.db, &a.dsn, former, keeper)?;
    }
    assert_eq!(a.admin, keeper);
    assert_eq!(row.get::<_, &str>(4), keeper.to_string());
    let (mut room, _) = open(&mut a)?;
    let (s, d) = room.move_pulse()?.ok_or("missing delivery")?;
    let young = d.family.unwrap().child.unwrap();
    assert_eq!((young.birth, young.keeper), (birth, keeper));
    assert!(young.taught && !young.assigned);
    if phase == "rest" {
        assert_eq!(
            (young.deliveries, s.jug.watered),
            (if resale { 3 + shifts } else { 2 }, 2)
        );
        if !resale {
            if std::env::var("WILDBOUND_PAIR_RESALE").as_deref() == Ok("1") {
                let (mut s, mut d) = (s, d);
                for n in 1..=shifts {
                    (s, d) = night_round(&mut room, s, d, keeper)?;
                    assert_eq!(d.family.unwrap().child.unwrap().deliveries, 2 + n);
                }
            }
            // Keep the second seller's real room image as well as the breeder's.
            a.db.query_one(
                "INSERT INTO pre_sale SELECT campaign,dew FROM orun_rooms
                 WHERE campaign=$1 AND dew::jsonb#>>'{nest,young,birth,id}'=$2 RETURNING campaign",
                &[&a.profile.campaign, &birth.id.to_string()],
            )?;
        }
        recall(&mut a, &mut room, birth.id)?;
        return room.close(2);
    }
    assert!(issue(&mut room, s, d, former, birth.id, Some(Care::Teach)).is_err());
    let (s, d) = if phase == "purchase" {
        prepare_shift(&mut room, s, d, keeper)?
    } else {
        (s, d)
    };
    let (_, assigned) = issue(&mut room, s, d, keeper, birth.id, Some(Care::Teach))
        .map_err(|e| format!("assign after {phase}: {e}"))?;
    room.close(2)?;
    let (mut room, _) = open(&mut a)?;
    // The wake heartbeat may have advanced the garden since acquire.
    let (mut s, mut d) = room.resumed_garden()?;
    let saved = d.family.unwrap().child.unwrap();
    assert_eq!(
        (saved.birth, saved.keeper, saved.assigned),
        (birth, keeper, true)
    );
    assert!(issue(&mut room, s, d, former, birth.id, Some(Care::Rest)).is_err());
    let mut frames = vec![assigned, d];
    if phase == "purchase" {
        let count = saved.deliveries;
        for i in 0..1400 {
            (s, d) = room
                .dew_tick(s, 0.1, true, None)?
                .ok_or("missing night tick")?;
            if i % 2 == 0 {
                frames.push(d);
            }
            let y = d.family.unwrap().child.unwrap();
            if y.deliveries > count {
                frames.push(d);
                break;
            }
        }
        let worked = d.family.unwrap().child.unwrap();
        assert_eq!(
            (worked.deliveries, worked.pouch, s.jug.watered),
            (count + 1, 0, 2)
        );
        assert_eq!((worked.keeper, worked.birth), (keeper, birth));
    }
    save_frames(&phase, &frames)?;
    issue(&mut room, s, d, keeper, birth.id, Some(Care::Rest))
        .map_err(|e| format!("rest after {phase}: {e}"))?;
    if phase == "purchase" && std::env::var_os("WILDBOUND_PAIR_SALE").is_some() {
        let count: i64 =
            a.db.query_one(
                "SELECT count(*) FROM orun_companion_work WHERE individual=$1::text::uuid",
                &[&birth.id.to_string()],
            )?
            .get(0);
        assert_eq!(count, if resale { i64::from(3 + shifts) * 4 } else { 8 });
    }
    recall(&mut a, &mut room, birth.id)?;
    room.close(2)
}

fn prepare_shift(
    room: &mut Ledger,
    mut s: Snapshot,
    mut d: Dew,
    keeper: Uuid,
) -> Result<(Snapshot, Dew)> {
    if s.jug.watered == 2 && d.family.unwrap().pods == 0 {
        (s, d) = issue(room, s, d, keeper, d.individual, Some(Care::Harvest))?;
    }
    // A normal sunset dries the beds. Never edit the jug or award a job.
    if d.family.unwrap().night {
        (s, d) = room
            .dew_tick(s, 0.1, false, None)?
            .ok_or("missing daylight")?;
    }
    Ok((s, d))
}

fn night_round(room: &mut Ledger, s: Snapshot, d: Dew, keeper: Uuid) -> Result<(Snapshot, Dew)> {
    let (s, d) = prepare_shift(room, s, d, keeper)?;
    let y = d.family.unwrap().child.unwrap();
    let (mut s, _) = issue(room, s, d, keeper, y.birth.id, Some(Care::Teach))?;
    for _ in 0..1400 {
        let (next, d) = room
            .dew_tick(s, 0.1, true, None)?
            .ok_or("missing training tick")?;
        s = next;
        if d.family.unwrap().child.unwrap().deliveries == y.deliveries + 1 {
            assert_eq!(s.jug.watered, 2);
            return issue(room, s, d, keeper, y.birth.id, Some(Care::Rest));
        }
    }
    Err("no training delivery".into())
}

fn deposit(source: &mut Home, mut room: Ledger, id: Uuid) -> Result<()> {
    source.db.batch_execute(
        "CREATE TABLE pre_sale AS SELECT campaign,dew FROM orun_rooms
        WHERE dew::jsonb#>>'{nest,young,birth,id}' IS NOT NULL",
    )?;
    recall(source, &mut room, id)?;
    room.close(2)
}

// Restore the seller's exact family, including its matching checksum.
// The global assignment must independently refuse the obsolete claim.
fn reject_old_save(db: &mut Pg, dsn: &str, seller: Uuid, buyer: Uuid) -> Result<()> {
    let row = db.query_one(
        "SELECT s.campaign,s.dew,r.dew FROM pre_sale s JOIN orun_rooms r USING(campaign)
         JOIN wb_home h USING(campaign) WHERE h.administrator=$1::text::uuid",
        &[&seller.to_string()],
    )?;
    let campaign: String = row.get(0);
    let instance = Uuid::new_v4();
    for index in [1, 2] {
        let mut tx = db.transaction()?;
        let dew: &str = row.get(index);
        tx.execute("UPDATE orun_rooms SET dew=$2 WHERE campaign=$1", &[
            &campaign, &dew,
        ])?;
        tx.query_one(
            "UPDATE wb_home SET \
             family_digest=sha256(convert_to($2,'UTF8')),generation=generation+1,
             phase='pending',instance=$3::text::uuid,lease_until=now()+interval '2 minutes'
             WHERE campaign=$1 AND administrator=$4::text::uuid RETURNING generation",
            &[&campaign, &dew, &instance.to_string(), &seller.to_string()],
        )?;
        tx.commit()?;
        let profile = common_net::msg::orun_profile(campaign.clone());
        let opened = Ledger::hosted(dsn, &profile, seller, instance);
        if index == 1 {
            let Err(rejected) = opened else {
                panic!("stale save resurrected a sold animal")
            };
            assert_eq!(rejected.to_string(), "companion assignment revoked");
        } else {
            let (mut restored, _) = opened?;
            restored.heartbeat(true, 1)?;
            save_frames("seller", &[restored.resumed_garden()?.1])?;
            assert!(restored.resumed_garden()?.1.family.unwrap().child.is_none());
            restored.close(2)?;
        }
    }
    db.query_one(
        "SELECT 1 FROM wb_assignment JOIN wb_origin USING(asset)
         WHERE principal=$1::text::uuid AND kind='young' AND purpose='travel'",
        &[&buyer.to_string()],
    )?;
    Ok(())
}

fn recall(a: &mut Home, room: &mut Ledger, asset: Uuid) -> Result<()> {
    a.db.query_one(
        "INSERT INTO wb_transfer(ticket,asset,principal,expected,source,status)
         SELECT gen_random_uuid(),asset,principal,generation,world,'queued'
         FROM wb_assignment WHERE asset=$1::text::uuid RETURNING ticket::text",
        &[&asset.to_string()],
    )?;
    assert!(
        room.move_pulse()?
            .unwrap()
            .1
            .family
            .unwrap()
            .child
            .is_none()
    );
    assert!(room.move_pulse()?.is_none());
    Ok(())
}

fn save_frames(phase: &str, frames: &[Dew]) -> Result<()> {
    if let Some(dir) = std::env::var_os("WILDBOUND_PAIR_FRAMES") {
        std::fs::write(
            std::path::Path::new(&dir).join(
                if std::env::var_os("WILDBOUND_PAIR_CYCLE").is_some() {
                    format!("resale-{phase}.ron")
                } else {
                    format!("{phase}.ron")
                },
            ),
            ron::ser::to_string(frames)?,
        )?;
    }
    Ok(())
}
