//! Exercise plan, stock, reservation and hand work through both room streams.
use super::*;
use crate::orun::crossing::joinery::{advance, prepare};
use Outcome::*;
use Tile::*;
use common::orun::work::{
    orders::{Action, Product, Request},
    plan::{self, Site, Span},
};

fn ready(t: &Trial, pos: Vec3<i32>) -> u8 {
    let read = |peer: &Peer| {
        peer.works
            .iter()
            .find_map(|p| p.cycle(pos))
            .and_then(|c| c.order)
            .map_or(0, |o| o.ready)
    };
    assert_eq!(read(&t.a), read(&t.b));
    read(&t.a)
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn one_drawing_fetches_two_pairs_and_keeps_its_cargo_across_restart() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("supply-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let bench = point(124, 384);
    let flag = point(121, 385);
    let site = Site {
        anchor: point(125, 387),
        turn: 1,
    };
    let design = Span {
        spacing: 1,
        ..Span::default()
    };
    let stand = |t: &mut Trial| {
        t.stand(true, point(122, 385));
        t.stand(false, point(127, 385));
    };
    let saw = |action| {
        Intent::Production(Request {
            pos: bench,
            product: Product::Boards,
            action,
        })
    };
    prepare(&mut t, crew, 0)?;
    stand(&mut t);
    t.submit(true, work(bench, Bench), Built);
    t.submit(true, saw(Action::KeepFour), Stocking);
    t.order(true, Order::Pitch(flag));
    t.submit(
        true,
        Intent::Drawing(plan::Request::Span { site, design }),
        PlanPinned,
    );
    let sheet = t.snapshot().joinery.drawing.unwrap();
    assert_eq!(plan::bill(sheet.edits(site)).boards, 9);
    assert_eq!(t.snapshot().joinery.boards, Some(6));
    t.submit(
        false,
        Intent::Crew {
            epoch: t.snapshot().epoch,
            order: Order::AssembleFromRacks,
        },
        HostOnly,
    );
    // Stock-only work must not claim even a full rack.
    advance(&mut t, crew, 31)?;
    advance(&mut t, crew, 31)?;
    assert_eq!(ready(&t, bench), 4);
    t.order(true, Order::Assemble);
    let mut legacy = serde_json::to_value(t.yard())?;
    legacy["job"]["assembly"]
        .as_object_mut()
        .unwrap()
        .remove("supply");
    assert_eq!(serde_json::from_value::<Yard>(legacy)?, t.yard());
    for _ in 0..180 {
        t.step();
        let j = t.yard().job.unwrap();
        if j.pause.is_some() {
            break;
        }
    }
    let capture = |t: &Trial| {
        (
            t.snapshot(),
            t.a.works.iter().flat_map(|p| p.edits()).collect::<Vec<_>>(),
        )
    };
    let mut frames = vec![capture(&t)];
    let waiting = t.yard().job.unwrap();
    assert_eq!(waiting.pause, Some(Pause::Supplies), "{:?}", t.yard());
    assert_eq!(waiting.assembly.unwrap().remaining.count_ones(), 3);
    assert_eq!(ready(&t, bench), 4);
    t.order(true, Order::Cancel);
    t.order(true, Order::AssembleFromRacks);
    t.step();
    assert!(t.yard().held(bench));
    t.submit(true, saw(Action::Collect), Reserved);
    t.order(true, Order::Cancel);
    assert!(!t.yard().held(bench));
    assert_eq!(ready(&t, bench), 4);
    t.order(true, Order::AssembleFromRacks);
    let id = t.yard().job.unwrap().id;
    let mut trips = Vec::new();
    for _ in 0..150 {
        t.step();
        let Some(j) = t.yard().job else { break };
        assert_eq!(j.pause, None, "{:?}", t.yard());
        assert_eq!(j.id, id);
        if frames.len() == 3 && j.taps == 1 {
            frames.push(capture(&t));
        }
        if let Some(f) = j.freight {
            if frames.len() == 1 && !j.carrying {
                frames.push(capture(&t));
            }
            assert_eq!(f.product, Product::Boards);
            assert_eq!(f.trips, 1);
            assert_eq!(j.target, bench);
            assert_eq!(j.assembly.unwrap().load, None);
            assert_eq!(t.snapshot().joinery.boards, Some(0));
            if j.carrying && trips.last() != Some(&j.freight_id()) {
                trips.push(j.freight_id());
                assert_eq!(ready(&t, bench), 4 - 2 * trips.len() as u8);
                if trips.len() == 1 {
                    t.stop();
                    t = start(&mut wire)?;
                    stand(&mut t);
                    let saved = t.yard().job.unwrap();
                    assert_eq!(saved.freight_id(), j.freight_id());
                    assert!(saved.carrying);
                }
                frames.push(capture(&t));
            }
        }
    }
    assert!(t.yard().job.is_none(), "{:?}", t.yard());
    assert_eq!(t.yard().feet, flag);
    frames.push(capture(&t));
    assert_eq!(frames.len(), 6);
    assert_eq!(trips.len(), 2);
    assert_ne!(trips[0], trips[1]);
    assert_eq!(t.snapshot().joinery.boards, Some(1));
    assert_eq!(ready(&t, bench), 0);
    for peer in [&mut t.a, &mut t.b] {
        peer.refresh(&t.state);
        for e in sheet.edits(site) {
            assert_eq!(peer.view.get(e.pos).ok().copied(), Some(e.tile.block()));
        }
    }
    let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
    let row = db.query_one(
        "SELECT count(*),count(delivered),count(distinct job) FROM orun_freight WHERE campaign=$1 \
         AND item='board'",
        &[&profile.campaign],
    )?;
    for i in 0..3 {
        assert_eq!(row.get::<_, i64>(i), 2)
    }
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_SUPPLY_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("supply.ron"), ron::to_string(&frames)?)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn salvage_before_pickup_releases_the_cord_and_keeps_the_plan() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("panel-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let mut t = Trial::start(&mut wire, &profile, &dsn, crew[0], crew[1])?;
    prepare(&mut t, crew, 1)?;
    let up = Vec3::unit_z();
    let post = point(124, 386);
    let floor = point(124, 385);
    let rack = floor + up;
    let flag = point(121, 385);
    let original = point(123, 386) + up;
    let anchor = point(124, 387) + up;
    t.stand(false, point(126, 385));
    t.stand(true, point(122, 386));
    for z in 0..=2 {
        t.submit(true, work(post + up * z, Post), Built);
    }
    t.stand(true, point(122, 385));
    t.submit(true, work(floor, Floor), Built);
    t.submit(true, work(rack, DryingRack), Built);
    t.submit(true, work(rack + up * 2, Panel), Built);
    t.submit(
        true,
        Intent::Production(Request {
            pos: rack,
            product: Product::Cord,
            action: Action::MakeTwo,
        }),
        Queued,
    );
    t.order(true, Order::Pitch(flag));
    t.stand(true, point(122, 386));
    t.submit(true, work(original, Panel), Built);
    t.submit(
        true,
        Intent::Drawing(plan::Request::Trace {
            first: original,
            last: original,
        }),
        PlanSaved,
    );
    t.submit(
        true,
        Intent::Drawing(plan::Request::Pin(Site { anchor, turn: 0 })),
        PlanPinned,
    );
    assert_eq!(t.snapshot().joinery.cord, Some(0));
    t.order(true, Order::AssembleFromRacks);
    let id = t.yard().job.unwrap().id;
    t.step();
    assert_eq!(t.yard().job.unwrap().pause, Some(Pause::Supplies));
    assert!(!t.yard().held(rack));
    advance(&mut t, crew, 31)?;
    assert_eq!(ready(&t, rack), 2);
    t.step();
    assert!(t.yard().held(rack), "{:?}", t.yard());
    t.step();
    assert_ne!(t.yard().feet, flag);
    t.submit(true, work(original, Cut), Reclaimed);
    t.step();
    assert!(!t.yard().held(rack));
    assert_eq!(ready(&t, rack), 2);
    assert_eq!(t.snapshot().joinery.cord, Some(1));
    assert_eq!(t.yard().job.unwrap().id, id);
    // Spending that loose cord again lets the same order resume at the rack.
    t.submit(true, work(original, Panel), Built);
    let mut picked = false;
    for _ in 0..55 {
        t.step();
        let Some(j) = t.yard().job else { break };
        assert_eq!(j.id, id);
        if j.carrying && j.freight.is_some() {
            assert_eq!(j.freight.unwrap().product, Product::Cord);
            assert_eq!(t.snapshot().joinery.cord, Some(0));
            picked = true;
        }
    }
    assert!(picked);
    assert!(t.yard().job.is_none(), "{:?}", t.yard());
    assert_eq!(ready(&t, rack), 0);
    assert_eq!(t.snapshot().joinery.cord, Some(1));
    assert_eq!(t.snapshot().joinery.boards, Some(0));
    for peer in [&t.a, &t.b] {
        assert_eq!(peer.works.iter().find_map(|p| p.tile(anchor)), Some(Panel));
    }
    t.stop();
    Ok(())
}
