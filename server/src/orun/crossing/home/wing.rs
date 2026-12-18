//! A visitor owns the herb beds. The other keeper brings a wild courier.
use super::{
    wild::{flush, live, send},
    *,
};
use common_net::msg::orun::{
    dew::{Decision, Dew, Talk},
    nursery::Care,
    pollen::{Bloom, FLIGHT, Seed::*, Task as Plant},
    wing::{
        self as bell, Phase as Pose, TRUST,
        Task::{self, *},
    },
};

fn order(s: Snapshot, d: Dew, individual: Uuid, task: Task) -> Talk {
    Talk {
        id: Uuid::new_v4(),
        epoch: s.epoch,
        sequence: d.sequence,
        individual,
        install: None,
        care: Some(Care::Wing(task)),
    }
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE"]
fn two_hands_one_bell_and_a_seed_after_restart() -> Result<()> {
    let (mut h, _wire, mut t) = garden_trial()?;
    let id = h.profile.campaign.clone();
    let before: String =
        h.db.query_one("SELECT dew FROM orun_rooms WHERE campaign=$1", &[&id])?
            .get(0);
    let asset = bell::identity(&id);
    let at = bell::downwind(Bloom::Sun);
    t.load(at.xy().as_::<i32>().wpos_to_cpos());
    let mut frames = Vec::new();
    let grove = |d: Dew| d.family.unwrap().grove;
    let act = |t: &mut Trial, task: Task, expected: Decision| {
        let talk = order(t.snapshot(), live(t), asset, task);
        send(t, h.admin, true, at, talk);
        flush(t);
        assert_eq!(
            t.room.0.as_ref().unwrap().carrier_replies[0].2.result,
            expected,
            "{task:?}"
        );
        t.sync();
    };
    assert_eq!(live(&t).owner, Some(h.guest));
    frames.push(grove(live(&t)));
    act(&mut t, Invite(Honey), Decision::Declined);
    t.state
        .ecs()
        .write_storage::<Pos>()
        .get_mut(t.b.entity)
        .unwrap()
        .0 = at;
    let start = Instant::now();
    wait_for("still hands", || {
        t.room.drain(&t.state, 10);
        (start.elapsed() >= Duration::from_millis(1070)).then_some(())
    });
    let advance = |t: &mut Trial, times: usize| {
        for _ in 0..times {
            t.room.advance_dew(Duration::from_millis(200), false);
            flush(t);
            t.sync();
        }
    };
    act(&mut t, Invite(Honey), Decision::Pollination);
    advance(&mut t, 10);
    frames.push(grove(live(&t)));
    act(&mut t, Bond(Honey), Decision::Declined);
    act(&mut t, Reach(Honey), Decision::Startled);
    advance(&mut t, 5);
    frames.push(grove(live(&t)));
    advance(&mut t, 6);
    act(&mut t, Invite(Honey), Decision::Pollination);
    advance(&mut t, 18);
    assert!(matches!(grove(live(&t)).phase,Pose::Visit(Honey,t) if t <= TRUST));
    frames.push(grove(live(&t)));
    let take = order(t.snapshot(), live(&t), asset, Bond(Honey));
    let rival = order(t.snapshot(), live(&t), asset, Bond(Honey));
    send(&mut t, h.admin, true, at, take);
    send(&mut t, h.guest, false, at, rival);
    flush(&mut t);
    let replies = &t.room.0.as_ref().unwrap().carrier_replies;
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0].2.result, Decision::Captured);
    assert_eq!(replies[1].2.result, Decision::Declined);
    t.sync();
    let current = live(&t);
    for peer in [&mut t.a, &mut t.b] {
        while peer.dew != Some(current) {
            peer.next();
        }
        assert_eq!(grove(peer.dew.unwrap()).courier.unwrap().keeper, h.admin);
    }
    advance(&mut t, 4);
    let mid = grove(live(&t));
    frames.push(mid);
    t.stop();
    let (mut db, mut s, mut d) = pollen::open(&mut h)?;
    assert_eq!(grove(d), mid);
    assert!(db.handle_carrier(s, h.admin, take, false)?.0.replay);
    for _ in 0..FLIGHT {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    }
    let first = grove(d).courier.unwrap();
    frames.push(grove(d));
    assert_eq!(
        (first.id, first.pollen, first.trips),
        (asset, Some(Honey), 1)
    );
    assert_eq!(s.jug.watered, 2);
    let claim = order(s, d, asset, Collect(Honey));
    assert!(db.handle_carrier(s, h.admin, claim, true)?.1.is_none());
    let route = order(s, d, asset, Send(Marsh));
    assert!(db.handle_carrier(s, h.guest, route, true)?.1.is_none());
    (s, _) = db.handle_carrier(s, h.admin, route, true)?.1.unwrap();
    for i in 1..=FLIGHT * 2 {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
        if i == FLIGHT || i == FLIGHT * 2 {
            frames.push(grove(d));
        }
    }
    let second = grove(d).courier.unwrap();
    assert_eq!((second.trips, second.pollen), (2, Some(Marsh)));
    assert!(
        db.handle_carrier(s, h.guest, order(s, d, asset, Collect(Honey)), true)?
            .1
            .is_none()
    );
    let draw = order(s, d, asset, Collect(Marsh));
    (s, d) = db.handle_carrier(s, h.guest, draw, true)?.1.unwrap();
    assert!(db.handle_carrier(s, h.guest, draw, true)?.0.replay);
    assert_eq!(s.jug.watered, 1);
    assert_eq!(d.family.unwrap().plot.seed, Some(Marsh));
    (s, d) = stable::issue(
        &mut db,
        s,
        d,
        h.guest,
        d.individual,
        Some(Care::Flower(Plant::Sow(Marsh))),
    )?;
    let pods = d.family.unwrap().pods;
    (s, d) = stable::issue(&mut db, s, d, h.guest, d.individual, Some(Care::Harvest))?;
    assert_eq!(s.jug.watered, 0);
    assert_eq!(d.family.unwrap().pods, pods + 2);
    if let Some(dir) = std::env::var_os("ORUN_WING_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("bell.ron"),
            ron::to_string(&frames)?,
        )?;
    }

    let mut other = stable::target(h.admin)?;
    stable::request(&mut h, asset, &other)?;
    let (_, gone) = db.move_pulse()?.unwrap();
    assert!(!grove(gone).visible());
    db.close(31)?;
    drop(db);
    let (mut visitor, _, _) = pollen::open(&mut other)?;
    let (_, arrived) = visitor.move_pulse()?.unwrap();
    assert_eq!(grove(arrived).courier, grove(d).courier);
    assert!(!grove(arrived).taken);
    let (mut db, _, source) = pollen::open(&mut h)?;
    assert!(!grove(source).visible());
    db.close(32)?;
    drop(db);
    h.db.execute("UPDATE orun_rooms SET dew=$2 WHERE campaign=$1", &[
        &id, &before,
    ])?;
    // Restore the original checkpoint and its matching room digest together.
    // The permanent origin still lives on, even if all local traces were lost.
    h.db.execute(
        "UPDATE wb_home SET family_digest=sha256(convert_to($2,'UTF8')) WHERE campaign=$1",
        &[&id, &before],
    )?;
    h.db.execute(
        "DELETE FROM orun_edits WHERE campaign=$1 AND resource='orun.003.wing'",
        &[&id],
    )?;
    let err = pollen::open(&mut h).err().expect("restored founder");
    assert!(
        err.to_string()
            .contains("bell garden disagrees with registry"),
        "{err:?}"
    );
    Ok(())
}
