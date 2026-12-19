//! Orders are attached to installed work surfaces, never to a connection.
//! The campaign revision serialises funding, collection and cancellation.
use super::{Outcome, Result, Snapshot, record_edit, snapshot, tank, works};
use common::{
    orun::{
        Receipt,
        work::{
            self, Bill, Edit,
            orders::{Action, Change, Request},
        },
    },
    terrain::CoordinateConversions,
    weather::WeatherGrid,
};
use postgres::Transaction;

pub(super) fn commit(
    tx: &mut Transaction<'_>,
    id: &str,
    prior: Snapshot,
    site: Edit,
    change: Change,
    actor: &str,
    key: &str,
) -> Result<i64> {
    let rev = record_edit(
        tx,
        id,
        actor,
        prior.epoch,
        prior.revision,
        "orun.production.v1",
        key,
    )?;
    works::apply(tx, id, change.bill)?;
    works::insert(tx, id, site, rev, change.bill, Some("order.v1"))?;
    if change.bill.can != 0 {
        tank::after_work(tx, id, prior.tank, rev, change.bill, Outcome::Firing)?;
    }
    let p = site.pos;
    if let Some(c) = change.cycle {
        works::store_cycle(tx, id, p, site.tile, rev, c)?;
    } else {
        tx.execute(
            "DELETE FROM orun_cycle WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4",
            &[&id, &p.x, &p.y, &p.z],
        )?;
    }
    let chunk = p.xy().wpos_to_cpos();
    tx.execute(
        "INSERT INTO orun_chunks(campaign,x,y,revision) VALUES($1,$2,$3,$4)
        ON CONFLICT(campaign,x,y) DO UPDATE SET revision=excluded.revision",
        &[&id, &chunk.x, &chunk.y, &rev],
    )?;
    Ok(rev)
}

// Sample at the world-space centre of each rack, including remote
// workshops. The worker sees the same threshold as the wildlife survey.
fn spray(weather: Option<&WeatherGrid>, pos: vek::Vec3<i32>) -> bool {
    weather.is_some_and(|grid| grid.get_interpolated(pos.xy().as_::<f32>() + 0.5).rain >= 0.1)
}

pub(super) fn act(
    tx: &mut Transaction<'_>,
    id: &str,
    actor_id: common::uuid::Uuid,
    workshop: Option<work::Workshop>,
    req: Request,
    ack: &mut Receipt,
    now: i64,
    held: bool,
    weather: Option<&WeatherGrid>,
    service_ready: bool,
) -> Result<Outcome> {
    let player = actor_id.to_string();
    let actor = player.as_str();
    let s = snapshot(tx, id)?;
    let prior = works::orders(tx, id, req.pos, 0)?.pop().map(|(_, c)| c);
    if workshop.is_some_and(|site| !req.permitted(site, actor_id, prior.and_then(|c| c.order))) {
        return Ok(Outcome::HostOnly);
    }
    if work::reserved(req.pos) || works::installed(tx, id, req.pos)? != Some(req.site().tile) {
        return Ok(Outcome::Stale);
    }
    // Adjustments leave the carrier's claim intact. A
    // keeper can unblock a waiting delivery without cancelling its trip.
    if s.tank.is_some_and(|t| t.plan.holds(req.pos))
        || (!req.action.adjusts()
            && s.yard.is_some_and(|y| y.held(req.pos)))
    {
        return Ok(Outcome::Reserved);
    }
    if req.action == Action::SetAside {
        let mut reserves = s.joinery.reserves;
        reserves.toggle(req.product);
        ack.revision = record_edit(
            tx,
            id,
            actor,
            s.epoch,
            s.revision,
            "orun.reserve.v1",
            &ack.id.to_string(),
        )?;
        tx.execute(
            "UPDATE orun_rooms SET hand_reserves=$2 WHERE campaign=$1",
            &[&id, &serde_json::to_string(&reserves)?],
        )?;
        return Ok(Outcome::ReservesChanged);
    }
    if req.action == Action::RunSaw {
        // The timber debit (if any), the water withdrawal and the new
        // rate share one revision, including when the wheel starts mid-cut.
        let (change, after) = match req.run_saw(
            prior, now, service_ready, Bill::available(s, held), s.tank,
        ) {
            Ok(v) => v,
            Err(reason) => return Ok(reason),
        };
        ack.revision = commit(tx, id, s, req.site(), change, actor, &ack.id.to_string())?;
        tank::write(tx, id, after, ack.revision, false)?;
        return Ok(Outcome::SawPowered);
    }
    let mut free = s.joinery.reserves.spendable(Bill::available(s, held));
    // A lone station can start immediately. Once another order exists,
    // let the same beat arbitrate every claim, including a new order
    // submitted between a harvest and the next beat.
    if matches!(req.action, Action::MakeTwo | Action::KeepFour)
        && req.product.missing(free).is_none()
        && tx
            .query_opt(
                "SELECT 1 FROM orun_cycle WHERE campaign=$1 AND production IS NOT NULL LIMIT 1",
                &[&id],
            )?
            .is_some()
    {
        free = Bill::default();
    }
    match req.apply_in_weather(prior, now, service_ready, free, spray(weather, req.pos)) {
        Err(reason) => Ok(reason),
        Ok((result, mut change)) => {
            if matches!(req.action, Action::MakeTwo | Action::KeepFour)
                && let Some(site) = workshop
            {
                change.cycle.as_mut().and_then(|c| c.order.as_mut())
                    .ok_or("new production order missing")?.requested_by = Some((actor_id, site));
            }
            ack.revision = commit(tx, id, s, req.site(), change, actor, &ack.id.to_string())?;
            Ok(result)
        },
    }
}

