//! The farmer's issued cheese buys a log from a real coppice. Its carrier
//! uses two neighbouring registered saws and puts it to work for the town.
use super::{
    super::barter::{Driver, provision, totals},
    *,
};
use common_net::msg::orun::parcel::Timber::{Log, Pair};

fn seals(t: &Trial, a: bool) -> Vec<common::orun::crew::caravan::Waybill> {
    let bags = t.state.ecs().read_storage::<common::comp::Inventory>();
    let bag = bags.get(if a { t.a.entity } else { t.b.entity }).unwrap();
    bag.slots()
        .flatten()
        .filter_map(|item| item.waybill())
        .collect()
}

fn carry(t: &mut Trial, d: &mut Driver, a: bool, req: Request, expect: Status) -> Reply {
    send(t, a, req);
    let peer = if a { &mut t.a } else { &mut t.b };
    let reply = wait_for("mill freight", || {
        t.room.handle_freight(t.state.ecs(), &mut d.updater);
        while let Some(msg) = peer.game.try_recv::<ServerGeneral>().unwrap() {
            match msg {
                ServerGeneral::OrunMill(reply) => return Some(reply),
                other => peer.receive(other),
            }
        }
        None
    });
    assert_eq!(reply.id, req.id);
    assert_eq!(reply.result, expect, "{req:?} -> {reply:?}");
    reply
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn a_coppice_log_trades_between_bags_and_reaches_another_towns_builders() -> Result<()> {
    let (mut f, _wire, mut t, locker, other, town) = two_saws()?;
    let (_store, mut d, [alice, bob]) = provision(&mut t)?;
    assert_eq!(totals(&t), [[0, 1], [0, 1]]);
    let supply = quote(&mut t, true, locker);
    assert_eq!(supply.logs, 2);
    let pack = accept(locker, supply, Pack(alice, Log));
    let wrong = accept(locker, supply, Pack(bob, Log));
    carry(&mut t, &mut d, true, wrong, Status::Changed);
    let swap_bag = |t: &Trial, bag| {
        let mut bags = t.state.ecs().write_storage::<common::comp::Inventory>();
        std::mem::replace(&mut *bags.get_mut(t.a.entity).unwrap(), bag)
    };
    let mut full = common::comp::Inventory::with_empty();
    let slots: Vec<_> = full.slots_with_id().map(|(id, _)| id).collect();
    for slot in slots {
        *full.slot_mut(slot).unwrap() = Some(common::comp::Item::new_from_asset_expect(
            "common.items.food.apple",
        ));
    }
    let original = swap_bag(&t, full);
    let over = accept(locker, supply, Pack(alice, Log));
    carry(&mut t, &mut d, true, over, Status::FullBag);
    swap_bag(&t, original);
    assert_eq!(quote(&mut t, true, locker).logs, 2);
    let packed = carry(&mut t, &mut d, true, pack, Status::Packed(Log));
    assert_eq!(packed.quote.unwrap().logs, 1);
    assert!(carry(&mut t, &mut d, true, pack, Status::Packed(Log)).replay);
    assert_eq!(totals(&t), [[1, 1], [0, 1]]);
    let stale = accept(locker, supply, Pack(alice, Log));
    carry(&mut t, &mut d, true, stale, Status::Changed);
    t.stand(true, locker.pos + Vec3::unit_x());
    t.stand(false, other.pos + Vec3::unit_x());
    d.sell(&mut t, "common.items.log.wood");
    assert_eq!(totals(&t), [[0, 2], [1, 0]]);
    let initial = seals(&t, false)[0];
    assert_eq!(
        (
            initial.origin,
            initial.from,
            initial.saw,
            initial.deliveries
        ),
        (1, 1, None, 0)
    );
    let deposit = accept(
        other,
        quote(&mut t, false, other),
        Stow(bob, Log, Some(initial.dispatch)),
    );
    let bin = carry(&mut t, &mut d, false, deposit, Status::Stowed(Log))
        .quote
        .unwrap();
    assert_eq!((bin.logs, bin.allowance), (1, 0));
    assert!(carry(&mut t, &mut d, false, deposit, Status::Stowed(Log)).replay);
    let empty = accept(other, bin, Stow(bob, Log, None));
    carry(&mut t, &mut d, false, empty, Status::EmptyBag(Log));
    assert_eq!(totals(&t), [[0, 2], [0, 0]]);
    let (_, mut reader) = t.room.keeper_scope().unwrap().open()?;
    let bag = reader
        .load(&f.guest.to_string(), common::character::CharacterId(bob))?
        .0
        .inventory;
    assert!(
        bag.get_slot_of_item(&common::comp::Item::new_from_asset_expect(
            "common.items.log.wood"
        ))
        .is_none()
    );
    let pack = accept(other, bin, Pack(bob, Log));
    carry(&mut t, &mut d, false, pack, Status::Packed(Log));
    let next = seals(&t, false)[0];
    assert_eq!(next.lot, initial.lot);
    assert_ne!(next.dispatch, initial.dispatch);
    assert_eq!((next.origin, next.from, next.deliveries), (1, 2, 1));
    let old = accept(
        town,
        quote(&mut t, false, town),
        Stow(bob, Log, Some(initial.dispatch)),
    );
    carry(&mut t, &mut d, false, old, Status::Changed);
    assert_eq!(seals(&t, false), [next]);
    let donate = accept(
        town,
        quote(&mut t, false, town),
        Stow(bob, Log, Some(next.dispatch)),
    );
    carry(&mut t, &mut d, false, donate, Status::Stowed(Log));
    let public = quote(&mut t, false, town);
    assert_eq!(public.logs, 1);
    let bad = accept(town, public, Pack(bob, Log));
    carry(&mut t, &mut d, false, bad, Status::Closed);
    let baseline = t.snapshot();
    commission::saw(&mut f, &mut t, false, town)?;
    // Put the pair on the public crossing before returning it to the
    // workshop. The original source survives both a handoff and a cut.
    t.order(
        true,
        orun::crew::Order::Pitch(point(385) + Vec3::unit_x() * 2),
    );
    t.load(district::arch::key());
    t.stand(true, point(385) - Vec3::unit_x() * 2);
    t.stand(false, town.pos - Vec3::unit_x() * 2);
    let loaded = quote(&mut t, false, town);
    let repair = accept(town, loaded, Repair(loaded.arch.unwrap()));
    run(&mut t, false, repair, Status::Dispatched);
    t.sync();
    arch::walk(&mut t, |s| s.planked);
    let credit = t.snapshot().arch.unwrap();
    assert_eq!(credit.keeper, f.guest);
    let manifest = credit.mill.unwrap();
    assert_eq!(
        (
            manifest.origin,
            manifest.saw,
            manifest.from,
            manifest.deliveries
        ),
        (1, Some(2), 2, 2)
    );
    assert_ne!(manifest.lot, initial.lot);
    arch::walk(&mut t, |s| s.arch_run.is_none());
    let bank = orun::plank_cells()[1] + Vec3::unit_x() * 2;
    t.stand(true, bank);
    t.stand(false, bank + Vec3::unit_y());
    t.submit(
        true,
        Intent::SetPlank { fitted: false },
        Outcome::ReturnedPair,
    );
    assert_eq!(t.snapshot().first_arch, Some(credit));
    t.stand(true, locker.pos + Vec3::unit_x());
    t.stand(false, town.pos + Vec3::unit_x());
    let returned = quote(&mut t, false, town);
    assert_eq!(returned.boards, 2);
    let give = accept(town, returned, Contribute);
    run(&mut t, false, give, Status::Contributed);
    assert_eq!(
        t.snapshot().joinery.boards.unwrap_or(0),
        baseline.joinery.boards.unwrap_or(0) + 2
    );
    assert_eq!(t.snapshot().logs, baseline.logs);
    let history = f.db.query_one(
        "SELECT parent.entered,pair.entered,pair.lot::text,
                (SELECT count(*) FROM orun_mill_shipment s
                 WHERE s.campaign=parent.campaign AND s.lot=parent.lot AND s.arrival IS NOT NULL)
         FROM orun_mill_lot pair JOIN orun_mill_lot parent
           ON parent.campaign=pair.campaign AND parent.lot=pair.cut_from
         JOIN orun_mill_receipt used ON used.campaign=pair.campaign AND \
         used.operation=pair.spent_by
         WHERE pair.campaign=$1 AND parent.lot=$2::text::uuid AND used.command_id=$3::text::uuid
           AND parent.spent_by IS NOT NULL AND used.board_delta=-2",
        &[
            &f.profile.campaign,
            &initial.lot.to_string(),
            &give.id.to_string(),
        ],
    )?;
    assert_eq!(history.get::<_, String>(2), manifest.lot.to_string());
    assert_eq!(
        (
            history.get::<_, i32>(0),
            history.get::<_, i32>(1),
            history.get::<_, i64>(3)
        ),
        (1, 2, 2)
    );
    assert_eq!(quote(&mut t, true, locker).logs, 1);
    assert_eq!(quote(&mut t, false, town).boards, 0);
    assert_eq!(totals(&t), [[0, 2], [0, 0]]);
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn lost_keeper_rolls_back_the_town_deposit_and_fences_the_staged_bag() -> Result<()> {
    let (mut f, _wire, mut t) = setup()?;
    let (_store, mut d, [alice, _]) = provision(&mut t)?;
    let bin = inspect(384, true);
    let deposit = accept(bin, quote(&mut t, true, bin), Stow(alice, Log, None));
    t.state
        .ecs()
        .write_storage::<common::comp::Inventory>()
        .get_mut(t.a.entity)
        .unwrap()
        .push(common::comp::Item::new_from_asset_expect(
            "common.items.log.wood",
        ))
        .unwrap();
    let id = &f.profile.campaign;
    // Fail the character write after the saw and bag have both staged changes.
    assert_eq!(
        f.db.execute(
            "DELETE FROM wb_keeper WHERE campaign=$1 AND character_id=$2",
            &[id, &alice]
        )?,
        1
    );
    carry(&mut t, &mut d, true, deposit, Status::Busy);
    assert!(d.updater.disconnect_all_clients_requested());
    let r = f.db.query_one(
        "SELECT (SELECT count(*) FROM orun_mill_lot WHERE campaign=$1),
                (SELECT count(*) FROM orun_mill_receipt WHERE campaign=$1 AND \
         command_id=$2::text::uuid)",
        &[id, &deposit.id.to_string()],
    )?;
    assert_eq!((r.get::<_, i64>(0), r.get::<_, i64>(1)), (0, 0));
    Ok(())
}

fn two_saws() -> Result<(Home, Wire, Trial, Request, Request, Request)> {
    let (mut f, _wire, mut t) = pair()?;
    let tree = inspect(385, true);
    let shared = inspect(385, false);
    let locker = inspect(384, true);
    let other = inspect(386, true);
    let town = inspect(386, false);
    let reg = accept(tree, quote(&mut t, true, tree), Register);
    run(&mut t, true, reg, Status::Registered);
    t.stand(true, other.pos + Vec3::unit_x());
    t.submit(true, work(other.pos, Bench), Outcome::Built);
    let id = f.profile.campaign.clone();
    f.db.execute(
        "INSERT INTO orun_mill_site(campaign,town,x,y,z,contribution)
        VALUES ($1,2,$2,$3,$4,true)",
        &[&id, &other.pos.x, &other.pos.y, &other.pos.z],
    )?;
    f.db.execute("INSERT INTO orun_mill_bin(campaign,town) VALUES ($1,2)", &[
        &id,
    ])?;
    let grant = accept(shared, quote(&mut t, true, shared), ToggleShare);
    run(&mut t, true, grant, Status::ShareOpened);
    f.db.execute(
        "UPDATE orun_timber_plot SET ready_at=now()-interval '1 second' WHERE campaign=$1",
        &[&id],
    )?;
    let harvest = accept(tree, quote(&mut t, true, tree), Harvest);
    run(&mut t, true, harvest, Status::Harvested);
    Ok((f, _wire, t, locker, other, town))
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn one_finished_pair_can_trade_travel_and_enter_public_works_only_once() -> Result<()> {
    let (mut f, _wire, mut t, locker, other, town) = two_saws()?;
    let (_store, mut d, [alice, bob]) = provision(&mut t)?;
    let baseline = t.snapshot().joinery.boards.unwrap_or(0);
    let before = quote(&mut t, true, locker);
    let empty = accept(locker, before, Pack(alice, Pair));
    carry(&mut t, &mut d, true, empty, Status::NeedBoards);
    commission::saw(&mut f, &mut t, true, locker)?;
    let stock = quote(&mut t, true, locker);
    assert_eq!((stock.logs, stock.boards), (1, 2));
    let pack = accept(locker, stock, Pack(alice, Pair));
    let left = carry(&mut t, &mut d, true, pack, Status::Packed(Pair))
        .quote
        .unwrap();
    assert_eq!((left.logs, left.boards), (1, 0));
    let asset = "common.items.wood.board_pair";
    t.stand(true, locker.pos + Vec3::unit_x());
    t.stand(false, other.pos + Vec3::unit_x());
    d.sell(&mut t, asset);
    let (_, mut reader) = t.room.keeper_scope().unwrap().open()?;
    let first = seals(&t, false)[0];
    assert_eq!(first.saw, Some(1));
    let mut saved = || -> Result<Option<common::orun::crew::caravan::Waybill>> {
        Ok(reader
            .load(&f.guest.to_string(), common::character::CharacterId(bob))?
            .0
            .inventory
            .slots()
            .flatten()
            .find_map(|i| i.waybill()))
    };
    assert_eq!(saved()?, Some(first));
    assert!(carry(&mut t, &mut d, true, pack, Status::Packed(Pair)).replay);
    let wrong = accept(other, quote(&mut t, false, other), Stow(bob, Log, None));
    carry(&mut t, &mut d, false, wrong, Status::EmptyBag(Log));
    let deposit = accept(
        other,
        quote(&mut t, false, other),
        Stow(bob, Pair, Some(first.dispatch)),
    );
    let bin = carry(&mut t, &mut d, false, deposit, Status::Stowed(Pair))
        .quote
        .unwrap();
    assert_eq!((bin.logs, bin.boards), (0, 2));
    assert_eq!(saved()?, None);
    let carry_out = accept(other, bin, Pack(bob, Pair));
    carry(&mut t, &mut d, false, carry_out, Status::Packed(Pair));
    let second = seals(&t, false)[0];
    assert_eq!(saved()?, Some(second));
    assert_eq!(second.lot, first.lot);
    assert_eq!(
        (second.origin, second.from, second.saw, second.deliveries),
        (1, 2, Some(1), 1)
    );
    let gift = accept(
        town,
        quote(&mut t, false, town),
        Stow(bob, Pair, Some(second.dispatch)),
    );
    let received = carry(&mut t, &mut d, false, gift, Status::Stowed(Pair))
        .quote
        .unwrap();
    assert_eq!((received.logs, received.boards), (0, 2));
    assert_eq!(saved()?, None);
    let take = accept(town, received, Pack(bob, Pair));
    carry(&mut t, &mut d, false, take, Status::Closed);
    run(
        &mut t,
        false,
        accept(town, received, Contribute),
        Status::Contributed,
    );
    assert!(carry(&mut t, &mut d, false, gift, Status::Stowed(Pair)).replay);
    let again = accept(town, quote(&mut t, false, town), Stow(bob, Pair, None));
    carry(&mut t, &mut d, false, again, Status::EmptyBag(Pair));
    assert_eq!(t.snapshot().joinery.boards.unwrap_or(0), baseline + 2);
    assert_eq!(quote(&mut t, false, town).boards, 0);
    let row = f.db.query_one(
        "SELECT count(*), count(spent_by) FROM orun_mill_lot
        WHERE campaign=$1 AND boards",
        &[&f.profile.campaign],
    )?;
    assert_eq!((row.get::<_, i64>(0), row.get::<_, i64>(1)), (1, 1));
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn two_seals_and_loose_wood_share_a_bag_without_substitution() -> Result<()> {
    let (mut f, _wire, mut t, locker, other, _) = two_saws()?;
    let (_store, mut d, [alice, bob]) = provision(&mut t)?;
    let loose = common::comp::Item::new_from_asset_expect(Log.asset());
    t.state
        .ecs()
        .write_storage::<common::comp::Inventory>()
        .get_mut(t.a.entity)
        .unwrap()
        .push(loose)
        .unwrap();
    for _ in 0..2 {
        let pack = accept(locker, quote(&mut t, true, locker), Pack(alice, Log));
        carry(&mut t, &mut d, true, pack, Status::Packed(Log));
    }
    let first = seals(&t, true);
    assert_eq!(first.len(), 2);
    assert_ne!(first[0].lot, first[1].lot);
    assert_ne!(first[0].dispatch, first[1].dispatch);
    assert_eq!(totals(&t)[0][0], 3);
    let mut reader = t.room.keeper_scope().unwrap().open()?.1;
    let saved = reader
        .load(
            &f.resident.to_string(),
            common::character::CharacterId(alice),
        )?
        .0
        .inventory;
    let wood: Vec<_> = saved.slots().flatten().filter(|i| Log.matches(i)).collect();
    assert_eq!(wood.len(), 3);
    for (n, item) in wood.iter().enumerate() {
        assert_eq!(item.amount(), 1);
        assert_eq!(item.is_stackable(), item.waybill().is_none());
        for other in &wood[..n] {
            assert!(!item.can_merge(other));
            assert_ne!(item.item_hash(), other.item_hash());
        }
    }
    t.stand(true, other.pos + Vec3::unit_x());
    t.stand(false, other.pos - Vec3::unit_x());
    let issue = first[1].dispatch;
    let absent = accept(
        other,
        quote(&mut t, false, other),
        Stow(bob, Log, Some(issue)),
    );
    carry(&mut t, &mut d, false, absent, Status::EmptyBag(Log));
    let wrong = accept(
        other,
        quote(&mut t, true, other),
        Stow(alice, Pair, Some(issue)),
    );
    carry(&mut t, &mut d, true, wrong, Status::Changed);
    let chosen = accept(
        other,
        quote(&mut t, true, other),
        Stow(alice, Log, Some(issue)),
    );
    carry(&mut t, &mut d, true, chosen, Status::Stowed(Log));
    assert_eq!(seals(&t, true), [first[0]]);
    let loose = accept(other, quote(&mut t, true, other), Stow(alice, Log, None));
    carry(&mut t, &mut d, true, loose, Status::Stowed(Log));
    let empty = accept(other, quote(&mut t, true, other), Stow(alice, Log, None));
    carry(&mut t, &mut d, true, empty, Status::EmptyBag(Log));
    assert_eq!(seals(&t, true), [first[0]]);
    assert_eq!(totals(&t)[0][0], 1);
    let row = f.db.query_one(
        "SELECT count(*),count(arrival) FROM orun_mill_shipment WHERE campaign=$1",
        &[&f.profile.campaign],
    )?;
    assert_eq!((row.get::<_, i64>(0), row.get::<_, i64>(1)), (2, 1));
    Ok(())
}
