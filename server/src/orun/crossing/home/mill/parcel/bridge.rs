use super::*;
use common::orun::work::{Bill, plan::Span};
use common_net::msg::orun::parcel::Job::{self, *};

fn plot(f: &mut Home, t: &mut Trial, a: bool, x: i32, boards: i64, fill: i64) -> Result<Vec3<i32>> {
    let p = meadow(t, x);
    let view = look(t, a, p);
    let q = act(t, a, p, view, Task::Claim, S::Claimed);
    // Supply a known balance. The neighbouring saw tests produce these
    // boards through the timed input, collection and handoff paths.
    let stock = Bill {
        boards,
        fill,
        ..Default::default()
    };
    f.db.execute(
        "UPDATE orun_parcel SET stock=$3::text::jsonb,revision=revision+1
        WHERE campaign=$1 AND town=$2",
        &[
            &f.profile.campaign,
            &q.town,
            &serde_json::to_string(&stock)?,
        ],
    )?;
    Ok(p + Vec3::unit_z() - Vec3::unit_y())
}

fn job(t: &mut Trial, a: bool, p: Vec3<i32>, j: Job, s: S) -> View {
    let q = look(t, a, p);
    act(t, a, p, q, Task::Bridge(j), s)
}

fn fit(t: &mut Trial, a: bool, q: View) -> View {
    let b = q.bridge.unwrap();
    let next = b.remaining()[0];
    let fit = req(next.pos, Task::Fit(next.tile, b.load.unwrap()), Some(q));
    let outcome = if next.tile == Tile::Footing {
        Outcome::Founded
    } else {
        Outcome::Built
    };
    let status = Status::Land(S::Applied(outcome));
    let done = run(t, a, fit, status).land.unwrap();
    assert!(run(t, a, fit, status).replay);
    assert_eq!(
        done.bridge.unwrap().remaining().len() + 1,
        b.remaining().len()
    );
    done
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn two_foremen_copy_one_bridge_and_revoke_only_one_carrier() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let p = plot(&mut f, &mut t, true, 144, 5, 0)?;
    let r = plot(&mut f, &mut t, false, 208, 3, 4)?;
    let start = t.snapshot();
    let span = Span {
        length: 3,
        ..Default::default()
    };
    let mine = look(&mut t, true, p);
    act(&mut t, true, p, mine, Task::Fund(span, 3), S::Outside);
    act(
        &mut t,
        true,
        p + Vec3::unit_z(),
        mine,
        Task::Fund(span, 1),
        S::Refused(Outcome::Bearing),
    );
    let contract = req(p, Task::Fund(span, 1), Some(mine));
    let paid = run(&mut t, true, contract, Status::Land(S::Funded))
        .land
        .unwrap();
    assert_eq!(paid.stock, Bill::default());
    assert!(run(&mut t, true, contract, Status::Land(S::Funded)).replay);
    act(&mut t, true, p, paid, Task::Work(Tile::Post), S::Pinned);
    let copy = look(&mut t, false, p).bridge.unwrap();
    assert!(!copy.authorised);
    job(&mut t, false, p, Lift, S::Closed);
    job(&mut t, false, p, Offer, S::Volunteer);
    job(&mut t, true, p, Assign, S::Granted);
    let a = job(&mut t, false, p, Lift, S::Lifted);
    let a = fit(&mut t, false, a);
    let carry = req(p, Task::Bridge(Lift), Some(a));
    let cargo = run(&mut t, false, carry, Status::Land(S::Lifted))
        .land
        .unwrap();
    let token = cargo.bridge.unwrap().load.unwrap();
    assert!(cargo.cargo.is_none());
    assert!(look(&mut t, true, p).bridge.unwrap().load.is_none());
    job(&mut t, true, p, Clear, S::Busy);
    job(&mut t, true, p, Dismiss, S::Revoked);
    let next = copy.remaining()[1];
    let stale = req(next.pos, Task::Fit(next.tile, token), Some(cargo));
    run(&mut t, false, stale, Status::Land(S::Changed));
    let guest = look(&mut t, false, p);
    act(
        &mut t,
        false,
        next.pos,
        guest,
        Task::Fit(next.tile, token),
        S::Closed,
    );
    assert!(run(&mut t, false, carry, Status::Land(S::Lifted)).replay);

    let id = &f.profile.campaign;
    let mut lock = f.db.transaction()?;
    lock.query_one("SELECT 1 FROM orun_rooms WHERE campaign=$1 FOR UPDATE", &[
        id,
    ])?;
    lock.query_one(
        "SELECT 1 FROM orun_parcel WHERE campaign=$1 AND town=$2 FOR UPDATE",
        &[id, &paid.town],
    )?;
    let second = look(&mut t, false, r);
    act(
        &mut t,
        false,
        r,
        second,
        Task::Fund(copy.span, 1),
        S::Refused(Outcome::NeedBoards),
    );
    let local = Span {
        footings: true,
        ..copy.span
    };
    let q = act(&mut t, false, r, second, Task::Fund(local, 1), S::Funded);
    assert_eq!(q.stock, Bill::default());
    job(&mut t, false, r, Lift, S::Busy);
    job(&mut t, true, r, Offer, S::Volunteer);
    job(&mut t, false, r, Assign, S::Granted);
    let load = job(&mut t, true, r, Lift, S::Lifted);
    act(
        &mut t,
        true,
        r,
        load,
        Task::Fit(Tile::Post, token),
        S::Closed,
    );
    act(
        &mut t,
        true,
        r,
        load,
        Task::Fit(Tile::Floor, load.bridge.unwrap().load.unwrap()),
        S::Closed,
    );
    let mut q = fit(&mut t, true, load);
    while !q.bridge.unwrap().remaining().is_empty() {
        let load = job(&mut t, true, r, Lift, S::Lifted);
        q = fit(&mut t, true, load);
    }
    // The second crew has installed every post, footing and tread while
    // a different connection still owns both global and first-lot locks.
    assert_eq!(
        lock.query_one(
            "SELECT count(*) FROM orun_parcel_cell WHERE campaign=$1 AND parcel=$2::text::uuid",
            &[id, &second.stamp.site.to_string()]
        )?
        .get::<_, i64>(0),
        5
    );
    assert_eq!(
        lock.query_one(
            "SELECT count(*) FROM orun_mill_receipt WHERE campaign=$1 AND common_revision IS NOT \
             NULL",
            &[id]
        )?
        .get::<_, i64>(0),
        0
    );
    lock.rollback()?;
    let done = job(&mut t, false, r, Clear, S::Cleared);
    assert_eq!(done.stock, Bill::default());
    job(&mut t, false, p, Return(token), S::Restowed);
    let back = job(&mut t, true, p, Clear, S::Cleared);
    assert_eq!(back.stock.boards, 4);
    let resume = act(&mut t, true, p, back, Task::Fund(span, 1), S::Funded);
    assert_eq!(resume.bridge.unwrap().remaining().len(), 4);
    assert_eq!(resume.stock, Bill::default());
    let end = t.snapshot();
    assert_eq!(end.revision, start.revision);
    assert_eq!(
        (end.joinery.boards, end.fill),
        (start.joinery.boards, start.fill)
    );
    let row = f.db.query_one(
        "SELECT count(*),count(delivery) FROM orun_parcel_load
        WHERE campaign=$1 AND project IS NOT NULL",
        &[id],
    )?;
    assert_eq!((row.get::<_, i64>(0), row.get::<_, i64>(1)), (7, 7));
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn a_new_lease_restores_the_paid_part_but_reenrolment_does_not_restore_the_assignment() -> Result<()>
{
    let (mut f, _wire, mut t) = public_workshop()?;
    let p = plot(&mut f, &mut t, true, 144, 5, 0)?;
    let span = Span {
        length: 3,
        ..Default::default()
    };
    let q = look(&mut t, true, p);
    act(&mut t, true, p, q, Task::Fund(span, 1), S::Funded);
    job(&mut t, false, p, Offer, S::Volunteer);
    job(&mut t, true, p, Assign, S::Granted);
    let far = p + Vec3::unit_y() * 2;
    job(&mut t, false, far, Lift, S::Depot);
    let guest = look(&mut t, false, p);
    let pickup = req(p, Task::Bridge(Lift), Some(guest));
    let carried = run(&mut t, false, pickup, Status::Land(S::Lifted))
        .land
        .unwrap();
    let token = carried.bridge.unwrap().load.unwrap();
    t.stop();

    let instance = f.reserve()?;
    let (mut db, _) = Ledger::hosted(&f.dsn, &f.profile, f.admin, instance)?;
    db.heartbeat(false, 1)?;
    let visit = |actor, request| Visit {
        actor,
        request,
        tile: Tile::Cut,
        sheltered: false,
        denial: None,
        clock: 0,
    };
    let inspect = |actor| visit(actor, req(p, Task::Look, None));
    assert!(db.mill(visit(f.guest, pickup))?.0.replay);
    assert_eq!(db.mill(inspect(f.guest))?.0.land, Some(carried));
    let discharged = "UPDATE wb_world_resident SET enrollment=enrollment+1
        WHERE campaign=$1 AND player=$2::text::uuid";
    f.db.execute(discharged, &[&f.profile.campaign, &f.guest.to_string()])?;
    let guest = db.mill(inspect(f.guest))?.0.land.unwrap();
    assert_eq!(guest.bridge.unwrap().load, Some(token));
    assert!(!guest.bridge.unwrap().authorised);
    let old = req(p, Task::Fit(Tile::Post, token), Some(guest));
    assert_eq!(
        db.mill(visit(f.guest, old))?.0.result,
        Status::Land(S::Closed)
    );
    let owner = db.mill(inspect(f.resident))?.0.land.unwrap();
    let recall = req(p, Task::Bridge(Recall), Some(owner));
    let back = db.mill(visit(f.resident, recall))?.0.land.unwrap();
    assert!(back.bridge.unwrap().carrier.is_none());
    assert_eq!(back.stock.boards, 0);
    assert!(db.mill(visit(f.resident, recall))?.0.replay);
    let bounced = req(p, Task::Bridge(Return(token)), Some(back));
    assert_eq!(
        db.mill(visit(f.guest, bounced))?.0.result,
        Status::Land(S::Closed)
    );
    let clear = req(p, Task::Bridge(Clear), Some(back));
    let empty = db.mill(visit(f.resident, clear))?.0.land.unwrap();
    assert_eq!(empty.stock.boards, 5);
    assert!(db.mill(visit(f.resident, clear))?.0.replay);
    assert_eq!(db.mill(inspect(f.resident))?.0.land, Some(empty));
    db.close(2)?;
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn two_builders_get_their_own_prepaid_parts_at_32_64_and_128_connections() -> Result<()> {
    let (mut f, mut wire, mut t) = public_workshop()?;
    let sites = [
        plot(&mut f, &mut t, true, 144, 5, 0)?,
        plot(&mut f, &mut t, false, 208, 3, 4)?,
    ];
    for (i, &p) in sites.iter().enumerate() {
        let q = look(&mut t, i == 0, p);
        let span = Span {
            length: 3,
            footings: i == 1,
            ..Default::default()
        };
        act(&mut t, i == 0, p, q, Task::Fund(span, 1), S::Funded);
    }
    let revision = t.snapshot().revision;
    let Trial {
        mut room,
        mut state,
        a,
        b,
    } = t;
    let ids = super::super::super::crowd::enroll(&mut f, &mut room, &state)?;
    let mut peers = vec![a, b];
    for target in [32, 64, 128] {
        while peers.len() < target {
            peers.push(wire.join(&mut state, &room, ids[peers.len() - 2], false)?);
            if peers.len() % 16 == 0 {
                room.drain(&state, 41);
            }
        }
        sync(&mut room, &state, "active");
        assert_eq!(room.0.as_ref().unwrap().present.len(), target);
        for peer in &mut peers {
            peer.synced(&room);
        }
        let stand = |peer: &Peer, p| {
            state
                .ecs()
                .write_storage::<Pos>()
                .get_mut(peer.entity)
                .unwrap()
                .0 = orun::crew::centre(p + Vec3::unit_x());
        };
        let review = |room: &mut Room, peer: &mut Peer, p, op, expected| {
            stand(peer, p);
            let mut send = |request, result| {
                peer.game.send(ClientGeneral::OrunMill(request)).unwrap();
                submit(room, &state, peer);
                let r = receive(room, &state, peer, request);
                assert_eq!(r.result, Status::Land(result));
                r.land.unwrap()
            };
            let q = send(req(p, Task::Look, None), S::Own);
            if op == Task::Look {
                q
            } else {
                send(req(p, op, Some(q)), expected)
            }
        };
        for (op, success) in [(Offer, S::Volunteer), (Lift, S::Lifted)] {
            let quotes = std::array::from_fn::<_, 2, _>(|i| {
                if op == Offer {
                    review(&mut room, &mut peers[i], sites[i], Task::Look, S::Own)
                } else {
                    review(
                        &mut room,
                        &mut peers[i],
                        sites[i],
                        Task::Bridge(Assign),
                        S::Granted,
                    )
                }
            });
            println!(
                "Orun bridge seed={} peers={target} role=resident order={op:?} revisions={:?}",
                orun::SEED,
                quotes.map(|q| q.stamp.revision)
            );
            // Even the two owners are applicants on the opposite plot.
            let requests: Vec<_> = peers
                .iter()
                .enumerate()
                .map(|(i, peer)| {
                    let lot = 1 - i % 2;
                    stand(peer, sites[lot]);
                    req(sites[lot], Task::Bridge(op), Some(quotes[lot]))
                })
                .collect();
            burst(
                &mut room,
                &state,
                &mut peers,
                &requests,
                Status::Land(success),
                2,
            );
        }
        for (i, &p) in sites.iter().enumerate() {
            let q = review(
                &mut room,
                &mut peers[i],
                p,
                Task::Bridge(Dismiss),
                S::Revoked,
            );
            assert!(q.bridge.unwrap().carrier.is_some());
            let q = review(
                &mut room,
                &mut peers[i],
                p,
                Task::Bridge(Recall),
                S::Restowed,
            );
            assert_eq!(q.bridge.unwrap().remaining().len(), 5);
            assert_eq!(q.stock, Bill::default());
        }
        assert_eq!(room.0.as_ref().unwrap().state.revision, revision);
    }
    let counts = f.db.query_one(
        "SELECT count(*),count(delivery),count(distinct project)
        FROM orun_parcel_load WHERE campaign=$1",
        &[&f.profile.campaign],
    )?;
    assert_eq!([0, 1, 2].map(|i| counts.get::<_, i64>(i)), [6, 6, 2]);
    let total = f.db.query_one(
        "SELECT count(*),count(distinct actor) FROM orun_mill_receipt
        WHERE campaign=$1",
        &[&f.profile.campaign],
    )?;
    assert_eq!((total.get::<_, i64>(0), total.get::<_, i64>(1)), (470, 128));
    room.stop(60);
    for peer in peers {
        peer.disconnect(&mut state);
    }
    Ok(())
}
