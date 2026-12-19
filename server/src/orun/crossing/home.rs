//! Real ledger sessions and native connections after JoyID admission.
//! The issuer tests race the authenticated calls that create reservations.
mod arch;
mod stable;
mod jobs;
mod workshop;
mod crowd;
mod mill;
mod barter;
mod pollen;
mod range;
mod spring;
mod mist;
mod firstlight;
mod wild;
mod wing;
mod voyage;
mod watch;
mod away;
mod replay;
use super::*;
use crate::orun::ledger::{Ledger, Phase};
use postgres::{Client as Pg, NoTls};

struct Home {
    dsn: String,
    db: Pg,
    profile: Profile,
    admin: Uuid,
    resident: Uuid,
    guest: Uuid,
}

impl Home {
    fn new() -> Result<Self> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|s| s.starts_with("wildbound_test"))
        );
        let mut db = Pg::connect(&dsn, NoTls)?;
        crate::orun::ledger::ensure_schema(
            &mut db, "test-signin", include_str!("../../../../signin/schema.sql"),
        )?;
        let mut tx = db.transaction()?;
        let [admin, resident, guest] = [(); 3].map(|_| Uuid::new_v4());
        for player in [admin, resident, guest] {
            tx.execute(
                "INSERT INTO wb_player(id,network,account_lock) \
                 VALUES($1::text::uuid,'testnet',uuid_send($1::text::uuid))",
                &[&player.to_string()],
            )?;
        }
        let campaign: String = tx
            .query_one(
                "INSERT INTO wb_home(administrator) VALUES($1::text::uuid) RETURNING campaign",
                &[&admin.to_string()],
            )?
            .get(0);
        tx.execute(
            "INSERT INTO wb_member(campaign,player,seat,role) VALUES
          ($1,$2::text::uuid,1,'resident'),($1,$3::text::uuid,2,'visitor')",
            &[&campaign, &resident.to_string(), &guest.to_string()],
        )?;
        tx.commit()?;
        Ok(Self {
            dsn,
            db,
            profile: common_net::msg::orun_profile(campaign),
            admin,
            resident,
            guest,
        })
    }

    fn reserve(&mut self) -> Result<Uuid> {
        let instance = Uuid::new_v4();
        self.db.query_one(
            "UPDATE wb_home SET instance=$2::text::uuid,generation=generation+1,phase='pending',
          lease_until=clock_timestamp()+interval '2 minutes',join_until=NULL
          WHERE campaign=$1 AND (phase='idle' OR lease_until<=clock_timestamp()) RETURNING \
             generation",
            &[&self.profile.campaign, &instance.to_string()],
        )?;
        Ok(instance)
    }

    fn phase(&mut self) -> String {
        self.db
            .query_one("SELECT phase FROM wb_home WHERE campaign=$1", &[&self
                .profile
                .campaign])
            .unwrap()
            .get(0)
    }
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn official_rosters_replace_private_seats_on_the_worker() -> Result<()> {
    let mut f = Home::new()?;
    let instance = f.reserve()?;
    let mut tx = f.db.transaction()?;
    let id = &f.profile.campaign;
    tx.execute(
        "INSERT INTO wb_world(campaign,issuer,title,endpoint)
         VALUES($1,'https://issuer.example.test',$1,'test.invalid:24114')",
        &[id],
    )?;
    tx.execute(
        "INSERT INTO wb_world_resident(campaign,player) VALUES($1,$2::text::uuid)",
        &[id, &f.guest.to_string()],
    )?;
    let lease = crate::orun::home::claim(&mut tx, id, &f.admin.to_string(), instance, false)?;
    assert_eq!(lease.members, [f.guest].into());
    assert_eq!(lease.residents, lease.members);
    tx.rollback()?;
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn official_workshop_grant_stops_at_the_survey_marks_and_revokes_in_flight() -> Result<()> {
    use common::orun::work::Tile::*;
    let mut f = Home::new()?;
    let id = f.profile.campaign.clone();
    f.db.execute(
        "INSERT INTO wb_world(campaign,issuer,title,endpoint)
         VALUES($1,'https://work.example.test',$1,'work.invalid:24114')", &[&id],
    )?;
    f.db.execute(
        "INSERT INTO wb_world_resident(campaign,player) VALUES($1,$2::text::uuid)",
        &[&id, &f.guest.to_string()],
    )?;
    f.db.execute("INSERT INTO wb_workshop VALUES($1,129,385,24)", &[&id])?;
    let instance = f.reserve()?;
    let (mut db, mut s) = Ledger::hosted(&f.dsn, &f.profile, f.admin, instance)?;
    let (epoch, _) = db.heartbeat(true, 1)?;
    let cell = |x,y,h| orun::world(Vec2::new(x,y)).with_z(orun::SEA+h);
    let mut apply = |player, intent, outcome| -> Result<()> {
        let command = Command { id: Uuid::new_v4(), expected: s.revision, intent };
        let (after, ack) = db.execute(player, epoch, command, None)?;
        assert_eq!(ack.outcome, outcome, "{intent:?}");
        if outcome == Outcome::HostOnly { assert_eq!(after.revision, s.revision); }
        s = after;
        Ok(())
    };
    let p = f.guest;
    apply(f.resident, work(cell(124,385,23), Cut), Outcome::HostOnly)?;
    apply(p, work(cell(123,385,23), Cut), Outcome::HostOnly)?;
    apply(p, work(cell(124,385,20), Cut), Outcome::HostOnly)?;
    apply(p, work(cell(124,385,33), Cut), Outcome::HostOnly)?;
    // Even a shed without a deck includes a saw bench. Earthworks
    // rights alone cannot replace the shared design with one.
    apply(p, Intent::Drawing(orun::work::plan::Request::Landing {
        site: orun::work::plan::Site {anchor: cell(128,385,24), turn: 0},
        design: orun::work::plan::Landing {length: 0, masonry: true, mirror: false},
    }), Outcome::HostOnly)?;
    apply(p, work(cell(124,385,25), Deck), Outcome::HostOnly)?;
    apply(p, work(cell(124,385,24), SplitBlock), Outcome::HostOnly)?;
    // The public sluice follows residency, independently of the workshop.
    apply(f.resident, Intent::SetSluice { diverted: true }, Outcome::HostOnly)?;
    apply(p, Intent::SetSluice { diverted: true }, Outcome::Opened)?;
    for x in 125..131 {
        apply(p, work(cell(x,385,23), Cut), Outcome::Excavated)?;
    }
    apply(p, work(cell(124,385,24), Footing), Outcome::Founded)?;
    let batch = work(cell(124,385,25), Press);
    apply(p, batch, Outcome::Built)?;
    f.db.execute("DELETE FROM wb_workshop WHERE campaign=$1", &[&id])?;
    apply(p, batch, Outcome::HostOnly)?;
    apply(p, Intent::SetSluice { diverted: false }, Outcome::Closed)?;
    f.db.execute("DELETE FROM wb_world_resident WHERE campaign=$1 AND player=$2::text::uuid",
        &[&id, &p.to_string()])?;
    apply(p, Intent::SetSluice { diverted: true }, Outcome::HostOnly)?;
    assert_eq!((s.fill, s.bricks), (2, None));
    db.close(2)?;
    Ok(())
}

fn public_workshop() -> Result<(Home, Wire, Trial)> {
    workshop_with(&[])
}

fn registered_workshop(extra: &[Uuid]) -> Result<Home> {
    let mut f = Home::new()?;
    let id = f.profile.campaign.clone();
    f.db.execute(
        "INSERT INTO wb_world(campaign,issuer,title,endpoint)
         VALUES($1,'https://studio.example.test',$1,'studio.invalid:24114')", &[&id],
    )?;
    for player in extra {
        f.db.execute("INSERT INTO wb_player(id,network,account_lock)
            VALUES($1::text::uuid,'testnet',uuid_send($1::text::uuid))", &[&player.to_string()])?;
    }
    for player in [f.resident, f.guest].into_iter().chain(extra.iter().copied()) {
        f.db.execute(
            "INSERT INTO wb_world_resident(campaign,player) VALUES($1,$2::text::uuid)",
            &[&id, &player.to_string()],
        )?;
    }
    f.db.execute("INSERT INTO wb_workshop VALUES($1,128,385,24,true)", &[&id])?;
    Ok(f)
}

fn workshop_with(extra: &[Uuid]) -> Result<(Home, Wire, Trial)> {
    let mut f = registered_workshop(extra)?;
    let mut wire = Wire::listen()?;
    let trial = open_workshop(&mut f, &mut wire)?;
    Ok((f, wire, trial))
}

fn open_workshop(f: &mut Home, wire: &mut Wire) -> Result<Trial> {
    open_workshop_at(f, wire, 128)
}

fn open_workshop_at(f: &mut Home, wire: &mut Wire, east: i32) -> Result<Trial> {
    let instance = f.reserve()?;
    let mut state = State::server(
        State::pools(GameMode::Server),
        MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
        Arc::new(TerrainChunk::water(0)),
        |_| {},
    );
    state.ecs_mut().register::<Client>();
    state.ecs_mut().register::<Presence>();
    crate::events::register_event_busses(state.ecs_mut());
    let mut room = Room::hosted(f.profile.clone(), instance, f.dsn.clone()).unwrap();
    regenerate(&mut state, &room);
    let mut a = wire.join(&mut state, &room, f.resident, false)?;
    sync(&mut room, &state, "active");
    let mut b = wire.join(&mut state, &room, f.guest, false)?;
    sync(&mut room, &state, "active");
    for peer in [&mut a, &mut b] {
        peer.synced(&room);
        assert!(peer.events.borrow().iter().any(|e| e["update"]["workshops"].as_array()
            .is_some_and(|rows| rows.iter().any(|w| w["east"] == east))));
    }
    Ok(Trial {state, room, a, b})
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn two_official_residents_share_a_press_without_host_powers() -> Result<()> {
    use common::orun::work::Tile::*;
    let (mut f, _wire, mut t) = public_workshop()?;
    let id = f.profile.campaign.clone();
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    for x in [124, 123] {
        for y in [382, 383, 384] {
            t.stand(true, cell(122, y));
            t.submit(true, work(cell(x, y) - up, Cut), Outcome::Excavated);
        }
    }
    let base = cell(124, 385);
    t.stand(true, cell(122, 385));
    t.submit(true, work(base, Footing), Outcome::Founded);
    t.submit(true, work(base + up, Press), Outcome::Built);
    t.stand(false, cell(122, 386));
    t.submit(false, work(base + up, Press), Outcome::Pressed);
    assert_eq!(t.snapshot().bricks, Some(4));
    t.submit(false, work(cell(122, 387) - up, Cut), Outcome::HostOnly);
    assert_eq!(t.snapshot().fill, 0);
    // Neither builder is the administrator. The second resident places
    // the first one's drawing, then loses permission between two parts.
    use common::orun::work::{Edit, plan::{Request, Site}};
    let trace = Request::Trace { first: base, last: base + up };
    t.submit(true, Intent::Drawing(trace), Outcome::PlanSaved);
    let anchor = cell(124,386);
    let pin = |anchor| Intent::Drawing(Request::Pin(Site {anchor, turn: 0}));
    t.submit(false, pin(cell(122,387)), Outcome::HostOnly);
    t.submit(false, pin(anchor), Outcome::PlanPinned);
    assert_eq!(t.snapshot().joinery.drawing.unwrap().author, f.resident);
    t.submit(true, work(base + up, Cut), Outcome::Reclaimed);
    t.submit(true, work(base, Cut), Outcome::Reclaimed);
    let part = |pos,tile| Intent::FitPart(Edit {pos,tile});
    t.submit(true, part(anchor, Footing), Outcome::Founded);
    let machine = part(anchor+up, Press);
    // A press is an earthwork. Moving the plot withdraws the actual right
    // even if a heartbeat observes the change before the in-flight edit.
    let crew = [f.resident, f.guest];
    f.db.execute("UPDATE wb_workshop SET east=148 WHERE campaign=$1",&[&id])?;
    t.submit(false, machine, Outcome::HostOnly);
    assert_eq!(t.snapshot().fill, 2);
    // Observe both publications before retrying with the restored grant.
    super::joinery::advance(&mut t,crew,1)?;
    assert!(!t.room.0.as_ref().unwrap().home.as_ref().unwrap()
        .permits(f.guest, |site| site.permits(Edit { pos: anchor+up, tile: Press })));
    f.db.execute("UPDATE wb_workshop SET east=128 WHERE campaign=$1",&[&id])?;
    super::joinery::advance(&mut t,crew,1)?;
    t.submit(false, machine, Outcome::Built);
    assert_eq!((t.snapshot().fill,t.snapshot().bricks), (0,Some(4)));
    t.submit(false, Intent::Drawing(Request::Lift), Outcome::PlanLifted);
    // The pivot is inside the workshop on both attempts. The last leg
    // crosses the north boundary on the first attempt.
    let draft = |south| Intent::Drawing(Request::Span {
        site: Site { anchor: cell(124,south), turn: 1 },
        design: orun::work::plan::Span { length: 8, ..Default::default() },
    });
    t.submit(false, draft(386), Outcome::HostOnly);
    assert_eq!(t.snapshot().joinery.drawing.unwrap().author, f.resident);
    t.submit(false, draft(387), Outcome::PlanPinned);
    assert_eq!(t.snapshot().joinery.drawing.unwrap().author, f.guest);
    t.submit(true, Intent::Drawing(Request::Lift), Outcome::PlanLifted);
    // The bench is inside the grant, the second deck would be outside.
    // Shorten the same draft and another resident can lift it.
    let shed = |length| Intent::Drawing(Request::Landing {
        site: Site {anchor: base, turn: 0},
        design: orun::work::plan::Landing {length, ..Default::default()},
    });
    let previous = t.snapshot();
    t.submit(false, shed(2), Outcome::HostOnly);
    assert_eq!(t.snapshot().joinery.drawing, previous.joinery.drawing);
    t.submit(false, shed(1), Outcome::PlanPinned);
    assert_eq!(t.snapshot().joinery.drawing.unwrap().author, f.guest);
    t.submit(true, Intent::Drawing(Request::Lift), Outcome::PlanLifted);
    t.submit(true, work(anchor+up, Cut), Outcome::Reclaimed);
    t.submit(true, work(anchor, Cut), Outcome::Reclaimed);
    t.submit(true, work(base, Footing), Outcome::Founded);
    let plant = work(cell(124,386), Coppice);
    let split = work(cell(124,387), SplitBlock);
    t.stand(true,cell(122,387));
    t.submit(true,split,Outcome::Built);
    t.submit(false,plant,Outcome::Built);
    super::joinery::advance(&mut t,crew,46)?;
    t.submit(false,plant,Outcome::HarvestLogs);
    t.submit(true,split,Outcome::Sawing);
    t.submit(false,split,Outcome::Working);
    super::joinery::advance(&mut t,crew,31)?;
    let old = t.snapshot().revision;
    t.submit(false,split,Outcome::BoardsReady);
    let duplicate = Command { id: Uuid::new_v4(), expected: old, intent: split };
    t.send(true,duplicate);
    replies(&mut t.room,&t.state,10,duplicate.id);
    t.sync();
    t.ack(true,duplicate,Outcome::Stale,false);
    assert_eq!((t.snapshot().logs,t.snapshot().joinery.boards), (1,Some(2)));
    let column = base + up;
    let refit = |from,tile| Intent::Refit(orun::work::Refit { from, edit:Edit { pos:column, tile } });
    t.stand(true,cell(122,385));
    t.submit(true,work(column,Post),Outcome::Built);
    t.submit(false,refit(Post,Pier),Outcome::Refitted);
    let reclaim = Intent::Reclaim(Edit {pos: column, tile: Pier});
    t.submit(false,reclaim,Outcome::Reclaimed);
    t.submit(true,work(column,Pier),Outcome::Built);
    assert_eq!((t.snapshot().bricks, t.snapshot().joinery.boards), (Some(3),Some(2)));
    f.db.execute("UPDATE wb_workshop SET timber=false WHERE campaign=$1",&[&id])?;
    t.submit(false,refit(Pier,Post),Outcome::HostOnly);
    t.submit(false,reclaim,Outcome::HostOnly);
    assert_eq!((t.snapshot().bricks, t.snapshot().joinery.boards), (Some(3),Some(2)));
    t.stand(true,cell(122,387));
    t.submit(true,split,Outcome::HostOnly);
    assert_eq!(t.snapshot().logs,1);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn a_new_instance_fences_the_connected_writer() -> Result<()> {
    let mut f = Home::new()?;
    let old = f.reserve()?;
    let (id, host) = (&f.profile.campaign, f.admin);
    assert!(Ledger::open(&f.dsn, &f.profile, host).is_err());
    assert!(Ledger::hosted(&f.dsn, &f.profile, Uuid::new_v4(), old).is_err());
    let (mut first, s) = Ledger::hosted(&f.dsn, &f.profile, host, old)?;
    assert!(Ledger::hosted(&f.dsn, &f.profile, host, old).is_err());
    assert_eq!(first.heartbeat(true, 1)?, (1, Phase::Active));
    let cmd = Command {
        id: Uuid::new_v4(),
        expected: s.revision,
        intent: Intent::FellOrchardTree,
    };
    let (after, receipt) = first.execute(f.resident, 1, cmd, None)?;
    assert_eq!(receipt.outcome, Outcome::Felled);
    f.db.execute(
        "UPDATE wb_home SET lease_until=now()-interval '1 s' WHERE campaign=$1",
        &[id],
    )?;
    assert!(first.heartbeat(true, 2).is_err());
    let next = f.reserve()?;
    let (mut second, resumed) = Ledger::hosted(&f.dsn, &f.profile, host, next)?;
    assert_eq!(
        (resumed.revision, resumed.logs, resumed.epoch),
        (after.revision, 1, 2)
    );
    assert_eq!(second.heartbeat(true, 3)?, (2, Phase::Active));
    // Both sockets still work. Publication, spending and closing are fenced.
    assert_eq!(first.db.query_one("SELECT 1", &[])?.get::<_, i32>(0), 1);
    assert!(
        first
            .execute(
                host,
                1,
                Command {
                    id: Uuid::new_v4(),
                    expected: resumed.revision,
                    intent: Intent::SetSluice { diverted: true }
                },
                None
            )
            .is_err()
    );
    assert!(first.close(4).is_err());
    assert!(Ledger::recover(&f.dsn, &f.profile, host, old).is_err());
    assert_eq!(f.phase(), "active");
    assert!(second.execute(f.resident, 2, cmd, None)?.1.replay);
    assert_eq!(second.heartbeat(true, 5)?, (2, Phase::Active));
    second.close(6)?;
    assert_eq!(f.phase(), "idle");
    println!("home epochs 1 -> 2, stale writes rejected, one log retained");
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn eviction_preserves_one_grace_deadline_and_the_saved_tick() -> Result<()> {
    let mut f = Home::new()?;
    let a = f.reserve()?;
    let (mut running, _) = Ledger::hosted(&f.dsn, &f.profile, f.admin, a)?;
    assert_eq!(running.heartbeat(true, 790)?, (1, Phase::Active));
    let id = f.profile.campaign.clone();
    f.db.execute(
        "UPDATE orun_rooms SET heartbeat=clock_timestamp()-interval '54 seconds' WHERE campaign=$1",
        &[&id],
    )?;
    f.db.execute(
        "UPDATE wb_home SET lease_until=now()-interval '1 second' WHERE campaign=$1",
        &[&id],
    )?;
    let b = f.reserve()?;
    let (mut replacement, _) = Ledger::hosted(&f.dsn, &f.profile, f.admin, b)?;
    let (_, phase) = replacement.heartbeat(false, 1)?;
    assert!(matches!(phase,Phase::Grace(d) if d.as_secs()<=36 && d.as_secs()>20));
    let cursor = |db: &mut Pg| -> Result<(i64, String)> {
        let r = db.query_one(
            "SELECT last_tick,grace_end::text FROM orun_rooms WHERE campaign=$1",
            &[&id],
        )?;
        Ok((r.get(0), r.get(1)))
    };
    let (ticks, limit) = cursor(&mut f.db)?;
    assert_eq!(ticks, 791);
    drop(replacement);
    let (mut again, _) = Ledger::recover(&f.dsn, &f.profile, f.admin, b)?;
    again.heartbeat(false, 3)?;
    assert_eq!(cursor(&mut f.db)?, (793, limit));
    // A late return between the final two heartbeat samples must drain.
    f.db.execute(
        "UPDATE orun_rooms SET grace_end=now()-interval '1 second' WHERE campaign=$1",
        &[&id],
    )?;
    assert_eq!(again.heartbeat(true, 4)?, (2, Phase::Suspended));
    assert_eq!(f.phase(), "draining");
    again.close(5)?;
    assert_eq!(f.phase(), "idle");
    let c = f.reserve()?;
    let (mut last, s) = Ledger::hosted(&f.dsn, &f.profile, f.admin, c)?;
    assert_eq!(s.epoch, 3);
    assert_eq!(last.heartbeat(true, 1)?, (3, Phase::Active));
    assert_eq!(
        f.db.query_one("SELECT last_tick FROM orun_rooms WHERE campaign=$1", &[&id])?
            .get::<_, i64>(0),
        795
    );
    last.close(2)?;
    Ok(())
}

fn sync(room: &mut Room, state: &State, phase: &str) {
    wait_for(phase, || {
        room.drain(state, 9);
        // A heartbeat can also move water across the doorway. A phase
        // change waits for the corresponding native block changes.
        state.apply_terrain_changes(|_, _| {});
        room.publish(state, 9);
        let r = room.0.as_ref().unwrap();
        (match phase {
            "active" => r.live(),
            "grace" => matches!(r.status(Instant::now()), OrunStatus::HostAway { .. }),
            "drain" => room.retired(),
            "removed" => r.live() && r.home.as_ref().unwrap().members.len() == 1,
            "tread" => r.builder.is_some(),
            _ => false,
        })
        .then_some(())
    });
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn resident_stays_after_admin_then_visitor_cannot_wake() -> Result<()> {
    let mut f = Home::new()?;
    let instance = f.reserve()?;
    let mut wire = Wire::listen()?;
    let mut state = State::server(
        State::pools(GameMode::Server),
        MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
        Arc::new(TerrainChunk::water(0)),
        |_| {},
    );
    state.ecs_mut().register::<Client>();
    state.ecs_mut().register::<Presence>();
    crate::events::register_event_busses(state.ecs_mut());
    let mut room = Room::hosted(f.profile.clone(), instance, f.dsn.clone()).unwrap();
    regenerate(&mut state, &room);
    assert_eq!(room.instance(), Some((instance, 1)));
    assert!(!room.admitted(f.guest));
    assert!(!room.admitted(Uuid::new_v4()));
    let mut resident = wire.join(&mut state, &room, f.resident, false)?;
    sync(&mut room, &state, "active");
    resident.synced(&room);
    let admin = wire.join(&mut state, &room, f.admin, true)?;
    let guest = wire.join(&mut state, &room, f.guest, false)?;
    sync(&mut room, &state, "active");
    let tree = Command {
        id: Uuid::new_v4(),
        expected: 0,
        intent: Intent::FellOrchardTree,
    };
    resident.send(tree);
    resident.submit(&state, &room);
    replies(&mut room, &state, 10, tree.id);
    state.apply_terrain_changes(|_, _| {});
    room.publish(&state, 10);
    resident.expect_receipt(tree, Outcome::Felled, false);
    room.assign_tread(f.admin, common_net::msg::OrunTread {
        epoch: 1,
        expected: 1,
        builder: Some(f.resident),
    });
    sync(&mut room, &state, "tread");
    admin.disconnect(&mut state);
    sync(&mut room, &state, "active");
    assert_eq!(room.0.as_ref().unwrap().builder, None);
    assert_eq!(f.phase(), "active");
    let gate = Command {
        id: Uuid::new_v4(),
        expected: 2,
        intent: Intent::SetSluice { diverted: true },
    };
    resident.send(gate);
    resident.submit(&state, &room);
    // This preflight denial creates no edit and no new revision.
    while resident.receipts.is_empty() {
        resident.next();
    }
    let denied = resident.receipts.remove(0);
    assert_eq!(
        (denied.id, denied.revision, denied.outcome, denied.replay),
        (gate.id, gate.expected, Outcome::HostOnly, false)
    );
    resident.send(tree);
    resident.submit(&state, &room);
    replies(&mut room, &state, 11, tree.id);
    room.publish(&state, 11);
    resident.expect_receipt(tree, Outcome::Felled, true);
    assert_eq!(room.0.as_ref().unwrap().state.logs, 1);
    resident.disconnect(&mut state);
    sync(&mut room, &state, "grace");
    assert_eq!(f.phase(), "grace");
    assert!(!room.admitted(f.guest));
    let back = wire.join(&mut state, &room, f.resident, false)?;
    sync(&mut room, &state, "active");
    assert_eq!(room.0.as_ref().unwrap().state.epoch, 1);
    let mut tx = f.db.transaction()?;
    tx.execute("UPDATE wb_home SET roster=roster+1 WHERE campaign=$1", &[
        &f.profile.campaign,
    ])?;
    tx.execute(
        "DELETE FROM wb_member WHERE campaign=$1 AND role='visitor'",
        &[&f.profile.campaign],
    )?;
    tx.commit()?;
    sync(&mut room, &state, "removed");
    assert!(!room.admitted(f.guest));
    assert!(
        state
            .ecs()
            .read_resource::<EventBus<ClientDisconnectEvent>>()
            .recv_all()
            .any(|ev| ev.0 == guest.entity)
    );
    guest.disconnect(&mut state);
    back.disconnect(&mut state);
    sync(&mut room, &state, "grace");
    f.db.execute(
        "UPDATE orun_rooms SET grace_end=now()-interval '1 second' WHERE campaign=$1",
        &[&f.profile.campaign],
    )?;
    sync(&mut room, &state, "drain");
    assert_eq!(f.phase(), "draining");
    room.stop(13);
    assert_eq!(f.phase(), "idle");
    println!(
        "admin left, resident continued, guest alone entered grace, resident resumed, revoked \
         guest left, room drained"
    );
    Ok(())
}

fn garden_trial() -> Result<(Home, Wire, Trial)> {
    let mut h = Home::new()?;
    let (mut db, _, _) = stable::founder(&mut h)?;
    db.close(2)?;
    drop(db);
    pump_trial(h)
}

fn pump_trial(mut h: Home) -> Result<(Home, Wire, Trial)> {
    let mut wire = Wire::listen()?;
    let mut state = State::server(
        State::pools(GameMode::Server),
        MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
        Arc::new(TerrainChunk::water(0)),
        |_| {},
    );
    state.ecs_mut().register::<Client>();
    state.ecs_mut().register::<Presence>();
    crate::events::register_event_busses(state.ecs_mut());
    let mut room = Room::hosted(h.profile.clone(), h.reserve()?, h.dsn.clone()).unwrap();
    regenerate(&mut state, &room);
    let host = wire.join(&mut state, &room, h.admin, true)?;
    sync(&mut room, &state, "active");
    let guest = wire.join(&mut state, &room, h.guest, false)?;
    sync(&mut room, &state, "active");
    let t = Trial {
        state,
        room,
        a: host,
        b: guest,
    };
    Ok((h, wire, t))
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn two_residents_share_only_a_fully_surveyed_cistern() -> Result<()> {
    use common::orun::{tank::{Op, Plan}, work::Tile};
    use Outcome::*;
    let mut f = registered_workshop(&[])?;
    let id = f.profile.campaign.clone();
    f.db.execute("UPDATE wb_workshop SET east=124 WHERE campaign=$1", &[&id])?;
    let mut wire = Wire::listen()?;
    let mut t = open_workshop_at(&mut f, &mut wire, 124)?;
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    t.submit(true, Intent::FellOrchardTree, Felled);
    t.stand(true, cell(122, 382));
    for x in [123, 124] {
        t.submit(true, work(cell(x, 382) - Vec3::unit_z(), Tile::Cut), Excavated);
    }
    let plan = Plan::new(cell(121, 387), 0);
    t.stand(true, plan.approach());
    t.tank_op(Op::Place(Plan::new(cell(119, 386), 0)), HostOnly);
    let unit = t.tank_op(Op::Place(plan), TankBuilt).id;
    t.stand(true, cell(124, 385));
    t.stand(false, plan.approach());
    let epoch = t.snapshot().epoch;
    assert!(plan.connected());
    t.load(district::terrace::pool_key());
    t.stand(false, cell(258, 329).with_z(orun::SEA + 21));
    t.submit(false, Intent::Tank { epoch, op: Op::Fetch(unit) }, TankLifted);
    t.stand(false, plan.approach());
    t.submit(false, Intent::Tank { epoch, op: Op::Fill(unit) }, TankFilled);
    t.submit(false, Intent::Tank { epoch, op: Op::Water(unit) }, TankWatered);
    assert_eq!(t.snapshot().jug.watered, 1);
    t.submit(false, Intent::Tank { epoch, op: Op::Drain(unit) }, TankDrained);
    t.submit(false, Intent::Tank { epoch, op: Op::Pack(unit) }, TankPacked);
    let next = t.submit(false, Intent::Tank { epoch, op: Op::Place(plan) }, TankBuilt);
    f.db.execute("UPDATE wb_workshop SET timber=false WHERE campaign=$1", &[&id])?;
    t.submit(false, Intent::Tank { epoch, op: Op::Pack(next.id) }, HostOnly);
    assert_eq!(t.inspect_tank().id, next.id);
    t.stop();
    Ok(())
}
