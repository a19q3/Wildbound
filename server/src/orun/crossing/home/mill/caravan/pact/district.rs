//! A resident river agreement across three distinct surveys on native terrain.
use super::*;

fn sign(t: &mut Trial, a: bool, req: Request, bank: Bank) -> Request {
    let q = quote(t, a, req);
    accept(
        req,
        q,
        SignRiver(board(q).change(q.town, Some(bank)).unwrap()),
    )
}

#[test]
#[ignore = "requires disposable ORUN_TEST_DATABASE and two TCP peers"]
fn three_surveys_keep_independent_consents_and_deliver_across_chunk_boundaries() -> Result<()> {
    let mut f = registered_workshop(&[])?;
    let id = f.profile.campaign.clone();
    let overlap =
        f.db.execute("INSERT INTO wb_workshop VALUES($1,138,395,44,true)", &[&id])
            .unwrap_err();
    assert_eq!(
        overlap.code(),
        Some(&postgres::error::SqlState::EXCLUSION_VIOLATION)
    );
    f.db.execute(
        "INSERT INTO wb_workshop VALUES($1,147,354,26,true),($1,168,343,28,true)",
        &[&id],
    )?;
    let mut wire = Wire::listen()?;
    let mut t = open_workshop(&mut f, &mut wire)?;
    let crew = [f.resident, f.guest];
    crate::orun::crossing::joinery::prepare(&mut t, crew, 0)?;
    for peer in [&t.a, &t.b] {
        assert!(peer.events.borrow().iter().any(|e| {
            e["update"]["workshops"].as_array().is_some_and(|rows| {
                rows.iter()
                    .map(|w| w["east"].as_i64().unwrap())
                    .eq([128, 147, 168])
            })
        }));
    }
    let benches = [(147, 354, 26), (124, 386, 24), (168, 343, 28)].map(|(x, y, z)| Request {
        pos: orun::world(Vec2::new(x, y)).with_z(orun::SEA + z),
        ..inspect(y, false)
    });
    let trees = benches.map(|b| Request {
        pos: b.pos + Vec3::unit_y(),
        private: true,
        ..inspect(0, true)
    });
    for (i, (b, tree)) in benches.into_iter().zip(trees).enumerate() {
        let a = i != 1;
        let key = b.pos.xy().wpos_to_cpos();
        if !t.state.terrain().contains_key_real(key) {
            t.load(key);
        }
        t.stand(a, b.pos - Vec3::unit_x());
        t.submit(a, work(b.pos, Tile::Bench), Outcome::Built);
        t.stand(a, tree.pos + Vec3::unit_x());
        t.submit(a, work(tree.pos, Tile::Coppice), Outcome::Built);
        let q = quote(&mut t, a, tree);
        assert_eq!(q.grove.unwrap().bench, b.pos);
        let q = run(&mut t, a, accept(tree, q, Register), Status::Registered)
            .quote
            .unwrap();
        assert_eq!((q.town, q.logs, q.boards), (i as i32 + 1, 0, 0));
    }
    let [top, wheel, farm] = trees;
    let up = sign(&mut t, true, top, Bank::Intake);
    run(&mut t, true, up, Status::RiverSigned);
    let mid = sign(&mut t, false, wheel, Bank::Wheel);
    run(&mut t, false, mid, Status::RiverSigned);
    let stale = sign(&mut t, true, farm, Bank::Farm);
    // The farm cannot accept the old board after just the intake loses timber.
    f.db.execute(
        "UPDATE wb_workshop SET timber=false WHERE campaign=$1 AND east=147",
        &[&id],
    )?;
    run(&mut t, true, stale, Status::Changed);
    assert!(!quote(&mut t, true, top).open);
    let q = quote(&mut t, false, wheel);
    assert!(q.open);
    assert_eq!(board(q).banks.map(|s| s.map(|s| s.town)), [
        None,
        Some(2),
        None
    ]);
    let down = sign(&mut t, true, farm, Bank::Farm);
    run(&mut t, true, down, Status::RiverSigned);
    f.db.execute(
        "UPDATE wb_workshop SET timber=true WHERE campaign=$1 AND east=147",
        &[&id],
    )?;
    let up = sign(&mut t, true, top, Bank::Intake);
    let live = run(&mut t, true, up, Status::RiverOpened).quote.unwrap();
    assert_eq!(board(live).banks.map(|s| s.unwrap().bench), benches.map(|b| b.pos));
    f.db.execute(
        "UPDATE orun_timber_plot SET ready_at=clock_timestamp()-interval '1 second' WHERE \
         campaign=$1",
        &[&id],
    )?;
    for tree in trees {
        let req = Request {
            private: false,
            ..tree
        };
        let q = quote(&mut t, true, req);
        let stock = run(&mut t, true, accept(req, q, Harvest), Status::Harvested)
            .quote
            .unwrap();
        assert_eq!(stock.logs, 2);
    }
    let [_, mid, low] = benches;
    let q = quote(&mut t, false, mid);
    run(&mut t, false, accept(mid, q, RiverCut), Status::Flowing);
    advance(&mut t, crew, 60)?;
    let q = quote(&mut t, false, mid);
    run(&mut t, false, accept(mid, q, Collect), Status::Delivered);
    let q = quote(&mut t, true, low);
    let charter = accept(low, q, Charter(q.reach.unwrap().offer.unwrap()));
    run(&mut t, true, charter, Status::Chartered);
    t.stand(true, point(385) - Vec3::unit_x() * 3);
    t.stand(false, point(386) - Vec3::unit_x() * 3);
    let mut crossed = [
        std::collections::HashSet::new(),
        std::collections::HashSet::new(),
    ];
    let mut restarted = false;
    for _ in 0..220 {
        advance(&mut t, crew, 1)?;
        let Some(cart) = animal(&mut t) else { break };
        assert_eq!(cart.trail, Trail::Clear);
        if let Some(p) = cart.feet {
            crossed[usize::from(cart.leg == Leg::Boards)].insert(p.xy().wpos_to_cpos());
            if !restarted && cart.leg == Leg::Boards && crossed[1].len() >= 2 {
                // Neither peer streams the far depot on reopening. Losing its
                // harvest grant cannot erase a live contract or its cargo.
                t.stop();
                f.db.execute(
                    "UPDATE wb_workshop SET timber=false WHERE campaign=$1 AND east=168",
                    &[&id],
                )?;
                t = open_workshop(&mut f, &mut wire)?;
                assert_eq!(animal(&mut t), Some(cart));
                assert!(!t.state.terrain().contains_key_real(low.pos.xy().wpos_to_cpos()));
                restarted = true;
            }
        }
    }
    assert!(restarted);
    assert_eq!(animal(&mut t), None);
    assert!(crossed.iter().all(|keys| keys.len() >= 3), "{crossed:?}");
    t.load(low.pos.xy().wpos_to_cpos());
    let received = quote(&mut t, true, low);
    let paid = quote(&mut t, false, mid);
    assert_eq!(
        (received.logs, received.boards, paid.logs, paid.boards),
        (1, 2, 2, 0)
    );
    t.stop();
    Ok(())
}
