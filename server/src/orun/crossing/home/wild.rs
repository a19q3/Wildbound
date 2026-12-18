//! Two native streams use one shared wild slot. Exercise the journal after
//! lease replacement, then send the very same runner to a second continent.
use super::*;
use common_net::msg::orun::{
    dew::{Decision, Dew, Talk},
    nursery::Care,
    pump,
    wild::{self, BREATH, Call, Gesture, OPEN, STARTLE, Signal},
};

mod spray;

fn order(id: &str, s: Snapshot, d: Dew, gesture: Gesture) -> Talk {
    Talk {
        id: Uuid::new_v4(),
        epoch: s.epoch,
        sequence: d.sequence,
        individual: wild::identity(id, 5),
        install: None,
        care: Some(Care::Wild(Call {
            slot: if matches!(gesture, Gesture::Send | Gesture::Screen) { 0 } else { 5 },
            south: false,
            gesture,
        })),
    }
}

pub(super) fn live(t: &Trial) -> Dew { t.room.0.as_ref().unwrap().dew.unwrap() }

pub(super) fn send(t: &mut Trial, actor: Uuid, host: bool, p: Vec3<f32>, talk: Talk) {
    let peer = if host { &mut t.a } else { &mut t.b };
    t.state
        .ecs()
        .write_storage::<Pos>()
        .get_mut(peer.entity)
        .unwrap()
        .0 = p;
    peer.game.send(ClientGeneral::OrunDew(talk)).unwrap();
    let mut clients = t.state.ecs().write_storage::<Client>();
    let client = clients.get_mut(peer.entity).unwrap();
    let ClientGeneral::OrunDew(request) = wait_for("companion order", || client.recv(2).unwrap()) else {
        panic!()
    };
    drop(clients);
    t.room
        .talk(peer.entity, actor, p, &t.state.terrain(), request, &[p]);
}

