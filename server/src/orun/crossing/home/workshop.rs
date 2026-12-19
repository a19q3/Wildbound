//! Neither native client is the service administrator.
use super::*;
use crate::orun::crossing::joinery::{advance, prepare};
use Outcome::*;
use common::orun::{
    crew::{Order, Pause},
    work::{
        Tile::*,
        orders::{Action, Product, Request},
        plan::{self, Site, Span},
    },
};

fn point(x: i32, y: i32) -> Vec3<i32> { orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24) }
fn command(t: &Trial, order: Order) -> Intent {
    Intent::Crew {
        epoch: t.snapshot().epoch,
        order,
    }
}
fn saw(pos: Vec3<i32>, action: Action) -> Intent {
    Intent::Production(Request {
        pos,
        product: Product::Boards,
        action,
    })
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn two_residents_control_separate_jobs_and_revocation_stops_new_debits() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let id = &f.profile.campaign;
    let crew = [f.resident, f.guest];
    prepare(&mut t, crew, 0)?;
    let bench = point(124, 384);
    let flag = point(123, 385);
    let job = |t: &Trial| t.snapshot().yard.unwrap().job.unwrap();
    let order = |t: &Trial| {
        t.a.works
            .iter()
            .find_map(|p| p.cycle(bench))
            .unwrap()
            .order
            .unwrap()
    };
    t.stand(true, point(122, 385));
    t.stand(false, point(126, 384));
    t.submit(true, work(bench, Bench), Built);
    t.submit(true, saw(bench, Action::SetAside), HostOnly);
    t.submit(true, saw(bench, Action::RunSaw), HostOnly);
    t.submit(true, saw(bench, Action::KeepFour), Stocking);
    assert_eq!(order(&t).requested_by.unwrap().0, f.resident);
    assert_eq!(t.snapshot().logs, 1);
    t.submit(false, saw(bench, Action::Rush), HostOnly);
    t.submit(false, saw(bench, Action::Stop), HostOnly);
    t.submit(true, saw(bench, Action::Rush), PriorityChanged);
    f.db.execute("UPDATE wb_workshop SET timber=false WHERE campaign=$1", &[
        id,
    ])?;
    advance(&mut t, crew, 31)?;
    assert_eq!(order(&t).ready, 2);
    assert!(!order(&t).running);
    assert_eq!(t.snapshot().logs, 1);
    t.submit(false, saw(bench, Action::Collect), HostOnly);
    f.db.execute("UPDATE wb_workshop SET timber=true WHERE campaign=$1", &[
        id,
    ])?;
    advance(&mut t, crew, 1)?;
    assert!(order(&t).running);
    assert_eq!(t.snapshot().logs, 0);
    t.submit(false, saw(bench, Action::Collect), Collected);
    t.submit(true, saw(bench, Action::Stop), Stopped);
    advance(&mut t, crew, 31)?;
    assert_eq!(order(&t).ready, 2);
    t.submit(true, command(&t, Order::Pitch(point(121, 385))), HostOnly);
    t.order(true, Order::Pitch(flag));
    let principal = f.db.query_one(
        "SELECT principal::text FROM wb_assignment WHERE asset=$1::text::uuid AND world=$2",
        &[&t.snapshot().yard.unwrap().worker.to_string(), id],
    )?;
    assert_eq!(principal.get::<_, &str>(0), f.admin.to_string());
    t.submit(false, command(&t, Order::Grant(Some(f.guest))), HostOnly);
    let send = |rack| Order::Supply {
        rack,
        product: Product::Boards,
    };
    t.submit(true, command(&t, send(point(122, 384))), HostOnly);
    t.order(false, send(bench));
    t.submit(true, command(&t, Order::Cancel), HostOnly);
    t.submit(true, command(&t, Order::Adopt), HostOnly);
    for _ in 0..18 {
        t.step();
        if job(&t).carrying {
            break;
        }
    }
    let loaded = job(&t);
    assert!(loaded.carrying);
    assert_eq!(loaded.actor, f.guest);
    assert!(loaded.workshop.is_some());
    // Revoke before the next writer step, while the session still has
    // the old survey in memory. Cargo cannot be deposited or seized.
    f.db.execute("DELETE FROM wb_workshop WHERE campaign=$1", &[id])?;
    t.step();
    assert_eq!(job(&t).pause, Some(Pause::Permission));
    assert_eq!(job(&t).cursor, loaded.cursor);
    assert_eq!(t.snapshot().joinery.boards, Some(8));
    t.submit(false, command(&t, job(&t).recall()), HostOnly);
    f.db.execute("INSERT INTO wb_workshop VALUES($1,128,385,24,true)", &[id])?;
    for _ in 0..18 {
        t.step();
        if t.snapshot().yard.unwrap().job.is_none() {
            break;
        }
    }
    assert!(t.snapshot().yard.unwrap().job.is_none());
    assert_eq!(t.snapshot().joinery.boards, Some(10));
    t.order(false, Order::Pack);
    t.stop();
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn a_resident_assigns_a_drawing_and_another_cannot_recall_it() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let crew = [f.resident, f.guest];
    prepare(&mut t, crew, 0)?;
    let bench = point(124, 384);
    let flag = point(123, 385);
    let site = Site {
        anchor: point(125, 387),
        turn: 1,
    };
    t.stand(true, point(122, 385));
    t.stand(false, point(127, 385));
    t.submit(true, work(bench, Bench), Built);
    t.submit(true, saw(bench, Action::KeepFour), Stocking);
    advance(&mut t, crew, 31)?;
    advance(&mut t, crew, 31)?;
    t.order(true, Order::Pitch(flag));
    t.submit(
        true,
        Intent::Drawing(plan::Request::Span {
            site,
            design: Span {
                spacing: 1,
                ..Span::default()
            },
        }),
        PlanPinned,
    );
    t.order(false, Order::AssembleFromRacks);
    t.step();
    let pending = t.snapshot().yard.unwrap().job.unwrap();
    assert!(pending.carrying);
    assert_eq!(pending.actor, f.guest);
    t.submit(true, command(&t, Order::Cancel), HostOnly);
    let id = &f.profile.campaign;
    f.db.execute("UPDATE wb_workshop SET east=east-1 WHERE campaign=$1", &[
        id,
    ])?;
    advance(&mut t, crew, 1)?;
    t.step();
    assert_eq!(
        t.snapshot().yard.unwrap().job.unwrap().pause,
        Some(Pause::Permission)
    );
    f.db.execute("UPDATE wb_workshop SET east=east+1 WHERE campaign=$1", &[
        id,
    ])?;
    advance(&mut t, crew, 1)?;
    let mut picked = false;
    for _ in 0..250 {
        t.step();
        let Some(j) = t.snapshot().yard.unwrap().job else {
            break;
        };
        assert_eq!(j.id, pending.id);
        assert_eq!(j.pause, None, "{j:?}");
        picked |= j.carrying && j.freight.is_some();
    }
    assert!(picked && t.snapshot().yard.unwrap().job.is_none());
    assert_eq!(t.snapshot().joinery.boards, Some(1));
    t.stop();
    Ok(())
}
