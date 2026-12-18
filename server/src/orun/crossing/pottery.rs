//! Place both runs on the same ground using only room commands. The
//! additional row must come from pressure, never a second water credit.
use super::{joinery::advance, *};
use Outcome::*;
use orun::{
    tank::{Line, Op, Plan},
    work::{Cycle, Tile::*},
};

fn cell(x: i32, y: i32, z: i32) -> Vec3<i32> { orun::world(Vec2::new(x, y)).with_z(orun::SEA + z) }

fn clock(t: &Trial, kiln: Vec3<i32>) -> Cycle {
    let read = |peer: &Peer| peer.works.iter().find_map(|p| p.cycle(kiln));
    assert_eq!(read(&t.a), read(&t.b));
    read(&t.a).unwrap()
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn open_and_sealed_runs_survive_blocked_firing_and_replacement() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let crew = [Uuid::new_v4(), Uuid::new_v4()];
    let profile = common_net::msg::orun_profile(format!("pot-{}", crew[0]));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, crew[0], crew[1]);
    let mut t = start(&mut wire)?;
    t.material(27);
    let tools = [
        (384, Coppice),
        (385, ReedBed),
        (386, SplitBlock),
        (387, Twister),
    ];
    for (y, tile) in tools {
        t.stand(true, cell(122, y, 24));
        t.submit(true, work(cell(124, y, 24), tile), Built);
    }
    for _ in 0..2 {
        advance(&mut t, crew, 46)?;
        t.stand(true, cell(122, 384, 24));
        t.submit(true, work(cell(124, 384, 24), Coppice), HarvestLogs);
        t.stand(true, cell(122, 385, 24));
        t.submit(true, work(cell(124, 385, 24), ReedBed), HarvestReeds);
    }
    for _ in 0..3 {
        t.stand(true, cell(122, 387, 24));
        t.submit(true, work(cell(124, 387, 24), Twister), Twisted);
        t.stand(true, cell(122, 386, 24));
        t.submit(true, work(cell(124, 386, 24), SplitBlock), Sawing);
        advance(&mut t, crew, 31)?;
        t.submit(true, work(cell(124, 386, 24), SplitBlock), BoardsReady);
    }
    t.stand(true, cell(122, 384, 24));
    t.submit(true, work(cell(124, 384, 24), Coppice), HarvestLogs);
    for (y, _) in tools {
        t.stand(true, cell(122, y, 24));
        t.submit(true, work(cell(124, y, 24), Cut), Reclaimed);
    }
    let bench = cell(124, 385, 24);
    t.stand(true, cell(122, 385, 24));
    t.submit(true, work(bench, Bench), Built);
    t.submit(true, work(bench, Gutter), MadeGutters);
    t.submit(true, work(bench, Cut), Reclaimed);
    let kiln = cell(124, 385, 25);
    t.submit(true, work(bench, Footing), Founded);
    t.submit(true, work(kiln, Press), Built);
    // One clay pair for the kiln and two for pipes.
    for _ in 0..3 {
        t.submit(true, work(kiln, Kiln), PressedClay);
    }
    t.submit(true, work(kiln, Cut), Reclaimed);
    t.submit(true, work(kiln, Kiln), Built);
    t.submit(true, work(kiln, Kiln), Charring);
    advance(&mut t, crew, 24)?;
    t.submit(true, work(kiln, Kiln), Working);
    advance(&mut t, crew, 1)?;
    t.submit(true, work(kiln, Kiln), Charred);
    t.submit(true, work(kiln, Sleeve), NeedCan);
    assert_eq!(t.snapshot().joinery.coal, Some(2));
    let plan = Plan::new(cell(121, 385, 25), 0);
    let face = plan.approach().with_z(orun::SEA + 24);
    for y in 382..=385 {
        for x in 120..=123 {
            let p = cell(x, y, 24);
            let brace = p == plan.inlet() - Vec3::unit_z();
            t.stand(true, cell(x, y + 1, 24));
            t.submit(
                true,
                work(p, if brace { Footing } else { Fill }),
                if brace { Founded } else { Packed },
            );
        }
    }
    t.stand(true, face);
    let id = t.tank_op(Op::Place(plan), TankBuilt).id;
    assert_eq!(t.snapshot().fill, 0);
    let near = cell(121, 386, 24);
    let far = cell(121, 387, 24);
    t.submit(true, work(near, Gutter), Built);
    assert_eq!(t.inspect_tank().line, Line::Gap);
    t.stand(true, cell(122, 387, 24));
    t.submit(true, work(far, Gutter), Built);
    let open = t.inspect_tank();
    assert_eq!(open.line, Line::Joined {
        sections: 2,
        open: 2,
        rows: 1
    });
    assert!(!open.pump_link());

    // A roof installed after payment stops the work clock until removed.
    t.load(district::terrace::pool_key());
    t.stand(true, cell(258, 329, 21));
    t.tank_op(Op::Fetch(id), TankLifted);
    let side = cell(126, 385, 24);
    t.stand(true, side);
    let paid = t.submit(true, work(kiln, Sleeve), Firing);
    let tank = t.inspect_tank();
    assert_eq!((tank.fired, tank.can, tank.lifted), (1, 1, 2));
    assert_eq!(t.snapshot().joinery.coal, Some(1));
    advance(&mut t, crew, 6)?;
    t.stand(true, cell(126, 386, 24));
    for z in [24, 25] {
        t.submit(true, work(cell(124, 386, z), Post), Built);
    }
    let cap = cell(124, 385, 26);
    t.stand(true, side);
    t.submit(true, work(cap, Panel), Built);
    let paused = clock(&t, kiln);
    assert!(paused.blocked);
    assert_eq!(paused.left_ms(i64::MAX), 14_000);
    t.submit(true, work(kiln, Kiln), NeedVent);
    advance(&mut t, crew, 90)?;
    t.stop();
    let mut t = start(&mut wire)?;
    t.stand(true, side);
    assert_eq!(clock(&t, kiln), paused);
    t.send(true, paid);
    replies(&mut t.room, &t.state, 10, paid.id);
    t.sync();
    t.ack(true, paid, Firing, true);
    assert_eq!(t.inspect_tank(), tank);
    assert_eq!(t.snapshot().joinery.coal, Some(1));
    t.submit(true, work(cap, Cut), Reclaimed);
    advance(&mut t, crew, 13)?;
    t.submit(true, work(kiln, Sleeve), Working);
    advance(&mut t, crew, 1)?;
    t.submit(true, work(kiln, Sleeve), Fired);
    assert_eq!(t.snapshot().joinery.sleeves, Some(2));

    // The last firing kit includes a real can of water. Even a rush
    // cannot debit it. The keeper can still tip that water into the tank.
    use orun::work::orders::{Action as Batch, Product, Request};
    let pipes = |action| {
        Intent::Production(Request {
            pos: kiln,
            product: Product::Sleeves,
            action,
        })
    };
    let stock = orun::work::Bill::available(t.snapshot(), false);
    assert_eq!(Product::Sleeves.missing(stock), None);
    t.submit(true, pipes(Batch::SetAside), ReservesChanged);
    t.submit(true, pipes(Batch::MakeTwo), Queued);
    t.submit(true, pipes(Batch::Rush), PriorityChanged);
    advance(&mut t, crew, 1)?;
    let order = clock(&t, kiln).order.unwrap();
    assert!(order.rush && !order.running);
    assert_eq!(t.inspect_tank(), tank);
    assert_eq!(t.snapshot().joinery.coal, Some(1));
    assert_eq!(t.snapshot().joinery.clay, Some(2));
    t.submit(true, pipes(Batch::Stop), Stopped);

    t.stand(true, face);
    t.tank_op(Op::Fill(id), TankFilled);
    t.load(district::terrace::pool_key());
    t.stand(true, cell(258, 329, 21));
    t.tank_op(Op::Fetch(id), TankLifted);
    t.stand(true, face);
    t.tank_op(Op::Fill(id), TankFilled);
    t.tank_op(Op::Water(id), TankWatered);
    t.tank_op(Op::Water(id), NoHead);
    assert_eq!(t.snapshot().jug.watered, 1);
    t.stand(true, cell(122, 387, 24));
    t.submit(true, work(far, Cut), Reclaimed);
    t.stand(true, face);
    t.tank_op(Op::Water(id), TankOffline);
    t.submit(true, work(near, Cut), Reclaimed);
    assert_eq!(t.snapshot().joinery.gutters, Some(2));
    t.submit(true, work(near, Sleeve), Built);
    t.stand(true, cell(122, 387, 24));
    t.submit(true, work(far, Sleeve), Built);
    let sealed = t.inspect_tank();
    assert!(sealed.pump_link());
    assert_eq!(sealed.line, Line::Joined {
        sections: 2,
        open: 0,
        rows: 2
    });
    t.stand(true, face);
    t.tank_op(Op::Water(id), TankWatered);
    assert_eq!(t.snapshot().jug.watered, 2);
    let done = t.inspect_tank();
    assert_eq!(
        (done.used, done.fired, done.water, done.lifted),
        (2, 1, 1, 4)
    );
    t.stop();
    let mut t = start(&mut wire)?;
    assert_eq!(t.inspect_tank(), done);

    // First cuts are finite. Replaying an acknowledgement, backfilling,
    // reopening the world and mining the same block must not credit it again.
    t.load(orun::gallery::key());
    t.stand(true, cell(340, 246, 42));
    let vein = |index, dig| Intent::Gallery(orun::gallery::Edit { index, dig });
    let first = t.submit(true, vein(16, true), Dug);
    t.send(true, first);
    replies(&mut t.room, &t.state, 10, first.id);
    t.sync();
    t.ack(true, first, Dug, true);
    assert_eq!(t.snapshot().joinery.ore, Some(1));
    t.submit(true, vein(16, false), Backfilled);
    t.stop();
    let mut t = start(&mut wire)?;
    t.load(orun::gallery::key());
    t.stand(true, cell(340, 246, 42));
    t.submit(true, vein(16, true), Dug);
    assert_eq!(t.snapshot().joinery.ore, Some(1));
    t.submit(true, vein(4, true), Dug);
    assert_eq!(t.snapshot().joinery.ore, Some(2));
    t.stand(true, side);
    // The pipe reserve also holds the last charcoal against unrelated
    // automatic smelting. Manual work may still draw it.
    let copper = |action| {
        Intent::Production(Request {
            pos: kiln,
            product: Product::Copper,
            action,
        })
    };
    let stock = orun::work::Bill::available(t.snapshot(), false);
    assert_eq!(Product::Copper.missing(stock), None);
    t.submit(true, copper(Batch::MakeTwo), Queued);
    advance(&mut t, crew, 1)?;
    assert!(!clock(&t, kiln).order.unwrap().running);
    assert_eq!(t.snapshot().joinery.coal, Some(1));
    t.submit(true, copper(Batch::Stop), Stopped);
    t.submit(true, work(kiln, Valve), Smelting);
    assert_eq!(t.snapshot().joinery.coal, Some(0));
    assert_eq!(t.snapshot().joinery.ore, Some(0));
    advance(&mut t, crew, 24)?;
    t.submit(true, work(kiln, Valve), Working);
    advance(&mut t, crew, 11)?;
    t.submit(true, work(kiln, Kiln), Smelted);
    assert_eq!(t.snapshot().joinery.blanks, Some(2));
    let vise = cell(124, 384, 24);
    t.stand(true, cell(126, 384, 24));
    t.submit(true, work(vise, Bench), Built);
    t.submit(true, work(vise, Valve), BentElbow);
    assert_eq!(t.snapshot().joinery.free_elbows(true, false), 1);

    // Retrofit the existing sleeve. Turning it edits the graph, with no
    // material debit or refund. Both operators must see the same colour.
    t.stand(true, face);
    t.submit(true, work(near, Valve), FittedValve);
    assert_eq!(t.snapshot().joinery.blanks, Some(0));
    assert_eq!(t.inspect_tank(), done);
    let shut = t.submit(true, work(near, Valve), ClosedValve);
    assert_eq!(t.inspect_tank().line, Line::Shut);
    t.tank_op(Op::Water(id), TankOffline);
    t.stop();
    let mut t = start(&mut wire)?;
    t.stand(true, face);
    t.send(true, shut);
    replies(&mut t.room, &t.state, 10, shut.id);
    t.sync();
    t.ack(true, shut, ClosedValve, true);
    let closed = t.inspect_tank();
    assert_eq!(closed.line, Line::Shut);
    assert!(!closed.needs_pump());
    for peer in [&mut t.a, &mut t.b] {
        peer.refresh(&t.state);
        assert_eq!(peer.view.get(near).ok().copied(), Some(ShutValve.block()));
    }
    t.submit(true, work(near, Valve), OpenedValve);
    assert_eq!(t.inspect_tank(), done);
    t.submit(true, work(near, Cut), Reclaimed);
    assert_eq!(t.snapshot().joinery.blanks, Some(1));
    assert_eq!(t.snapshot().joinery.sleeves, Some(1));
    t.submit(true, work(near, Valve), Built);
    assert_eq!(t.snapshot().joinery.blanks, Some(0));
    assert_eq!(t.inspect_tank(), done);

    // Use the extra elbow. The portable installation stays active through
    // the bond, the fixed installation, publisher replacement and packing.
    use common_net::msg::orun::dew::{self, Action, Talk};
    t.load(district::arch::key());
    t.stand(true, cell(181, 337, 27));
    t.submit(true, Intent::SetPlank { fitted: true }, Fitted);
    let offered = wait_for("carrier delivers across the restored arch", || {
        t.room.advance_dew(Duration::from_millis(200), false);
        t.room.drain(&t.state, 13);
        t.room.0.as_ref()?.dew.filter(|d| d.action == Action::Offer)
    });
    t.sync();
    assert_eq!(t.a.dew.unwrap().sequence, offered.sequence);
    assert!(offered.can_handle(crew[0]));
    let keeper = offered.pos + Vec3::unit_y();
    let target = offered.pos + Vec3::unit_z() * 0.8;
    assert!(
        t.state
            .terrain()
            .contains_key_real(target.xy().as_::<i32>().wpos_to_cpos()),
        "unloaded {target:?}"
    );
    assert!(
        matches!(
            t.state
                .terrain()
                .ray(keeper + Vec3::unit_z(), target)
                .until(Block::is_solid)
                .cast()
                .1,
            Ok(None)
        ),
        "occluded {target:?}"
    );
    let request = Talk {
        id: Uuid::new_v4(),
        individual: offered.individual,
        sequence: offered.sequence,
        epoch: t.snapshot().epoch,
        care: None,
        install: None,
    };
    t.room
        .talk(t.a.entity, crew[0], keeper, &t.state.terrain(), request, &[
        ]);
    wait_for("keeper receives the carrier", || {
        t.room.drain(&t.state, 14);
        t.room.0.as_ref()?.dew?.owner
    });
    t.sync();
    let fitting = |t: &mut Trial, install: bool| {
        let talk = Talk {
            id: Uuid::new_v4(),
            epoch: t.snapshot().epoch,
            sequence: t.a.dew.unwrap().sequence,
            install: Some(install),
            ..request
        };
        t.room.talk(
            t.a.entity,
            crew[0],
            dew::tap() + Vec3::unit_y(),
            &t.state.terrain(),
            talk,
            &[],
        );
        wait_for("use a separate elbow at the trough", || {
            t.room.drain(&t.state, 15);
            (t.room.0.as_ref()?.dew?.cistern == install.then_some(0)).then_some(())
        });
        t.sync();
        for peer in [&t.a, &t.b] {
            assert_eq!(peer.dew.unwrap().cistern, install.then_some(0));
        }
        assert_eq!(
            t.snapshot().joinery.free_elbows(true, install),
            i64::from(!install)
        );
    };
    fitting(&mut t, true);
    let both = t.inspect_tank();
    t.stop();
    let mut t = start(&mut wire)?;
    assert_eq!(t.inspect_tank(), both);
    assert_eq!(t.a.dew.unwrap().cistern, Some(0));
    t.stand(true, face);
    t.tank_op(Op::Drain(id), TankDrained);
    fitting(&mut t, false);
    assert_eq!(t.snapshot().joinery.elbows, Some(1));
    t.stop();
    Ok(())
}