// Rush one pair, then favour the station waiting longest. A blocked or
// underfunded station leaves every ingredient available to the next one.
pub(super) fn tick(
    tx: &mut Transaction<'_>,
    id: &str,
    s: &mut Snapshot,
    now: i64,
    held: bool,
    weather: Option<&WeatherGrid>,
    home: Option<&crate::orun::home::Lease>,
) -> Result<crate::orun::worker::Clocks> {
    let mut clocks = vec![];
    let rows = tx.query(
        "SELECT x,y,z,at_ms,units,sheltered,recipe,blocked,production,mill
        FROM orun_cycle WHERE campaign=$1 AND production IS NOT NULL",
        &[&id],
    )?;
    if rows.is_empty() {
        return Ok(clocks);
    }
    tx.query_one(
        "SELECT 1 FROM orun_rooms WHERE campaign=$1 AND epoch=$2 AND revision=$3 FOR UPDATE",
        &[&id, &s.epoch, &s.revision],
    )?;
    let mut orders = Vec::with_capacity(rows.len());
    for row in rows {
        let (pos, c) = works::read_order(&row)?;
        let order = c.order.ok_or("missing workshop order")?;
        let tile = order.product.station();
        if !c.valid(tile) {
            return Err("invalid workshop order".into());
        }
        let rank = (!order.rush, order.turn, pos.into_array());
        orders.push((rank, pos, c, tile));
    }
    orders.sort_unstable_by_key(|entry| entry.0);
    let mut verified = std::collections::HashMap::new();
    for (_, pos, c, tile) in orders {
        let mut free = s.joinery.reserves.spendable(Bill::available(*s, held));
        // Paid work finishes. Neither a new batch nor the next turn of a
        // repeat order can debit the stores on a withdrawn survey.
        let order = c.order.unwrap();
        if let Some((player, origin)) = order.requested_by {
            let grant = match verified.entry((player, origin.east, origin.south, origin.level)) {
                std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
                std::collections::hash_map::Entry::Vacant(entry) => *entry.insert(match home {
                    Some(h) => h.verified_workshop(tx, id, player, |w| w.same_plot(origin))?,
                    None => None,
                }),
            };
            if !grant.is_some_and(|site| site.permits_station(pos, order.product)) {
                free = Bill::default();
            }
        }
        let next = if tile == work::Tile::DryingRack { c.weather(now, spray(weather, pos)) } else { c };
        // Publish a rate change even when no pair is due. Unchanged
        // weather on a paused rack produces no revision.
        let Some(change) = next.produce(now, free).or_else(|| (next != c).then_some(Change {
            cycle: Some(next),
            bill: Bill::default(),
        })) else {
            continue;
        };
        if works::installed(tx, id, pos)? != Some(tile) {
            return Err("missing ordered station".into());
        }
        let key = format!("batch:{}", s.revision);
        let rev = commit(tx, id, *s, Edit { pos, tile }, change, "workshop", &key)?;
        clocks.push((pos, change.cycle.ok_or("lost workshop order")?, rev));
        *s = snapshot(tx, id)?;
    }
    Ok(clocks)
}
