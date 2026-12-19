use super::*;
use common::orun::work::Edit;

fn seen(peer: &Peer, p: Vec3<i32>) -> Option<Tile> {
    peer.works.iter().find_map(|patch| patch.tile(p))
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn proximity_and_lease_recovery_follow_the_parcel_even_when_the_room_revision_is_static()
-> Result<()> {
    let (mut f, mut wire, mut t) = public_workshop()?;
    let p = meadow(&mut t, 144);
    let up = Vec3::unit_z();
    let tree = p + up;
    let pit = p - Vec3::unit_y();
    let far = p + Vec3::unit_x() * 320;
    let revision = t.snapshot().revision;
    let q = look(&mut t, true, p);
    let q = act(&mut t, true, p, q, Task::Claim, S::Claimed);
    t.stand(false, far);
    let mut lock = f.db.transaction()?;
    lock.query_one("SELECT 1 FROM orun_rooms WHERE campaign=$1 FOR UPDATE", &[
        &f.profile.campaign,
    ])?;
    let q = place(&mut t, true, pit, q, Tile::Cut, Outcome::Excavated);
    let q = place(&mut t, true, tree, q, Tile::Coppice, Outcome::Built);
    lock.rollback()?;
    assert_eq!(seen(&t.a, tree), Some(Tile::Coppice));
    assert_eq!(seen(&t.a, pit), Some(Tile::Cut));
    // The lookup is a stream barrier. No stale projection is in flight.
    look(&mut t, false, far);
    assert_eq!(seen(&t.b, tree), None);
    look(&mut t, false, p);
    assert_eq!(seen(&t.b, tree), Some(Tile::Coppice));
    let cycle = t.b.works.iter().find_map(|b| b.cycle(tree)).unwrap();
    assert_eq!(t.snapshot().revision, revision);
    t.stop();

    let mut t = open_workshop(&mut f, &mut wire)?;
    t.load(p.xy().wpos_to_cpos());
    let next = look(&mut t, true, tree);
    assert_eq!(next.stamp, q.stamp);
    assert_eq!(t.a.works.iter().find_map(|b| b.cycle(tree)), Some(cycle));
    assert_eq!(t.state.terrain().get(tree).unwrap(), &Tile::Coppice.block());
    assert_eq!(t.state.terrain().get(pit).unwrap(), &Tile::Cut.block());
    assert_eq!(t.snapshot().revision, revision);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn a_lost_delivery_can_be_replayed_and_an_old_reply_cannot_resurrect_a_dismantled_post()
-> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let p = meadow(&mut t, 144);
    let build = p + Vec3::unit_z();
    let q = look(&mut t, true, p);
    let q = act(&mut t, true, p, q, Task::Claim, S::Claimed);
    let key = q.stamp.site.to_string();
    f.db.execute(
        "UPDATE orun_parcel SET stock=jsonb_set(stock,'{boards}','1'::jsonb),revision=revision+1
        WHERE campaign=$1 AND parcel=$2::text::uuid",
        &[&f.profile.campaign, &key],
    )?;
    let q = look(&mut t, true, p);
    let command = req(build, Task::Work(Tile::Post), Some(q));
    let h = t.room.0.as_ref().unwrap().home.as_ref().unwrap();
    let (reply, world, surface) = crate::orun::ledger::mill::apply(
        &mut f.db,
        &f.profile.campaign,
        h.instance,
        h.generation,
        Visit {
            actor: f.resident,
            request: command,
            tile: Tile::Cut,
            clock: 0,
            denial: None,
            sheltered: false,
        },
        false,
    )?;
    assert_eq!(reply.result, Status::Land(S::Applied(Outcome::Built)));
    assert!(world.is_none());
    let lost = surface.unwrap();
    assert_eq!(lost.cells, [(
        Edit {
            pos: build,
            tile: Tile::Post
        },
        None
    )]);
    assert_eq!(seen(&t.a, build), None);
    assert!(run(&mut t, true, command, reply.result).replay);
    assert_eq!(seen(&t.a, build), Some(Tile::Post));
    let q = look(&mut t, true, p);
    assert_eq!(q.stock.boards, 0);
    let q = place(&mut t, true, build, q, Tile::Cut, Outcome::Reclaimed);
    assert_eq!(q.stock.boards, 1);
    let restored = t.room.0.as_ref().unwrap().surfaces[&q.stamp.site].clone();
    let room = t.room.0.as_mut().unwrap();
    room.install_surface(lost.clone(), Some(&t.state));
    assert_eq!(room.work_tile(build), Some(Tile::Cut));
    // Rebuild both committed versions before one native terrain flush.
    room.surfaces.clear();
    room.install_surface(lost, Some(&t.state));
    room.install_surface(restored, Some(&t.state));
    t.sync();
    assert_eq!(t.state.terrain().get(build).unwrap(), &Tile::Cut.block());
    assert!(run(&mut t, true, command, reply.result).replay);
    assert_eq!(seen(&t.a, build), Some(Tile::Cut));
    assert_eq!(look(&mut t, true, p).stock.boards, 1);
    t.stop();
    Ok(())
}

fn seam_site(t: &mut Trial) -> Vec3<i32> {
    let origin = orun::world(Vec2::new(144, 352)).wpos_to_cpos();
    for dx in [0, 1, 2, -1] {
        let key = origin + Vec2::unit_x() * dx;
        t.load(key);
        t.load(key + Vec2::unit_y());
        let terrain = t.state.terrain();
        for x in 4..28 {
            let c = key.cpos_to_wpos() + Vec2::new(x, 31);
            for z in (orun::SEA + 4..orun::SEA + 80).rev() {
                let p = c.with_z(z);
                if !terrain.get(p).is_ok_and(|b| b.is_solid()) {
                    continue;
                }
                // The test peer approaches each socket from the east.
                // A sloping bank can leave that standing cell inside rock.
                let open = [p, p + Vec3::unit_y()].into_iter().all(|q| {
                    let pos = q + Vec3::unit_z();
                    let feet = pos + Vec3::unit_x();
                    terrain.get(feet).is_ok_and(|b| *b == Block::empty())
                        && terrain
                            .get(feet - Vec3::unit_z())
                            .is_ok_and(|b| b.is_solid())
                        && Edit {
                            pos,
                            tile: Tile::Post,
                        }
                        .check(
                            &terrain,
                            orun::crew::centre(feet),
                            Tile::Post.cost(),
                            None,
                            |_| None,
                            |_| false,
                        )
                        .is_ok()
                });
                if open
                    && crate::orun::mill::field(
                        t.room.0.as_ref().unwrap(),
                        &terrain,
                        Area::new(p),
                        None,
                    )
                    .is_none()
                {
                    return p;
                }
                break;
            }
        }
    }
    panic!("no two-chunk plot");
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn a_beam_across_a_chunk_seam_keeps_its_support_and_refunds_once_after_restart() -> Result<()> {
    let (mut f, mut wire, mut t) = public_workshop()?;
    let p = seam_site(&mut t);
    let post = p + Vec3::unit_z();
    let beam = post + Vec3::unit_y();
    let keys = [post, beam].map(|p| p.xy().wpos_to_cpos());
    assert_ne!(keys[0], keys[1]);
    let revision = t.snapshot().revision;
    let q = look(&mut t, true, p);
    let q = act(&mut t, true, p, q, Task::Claim, S::Claimed);
    f.db.execute(
        "UPDATE orun_parcel SET stock=jsonb_set(stock,'{boards}','3'::jsonb),revision=revision+1
        WHERE campaign=$1 AND parcel=$2::text::uuid",
        &[&f.profile.campaign, &q.stamp.site.to_string()],
    )?;
    let q = look(&mut t, true, p);
    let q = place(&mut t, true, post, q, Tile::Post, Outcome::Built);
    let q = place(&mut t, true, beam, q, Tile::Beam, Outcome::Built);
    assert_eq!(q.stock.boards, 0);
    assert_eq!(t.snapshot().revision, revision);
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    // Opposite load order. No observer request is required to restore
    // native collision and the server's support graph.
    t.load(keys[1]);
    t.load(keys[0]);
    assert_eq!(t.state.terrain().get(post).unwrap(), &Tile::Post.block());
    assert_eq!(t.state.terrain().get(beam).unwrap(), &Tile::Beam.block());
    let q = look(&mut t, true, p);
    act(
        &mut t,
        true,
        post,
        q,
        Task::Work(Tile::Cut),
        S::Refused(Outcome::Bearing),
    );
    let cut = req(beam, Task::Work(Tile::Cut), Some(q));
    let q = run(
        &mut t,
        true,
        cut,
        Status::Land(S::Applied(Outcome::Reclaimed)),
    )
    .land
    .unwrap();
    assert_eq!(q.stock.boards, 2);
    assert!(
        run(
            &mut t,
            true,
            cut,
            Status::Land(S::Applied(Outcome::Reclaimed))
        )
        .replay
    );
    let q = place(&mut t, true, post, q, Tile::Cut, Outcome::Reclaimed);
    assert_eq!(q.stock.boards, 3);
    assert_eq!(t.snapshot().revision, revision);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn a_waiting_dig_does_not_occupy_the_other_district_writer() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let a = meadow(&mut t, 144);
    let b = meadow(&mut t, 208);
    let qa = look(&mut t, true, a);
    let qa = act(&mut t, true, a, qa, Task::Claim, S::Claimed);
    let qb = look(&mut t, false, b);
    let qb = act(&mut t, false, b, qb, Task::Claim, S::Claimed);
    assert_ne!(qa.town, qb.town);
    let revision = t.snapshot().revision;
    let mut lock = f.db.transaction()?;
    lock.query_one(
        "SELECT 1 FROM orun_parcel WHERE campaign=$1 AND parcel=$2::text::uuid FOR UPDATE",
        &[&f.profile.campaign, &qa.stamp.site.to_string()],
    )?;
    let dig = req(a, Task::Work(Tile::Cut), Some(qa));
    let started = Instant::now();
    send(&mut t, true, dig);
    // Observe real contention on this test connection before dispatching
    // the other district. Do not depend on a sleep or relative scheduling.
    wait_for("blocked private writer", || {
        let waiting: bool = lock
            .query_one(
                "SELECT EXISTS(SELECT FROM pg_stat_activity
            WHERE datname=current_database() AND pg_backend_pid()=ANY(pg_blocking_pids(pid)))",
                &[],
            )
            .unwrap()
            .get(0);
        waiting.then_some(())
    });
    let free = Instant::now();
    let done = place(&mut t, false, b, qb, Tile::Cut, Outcome::Excavated);
    let free_ms = free.elapsed().as_millis();
    assert_eq!(done.stock.fill, 1);
    assert_eq!(seen(&t.b, b), Some(Tile::Cut));
    assert_eq!(t.room.0.as_ref().unwrap().work_tile(a), None);
    lock.rollback()?;
    let first = read(&mut t, true, dig);
    assert_eq!(first.result, Status::Land(S::Applied(Outcome::Excavated)));
    assert_eq!(first.land.unwrap().stock.fill, 1);
    println!(
        "Orun two districts seed={} residents=2 holds=1 independent_ms={free_ms} delayed_ms={} \
         terrain_revision={revision}",
        orun::SEED,
        started.elapsed().as_millis()
    );
    assert_eq!(t.snapshot().revision, revision);
    assert_eq!(seen(&t.a, a), Some(Tile::Cut));
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn a_pre_split_coppice_keeps_its_clock_then_local_air_masks_it_after_another_restart() -> Result<()>
{
    let (mut f, mut wire, mut t) = public_workshop()?;
    let p = meadow(&mut t, 144);
    let q = look(&mut t, true, p);
    act(&mut t, true, p, q, Task::Claim, S::Claimed);
    let tree = p + Vec3::unit_z();
    t.stop();
    // This is the pre-67 projection of a paid coppice. Keep both original
    // journal rows through an upgrade and a subsequent private removal.
    let id = f.profile.campaign.clone();
    let mut tx = f.db.transaction()?;
    let revision: i64 = tx
        .query_one(
            "UPDATE orun_rooms SET revision=revision+1 WHERE campaign=$1 RETURNING revision",
            &[&id],
        )?
        .get(0);
    tx.execute(
        "INSERT INTO orun_edits(campaign,revision,resource,actor,command_id,epoch)
        SELECT campaign,revision,'orun.parcel.v1',$2,$3,epoch FROM orun_rooms WHERE campaign=$1",
        &[&id, &f.resident.to_string(), &Uuid::new_v4().to_string()],
    )?;
    tx.execute(
        "INSERT INTO orun_work(campaign,revision,x,y,z,tile,fill_delta,log_delta,bill,recipe)
        VALUES($1,$2,$3,$4,$5,$6,-1,0,jsonb_build_object('fill',-1),'coppice.v1')",
        &[
            &id,
            &revision,
            &tree.x,
            &tree.y,
            &tree.z,
            &(Tile::Coppice as i16),
        ],
    )?;
    tx.execute(
        "INSERT INTO orun_cycle(campaign,x,y,z,revision,recipe,at_ms,units,sheltered)
        VALUES($1,$2,$3,$4,$5,'coppice.v1',0,0,false)",
        &[&id, &tree.x, &tree.y, &tree.z, &revision],
    )?;
    tx.commit()?;
    let mut t = open_workshop(&mut f, &mut wire)?;
    t.load(tree.xy().wpos_to_cpos());
    let q = look(&mut t, true, tree);
    assert_eq!(seen(&t.a, tree), Some(Tile::Coppice));
    assert!(t.a.works.iter().any(|b| b.cycle(tree).is_some()));
    let q = place(&mut t, true, tree, q, Tile::Cut, Outcome::Reclaimed);
    assert_eq!(q.stock.fill, 1);
    assert_eq!(t.snapshot().revision, revision);
    t.stop();
    let mut t = open_workshop(&mut f, &mut wire)?;
    t.load(tree.xy().wpos_to_cpos());
    let current = look(&mut t, true, tree);
    assert_eq!(current.stock.fill, 1);
    assert_eq!(seen(&t.a, tree), Some(Tile::Cut));
    assert_eq!(t.state.terrain().get(tree).unwrap(), &Block::empty());
    assert!(t.a.works.iter().all(|b| b.cycle(tree).is_none()));
    assert_eq!(
        f.db.query_one("SELECT count(*) FROM orun_work WHERE campaign=$1", &[&id])?
            .get::<_, i64>(0),
        1
    );
    t.stop();
    Ok(())
}