pub(super) fn flush(t: &mut Trial) {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    t.room
        .0
        .as_ref()
        .unwrap()
        .jobs
        .send(crate::orun::worker::Job::Flush(tx))
        .unwrap();
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    t.room.drain(&t.state, 10);
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn two_keepers_race_reconnect_water_at_dusk_and_travel() -> Result<()> {
    let (mut h, _wire, mut t) = garden_trial()?;
    let id = h.profile.campaign.clone();
    t.load(world::orun_plate::key());
    // This post-admission fixture loads a single chunk without the full
    // continent simulator. Materialise precisely its resident mask.
    let c = &mut t.room.0.as_mut().unwrap().pump.colony;
    c.live = c.banks[0];
    let mut frames = Vec::new();
    let observe = |t: &Trial| (t.room.0.as_ref().unwrap().pump, live(t), t.snapshot().jug);
    frames.push(observe(&t));
    let here = pump::bank(5, false);
    let whistle = order(&id, t.snapshot(), live(&t), Gesture::Whistle);
    send(&mut t, h.guest, false, here, whistle);
    flush(&mut t);
    assert_eq!(
        t.room.0.as_ref().unwrap().carrier_replies[0].2.result,
        Decision::Declined
    );
    t.sync();
    send(&mut t, h.guest, false, pump::doorway(), whistle);
    flush(&mut t);
    assert_eq!(
        t.room.0.as_ref().unwrap().carrier_replies[0].2.result,
        Decision::Whistled
    );
    t.sync();
    frames.push(observe(&t));
    for _ in 0..11 {
        t.room.advance_dew(Duration::from_millis(200), false);
        flush(&mut t);
    }
    assert!(live(&t).family.unwrap().shoal.signals[5].open(false));
    frames.push(observe(&t));
    let catch = order(&id, t.snapshot(), live(&t), Gesture::Bond);
    let rival = order(&id, t.snapshot(), live(&t), Gesture::Bond);
    send(&mut t, h.guest, false, here, catch);
    send(&mut t, h.admin, true, here, rival);
    flush(&mut t);
    let replies = &t.room.0.as_ref().unwrap().carrier_replies;
    assert_eq!(replies.len(), 2);
    assert_eq!(
        (replies[0].1, replies[0].2.result),
        (h.guest, Decision::Captured)
    );
    assert_eq!(
        (replies[1].1, replies[1].2.result),
        (h.admin, Decision::Declined)
    );
    t.sync();
    let after = live(&t);
    for peer in [&mut t.a, &mut t.b] {
        while peer.dew != Some(after) || peer.pump.is_none_or(|p| p.colony.banks[0] != 31) {
            peer.next();
        }
        let r = peer.dew.unwrap().family.unwrap().shoal.roost[0].unwrap();
        assert_eq!((r.keeper, r.id), (h.guest, catch.individual));
        assert!(peer.pump.unwrap().wild(5).is_none());
    }
    for _ in 0..8 {
        t.room.advance_dew(Duration::from_millis(200), false);
        flush(&mut t);
    }
    frames.push(observe(&t));
    t.stop();
    let (mut db, mut s, mut d) = pollen::open(&mut h)?;
    assert_eq!(db.pump.colony.banks, [31, 0]);
    let (reply, change) = db.handle_carrier(s, h.guest, catch, false)?;
    assert!(reply.replay && reply.result == Decision::Captured && change.is_none());
    assert!(!db.handle_carrier(s, h.admin, catch, true)?.0.replay);
    assert_eq!(d.family.unwrap().shoal.roost[0].unwrap().keeper, h.guest);
    for _ in 0..100 {
        (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    }
    assert_eq!(s.jug.watered, 0);
    frames.push((db.pump, d, s.jug));
    let task = order(&id, s, d, Gesture::Send);
    assert!(db.handle_carrier(s, h.admin, task, true)?.1.is_none());
    (s, _) = db.handle_carrier(s, h.guest, task, true)?.1.unwrap();
    for i in 0..80 {
        (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
        if i == 40 {
            frames.push((db.pump, d, s.jug));
        }
    }
    assert_eq!(s.jug.watered, 0);
    db.close(12)?;
    drop(db);
    let (mut db, mut s, mut d) = pollen::open(&mut h)?;
    let mid = d.family.unwrap().shoal.roost[0].unwrap();
    assert!(mid.full && mid.trip > 0);
    for i in 0..180 {
        (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
        if i == 21 || i == 44 {
            frames.push((db.pump, d, s.jug));
        }
    }
    let home = d.family.unwrap().shoal.roost[0].unwrap();
    assert_eq!(
        (s.jug.watered, home.trip, home.full, home.drops),
        (1, 0, false, 1)
    );
    assert!(db.handle_carrier(s, h.guest, task, true)?.0.replay);
    assert!(
        db.handle_carrier(s, h.guest, order(&id, s, d, Gesture::Send), true)?
            .1
            .is_none()
    );
    if let Some(dir) = std::env::var_os("ORUN_WILD_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("ledge.ron"),
            ron::to_string(&frames)?,
        )?;
    }
    let mut other = stable::target(h.guest)?;
    stable::request(&mut h, home.id, &other)?;
    let (_, gone) = db.move_pulse()?.unwrap();
    assert!(gone.family.unwrap().shoal.roost[0].is_none());
    db.close(13)?;
    drop(db);
    let (mut visitor, _, _) = pollen::open(&mut other)?;
    let (_, delivered) = visitor.move_pulse()?.unwrap();
    assert_eq!(delivered.family.unwrap().shoal.roost[0], Some(home));
    assert_eq!(visitor.pump.colony.banks, [63, 0]);
    let (mut db, _, after) = pollen::open(&mut h)?;
    assert_eq!(db.pump.colony.banks, [31, 0]);
    assert!(after.family.unwrap().shoal.roost[0].is_none());
    let row = h.db.query_one(
        "SELECT principal::text,world,kind FROM wb_assignment JOIN wb_origin USING(asset)
        WHERE asset=$1::text::uuid",
        &[&home.id.to_string()],
    )?;
    assert_eq!(
        (
            row.get::<_, String>(0),
            row.get::<_, String>(1),
            row.get::<_, String>(2)
        ),
        (
            h.guest.to_string(),
            other.profile.campaign,
            "ledge".to_owned()
        )
    );
    db.close(14)?;
    drop(db);
    // Restore the source's original six founders and remove its local
    // capture receipt. A transferred companion still has a global origin.
    let restored = h.db.execute(
        "UPDATE orun_rooms SET habitat=(habitat::jsonb || \
         '{\"captured\":0,\"residents\":[63,0]}'::jsonb)::text
         WHERE campaign=$1",
        &[&id],
    )?;
    assert_eq!(restored, 1);
    assert_eq!(
        h.db.execute(
            "DELETE FROM orun_edits WHERE campaign=$1 AND resource='orun.001.ledge'",
            &[&id],
        )?,
        1
    );
    let result = pollen::open(&mut h);
    assert!(result.err().is_some_and(|e| {
        e.to_string()
            .contains("wild population disagrees with registry")
    }));
    Ok(())
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn startle_recovery_expiry_and_a_dry_bank() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, mut s, mut d) = stable::founder(&mut h)?;
    let call = |s, d, g| order(&h.profile.campaign, s, d, g);
    (s, d) = db
        .handle_carrier(s, h.guest, call(s, d, Gesture::Flinch), true)?
        .1
        .unwrap();
    assert!(matches!(
        d.family.unwrap().shoal.signals[5],
        Signal::Hidden(_)
    ));
    assert!(
        db.handle_carrier(s, h.guest, call(s, d, Gesture::Whistle), true)?
            .1
            .is_none()
    );
    for _ in 0..STARTLE {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    }
    (s, d) = db
        .handle_carrier(s, h.guest, call(s, d, Gesture::Whistle), true)?
        .1
        .unwrap();
    assert!(
        db.handle_carrier(s, h.guest, call(s, d, Gesture::Bond), true)?
            .1
            .is_none()
    );
    for _ in 0..BREATH + OPEN {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    }
    assert!(
        db.handle_carrier(s, h.guest, call(s, d, Gesture::Bond), true)?
            .1
            .is_none()
    );
    (s, d) = db
        .handle_carrier(s, h.guest, call(s, d, Gesture::Whistle), true)?
        .1
        .unwrap();
    for _ in 0..BREATH {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    }
    let wrong = Talk {
        individual: d.individual,
        ..call(s, d, Gesture::Bond)
    };
    assert!(db.handle_carrier(s, h.guest, wrong, true)?.1.is_none());
    let cmd = pump::Operate {
        epoch: s.epoch,
        expected: s.revision,
        control: pump::Control::Transfer,
    };
    (s, _) = db.operate(h.admin, cmd, Instant::now())?.unwrap();
    assert!(
        db.handle_carrier(s, h.guest, call(s, d, Gesture::Bond), true)?
            .1
            .is_none()
    );
    assert_eq!(db.pump.colony.banks, [63, 0]);
    Ok(())
}
