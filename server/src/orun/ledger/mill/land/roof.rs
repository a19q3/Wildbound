//! An outstanding pledge is one resident's log, never a debit against
//! public reserves. Bind payment and the handoff to one drawing socket.
use super::*;
use crate::orun::ledger::{crew, snapshot};
use common::orun::{Snapshot, crew::Pause};
use parcel::{Command, Exchange, Notice, Roof, SupplyItem};

fn shortage(tx: &mut Transaction<'_>, id: &str, s: Snapshot, now: i64) -> Result<Option<Roof>> {
    let Some(y) = s.yard.filter(|y| y.feet == y.source && y.grant.is_none()) else {
        return Ok(None);
    };
    let Some(j) = y.job.filter(|j| {
        j.pause == Some(Pause::Supplies)
            && !j.carrying
            && j.freight.is_none()
            && j.workshop.is_some()
    }) else {
        return Ok(None);
    };
    let Some((a, sheet)) = j.assembly.zip(s.joinery.drawing) else {
        return Ok(None);
    };
    let mut stock = s.joinery.reserves.spendable(Bill::available(s, false));
    if s.arch_run.is_some()
        || a.load.is_some()
        || stock.cord != 0
        || stock.boards < Tile::Panel.cost().boards
    {
        return Ok(None);
    }
    let Some((site, _)) = super::super::grove::workshop(tx, id, y.source)? else {
        return Ok(None);
    };
    if !site.permits_flag(y.source)
        || !site.permits_job(j, Some(&sheet))
        || tx
            .query_opt(
                "SELECT FROM wb_world_resident WHERE campaign=$1 AND player=$2::text::uuid FOR \
                 SHARE",
                &[&id, &j.actor.to_string()],
            )?
            .is_none()
    {
        return Ok(None);
    }
    stock.cord = 1;
    for (bit, e) in a.parts(&sheet).filter(|(_, e)| e.tile == Tile::Panel) {
        if !y.held(e.pos)
            && !s.tank.is_some_and(|t| t.plan.holds(e.pos))
            && works::quote(tx, id, e, stock, now)?.1 == -e.tile.cost()
        {
            return Ok(Some(Roof {
                job: j.id,
                bit,
                flag: y.source,
                panel: e.pos,
            }));
        }
    }
    Ok(None)
}

pub(super) fn describe(tx: &mut Transaction<'_>, id: &str, v: Visit, q: &mut View) -> Result<()> {
    let actor = v.actor.to_string();
    // Most plots have no pending public job. Read the carrying slot
    // and yard together before considering a full workshop snapshot.
    let cargo = tx.query_one(
        "SELECT r.yard,l.pickup::text,l.project IS NULL,k.ticket::text FROM orun_rooms r
         LEFT JOIN orun_parcel_load l ON l.campaign=r.campaign
             AND l.carrier=$2::text::uuid AND l.delivery IS NULL
         LEFT JOIN orun_roof_bundle k ON k.campaign=l.campaign AND k.pickup=l.pickup
         WHERE r.campaign=$1",
        &[&id, &actor],
    )?;
    let load = cargo
        .get::<_, Option<&str>>(1)
        .map(str::parse)
        .transpose()?;
    if cargo.get(2) {
        q.cargo = load;
    }
    let ticket = cargo.get::<_, Option<&str>>(3);
    let pickup = ticket.and(load);
    let need = if crew::read(cargo.get(0))?
        .and_then(|y| y.job)
        .is_some_and(|j| j.assembly.is_some() && j.pause == Some(Pause::Supplies))
    {
        let s = snapshot(tx, id)?;
        shortage(tx, id, s, v.clock)?
    } else {
        None
    };
    let bit = need.map(|n| n.bit.to_string());
    let job = need.map(|n| n.job.to_string());
    // Show a carrier their own load even after withdrawal. A sponsor's
    // stale pledge can always be reclaimed at a home station.
    let row = tx.query_opt(
        "SELECT ticket::text,sponsor=$2::text::uuid,roof::text,closed IS NULL
         FROM orun_roof_bid WHERE campaign=$1 AND
          (ticket=$3::text::uuid OR (closed IS NULL AND (sponsor=$2::text::uuid OR \
         (job=$4::text::uuid AND roof->>'bit'=$5))))
         ORDER BY (ticket=$3::text::uuid) DESC NULLS LAST,(sponsor=$2::text::uuid) DESC LIMIT 1",
        &[&id, &actor, &ticket, &job, &bit],
    )?;
    if let Some(row) = row {
        let roof = serde_json::from_str(row.get(2))?;
        q.roof = Some(Notice {
            roof,
            ticket: Some(row.get::<_, &str>(0).parse()?),
            mine: row.get(1),
            live: row.get::<_, bool>(3) && Some(roof) == need,
            pickup,
        });
    } else if let Some(roof) = need {
        q.roof = Some(Notice {
            roof,
            ticket: None,
            mine: false,
            live: true,
            pickup: None,
        });
    }
    Ok(())
}

