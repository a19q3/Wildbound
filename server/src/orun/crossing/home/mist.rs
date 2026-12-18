use super::*;
use common_net::msg::orun::{
    dew::{Decision, Dew, Talk},
    mist::{
        DRINK, FINISH, ROOT, Site,
        Task::{self, *},
    },
    nursery::Care,
};

fn order(s: Snapshot, d: Dew, task: Task) -> Talk {
    Talk {
        id: Uuid::new_v4(),
        epoch: s.epoch,
        sequence: d.sequence,
        individual: d.family.unwrap().veilmist,
        install: None,
        care: Some(Care::Trail(task)),
    }
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn two_observers_join_different_tracks_and_share_one_shutter() -> Result<()> {
    let (h, _wire, mut t) = garden_trial()?;
    for site in [Site::Pool, Site::Saddle, Site::Lamp] {
        let key = site.feet().xy().as_::<i32>().wpos_to_cpos();
        t.load(key);
        assert_eq!(Site::at(site.feet()), Some(site));
        assert!(
            site.supported(|p| t.state.get_block(p)),
            "unsupported {site:?}"
        );
    }
    assert!(!Site::Lamp.supported(|p| {
        let source = common_net::msg::orun::spring::source();
        (p != source.as_::<i32>() - Vec3::unit_z())
            .then(|| t.state.get_block(p))
            .flatten()
    }));
    let mut visit = |host, task: Task, pos, expected| {
        let d = t.room.0.as_ref().unwrap().dew.unwrap();
        let call = order(t.snapshot(), d, task);
        let (peer, actor) = if host {
            (&mut t.a, h.admin)
        } else {
            (&mut t.b, h.guest)
        };
        t.state
            .ecs()
            .write_storage::<Pos>()
            .get_mut(peer.entity)
            .unwrap()
            .0 = pos;
        peer.game.send(ClientGeneral::OrunDew(call)).unwrap();
        let mut clients = t.state.ecs().write_storage::<Client>();
        let client = clients.get_mut(peer.entity).unwrap();
        let ClientGeneral::OrunDew(received) = wait_for("mist", || client.recv(2).unwrap()) else {
            panic!("missing trail order")
        };
        drop(clients);
        t.room
            .talk(peer.entity, actor, pos, &t.state.terrain(), received, &[
                pos,
            ]);
        let reply = wait_for("trail result", || {
            t.room.drain(&t.state, 14);
            t.room
                .0
                .as_ref()?
                .carrier_replies
                .first()
                .map(|(_, _, r)| *r)
        });
        assert_eq!(reply.result, expected, "{task:?}");
        t.sync();
        if expected != Decision::Declined {
            let after = t.room.0.as_ref().unwrap().dew.unwrap();
            for p in [&mut t.a, &mut t.b] {
                while p.dew != Some(after) {
                    p.next();
                }
            }
        }
    };
    visit(true, Print, Site::Lamp.feet(), Decision::Declined);
    visit(false, Dew, Site::Saddle.feet(), Decision::Surveyed);
    visit(true, Weave, Site::Lamp.feet(), Decision::Declined);
    visit(true, Print, Site::Pool.feet(), Decision::Surveyed);
    visit(false, Weave, Site::Lamp.feet(), Decision::Shaded);
    visit(true, Pick, Site::Lamp.feet(), Decision::Declined);
    visit(true, Light, Site::Lamp.feet(), Decision::Surveyed);
    visit(false, Screen, Site::Lamp.feet(), Decision::Surveyed);
    assert_eq!(t.a.dew, t.b.dew);
    let f = t.b.dew.unwrap().family.unwrap();
    assert!(f.lane.covered && f.shaded && f.lane.matched());
    assert_eq!(f.pods, 1);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn the_missing_shift_survives_a_loaded_restart_and_pays_only_one_pod() -> Result<()> {
    let mut h = Home::new()?;
    let (mut db, mut s, mut d) = stable::founder(&mut h)?;
    let actor = h.guest;
    let family = |d: Dew| d.family.unwrap();
    let id = family(d).veilmist;
    let visit =
        |db: &mut Ledger, s, d, task| stable::issue(db, s, d, actor, id, Some(Care::Trail(task)));
    let floor = s.fill;
    let mut frames = vec![d];
    for task in [Print, Dew, Weave] {
        (s, d) = visit(&mut db, s, d, task)?;
    }
    assert_eq!((s.fill, family(d).pods), (floor, 1));
    frames.push(d);
    for _ in 0..30 {
        (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    }
    assert_eq!(family(d).lane.leg, 0);
    let loaded = DRINK + 36;
    for tick in 1..=loaded {
        (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
        if tick == 108 || tick == loaded {
            frames.push(d);
        }
    }
    assert_eq!(family(d).lane.leg, loaded);
    db.close(2)?;
    drop(db);
    let (mut db, mut s, mut d) = pollen::open(&mut h)?;
    assert_eq!(family(d).lane.leg, loaded);
    let water = s.jug;
    for tick in loaded + 1..=FINISH {
        (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
        assert_eq!(family(d).lane.ripe, tick == FINISH);
        if tick == ROOT + 20 || tick == FINISH {
            frames.push(d);
        }
    }
    assert_eq!(water, s.jug);
    let pick = order(s, d, Pick);
    let (_, change) = db.handle_carrier(s, actor, pick, true)?;
    (s, d) = change.unwrap();
    assert_eq!(family(d).pods, 2);
    assert!(visit(&mut db, s, d, Pick).is_err());
    let (reply, change) = db.handle_carrier(s, actor, pick, false)?;
    assert!(reply.replay && change.is_none());
    for task in [Light, Screen] {
        (s, d) = visit(&mut db, s, d, task)?;
    }
    for _ in 0..FINISH {
        (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    }
    assert!(!family(d).lane.ripe);
    (s, d) = stable::issue(&mut db, s, d, actor, id, Some(Care::Bond))?;
    assert_eq!(family(d).keeper, Some(actor));
    assert!(!family(d).lane.covered);
    assert!(stable::issue(&mut db, s, d, h.admin, id, Some(Care::Trail(Screen))).is_err());
    (s, d) = visit(&mut db, s, d, Screen)?;
    assert_eq!(family(d).pods, 1);
    assert_eq!(s.fill, floor);

    // A second dusk pays the balance of the nursery meal without
    // harvesting the herbs at A. Incubation takes the parent off duty.
    (s, d) = db.dew_tick(s, 1. / 30., false, None)?.unwrap();
    assert!(!family(d).lane.spent);
    for _ in 0..FINISH {
        (s, d) = db.dew_tick(s, 1. / 30., true, None)?.unwrap();
    }
    (s, d) = visit(&mut db, s, d, Pick)?;
    assert_eq!(family(d).pods, common_net::msg::orun::nursery::MEAL);
    let day = d.individual;
    (s, d) = stable::issue(&mut db, s, d, actor, day, Some(Care::Pair([day, id])))?;
    assert!(family(d).egg.is_some() && !family(d).lane.covered);
    assert_eq!(family(d).pods, 0);
    assert!(visit(&mut db, s, d, Screen).is_err());
    db.close(3)?;
    if let Some(dir) = std::env::var_os("ORUN_MIST_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("lane.ron"),
            ron::to_string(&frames)?,
        )?;
    }
    Ok(())
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE"]
fn transfer_leaves_the_plant_and_the_shift_in_the_source_garden() -> Result<()> {
    let mut a = Home::new()?;
    let actor = a.guest;
    let mut b = stable::target(actor)?;
    let (mut to, s, d) = stable::founder(&mut b)?;
    stable::issue(
        &mut to,
        s,
        d,
        b.guest,
        d.family.unwrap().veilmist,
        Some(Care::Shade),
    )?;
    let (mut from, mut s, mut d) = stable::founder(&mut a)?;
    let id = d.family.unwrap().veilmist;
    for task in [Dew, Print, Weave] {
        (s, d) = stable::issue(&mut from, s, d, actor, id, Some(Care::Trail(task)))?;
    }
    (s, d) = from.dew_tick(s, 1. / 30., true, None)?.unwrap();
    (s, d) = stable::issue(&mut from, s, d, actor, id, Some(Care::Bond))?;
    (s, d) = stable::issue(&mut from, s, d, actor, id, Some(Care::Trail(Screen)))?;
    assert!(!d.family.unwrap().lane.ripe);
    let assignment = |h: &mut Home| -> Result<(String, String)> {
        let row = h.db.query_one(
            "SELECT world,purpose FROM wb_assignment WHERE asset=$1::text::uuid",
            &[&id.to_string()],
        )?;
        Ok((row.get(0), row.get(1)))
    };
    assert_eq!(
        assignment(&mut a)?,
        (a.profile.campaign.clone(), "work".into())
    );
    for i in 1..=50 {
        if let Some(frame) =
            from.run_carrier(s, std::time::Duration::from_millis(200), true, None)?
        {
            (s, d) = frame;
        }
        assert_eq!(d.family.unwrap().lane.ripe, i == 50);
    }
    let pending = order(s, d, Pick);
    stable::request(&mut a, id, &b)?;
    let (s, left) = from.move_pulse()?.unwrap();
    let garden = left.family.unwrap();
    assert_ne!(garden.veilmist, id);
    assert!(garden.lane.ripe && !garden.lane.covered);
    assert_eq!(
        from.handle_carrier(s, actor, pending, true)?.0.result,
        Decision::Declined
    );
    let (_, picked) = stable::issue(
        &mut from,
        s,
        left,
        a.admin,
        garden.veilmist,
        Some(Care::Trail(Pick)),
    )?;
    assert_eq!(picked.family.unwrap().pods, garden.pods + 1);
    let (_, arrived) = to.move_pulse()?.unwrap();
    let migrant = arrived.family.unwrap();
    assert_eq!((migrant.veilmist, migrant.keeper), (id, Some(actor)));
    assert_eq!(migrant.lane, Default::default());
    assert_eq!(
        assignment(&mut b)?,
        (b.profile.campaign.clone(), "home".into())
    );
    assert!(to.move_pulse()?.is_none());
    from.close(2)?;
    to.close(2)?;
    Ok(())
}
