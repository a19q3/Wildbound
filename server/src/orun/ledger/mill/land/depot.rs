//! A saw's outgoing loads belong to the supplying plot until a named
//! recipient unloads at home. Each command locks one plot and one ticket.
use super::{
    Bill, Result, S, Transaction, Uuid, Vec3, View, Visit,
    shop::{label, resident},
};
use common_net::msg::orun::parcel::{Order, Route, Stage, Timber, Transfer};

const OPEN: &str = "SELECT d.ticket::text,d.keeper::text,d.source::text,d.destination::text,
    d.x,d.y,d.z,d.timber,d.funding IS NOT NULL,d.pickup IS NOT NULL,
    a.town,a.x,a.y,a.z,d.enrollment,coalesce(r.enrollment=d.enrollment,false)
    FROM orun_depot_order d
    JOIN orun_parcel a ON (a.campaign,a.parcel)=(d.campaign,d.destination)
    LEFT JOIN wb_world_resident r ON (r.campaign,r.player)=(d.campaign,d.keeper)
    WHERE d.campaign=$1 AND d.closed IS NULL";

struct Lot {
    route: Route,
    keeper: Uuid,
    enrollment: i64,
    source: Uuid,
    destination: Uuid,
}

impl Lot {
    fn read(row: postgres::Row) -> Result<Self> {
        let keeper = row.get::<_, &str>(1).parse()?;
        let order = Order {
            ticket: row.get::<_, &str>(0).parse()?,
            town: row.get(10),
            keeper: label(keeper),
            timber: match row.get::<_, &str>(7) {
                "log" => Timber::Log,
                "pair" => Timber::Pair,
                _ => return Err("unknown depot cargo".into()),
            },
            stage: if row.get(9) {
                Stage::InTransit
            } else if row.get(8) {
                Stage::Ready
            } else {
                Stage::Requested
            },
            current: row.get(15),
        };
        Ok(Self {
            keeper,
            enrollment: row.get(14),
            source: row.get::<_, &str>(2).parse()?,
            destination: row.get::<_, &str>(3).parse()?,
            route: Route {
                order,
                from: Vec3::new(row.get(4), row.get(5), row.get(6)),
                home: Vec3::new(row.get(11), row.get(12), row.get(13)),
            },
        })
    }
}

pub(super) fn route(tx: &mut Transaction<'_>, id: &str, actor: Uuid) -> Result<Option<Route>> {
    Ok(tx
        .query_opt(&format!("{OPEN} AND d.keeper=$2::text::uuid"), &[
            &id,
            &actor.to_string(),
        ])?
        .map(Lot::read)
        .transpose()?
        .map(|l| l.route))
}

pub(super) fn in_use(tx: &mut Transaction<'_>, id: &str, p: Vec3<i32>) -> Result<bool> {
    Ok(tx
        .query_opt(
            "SELECT 1 FROM orun_depot_order WHERE campaign=$1 AND closed IS NULL
        AND x=$2 AND y=$3 AND z=$4 AND funding IS NOT NULL LIMIT 1",
            &[&id, &p.x, &p.y, &p.z],
        )?
        .is_some())
}

pub(super) fn describe(tx: &mut Transaction<'_>, id: &str, v: Visit, q: &mut View) -> Result<()> {
    let desk = q.desk.as_mut().unwrap();
    if q.owner {
        let p = v.request.pos;
        let lots = tx.query(
            &format!("{OPEN} AND d.x=$2 AND d.y=$3 AND d.z=$4 ORDER BY d.ticket"),
            &[&id, &p.x, &p.y, &p.z],
        )?;
        if lots.len() > desk.orders.len() {
            return Err("depot over capacity".into());
        }
        for (slot, row) in desk.orders.iter_mut().zip(lots) {
            *slot = Some(Lot::read(row)?.route.order);
        }
    } else if q.route.is_none() {
        desk.may_ask = tx
            .query_opt(
                "SELECT 1 FROM orun_parcel WHERE campaign=$1 AND keeper=$2::text::uuid",
                &[&id, &v.actor.to_string()],
            )?
            .is_some();
    }
    Ok(())
}

fn request(
    tx: &mut Transaction<'_>,
    id: &str,
    v: Visit,
    q: &View,
    timber: Timber,
    op: &str,
) -> Result<S> {
    if q.owner {
        return Ok(S::Closed);
    }
    if q.route.is_some() {
        return Ok(S::Busy);
    }
    if !q.desk.unwrap().may_ask {
        return Ok(S::NoHolding);
    }
    let p = v.request.pos;
    // The source plot lock serializes the capacity check. One open inbound
    // ticket per resident is enforced even across concurrent source plots.
    let count: i64 = tx
        .query_one(
            "SELECT count(*) FROM orun_depot_order WHERE campaign=$1 AND closed IS NULL
        AND x=$2 AND y=$3 AND z=$4",
            &[&id, &p.x, &p.y, &p.z],
        )?
        .get(0);
    if count >= common_net::msg::orun::parcel::SLOTS as i64 {
        return Ok(S::DepotFull);
    }
    let kind = match timber {
        Timber::Log => "log",
        Timber::Pair => "pair",
    };
    let inserted = tx.execute(
        "INSERT INTO \
         orun_depot_order(campaign,ticket,source,x,y,z,destination,keeper,enrollment,timber)
         SELECT $1,$2::text::uuid,$3::text::uuid,$4,$5,$6,a.parcel,a.keeper,r.enrollment,$8
         FROM orun_parcel a JOIN wb_world_resident r ON (r.campaign,r.player)=(a.campaign,a.keeper)
         WHERE a.campaign=$1 AND a.keeper=$7::text::uuid ON CONFLICT DO NOTHING",
        &[
            &id,
            &op,
            &q.stamp.site.to_string(),
            &p.x,
            &p.y,
            &p.z,
            &v.actor.to_string(),
            &kind,
        ],
    )?;
    Ok(if inserted == 1 { S::Asked } else { S::Busy })
}

