//! The bridge is on shared land, outside the registered mill.
use super::*;
use common_net::msg::orun::dew::{Action, Dew};

fn advance_until(t: &mut Trial, action: Action) -> Dew {
    let dew = wait_for("public water carrier", || {
        t.room.advance_dew(Duration::from_millis(200), false);
        t.room.drain(&t.state, 13);
        t.room.0.as_ref()?.dew.filter(|d| d.action == action)
    });
    t.sync();
    dew
}

fn arrive(t: &mut Trial) {
    t.load(district::arch::key());
    let bank = orun::plank_cells()[1] + Vec3::unit_x() * 2;
    t.stand(true, bank);
    t.stand(false, bank + Vec3::unit_y());
}

fn replay(t: &mut Trial, a: bool, cmd: Command, result: Outcome) {
    t.send(a, cmd);
    replies(&mut t.room, &t.state, 10, cmd.id);
    t.sync();
    t.ack(a, cmd, result, true);
}

fn check(t: &Trial, logs: i64, credit: Option<(Uuid, i64)>) {
    for state in [t.snapshot(), t.a.snapshot.unwrap(), t.b.snapshot.unwrap()] {
        assert_eq!(
            (
                state.logs,
                state.planked,
                state.arch.map(|c| (c.keeper, c.revision))
            ),
            (logs, credit.is_some(), credit)
        );
    }
    assert!(district::arch::matches(credit.is_some(), |p| t
        .state
        .get_block(p)));
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn residents_share_one_repair_and_keep_the_current_builders_credit() -> Result<()> {
    let (mut f, mut wire, mut t) = public_workshop()?;
    let name = format!("Mariner-{}", &f.resident.to_string()[..8]);
    f.db.execute(
        "UPDATE wb_player SET display_name=$2,name_key=lower($2)
        WHERE id=$1::text::uuid",
        &[&f.resident.to_string(), &name],
    )?;
    t.submit(false, Intent::FellOrchardTree, Outcome::Felled);
    arrive(&mut t);
    check(&t, 1, None);

    let fit = Intent::SetPlank { fitted: true };
    let remove = Intent::SetPlank { fitted: false };
    let a = Command {
        id: Uuid::new_v4(),
        expected: t.snapshot().revision,
        intent: fit,
    };
    let b = Command {
        id: Uuid::new_v4(),
        ..a
    };
    // Both residents submit against the same visible state before publication.
    t.send(true, a);
    t.send(false, b);
    replies(&mut t.room, &t.state, 10, b.id);
    t.sync();
    t.ack(true, a, Outcome::Fitted, false);
    t.ack(false, b, Outcome::Stale, false);
    let original = Some((f.resident, a.expected + 1));
    check(&t, 0, original);
    t.stop();

    let mut t = open_workshop(&mut f, &mut wire)?;
    arrive(&mut t);
    check(&t, 0, original);
    assert_eq!(t.b.snapshot.unwrap().arch.unwrap().byline(), name);
    replay(&mut t, false, b, Outcome::Stale);
    // Change the crossing while this individual is out carrying water.
    let departing = advance_until(&mut t, Action::Haul);
    assert_eq!(departing.pouch, 2);
    let refund = t.submit(false, remove, Outcome::Salvaged);
    assert_eq!(t.snapshot().first_arch.unwrap().byline(), name);
    check(&t, 1, None);

    // The worker still has a roster. The database no longer grants a repair.
    let id = &f.profile.campaign;
    let player = f.guest.to_string();
    f.db.execute(
        "DELETE FROM wb_world_resident WHERE campaign=$1 AND player=$2::text::uuid",
        &[id, &player],
    )?;
    t.submit(false, fit, Outcome::TreadDenied);
    check(&t, 1, None);
    f.db.execute(
        "INSERT INTO wb_world_resident(campaign,player) VALUES($1,$2::text::uuid)",
        &[id, &player],
    )?;

    let replacement = t.submit(false, fit, Outcome::Fitted);
    replay(&mut t, false, refund, Outcome::Salvaged);
    replay(&mut t, true, a, Outcome::Fitted);
    assert_eq!(t.snapshot().first_arch.unwrap().byline(), name);
    check(&t, 0, Some((f.guest, replacement.expected + 1)));
    assert_eq!(
        t.a.snapshot.unwrap().arch.unwrap().byline(),
        format!("Keeper-{}", &player[..8])
    );
    // Let the district's actual carrier walk the replacement and deliver the
    // whole load. Subsequent watering edits must leave the repair credit alone.
    let loaded = t.room.0.as_ref().unwrap().dew.unwrap();
    assert_eq!((loaded.individual, loaded.pouch), (departing.individual, 2));
    let carried = advance_until(&mut t, Action::Offer);
    assert_eq!(carried.individual, departing.individual);
    assert_eq!(carried.spills, departing.spills);
    for peer in [&t.a, &t.b] {
        let jug = peer.snapshot.unwrap().jug;
        assert_eq!((jug.watered, jug.spilled), (2, 0));
        assert_eq!(peer.dew.unwrap().individual, carried.individual);
    }
    check(&t, 0, Some((f.guest, replacement.expected + 1)));
    t.stop();
    Ok(())
}
