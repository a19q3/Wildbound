//! The farmer's issued cheese buys a log from a real coppice. Its carrier
//! uses two neighbouring registered saws and puts it to work for the town.
use super::{
    super::barter::{Driver, provision, totals},
    *,
};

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
    let (_store, mut d, [alice, bob]) = provision(&mut t)?;
    assert_eq!(totals(&t), [[0, 1], [0, 1]]);
    let supply = quote(&mut t, true, locker);
    assert_eq!(supply.logs, 2);
    let pack = accept(locker, supply, Pack(alice));
    let wrong = accept(locker, supply, Pack(bob));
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
    let over = accept(locker, supply, Pack(alice));
    carry(&mut t, &mut d, true, over, Status::FullBag);
    swap_bag(&t, original);
    assert_eq!(quote(&mut t, true, locker).logs, 2);
    let packed = carry(&mut t, &mut d, true, pack, Status::Packed);
    assert_eq!(packed.quote.unwrap().logs, 1);
    assert!(carry(&mut t, &mut d, true, pack, Status::Packed).replay);
    assert_eq!(totals(&t), [[1, 1], [0, 1]]);
    let stale = accept(locker, supply, Pack(alice));
    carry(&mut t, &mut d, true, stale, Status::Changed);
    t.stand(true, locker.pos + Vec3::unit_x());
    t.stand(false, other.pos + Vec3::unit_x());
    d.sell_log(&mut t);
    assert_eq!(totals(&t), [[0, 2], [1, 0]]);
    let deposit = accept(other, quote(&mut t, false, other), Stow(bob));
    let bin = carry(&mut t, &mut d, false, deposit, Status::Stowed)
        .quote
        .unwrap();
    assert_eq!((bin.logs, bin.allowance), (1, 0));
    assert!(carry(&mut t, &mut d, false, deposit, Status::Stowed).replay);
    let empty = accept(other, bin, Stow(bob));
    carry(&mut t, &mut d, false, empty, Status::EmptyBag);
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
    let pack = accept(other, bin, Pack(bob));
    carry(&mut t, &mut d, false, pack, Status::Packed);
    let donate = accept(town, quote(&mut t, false, town), Stow(bob));
    carry(&mut t, &mut d, false, donate, Status::Stowed);
    let public = quote(&mut t, false, town);
    assert_eq!(public.logs, 1);
    let bad = accept(town, public, Pack(bob));
    carry(&mut t, &mut d, false, bad, Status::Closed);
    let baseline = t.snapshot();
    commission::saw(&mut f, &mut t, false, town)?;
    let give = accept(town, quote(&mut t, false, town), Contribute);
    run(&mut t, false, give, Status::Contributed);
    assert_eq!(
        t.snapshot().joinery.boards.unwrap_or(0),
        baseline.joinery.boards.unwrap_or(0) + 2
    );
    assert_eq!(t.snapshot().logs, baseline.logs);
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
    let deposit = accept(bin, quote(&mut t, true, bin), Stow(alice));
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
