//! Run surveys and paid edits over the same native stream as the saw.
mod bridge;
mod district;
mod shop;
mod surface;
use super::*;
use common::orun::work::Tile;
use common_net::msg::orun::parcel::{Action as Task, Area, Status as S, View};

fn req(p: Vec3<i32>, task: Task, view: Option<View>) -> Request {
    Request {
        id: Uuid::new_v4(),
        pos: p,
        action: Land(task),
        private: false,
        accepted: view.map(|v| v.stamp),
    }
}
fn look(t: &mut Trial, a: bool, p: Vec3<i32>) -> View {
    let query = req(p, Task::Look, None);
    send(t, a, query);
    let r = read(t, a, query);
    r.land.unwrap_or_else(|| panic!("missing land offer {r:?}"))
}
fn act(t: &mut Trial, a: bool, p: Vec3<i32>, v: View, op: Task, expect: S) -> View {
    run(t, a, req(p, op, Some(v)), Status::Land(expect))
        .land
        .unwrap()
}
fn place(t: &mut Trial, a: bool, p: Vec3<i32>, v: View, tile: Tile, outcome: Outcome) -> View {
    act(t, a, p, v, Task::Work(tile), S::Applied(outcome))
}
fn meadow(t: &mut Trial, x: i32) -> Vec3<i32> {
    let key = orun::world(Vec2::new(x, 352)).wpos_to_cpos();
    t.load(key);
    let grid = t.state.terrain();
    for i in 5..27 {
        for j in 5..27 {
            let c = key * 32 + Vec2::new(i, j);
            for z in (orun::SEA + 4..orun::SEA + 80).rev() {
                let p = c.with_z(z);
                if !grid.get(p).is_ok_and(|b| b.is_solid()) {
                    continue;
                }
                let area = Area::new(p).extended(false).unwrap();
                if crate::orun::mill::field(t.room.0.as_ref().unwrap(), &grid, area, None).is_none()
                    && [-1, 0, 1].iter().all(|&dy| {
                        let q = p + Vec3::unit_y() * dy;
                        grid.get(q).unwrap().is_solid()
                            && !grid.get(q + Vec3::unit_z()).unwrap().is_solid()
                    })
                {
                    return p;
                }
                break;
            }
        }
    }
    panic!("no open meadow in {key:?}");
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn land_permissions_follow_the_volume_not_the_room_host() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let id = &f.profile.campaign;
    let p = meadow(&mut t, 144);
    let y = Vec3::unit_y();
    let z = Vec3::unit_z();
    let before = t.snapshot();
    let view = look(&mut t, true, p);
    assert_eq!(view.status, S::Available, "{view:?}");
    let other = look(&mut t, false, p);
    let claim = req(p, Task::Claim, Some(view));
    let mine = run(&mut t, true, claim, Status::Land(S::Claimed))
        .land
        .unwrap();
    assert!(mine.owner);
    assert!(run(&mut t, true, claim, Status::Land(S::Claimed)).replay);
    act(&mut t, false, p, other, Task::Claim, S::Changed);
    let guest = look(&mut t, false, p);
    assert!(!guest.owner);
    // The old hand-tool path cannot spend common stock within a parcel.
    t.submit(false, work(p, Tile::Cut), Outcome::Reserved);
    act(&mut t, false, p, guest, Task::Work(Tile::Cut), S::Closed);
    act(&mut t, false, p, guest, Task::Helpers, S::Closed);
    act(
        &mut t,
        true,
        p + z * 7,
        mine,
        Task::Work(Tile::Fill),
        S::Outside,
    );
    act(
        &mut t,
        true,
        p + y * 3,
        mine,
        Task::Work(Tile::Cut),
        S::Outside,
    );
    let soil = place(&mut t, true, p, mine, Tile::Cut, Outcome::Excavated);
    let soil = place(&mut t, true, p - y, soil, Tile::Cut, Outcome::Excavated);
    assert_eq!(soil.stock.fill, 2);
    let open = act(&mut t, true, p, soil, Task::Helpers, S::Shared);
    let guest = look(&mut t, false, p);
    assert_eq!(guest.helpers, 4);
    act(
        &mut t,
        false,
        p + y,
        guest,
        Task::Work(Tile::Cut),
        S::Closed,
    );
    let work = req(p + y + z, Task::Work(Tile::Footing), Some(guest));
    let closed = act(&mut t, true, p, open, Task::Helpers, S::Own);
    let declined = run(&mut t, false, work, Status::Land(S::Changed));
    assert_eq!(declined.land.unwrap().stock, Default::default());
    assert_eq!(look(&mut t, true, p).stock.fill, 2);
    act(&mut t, true, p, closed, Task::Helpers, S::Shared);
    assert!(run(&mut t, false, work, Status::Land(S::Changed)).replay);
    let guest = look(&mut t, false, p);
    let built = place(
        &mut t,
        false,
        p + y + z,
        guest,
        Tile::Footing,
        Outcome::Founded,
    );
    assert_eq!((built.helpers, built.stock.fill), (3, 0));
    act(
        &mut t,
        false,
        p + y + z,
        built,
        Task::Work(Tile::Cut),
        S::Closed,
    );
    let saved = look(&mut t, true, p);
    assert_eq!(t.snapshot().fill, before.fill);
    assert_eq!(t.snapshot().logs, before.logs);
    let hits = f.db.query_one(
        "SELECT count(*),count(distinct r.actor) FROM orun_parcel_event e
        JOIN orun_mill_receipt r USING(campaign,operation) WHERE campaign=$1",
        &[id],
    )?;
    assert_eq!((hits.get::<_, i64>(0), hits.get::<_, i64>(1)), (7, 2));
    let home = look(&mut t, true, p + y + z);
    let cleared = place(&mut t, true, p + y + z, home, Tile::Cut, Outcome::Reclaimed);
    assert_eq!(cleared.stock.fill, 2);
    assert_eq!(saved.town, cleared.town);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn racing_claims_local_timber_and_expansion_survive_a_new_lease() -> Result<()> {
    use crate::orun::crossing::joinery::advance;
    let (mut f, _wire, mut t) = public_workshop()?;
    let crew = [f.resident, f.guest];
    let p = meadow(&mut t, 144);
    let a = req(p, Task::Claim, Some(look(&mut t, true, p)));
    let b = req(p, Task::Claim, Some(look(&mut t, false, p)));
    send(&mut t, true, a);
    send(&mut t, false, b);
    let ra = read(&mut t, true, a);
    let rb = read(&mut t, false, b);
    let first = ra.result == Status::Land(S::Claimed);
    let (won, lost) = if first { (ra, rb) } else { (rb, ra) };
    assert_eq!(won.result, Status::Land(S::Claimed));
    assert_eq!(lost.result, Status::Land(S::Changed));
    let q = won.land.unwrap();
    let other = meadow(&mut t, 208);
    assert_eq!(look(&mut t, first, other).status, S::AlreadyHeld);
    let vacant = look(&mut t, !first, other);
    let second = act(&mut t, !first, other, vacant, Task::Claim, S::Claimed);
    assert_ne!(q.town, second.town);
    // The second owner can manage grants while the other parcel and
    // the common overlay are busy.
    let mut lock = f.db.transaction()?;
    lock.query_one("SELECT 1 FROM orun_rooms WHERE campaign=$1 FOR UPDATE", &[
        &f.profile.campaign,
    ])?;
    lock.query_one(
        "SELECT 1 FROM orun_parcel WHERE campaign=$1 AND town=$2 FOR UPDATE",
        &[&f.profile.campaign, &q.town],
    )?;
    let shared = act(&mut t, !first, other, second, Task::Helpers, S::Shared);
    assert_eq!(shared.helpers, 4);
    lock.rollback()?;
    let z = Vec3::unit_z();
    let y = Vec3::unit_y();
    act(
        &mut t,
        first,
        p,
        q,
        Task::Extend(q.area, false),
        S::NeedBoards,
    );
    let stock = place(&mut t, first, p - y, q, Tile::Cut, Outcome::Excavated);
    let stock = place(
        &mut t,
        first,
        p - Vec3::unit_x(),
        stock,
        Tile::Cut,
        Outcome::Excavated,
    );
    let planted = place(&mut t, first, p + z, stock, Tile::Coppice, Outcome::Built);
    let setup = place(
        &mut t,
        first,
        p + y + z,
        planted,
        Tile::SplitBlock,
        Outcome::Built,
    );
    advance(&mut t, crew, 46)?;
    let harvest = place(
        &mut t,
        first,
        p + z,
        setup,
        Tile::Coppice,
        Outcome::HarvestLogs,
    );
    assert_eq!(harvest.stock.logs, 2);
    let cut = place(
        &mut t,
        first,
        p + y + z,
        harvest,
        Tile::SplitBlock,
        Outcome::Sawing,
    );
    advance(&mut t, crew, 31)?;
    let ready = place(
        &mut t,
        first,
        p + y + z,
        cut,
        Tile::SplitBlock,
        Outcome::BoardsReady,
    );
    assert_eq!(ready.stock.boards, 2);
    let expand = req(p, Task::Extend(q.area, false), Some(ready));
    let wide = run(&mut t, first, expand, Status::Land(S::Enlarged))
        .land
        .unwrap();
    assert_eq!((wide.area.radius, wide.stock.boards), (3, 0));
    assert_eq!(look(&mut t, !first, other).stock, second.stock);
    assert_eq!(look(&mut t, first, p + y * 3).status, S::Own);
    assert_eq!(look(&mut t, first, p + y * 4).status, S::Outside);
    let next = place(
        &mut t,
        first,
        p + y + z,
        wide,
        Tile::SplitBlock,
        Outcome::Sawing,
    );
    advance(&mut t, crew, 31)?;
    let pair = place(
        &mut t,
        first,
        p + y + z,
        next,
        Tile::SplitBlock,
        Outcome::BoardsReady,
    );
    let tall = act(
        &mut t,
        first,
        p,
        pair,
        Task::Extend(wide.area, true),
        S::Enlarged,
    );
    assert_eq!((tall.area.height, tall.stock.boards), (9, 0));
    assert_eq!(
        tall.capacity,
        q.capacity + q.area.volume() - tall.area.volume()
    );
    assert_eq!(look(&mut t, first, p + z * 9).status, S::Own);
    assert_eq!(look(&mut t, first, p + z * 10).status, S::Outside);
    act(
        &mut t,
        first,
        p,
        tall,
        Task::Extend(tall.area, true),
        S::Limit,
    );
    t.stop();
    let instance = f.reserve()?;
    let (mut db, _) = Ledger::hosted(&f.dsn, &f.profile, f.admin, instance)?;
    db.heartbeat(false, 1)?;
    let visit = |request| Visit {
        actor: if first { f.resident } else { f.guest },
        tile: Tile::Cut,
        clock: 0,
        request,
        denial: None,
        sheltered: false,
    };
    assert!(db.mill(visit(expand))?.0.replay);
    assert_eq!(db.mill(visit(req(p, Task::Look, None)))?.0.land, Some(tall));
    db.close(2)?;
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn one_holder_per_site_at_32_64_and_128_connections() -> Result<()> {
    let (mut f, mut wire, mut t) = public_workshop()?;
    let sites = [144, 208, 176].map(|x| {
        let p = meadow(&mut t, x);
        let view = look(&mut t, true, p);
        assert_eq!(view.status, S::Available);
        (p, view)
    });
    let revision = t.snapshot().revision;
    let Trial {
        mut room,
        mut state,
        a,
        b,
    } = t;
    let ids = super::super::crowd::enroll(&mut f, &mut room, &state)?;
    let mut peers = vec![a, b];
    for (target, (p, view)) in [32, 64, 128].into_iter().zip(sites) {
        while peers.len() < target {
            peers.push(wire.join(&mut state, &room, ids[peers.len() - 2], false)?);
            if peers.len() % 16 == 0 {
                room.drain(&state, 41);
            }
        }
        sync(&mut room, &state, "active");
        let mut cmds = vec![];
        for peer in &mut peers {
            peer.synced(&room);
            state
                .ecs()
                .write_storage::<Pos>()
                .get_mut(peer.entity)
                .unwrap()
                .0 = orun::crew::centre(p + Vec3::unit_x() + Vec3::unit_z());
            cmds.push(req(p, Task::Claim, Some(view)));
        }
        assert_eq!(room.0.as_ref().unwrap().present.len(), target);
        burst(
            &mut room,
            &state,
            &mut peers,
            &cmds,
            Status::Land(S::Claimed),
            1,
        );
        assert_eq!(room.0.as_ref().unwrap().state.revision, revision);
    }
    let id = &f.profile.campaign;
    let counts = f.db.query_one(
        "SELECT count(*),count(distinct keeper),count(distinct town)
        FROM orun_parcel WHERE campaign=$1",
        &[id],
    )?;
    for col in 0..3 {
        assert_eq!(counts.get::<_, i64>(col), 3);
    }
    let receipts = f.db.query_one(
        "SELECT count(*),count(distinct actor)
        FROM orun_mill_receipt WHERE campaign=$1",
        &[id],
    )?;
    assert_eq!(
        (receipts.get::<_, i64>(0), receipts.get::<_, i64>(1)),
        (224, 128)
    );
    room.stop(60);
    for peer in peers {
        peer.disconnect(&mut state);
    }
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn parcel_expansion_uses_the_nearest_survey_to_the_recorded_centre() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let p = meadow(&mut t, 208);
    let id = &f.profile.campaign;
    let c = orun::local(p.xy());
    let level = p.z - orun::SEA;
    let pending = look(&mut t, true, p);
    assert_eq!(pending.status, S::Available);
    f.db.execute(
        "INSERT INTO wb_workshop VALUES ($1,$2,$3,$4),($1,$5,$3,$4)",
        &[id, &(c.x + 8), &c.y, &level, &(c.x - 10)],
    )?;
    act(&mut t, true, p, pending, Task::Claim, S::Protected);
    // Moving the eastern sign by one opens just enough space for the
    // initial footprint and lane. The first expansion would hit the sign.
    f.db.execute(
        "UPDATE wb_workshop SET east=east+1 WHERE campaign=$1 AND east=$2",
        &[id, &(c.x + 8)],
    )?;
    let view = look(&mut t, true, p);
    assert_eq!(view.status, S::Available);
    let mine = act(&mut t, true, p, view, Task::Claim, S::Claimed);
    let edge = p - Vec3::unit_x() * 2;
    let west = look(&mut t, true, edge);
    assert_eq!(west.common, Some(p + Vec3::unit_x() * 9));
    act(&mut t, true, edge, west, Task::Extend(mine.area, false), S::Protected);
    assert_eq!(look(&mut t, true, p).area, mine.area);
    t.stop();
    Ok(())
}