pub(super) fn act(
    tx: &mut Transaction<'_>,
    id: &str,
    v: Visit,
    q: &View,
    action: Transfer,
    op: &str,
    delta: &mut Bill,
) -> Result<S> {
    use Transfer::*;
    let key = match action {
        Ask(timber) => return request(tx, id, v, q, timber, op),
        PickUp(k) | Fund(k) | Cancel(k) | Unload(k) | Recall(k) => k.to_string(),
    };
    // Returns at the supplier and deliveries at the receiving plot can
    // race. Lock the common ticket before touching the carrier or stock.
    let Some(row) = tx.query_opt(
        &format!("{OPEN} AND d.ticket=$2::text::uuid FOR UPDATE OF d"),
        &[&id, &key],
    )?
    else {
        return Ok(S::Changed);
    };
    let lot = Lot::read(row)?;
    let order = lot.route.order;
    let receiver = lot.keeper == v.actor;
    let source = q.stamp.site == lot.source && v.request.pos == lot.route.from;
    let home = q.owner && receiver && q.stamp.site == lot.destination;
    if !(source && (q.owner || receiver) || home && matches!(action, Unload(_))) {
        return Ok(S::Closed);
    }
    let bill = order.timber.bill();
    let args: &[&(dyn postgres::types::ToSql + Sync)] = &[&id, &key, &op];
    match action {
        Fund(_) if source && q.owner && order.stage == Stage::Requested => {
            if resident(tx, id, lot.keeper)?
                .is_none_or(|permit| permit.enrollment != lot.enrollment)
            {
                return Ok(S::Changed);
            }
            if q.stock.boards < bill.boards {
                return Ok(S::NeedBoards);
            }
            if q.stock.logs < bill.logs {
                return Ok(S::NoLog);
            }
            if bill.logs > 0 && q.desk.unwrap().reserve && q.stock.logs == 1 {
                return Ok(S::ReservedLog);
            }
            tx.execute(
                "UPDATE orun_depot_order SET funding=$3::text::uuid WHERE campaign=$1 AND \
                 ticket=$2::text::uuid",
                args,
            )?;
            *delta = -bill;
            Ok(S::Earmarked)
        },
        PickUp(_) if receiver && source && order.stage == Stage::Ready => {
            if !order.current {
                return Ok(S::Changed);
            }
            if tx.execute(
                "INSERT INTO orun_parcel_load(campaign,project,pickup,carrier)
                VALUES($1,$2::text::uuid,$3::text::uuid,$4::text::uuid) ON CONFLICT DO NOTHING",
                &[&id, &key, &op, &v.actor.to_string()],
            )? != 1
            {
                return Ok(S::Busy);
            }
            tx.execute(
                "UPDATE orun_depot_order SET pickup=$3::text::uuid WHERE campaign=$1 AND \
                 ticket=$2::text::uuid",
                args,
            )?;
            Ok(S::Loading)
        },
        Cancel(_) if source && order.stage != Stage::InTransit => {
            tx.execute(
                "UPDATE orun_depot_order SET closed=$3::text::uuid WHERE campaign=$1 AND \
                 ticket=$2::text::uuid",
                args,
            )?;
            if order.stage == Stage::Ready {
                *delta = bill;
                Ok(S::Refunded)
            } else {
                Ok(S::Dropped)
            }
        },
        Unload(_) | Recall(_) if order.stage == Stage::InTransit => {
            let delivered = matches!(action, Unload(_));
            if (delivered && !home) || (!delivered && !source) {
                return Ok(S::Closed);
            }
            // Re-enrolment cannot collect a new grant. Cargo already picked
            // up can still go to its original destination or back to source.
            if tx.execute(
                "UPDATE orun_parcel_load SET delivery=$3::text::uuid
                WHERE campaign=$1 AND project=$2::text::uuid AND delivery IS NULL",
                args,
            )? != 1
            {
                return Err("missing depot pickup".into());
            }
            tx.execute(
                "UPDATE orun_depot_order SET closed=$3::text::uuid,delivered=$4
                WHERE campaign=$1 AND ticket=$2::text::uuid",
                &[&id, &key, &op, &delivered],
            )?;
            *delta = bill;
            Ok(if delivered { S::Unloaded } else { S::Refunded })
        },
        _ => Ok(S::Closed),
    }
}
