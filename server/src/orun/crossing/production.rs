//! Two native peers, room commands, real stock and a database restart.
use super::{joinery::advance, *};
use Outcome::*;
use orun::work::{
    Cycle,
    Tile::*,
    orders::{Action::*, Mode, Product, Request},
};

fn clock(t: &Trial, site: Vec3<i32>) -> Option<Cycle> {
    let read = |peer: &Peer| peer.works.iter().find_map(|p| p.cycle(site));
    assert_eq!(read(&t.a), read(&t.b));
    read(&t.a)
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn competing_kilns_wait_for_timber_and_release_each_rack_once() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("order-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let site = |y| cell(124, y) + Vec3::unit_z();
    let order = |pos, action| {
        Intent::Production(Request {
            pos,
            product: Product::Charcoal,
            action,
        })
    };
    let harvest = work(cell(124, 384), Coppice);
    t.material(11);
    t.stand(true, cell(122, 384));
    t.submit(true, harvest, Built);
    advance(&mut t, crew, 46)?;
    t.submit(true, harvest, HarvestLogs);
    for y in [385, 386] {
        t.stand(true, cell(122, y));
        t.submit(true, work(cell(124, y), Footing), Founded);
        t.submit(true, work(site(y), Press), Built);
        t.submit(true, work(site(y), Kiln), PressedClay);
        t.submit(true, work(site(y), Cut), Reclaimed);
        t.submit(true, work(site(y), Kiln), Built);
    }
    t.stand(true, cell(122, 387));
    t.submit(true, work(cell(124, 387), Footing), Founded);
    t.submit(true, work(site(387), Deck), Decked);
    assert_eq!(t.snapshot().logs, 0);
    // Submit in reverse order. A single salvaged log cannot pay both kilns.
    // Local south increases as the world Y coordinate decreases.
    let a = site(386);
    let b = site(385);
    assert!(a.y < b.y);
    t.stand(true, cell(122, 385));
    t.submit(true, order(b, MakeTwo), Queued);
    t.stand(true, cell(122, 386));
    t.stand(false, cell(126, 386));
    t.submit(false, order(a, KeepFour), HostOnly);
    let ticket = t.submit(true, order(a, KeepFour), Stocking);
    t.submit(true, work(a, Cut), OrderActive);
    t.submit(true, work(a, Valve), OrderActive);
    t.submit(true, order(a, Collect), Working);
    t.submit(
        true,
        Intent::Production(Request {
            pos: a,
            product: Product::Copper,
            action: Stop,
        }),
        Stale,
    );
    let state = |t: &Trial, p| clock(t, p).unwrap().order.unwrap();
    assert!(!state(&t, a).running && !state(&t, b).running);
    t.stand(true, cell(122, 387));
    t.submit(true, work(site(387), Cut), Reclaimed);
    advance(&mut t, crew, 1)?;
    assert!(state(&t, a).running && !state(&t, b).running);
    assert_eq!(t.snapshot().logs, 0);
    let paid = clock(&t, a);
    t.stop();
    let mut t = start(&mut wire)?;
    t.stand(true, cell(122, 386));
    assert_eq!(clock(&t, a), paid);
    t.send(true, ticket);
    replies(&mut t.room, &t.state, 10, ticket.id);
    t.sync();
    t.ack(true, ticket, Stocking, true);
    assert_eq!(clock(&t, a), paid);
    advance(&mut t, crew, 46)?;
    assert_eq!(state(&t, a).ready, 2);
    assert!(!state(&t, a).running && !state(&t, b).running);
    t.stand(true, cell(122, 384));
    t.submit(true, harvest, HarvestLogs);
    advance(&mut t, crew, 1)?;
    assert_eq!(t.snapshot().logs, 0);
    assert!(state(&t, a).running && state(&t, b).running);
    // The warm kiln reuses its heat. Its cold neighbour needs ten more seconds.
    advance(&mut t, crew, 15)?;
    assert_eq!(state(&t, a).ready, 4);
    assert!(state(&t, b).running);
    advance(&mut t, crew, 31)?;
    assert_eq!(state(&t, b).mode, Mode::Finish);
    t.stand(true, cell(122, 384));
    t.submit(true, harvest, HarvestLogs);
    let full = t.snapshot();
    advance(&mut t, crew, 70)?;
    assert_eq!(t.snapshot().logs, 2);
    assert_eq!(t.snapshot().revision, full.revision);
    assert_eq!(t.snapshot().joinery.coal, None);
    assert!(a.y < b.y);
    t.stand(true, cell(122, 385));
    t.submit(true, order(b, Collect), Collected);
    assert!(clock(&t, b).is_none());
    t.stand(true, cell(122, 386));
    let pickup = t.submit(true, order(a, Collect), Collected);
    assert_eq!(t.snapshot().joinery.coal, Some(6));
    advance(&mut t, crew, 1)?;
    assert_eq!(t.snapshot().logs, 1);
    t.submit(true, order(a, Stop), Stopped);
    t.stop();
    let mut t = start(&mut wire)?;
    t.stand(true, cell(122, 386));
    t.send(true, pickup);
    replies(&mut t.room, &t.state, 10, pickup.id);
    t.sync();
    t.ack(true, pickup, Collected, true);
    assert_eq!(t.snapshot().joinery.coal, Some(6));
    advance(&mut t, crew, 26)?;
    t.submit(true, order(a, Collect), Collected);
    assert_eq!(t.snapshot().joinery.coal, Some(8));
    assert_eq!(t.snapshot().logs, 1);
    assert!(clock(&t, a).unwrap().order.is_none());
    t.submit(true, work(a, Cut), Reclaimed);
    assert_eq!(t.snapshot().logs, 2);
    t.stop();
    Ok(())
}