pub(super) fn station(
    tx: &mut Transaction<'_>,
    id: &str,
    v: Visit,
    q: &View,
    cmd: Command,
    op: &str,
    delta: &mut Bill,
) -> Result<S> {
    if !q.owner {
        return Ok(S::Closed);
    }
    let Some(n) = q.roof else {
        return Ok(S::Changed);
    };
    let actor = v.actor.to_string();
    match cmd {
        Command::Withdraw(ticket) if n.mine && n.ticket == Some(ticket) => {
            if tx.execute(
                "UPDATE orun_roof_bid SET closed=$4::text::uuid
                WHERE campaign=$1 AND ticket=$2::text::uuid AND sponsor=$3::text::uuid AND closed \
                 IS NULL",
                &[&id, &ticket.to_string(), &actor, &op],
            )? != 1
            {
                return Ok(S::Changed);
            }
            delta.logs = 1;
            Ok(S::Withdrawn)
        },
        Command::PackCord { ticket, twist }
            if n.live && !n.mine && n.ticket == Some(ticket) && v.tile == Tile::Twister =>
        {
            let input = if twist {
                SupplyItem::Reeds
            } else {
                SupplyItem::Cord
            }
            .bill();
            if input.reeds > q.stock.reeds {
                return Ok(S::Refused(Outcome::NeedReeds));
            }
            if input.cord > q.stock.cord {
                return Ok(S::Refused(Outcome::NeedCord));
            }
            // Do not sell an already withdrawn order or reserve the bid
            // indefinitely for a carrier who disconnects on the way.
            if tx
                .query_opt(
                    "SELECT FROM orun_roof_bid WHERE campaign=$1 AND ticket=$2::text::uuid
                AND closed IS NULL FOR SHARE",
                    &[&id, &ticket.to_string()],
                )?
                .is_none()
            {
                return Ok(S::Changed);
            }
            if tx.execute(
                "INSERT INTO orun_parcel_load(campaign,carrier,pickup,project)
                VALUES($1,$2::text::uuid,$3::text::uuid,$3::text::uuid) ON CONFLICT DO NOTHING",
                &[&id, &actor, &op],
            )? != 1
            {
                return Ok(S::Busy);
            }
            tx.execute(
                "INSERT INTO orun_roof_bundle(campaign,pickup,ticket)
                VALUES($1,$2::text::uuid,$3::text::uuid)",
                &[&id, &op, &ticket.to_string()],
            )?;
            *delta = -input;
            Ok(S::Bound)
        },
        Command::UnpackCord(k) if n.pickup == Some(k) => {
            if !close_load(tx, id, v.actor, k, op, true)? {
                return Ok(S::Changed);
            }
            *delta = SupplyItem::Cord.bill();
            Ok(S::Unbound)
        },
        _ => Ok(S::Changed),
    }
}

fn close_load(
    tx: &mut Transaction<'_>,
    id: &str,
    actor: Uuid,
    pickup: Uuid,
    op: &str,
    bundle: bool,
) -> Result<bool> {
    Ok(tx.execute(
        "UPDATE orun_parcel_load SET delivery=$4::text::uuid WHERE campaign=$1
        AND carrier=$2::text::uuid AND pickup=$3::text::uuid AND delivery IS NULL
        AND (project IS NOT NULL)=$5",
        &[&id, &actor.to_string(), &pickup.to_string(), &op, &bundle],
    )? == 1)
}

// These commands run on the world writer under its exclusive lease.
// Closing the bid, paying the carrier, and loading the kit commit together.
pub(super) fn exchange(
    tx: &mut Transaction<'_>,
    id: &str,
    v: Visit,
    q: &View,
    site: Roof,
    action: Exchange,
    op: &str,
) -> Result<S> {
    let Some(n) = q
        .roof
        .filter(|n| n.live && n.roof == site && site.at_flag(v.request.pos))
    else {
        return Ok(S::Changed);
    };
    let actor = v.actor.to_string();
    match action {
        Exchange::Post(load) if n.ticket.is_none() && q.cargo == Some(load) => {
            if !close_load(tx, id, v.actor, load, op, false)? {
                return Ok(S::Changed);
            }
            tx.execute(
                "INSERT INTO orun_roof_bid(campaign,ticket,sponsor,job,roof)
                VALUES($1,$2::text::uuid,$3::text::uuid,$4::text::uuid,$5::text::jsonb)",
                &[
                    &id,
                    &op,
                    &actor,
                    &site.job.to_string(),
                    &serde_json::to_string(&site)?,
                ],
            )?;
            Ok(S::Posted)
        },
        Exchange::Sell { ticket, pickup }
            if !n.mine && n.ticket == Some(ticket) && n.pickup == Some(pickup) =>
        {
            let s = snapshot(tx, id)?;
            let panel = Edit {
                pos: site.panel,
                tile: Tile::Panel,
            };
            if !crew::accept_cord(tx, id, s, panel, v.clock)? {
                return Ok(S::Changed);
            }
            if !close_load(tx, id, v.actor, pickup, op, true)? {
                return Err("missing roof cargo".into());
            }
            tx.query_one(
                "UPDATE orun_roof_bid SET closed=$4::text::uuid,paid=true
                WHERE campaign=$1 AND ticket=$2::text::uuid AND sponsor<>$3::text::uuid
                AND closed IS NULL RETURNING ticket",
                &[&id, &ticket.to_string(), &actor, &op],
            )?;
            tx.execute(
                "INSERT INTO orun_parcel_load(campaign,carrier,pickup)
                VALUES($1,$2::text::uuid,$3::text::uuid)",
                &[&id, &actor, &op],
            )?;
            Ok(S::Paid)
        },
        _ => Ok(S::Changed),
    }
}
