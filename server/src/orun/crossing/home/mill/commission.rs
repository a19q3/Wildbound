//! Drive both sides of the shortage through actual grove harvests and cuts.
use super::*;
use common_net::msg::orun::mill::{Need, Reward};

fn trade(t: &mut Trial, a: bool, req: Request) -> Request {
    let q = quote(t, a, req);
    accept(req, q, Fulfil(q.commission.unwrap()))
}

pub(super) fn saw(f: &mut Home, t: &mut Trial, actor: bool, bin: Request) -> Result<()> {
    let start = accept(bin, quote(t, actor, bin), Cut);
    run(t, actor, start, Status::Started);
    f.db.execute(
        "UPDATE orun_mill_cut SET ready_at=now()-interval '1 second' WHERE campaign=$1 AND river_end IS NULL",
        &[&f.profile.campaign],
    )?;
    let take = accept(bin, quote(t, actor, bin), Collect);
    run(t, actor, take, Status::Delivered);
    Ok(())
}

fn inventory(f: &mut Home) -> Result<Vec<(String, String, i16, bool)>> {
    Ok(f.db
        .query(
            "SELECT lot::text,origin::text,piece,boards FROM orun_mill_lot
         WHERE campaign=$1 AND spent_by IS NULL ORDER BY lot",
            &[&f.profile.campaign],
        )?
        .into_iter()
        .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3)))
        .collect())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE and loopback TCP"]
fn two_residents_race_a_real_shortage_and_the_town_buys_back_timber() -> Result<()> {
    let (mut f, mut wire, mut t) = pair()?;
    let shared = inspect(385, false);
    let tree = inspect(385, true);
    let public = inspect(384, false);
    let private = inspect(384, true);
    let reg = accept(tree, quote(&mut t, true, tree), Register);
    run(&mut t, true, reg, Status::Registered);
    // A different site in the same town uses the same public bin.
    let other = inspect(386, true);
    t.stand(true, other.pos + Vec3::unit_x());
    t.submit(true, work(other.pos, Bench), Outcome::Built);
    f.db.execute(
        "INSERT INTO orun_mill_site(campaign,town,x,y,z,contribution)
        SELECT campaign,town,$2,$3,$4,true FROM orun_mill_site WHERE campaign=$1",
        &[
            &f.profile.campaign,
            &other.pos.x,
            &other.pos.y,
            &other.pos.z,
        ],
    )?;
    let baseline = t.snapshot().revision;
    for (actor, personal) in [(true, true), (false, true), (true, false), (false, false)] {
        let bin = if personal {
            let grant = accept(shared, quote(&mut t, true, shared), ToggleShare);
            run(&mut t, true, grant, Status::ShareOpened);
            tree
        } else {
            shared
        };
        f.db.execute(
            "UPDATE orun_timber_plot SET ready_at=now()-interval '1 second' WHERE campaign=$1",
            &[&f.profile.campaign],
        )?;
        let harvest = accept(bin, quote(&mut t, actor, bin), Harvest);
        run(&mut t, actor, harvest, Status::Harvested);
        if personal {
            saw(&mut f, &mut t, actor, private)?;
        }
    }
    let before = inventory(&mut f)?;
    assert_eq!(before.len(), 8);
    let q = quote(&mut t, true, private);
    let offer = q.commission.unwrap();
    assert_eq!(offer.need, Need::Boards);
    let posted = quote(&mut t, false, public);
    assert_eq!(posted.commission, Some(offer));
    let denied = accept(public, posted, Fulfil(offer));
    run(&mut t, false, denied, Status::Changed);
    let changed = accept(
        private,
        q,
        Fulfil(common_net::msg::orun::mill::Commission {
            need: Need::Log,
            ..offer
        }),
    );
    run(&mut t, true, changed, Status::Changed);
    assert_eq!(inventory(&mut f)?, before);
    let orders = [trade(&mut t, true, private), trade(&mut t, false, other)];
    send(&mut t, true, orders[0]);
    send(&mut t, false, orders[1]);
    let replies = [
        read(&mut t, true, orders[0]),
        read(&mut t, false, orders[1]),
    ];
    let won = replies
        .iter()
        .position(|r| matches!(r.result, Status::Supplied(Reward::Logs {second: Some(_), third: None, ..})))
        .unwrap();
    assert_eq!(replies[1 - won].result, Status::Changed);
    let winner = won == 0;
    let rewarded = quote(&mut t, winner, private);
    assert_eq!(
        (rewarded.logs, rewarded.boards, rewarded.commission),
        (3, 0, None)
    );
    let home = quote(&mut t, true, public);
    assert_eq!((home.logs, home.boards), (2, 2));
    assert_eq!(inventory(&mut f)?, before);
    t.stop();

    let mut t = open_workshop(&mut f, &mut wire)?;
    assert!(run(&mut t, winner, orders[won], replies[won].result).replay);
    for _ in 0..2 {
        saw(&mut f, &mut t, true, public)?;
    }
    let before = inventory(&mut f)?;
    let q = quote(&mut t, winner, private);
    let offer = q.commission.unwrap();
    assert_eq!(offer.need, Need::Log);
    let deliver = accept(private, q, Fulfil(offer));
    send(&mut t, winner, deliver);
    let paid = read(&mut t, winner, deliver);
    assert!(matches!(paid.result, Status::Supplied(Reward::Boards(_))));
    assert!(run(&mut t, winner, deliver, paid.result).replay);
    let q = quote(&mut t, winner, private);
    assert_eq!((q.logs, q.boards, q.commission), (2, 2, None));
    let home = quote(&mut t, true, public);
    assert_eq!((home.logs, home.boards), (1, 4));
    assert_eq!(inventory(&mut f)?, before);
    assert_eq!(t.snapshot().revision, baseline);
    t.stop();
    Ok(())
}
