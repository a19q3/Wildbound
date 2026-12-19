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

type Capture = (
    orun::Snapshot,
    Option<Run>,
    Vec<orun::work::Edit>,
    common_net::msg::orun::pump::PackRoad,
);

fn capture(t: &Trial, cart: Run) -> Capture {
    let edits = t.a.works.iter().flat_map(|p| p.edits()).collect();
    let road = t.a.pump.unwrap().river_saw.unwrap().road.unwrap();
    (t.snapshot(), Some(cart), edits, road)
}

// Recall a moving load well away from either bench. Once every original
// piece is back the farm can buy the very same pair on a second order.
fn recall(f: &mut Home, t: &mut Trial, low: Request) -> Result<Capture> {
    let crew = [f.resident, f.guest];
    let before = lots(f)?;
    let q = quote(t, true, low);
    let charter = accept(low, q, Charter(q.reach.unwrap().offer.unwrap()));
    run(t, true, charter, Status::Chartered);
    t.stand(true, point(385) - Vec3::unit_x() * 3);
    t.stand(false, point(386) - Vec3::unit_x() * 3);
    for _ in 0..32 {
        advance(t, crew, 1)?;
    }
    let out = animal(t).unwrap();
    assert_eq!(out.leg, Leg::Payment);
    let q = quote(t, true, low);
    run(t, true, accept(low, q, TurnBack(out.order)), Status::Returning);
    t.stand(true, point(385) - Vec3::unit_x() * 3);
    let mut sample = None;
    let mut expected = None;
    for _ in 0..64 {
        advance(t, crew, 1)?;
        let Some(cart) = animal(t) else { break };
        assert_eq!((cart.leg, cart.order, cart.carrier), (Leg::Recall, out.order, out.carrier));
        let saw = t.a.pump.unwrap().river_saw.unwrap();
        assert_eq!(Some(saw), t.b.pump.unwrap().river_saw);
        let p = cart.feet.unwrap();
        if let Some(next) = expected {
            assert_eq!(p, next);
        }
        let Some(road) = saw.road else {
            assert_eq!(cart.cursor, out.cursor);
            continue;
        };
        let mut path = road.cells(p);
        expected = path.nth(1);
        assert!(orun::crew::at_rack(road.cells(p).last().unwrap(), low.pos));
        if cart.cursor == out.cursor + 6 {
            sample = Some(capture(t, cart));
        }
    }
    assert!(animal(t).is_none() && expected.is_none());
    assert_eq!(lots(f)?, before);
    Ok(sample.expect("loaded return walk"))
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
    let returned = recall(&mut f, &mut t, low)?;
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
    let mut next_foot = None;
    let mut longest = [0; 2];
    let mut previous_leg = Leg::Payment;
    let mut captures = Vec::new();
    for _ in 0..220 {
        advance(&mut t, crew, 1)?;
        let Some(cart) = animal(&mut t) else { break };
        assert_eq!(cart.trail, Trail::Clear);
        if let Some(p) = cart.feet {
            let leg = usize::from(cart.leg == Leg::Boards);
            crossed[leg].insert(p.xy().wpos_to_cpos());
            let saw = t.a.pump.unwrap().river_saw.unwrap();
            assert_eq!(saw, t.b.pump.unwrap().river_saw.unwrap());
            if cart.leg != previous_leg {
                assert!(saw.road.is_none() && next_foot.is_none());
                previous_leg = cart.leg;
                continue;
            }
            let path = saw.road.expect("one survey per committed stride");
            let cells = path.cells(p).collect::<Vec<_>>();
            assert_eq!(cells.len(), path.steps() as usize + 1);
            assert!(orun::crew::at_rack(*cells.last().unwrap(), cart.destination()));
            if let Some(expected) = next_foot {
                assert_eq!(p, expected, "unchanged lane must follow the announced step");
            }
            next_foot = cells.get(1).copied();
            longest[leg] = longest[leg].max(path.steps());
            if captures.len() == leg && path.steps() == 58 {
                captures.push(capture(&t, cart));
            }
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
                assert!(t.a.pump.unwrap().river_saw.unwrap().road.is_none());
                assert!(!t.state.terrain().contains_key_real(low.pos.xy().wpos_to_cpos()));
                restarted = true;
            }
        }
    }
    assert!(restarted);
    assert!(longest.into_iter().all(|n| n > 64), "{longest:?}");
    assert!(next_foot.is_none());
    assert_eq!(animal(&mut t), None);
    assert!(crossed.iter().all(|keys| keys.len() >= 3), "{crossed:?}");
    t.load(low.pos.xy().wpos_to_cpos());
    assert!(t.room.0.as_ref().unwrap().pump.river_saw.unwrap().road.is_none());
    let received = quote(&mut t, true, low);
    let paid = quote(&mut t, false, mid);
    assert_eq!(
        (received.logs, received.boards, paid.logs, paid.boards),
        (1, 2, 2, 0)
    );
    if let Some(dir) = std::env::var_os("ORUN_ROAD_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        assert_eq!(captures.len(), 2);
        captures.push(returned);
        std::fs::write(dir.join("pack.ron"), ron::to_string(&captures)?)?;
    }
    t.stop();
    Ok(())
}
