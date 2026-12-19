//! Physical writes on separate plots over the native post-admission streams.
use super::*;
use common::orun::work::{Bill, Edit};

fn stance(p: Vec3<i32>) -> Vec3<f32> { orun::crew::centre(p + Vec3::unit_x() + Vec3::unit_z()) }

// Visit two chunks per 64m district. Leave a full border between
// plots and verify a stance for every cut before issuing a survey.
pub(super) fn sites(t: &mut Trial, count: usize) -> Vec<Vec3<i32>> {
    let mut sites = vec![];
    for y in (32..512).step_by(64).rev() {
        for x in (0..512).step_by(32) {
            let key = orun::world(Vec2::new(x, y)).wpos_to_cpos();
            t.load(key);
            let grid = t.state.terrain();
            let r = t.room.0.as_ref().unwrap();
            // Ten surveys per chunk keep the district within its volume budget.
            let start = sites.len();
            'chunk: for i in (4..28).step_by(7) {
                for j in (4..28).step_by(7) {
                    let xy = key * 32 + Vec2::new(i, j);
                    let Some(p) = (orun::SEA + 4..orun::SEA + 80)
                        .rev()
                        .map(|z| xy.with_z(z))
                        .find(|&p| grid.get(p).unwrap().is_solid())
                    else {
                        continue;
                    };
                    if crate::orun::mill::field(r, &grid, Area::new(p), None).is_some() {
                        continue;
                    }
                    if (-1..=1).all(|dy| {
                        let pos = p + Vec3::unit_y() * dy;
                        let feet = stance(pos);
                        let under = pos + Vec3::unit_x();
                        grid.get(under).unwrap().is_solid()
                            && !grid.get(under + Vec3::unit_z()).unwrap().is_solid()
                            && r.placement_denial(
                                Edit {
                                    pos,
                                    tile: Tile::Cut,
                                },
                                &grid,
                                feet,
                                &[feet],
                                Bill::default(),
                            )
                            .is_none()
                    }) {
                        sites.push(p);
                        if sites.len() == count {
                            return sites;
                        }
                        if sites.len() - start == 10 {
                            break 'chunk;
                        }
                    }
                }
            }
        }
    }
    panic!("only {} suitable sites", sites.len());
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn separate_plots_excavate_at_32_64_and_128_connections() -> Result<()> {
    let (mut f, mut wire, mut t) = public_workshop()?;
    let sites = sites(&mut t, 128);
    let revision = t.snapshot().revision;
    let Trial {
        mut room,
        mut state,
        a,
        b,
    } = t;
    let ids = super::super::super::crowd::enroll(&mut f, &mut room, &state)?;
    let mut peers = vec![a, b];
    let mut plots = vec![];
    let mut total = 0i64;
    for (dy, target) in [(-1, 32), (0, 64), (1, 128)] {
        let first = plots.len();
        while peers.len() < target {
            peers.push(wire.join(&mut state, &room, ids[peers.len() - 2], false)?);
            if peers.len() % 16 == 0 {
                room.drain(&state, 41);
            }
        }
        sync(&mut room, &state, "active");
        assert_eq!(room.0.as_ref().unwrap().present.len(), target);
        let stand = |peer: &Peer, p| {
            state
                .ecs()
                .write_storage::<Pos>()
                .get_mut(peer.entity)
                .unwrap()
                .0 = stance(p);
        };
        let new = &mut peers[first..];
        let mut requests = vec![];
        for (peer, &p) in new.iter_mut().zip(&sites[first..target]) {
            peer.synced(&room);
            stand(peer, p);
            requests.push(req(p, Task::Look, None));
        }
        let surveys = burst(
            &mut room,
            &state,
            new,
            &requests,
            Status::Land(S::Available),
            new.len(),
        );
        for (request, q) in requests.iter_mut().zip(surveys) {
            *request = req(request.pos, Task::Claim, q);
        }
        plots.extend(burst(
            &mut room,
            &state,
            new,
            &requests,
            Status::Land(S::Claimed),
            new.len(),
        ));
        let digs: Vec<_> = peers
            .iter()
            .enumerate()
            .map(|(i, peer)| {
                let p = sites[i] + Vec3::unit_y() * dy;
                stand(peer, p);
                req(p, Task::Work(Tile::Cut), plots[i])
            })
            .collect();
        let after = burst(
            &mut room,
            &state,
            &mut peers,
            &digs,
            Status::Land(S::Applied(Outcome::Excavated)),
            target,
        );
        for (i, peer) in peers.iter().enumerate() {
            let p = digs[i].pos;
            let q = after[i].unwrap();
            let prior = plots[i].unwrap();
            assert!(q.owner);
            assert_eq!(q.stamp.site, prior.stamp.site);
            assert_eq!(q.stock.fill, prior.stock.fill + 1);
            assert_eq!(state.terrain().get(p).unwrap(), &Tile::Cut.block());
            assert_eq!(
                peer.works.iter().find_map(|patch| patch.tile(p)),
                Some(Tile::Cut)
            );
        }
        plots = after;
        total += target as i64;
        let row = f.db.query_one(
            "SELECT count(*),count(distinct c.parcel),count(distinct (p.district_x,p.district_y))
             FROM orun_parcel_cell c JOIN orun_parcel p USING(campaign,parcel)
             JOIN orun_parcel_event e ON \
             (e.campaign,e.parcel,e.revision)=(c.campaign,c.parcel,c.revision)
             JOIN orun_mill_receipt r ON (r.campaign,r.operation)=(e.campaign,e.operation)
             WHERE c.campaign=$1 AND c.tile=$2 AND r.actor=p.keeper AND r.common_revision IS NULL",
            &[&f.profile.campaign, &(Tile::Cut as i16)],
        )?;
        let districts: i64 = row.get(2);
        assert_eq!(
            (row.get::<_, i64>(0), row.get::<_, i64>(1)),
            (total, target as i64)
        );
        assert!(districts > 1);
        assert_eq!(room.0.as_ref().unwrap().state.revision, revision);
        println!(
            "Orun terrain seed={} peers={target} districts={districts} cumulative={total} \
             room_revision={revision}",
            orun::SEED
        );
    }
    room.stop(60);
    for peer in peers {
        peer.disconnect(&mut state);
    }
    Ok(())
}
