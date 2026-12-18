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
    // Give the younger, higher-coordinate kiln priority for one pair.
    let a = site(385);
    let b = site(386);
    assert!(a.y > b.y);
    t.stand(true, cell(122, 386));
    let hold = t.submit(true, order(b, SetAside), ReservesChanged);
    t.submit(true, order(b, MakeTwo), Queued);
    advance(&mut t, crew, 1)?;
    t.stand(true, cell(122, 385));
    t.stand(false, cell(126, 385));
    t.submit(false, order(a, KeepFour), HostOnly);
    let ticket = t.submit(true, order(a, KeepFour), Stocking);
    t.submit(false, order(a, Rush), HostOnly);
    t.submit(false, order(a, SetAside), HostOnly);
    let rush = t.submit(true, order(a, Rush), PriorityChanged);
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
    assert!(state(&t, a).rush && !state(&t, a).running && !state(&t, b).running);
    assert_eq!(t.snapshot().logs, 1);
    // A manual build can use that last log and return it.
    t.submit(true, work(site(387), Deck), Decked);
    assert_eq!(t.snapshot().logs, 0);
    // The same reserve keeps the carrier from taking the last log.
    // Completing the unit by hand crosses it off, even if removed before
    // the next crew tick.
    use orun::crew::{Order as CrewOrder, Pause};
    let deck = site(387);
    t.submit(
        true,
        Intent::Drawing(Drawing::Trace {
            first: deck,
            last: deck,
        }),
        PlanSaved,
    );
    t.submit(true, work(deck, Cut), Reclaimed);
    t.submit(
        true,
        Intent::Drawing(Drawing::Pin(Site {
            anchor: deck,
            turn: 0,
        })),
        PlanPinned,
    );
    t.stand(true, cell(122, 384));
    t.order(true, CrewOrder::Pitch(cell(121, 382)));
    t.stand(true, cell(122, 387));
    t.order(true, CrewOrder::Assemble);
    t.step();
    assert_eq!(
        t.snapshot().yard.unwrap().job.unwrap().pause,
        Some(Pause::Supplies)
    );
    assert_eq!(t.snapshot().logs, 1);
    t.submit(true, work(deck, Deck), Decked);
    t.submit(true, work(deck, Cut), Reclaimed);
    t.step();
    assert!(t.snapshot().yard.unwrap().job.is_none());
    assert_eq!(t.snapshot().logs, 1);
    t.submit(true, Intent::Drawing(Drawing::Lift), PlanLifted);
    t.stop();
    let mut t = start(&mut wire)?;
    let saved = t.snapshot();
    assert!(saved.joinery.reserves.protects(Product::Boards));
    assert!(state(&t, a).rush);
    for (y, cmd, outcome) in [(385, rush, PriorityChanged), (386, hold, ReservesChanged)] {
        t.stand(true, cell(122, y));
        t.send(true, cmd);
        replies(&mut t.room, &t.state, 10, cmd.id);
        t.sync();
        t.ack(true, cmd, outcome, true);
        assert_eq!(t.snapshot().revision, saved.revision);
    }
    assert!(state(&t, a).rush);
    assert_eq!(t.snapshot().joinery.reserves, saved.joinery.reserves);
    assert!(state(&t, a).turn >= state(&t, b).turn);
    t.submit(true, order(b, SetAside), ReservesChanged);
    assert_eq!(t.snapshot().logs, 1);
    advance(&mut t, crew, 1)?;
    assert!(!state(&t, a).rush);
    assert!(state(&t, a).running && !state(&t, b).running);
    assert_eq!(t.snapshot().logs, 0);
    let paid = clock(&t, a);
    // Trace a paid, running kiln. The drawing costs a fresh housing,
    // and cannot spend the input committed to the live batch.
    use orun::work::plan::{Request as Drawing, Site, bill};
    let destination = Site {
        anchor: site(387),
        turn: 0,
    };
    t.submit(
        true,
        Intent::Drawing(Drawing::Trace { first: a, last: a }),
        PlanSaved,
    );
    t.submit(true, Intent::Drawing(Drawing::Pin(destination)), PlanPinned);
    let drawing = t.snapshot().joinery.drawing.unwrap();
    assert_eq!(bill(drawing.edits(destination)), Kiln.cost());
    let copy = Intent::FitPart(drawing.edits(destination).next().unwrap());
    t.submit(true, copy, NeedTimber);
    assert_eq!(clock(&t, a), paid);
    assert_eq!(clock(&t, destination.anchor), None);
    assert_eq!(t.snapshot().logs, 0);
    t.stop();
    let mut t = start(&mut wire)?;
    t.stand(true, cell(122, 385));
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
    t.stand(true, cell(122, 386));
    t.submit(true, order(b, Collect), Collected);
    assert!(clock(&t, b).is_none());
    t.stand(true, cell(122, 385));
    let pickup = t.submit(true, order(a, Collect), Collected);
    assert_eq!(t.snapshot().joinery.coal, Some(6));
    advance(&mut t, crew, 1)?;
    assert_eq!(t.snapshot().logs, 1);
    t.submit(true, order(a, Stop), Stopped);
    t.stop();
    let mut t = start(&mut wire)?;
    t.stand(true, cell(122, 385));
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
    // A lone kiln honours the floor even on immediate submission.
    t.submit(true, order(a, SetAside), ReservesChanged);
    t.submit(true, order(a, MakeTwo), Queued);
    assert_eq!(t.snapshot().logs, 1);
    assert!(!state(&t, a).running);
    advance(&mut t, crew, 1)?;
    assert!(!state(&t, a).running);
    // A new order arriving between release and the shared beat cannot
    // take the last log ahead of an older order, even at a lower address.
    t.submit(true, order(a, SetAside), ReservesChanged);
    t.stand(true, cell(122, 386));
    t.submit(true, order(b, MakeTwo), Queued);
    assert_eq!(t.snapshot().logs, 1);
    assert!(state(&t, a).turn < state(&t, b).turn);
    advance(&mut t, crew, 1)?;
    assert!(state(&t, a).running && !state(&t, b).running);
    advance(&mut t, crew, 26)?;
    t.stand(true, cell(122, 385));
    t.submit(true, order(a, Collect), Collected);
    t.submit(true, work(a, Cut), Reclaimed);
    assert_eq!(t.snapshot().logs, 1);
    advance(&mut t, crew, 1)?;
    assert!(state(&t, b).running);
    assert_eq!(t.snapshot().logs, 0);
    let mut legacy = clock(&t, b).unwrap();
    legacy.order.as_mut().unwrap().turn = 0;
    t.stop();

    // Restore the protocol 47 shape of this disposable world's last
    // paid batch. It must finish exactly once without any timber left.
    let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
    let changed = db.execute(
        "UPDATE orun_cycle SET production=(production::jsonb - 'turn' - 'rush')::text
         WHERE campaign=$1 AND production IS NOT NULL",
        &[&profile.campaign],
    )?;
    assert_eq!(changed, 1);
    let mut t = start(&mut wire)?;
    assert_eq!(clock(&t, b), Some(legacy));
    t.stand(true, cell(122, 386));
    advance(&mut t, crew, 26)?;
    t.submit(true, order(b, Collect), Collected);
    assert_eq!(t.snapshot().joinery.coal, Some(12));
    assert_eq!(t.snapshot().logs, 0);
    // Reclaim the remaining kiln to pay for the copy. No orders,
    // products or heat should travel with the drawing across restarts.
    assert_eq!(t.snapshot().joinery.drawing, Some(drawing));
    t.submit(true, work(b, Cut), Reclaimed);
    t.submit(true, copy, Built);
    assert_eq!(clock(&t, destination.anchor), None);
    assert_eq!(t.snapshot().joinery.coal, Some(12));
    assert_eq!(t.snapshot().logs, 0);
    t.stop();
    Ok(())
}
