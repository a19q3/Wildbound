//! Spatial ownership, private terrain and workshop stock on listed worlds.
mod bridge;
mod depot;
mod roof;
mod shop;
use super::{
    super::super::works::StationSurvey, Reply, Result, Stamp, Status as Code, Visit, surface, works,
};
use common::{
    orun::{
        self, Outcome,
        work::{Bill, Edit, Tile},
    },
    uuid::Uuid,
};
use common_net::msg::orun::parcel::{self, Action, Area, Status as S, View};
use postgres::Transaction;
pub(in crate::orun) use shop::pulse;
use vek::Vec3;

pub(in crate::orun) fn intersects(
    tx: &mut Transaction<'_>,
    id: &str,
    p: Vec3<i32>,
    r: i32,
) -> Result<bool> {
    if !orun::work::in_bounds(p) {
        return Ok(true);
    }
    Ok(tx
        .query_opt(
            "SELECT 1 FROM orun_parcel_column WHERE campaign=$1
        AND x BETWEEN $2::integer-$4::integer AND $2::integer+$4
        AND y BETWEEN $3::integer-$4 AND $3::integer+$4 LIMIT 1",
            &[&id, &p.x, &p.y, &r],
        )?
        .is_some())
}

fn district(a: Area) -> (i32, i32) {
    (
        a.ground.x.div_euclid(parcel::DISTRICT),
        a.ground.y.div_euclid(parcel::DISTRICT),
    )
}
fn capacity(tx: &mut Transaction<'_>, id: &str, a: Area) -> Result<i32> {
    let (x, y) = district(a);
    let used: i64 = tx
        .query_one(
            "SELECT COALESCE(sum((2*radius+1)*(2*radius+1)*(height+2)),0)
            FROM orun_parcel WHERE campaign=$1 AND district_x=$2 AND district_y=$3",
            &[&id, &x, &y],
        )?
        .get(0);
    Ok(parcel::CAPACITY - used as i32)
}

fn read(
    tx: &mut Transaction<'_>,
    id: &str,
    v: Visit,
    lock: bool,
) -> Result<(View, shop::Shop, i64)> {
    let p = v.request.pos;
    let mut q = View {
        area: Area::new(p),
        town: 0,
        owner: false,
        helpers: 0,
        stock: Bill::default(),
        capacity: 0,
        common: None,
        status: S::Available,
        desk: None,
        cargo: None,
        route: None,
        demand: None,
        roof: None,
        bridge: None,
        stamp: Stamp {
            site: Uuid::nil(),
            revision: 0,
            bin: 0,
            survey: None,
            grant: None,
            outlet: None,
            sheltered: false,
        },
    };
    let mut shop = shop::Shop::default();
    let mut sql = "SELECT a.parcel::text,town,keeper::text,revision,a.x,a.y,z,radius,height,\
                   helpers,stock::text,shop::text
        FROM orun_parcel a JOIN orun_parcel_column c USING(campaign,parcel)
        WHERE campaign=$1 AND c.x=$2 AND c.y=$3"
        .to_owned();
    if lock {
        sql.push_str(" FOR NO KEY UPDATE OF a")
    }
    if let Some(row) = tx.query_opt(&sql, &[&id, &p.x, &p.y])? {
        q.area = Area {
            ground: Vec3::new(row.get(4), row.get(5), row.get(6)),
            radius: row.get(7),
            height: row.get(8),
        };
        q.stamp.site = row.get::<_, &str>(0).parse()?;
        q.town = row.get(1);
        q.owner = row.get::<_, &str>(2) == v.actor.to_string();
        q.stamp.revision = row.get(3);
        q.helpers = row.get(9);
        q.stock = serde_json::from_str(row.get(10))?;
        shop = serde_json::from_str(row.get(11))?;
        q.status = if !q.area.covers(p) {
            S::Outside
        } else if q.owner {
            S::Own
        } else if q.helpers > 0 {
            S::Guest
        } else {
            S::Closed
        };
    }
    // The nearest square in Chebyshev distance suffices for the intersection
    // check, even on expansion. Use the recorded lot centre, not the cursor.
    let center = orun::local(q.area.ground.xy());
    q.common = tx.query_opt(
        "SELECT east,south,level FROM wb_workshop WHERE campaign=$1
         ORDER BY greatest(abs(east-$2::integer),abs(south-$3::integer)),east,south
         LIMIT 1 FOR SHARE",
        &[&id, &center.x, &center.y],
    )?.map(|r| {
        orun::world(vek::Vec2::new(r.get(0), r.get(1))).with_z(orun::SEA + r.get::<_, i32>(2))
    });
    q.capacity = capacity(tx, id, q.area)?;
    let now = super::saw::now(tx)?;
    if shop.due_at(now) {
        if !lock {
            return read(tx, id, v, true);
        }
        q.stamp.revision = shop.save(tx, id, q.stamp.site, &mut q.stock, now)?;
    }
    if q.owner {
        q.demand = depot::demand(tx, id, q.stamp.site)?;
    }
    shop.describe(tx, id, v, &mut q, now)?;
    roof::describe(tx, id, v, &mut q)?;
    if let Some(b) = &shop.bridge {
        b.describe(tx, id, v, &mut q)?;
    }
    Ok((q, shop, now))
}

// The shared lease guard excludes public placement. Only allocation and
// enlargement take the address lock. Existing lots reserve their borders.
fn free(tx: &mut Transaction<'_>, id: &str, v: Visit, q: View, a: Area) -> Result<S> {
    if !a.valid() {
        return Ok(S::Protected);
    }
    if let Some(Code::Land(reason)) = v.denial {
        return Ok(reason);
    }
    let p = a.ground;
    let edge = a.radius + 1;
    if q.common
        .is_some_and(|c| (p.x - c.x).abs() <= edge + 5 && (p.y - c.y).abs() <= edge + 5)
    {
        return Ok(S::Protected);
    }
    let except = q.stamp.site.to_string();
    let args: &[&(dyn postgres::types::ToSql + Sync)] = &[&id, &p.x, &p.y, &edge, &except];
    if tx
        .query_opt(
            "SELECT 1 FROM orun_parcel_column WHERE campaign=$1
        AND x BETWEEN $2::integer-$4::integer AND $2::integer+$4
        AND y BETWEEN $3::integer-$4 AND $3::integer+$4 AND parcel<>$5::text::uuid LIMIT 1",
            args,
        )?
        .is_some()
    {
        return Ok(S::Overlap);
    }
    if tx
        .query_opt(
            "SELECT 1 FROM orun_work w WHERE w.campaign=$1
        AND w.x BETWEEN $2::integer-$4::integer AND $2::integer+$4
        AND w.y BETWEEN $3::integer-$4 AND $3::integer+$4
        AND NOT EXISTS(SELECT 1 FROM orun_parcel_column c WHERE c.campaign=$1
          AND c.parcel=$5::text::uuid AND c.x=w.x AND c.y=w.y) LIMIT 1",
            args,
        )?
        .is_some()
    {
        return Ok(S::Protected);
    }
    if q.town == 0
        && tx
            .query_opt(
                "SELECT 1 FROM orun_parcel WHERE campaign=$1 AND keeper=$2::text::uuid",
                &[&id, &v.actor.to_string()],
            )?
            .is_some()
    {
        return Ok(S::AlreadyHeld);
    }
    if a.volume() > q.capacity + if q.town > 0 { q.area.volume() } else { 0 } {
        return Ok(S::Full);
    }
    Ok(S::Available)
}

fn reserve(tx: &mut Transaction<'_>, id: &str, q: View) -> Result<()> {
    let p = q.area.ground;
    let r = q.area.radius + 1;
    tx.execute(
        "INSERT INTO orun_parcel_column(campaign,x,y,parcel)
        SELECT $1,i,j,$6::text::uuid FROM generate_series($2::integer,$3::integer) i
         CROSS JOIN generate_series($4::integer,$5::integer) j
        WHERE NOT EXISTS (SELECT 1 FROM orun_parcel_column c WHERE c.campaign=$1
          AND c.parcel=$6::text::uuid AND c.x=i AND c.y=j)",
        &[
            &id,
            &(p.x - r),
            &(p.x + r),
            &(p.y - r),
            &(p.y + r),
            &q.stamp.site.to_string(),
        ],
    )?;
    Ok(())
}

fn charge(stock: &mut Bill, delta: Bill) -> Result<()> {
    for (n, d) in [
        (&mut stock.fill, delta.fill),
        (&mut stock.logs, delta.logs),
        (&mut stock.reeds, delta.reeds),
        (&mut stock.cord, delta.cord),
        (&mut stock.boards, delta.boards),
    ] {
        *n = n
            .checked_add(d)
            .filter(|q| *q >= 0)
            .ok_or("invalid parcel balance")?;
    }
    Ok(())
}

fn act(
    tx: &mut Transaction<'_>,
    id: &str,
    v: Visit,
    task: Action,
    q: &mut View,
    survey: &StationSurvey,
    delta: &mut Bill,
    shop: &mut shop::Shop,
    now: i64,
    op: &str,
) -> Result<S> {
    let p = v.request.pos;
    if task == Action::Look {
        return if q.town == 0 {
            free(tx, id, v, *q, q.area)
        } else {
            Ok(q.status)
        };
    }
    if v.request.accepted != Some(q.stamp) {
        return Ok(S::Changed);
    }
    if let Action::Roof(site, action) = task {
        if v.denial.is_some() || q.town != 0 {
            return Ok(S::Changed);
        }
        return roof::exchange(tx, id, v, q, site, action, op);
    }
    if task == Action::Claim {
        if q.town != 0 {
            return Ok(S::Overlap);
        }
        let available = free(tx, id, v, *q, q.area)?;
        if available != S::Available {
            return Ok(available);
        }
        q.town = tx
            .query_one(
                "INSERT INTO orun_settlement(campaign,town)
             SELECT $1,COALESCE(max(town),0)+1 FROM orun_settlement WHERE campaign=$1 RETURNING \
                 town",
                &[&id],
            )?
            .get(0);
        let (x, y) = district(q.area);
        let row = tx.query_one(
            "INSERT INTO \
             orun_parcel(campaign,town,keeper,x,y,z,district_x,district_y,radius,height)
            VALUES($1,$2,$3::text::uuid,$4,$5,$6,$7,$8,$9,$10) RETURNING parcel::text",
            &[
                &id,
                &q.town,
                &v.actor.to_string(),
                &p.x,
                &p.y,
                &p.z,
                &x,
                &y,
                &q.area.radius,
                &q.area.height,
            ],
        )?;
        q.stamp.site = row.get::<_, &str>(0).parse()?;
        q.stamp.revision = 1;
        reserve(tx, id, *q)?;
        return Ok(S::Claimed);
    }
    if q.town == 0 || !q.area.covers(p) {
        return Ok(S::Outside);
    }
    let result = match task {
        Action::Helpers if q.owner => {
            q.helpers = if q.helpers == 0 { parcel::HELP } else { 0 };
            if q.helpers == 0 { S::Own } else { S::Shared }
        },
        Action::Extend(old, up) if q.owner => {
            if old != q.area {
                return Ok(S::Changed);
            }
            let Some(next) = old.extended(up) else {
                return Ok(S::Limit);
            };
            let available = free(tx, id, v, *q, next)?;
            if available != S::Available {
                return Ok(available);
            }
            if q.stock.boards < parcel::EXTEND_COST {
                return Ok(S::NeedBoards);
            }
            delta.boards = -parcel::EXTEND_COST;
            q.area = next;
            if !up {
                reserve(tx, id, *q)?;
            }
            S::Enlarged
        },
        Action::Shop(cmd) => {
            if let Some(Code::Land(reason)) = v.denial {
                return Ok(reason);
            }
            let status = shop.command(tx, id, v, q, cmd, op, delta, now)?;
            if !matches!(
                status,
                S::Requested
                    | S::Stocking
                    | S::Stopped
                    | S::Collected
                    | S::Carrying
                    | S::Donated
                    | S::Returned
                    | S::Granted
                    | S::Revoked
                    | S::HeldBack
                    | S::Released
                    | S::Earmarked
                    | S::TwistedToOrder
                    | S::Unloaded
                    | S::Refunded
                    | S::Bound
                    | S::Unbound
                    | S::Withdrawn
            ) {
                return Ok(status);
            }
            status
        },
        Action::Fund(span, turn) => {
            let s = bridge::fund(tx, id, v, q, span, turn, &mut shop.bridge, op, delta)?;
            if s != S::Funded {
                return Ok(s);
            }
            s
        },
        Action::Bridge(job) => {
            let s = bridge::order(tx, id, v, q, job, &mut shop.bridge, op, delta)?;
            if !matches!(
                s,
                S::Volunteer | S::Granted | S::Revoked | S::Lifted | S::Restowed | S::Cleared
            ) {
                return Ok(s);
            }
            s
        },
        Action::Work(tile) | Action::Fit(tile, _) => {
            let edit = Edit { pos: p, tile };
            let prepaid = if let Action::Fit(_, token) = task {
                if !q.bridge.is_some_and(|b| {
                    b.authorised && b.load == Some(token) && b.remaining().first() == Some(&edit)
                }) {
                    return Ok(S::Closed);
                }
                true
            } else {
                if !q.owner && (q.helpers == 0 || !parcel::helper(tile)) {
                    return Ok(S::Closed);
                }
                if shop.bridge.as_ref().is_some_and(|b| b.holds(p)) {
                    return Ok(S::Pinned);
                }
                false
            };
            if !parcel::allowed(tile) {
                return Ok(S::Station);
            }
            if let Some(Code::Land(reason)) = v.denial {
                return Ok(reason);
            }
            if tile == Tile::Cut && depot::in_use(tx, id, p)? {
                return Ok(S::DepotInUse);
            }
            if shop.occupied(p) {
                return Ok(S::Busy);
            }
            let stock = if prepaid { tile.cost() } else { q.stock };
            let (outcome, bill) = works::quote_at(tx, id, edit, stock, v.clock, false)?;
            if !matches!(
                outcome,
                Outcome::Built
                    | Outcome::Excavated
                    | Outcome::Reclaimed
                    | Outcome::Packed
                    | Outcome::Founded
                    | Outcome::Decked
                    | Outcome::Sawing
                    | Outcome::HarvestLogs
                    | Outcome::HarvestReeds
                    | Outcome::BoardsReady
                    | Outcome::Twisted
            ) {
                return Ok(S::Refused(outcome));
            }
            // Public site placement and claim changes take the exclusive
            // lease guard. Check the actual yard and tank footprints here.
            let row = tx.query_one(
                "SELECT yard,(SELECT balance FROM orun_tanks WHERE campaign=$1 AND NOT packed)
                FROM orun_rooms WHERE campaign=$1",
                &[&id],
            )?;
            if super::super::crew::read(row.get(0))?.is_some_and(|y| y.held(p))
                || super::super::tank::read(row.get(1))?.is_some_and(|t| t.plan.holds(p))
            {
                return Ok(S::Protected);
            }
            shop.edit(p, tile, survey, now);
            if prepaid {
                if bill != -tile.cost() {
                    return Err("bridge bill mismatch".into());
                }
                shop.bridge
                    .as_mut()
                    .ok_or("missing project")?
                    .fit(tx, id, op, edit)?;
            } else {
                *delta = bill;
                if !q.owner {
                    q.helpers -= 1;
                }
            }
            S::Applied(outcome)
        },
        _ => return Ok(S::Closed),
    };
    charge(&mut q.stock, *delta)?;
    if matches!(task, Action::Helpers | Action::Extend(..))
        || !q.owner && matches!(task, Action::Work(_))
    {
        tx.execute(
            "UPDATE orun_parcel SET helpers=$3,radius=$4,height=$5
            WHERE campaign=$1 AND parcel=$2::text::uuid",
            &[
                &id,
                &q.stamp.site.to_string(),
                &q.helpers,
                &q.area.radius,
                &q.area.height,
            ],
        )?;
    }
    q.stamp.revision = shop.save(tx, id, q.stamp.site, &mut q.stock, now)?;
    if let (Action::Work(tile) | Action::Fit(tile, _), S::Applied(outcome)) = (task, result) {
        if tile == Tile::Cut {
            // Unfunded requests cannot prevent the owner removing a saw.
            tx.execute(
                "UPDATE orun_depot_order SET closed=$5::text::uuid WHERE campaign=$1
                AND x=$2 AND y=$3 AND z=$4 AND funding IS NULL AND closed IS NULL",
                &[&id, &p.x, &p.y, &p.z, &op],
            )?;
        }
        surface::record(tx, id, q, Edit { pos: p, tile }, outcome, v.clock, survey)?;
    }
    Ok(result)
}

pub(super) fn visit(
    tx: &mut Transaction<'_>,
    id: &str,
    v: Visit,
    task: Action,
    op: &str,
    survey: &StationSurvey,
) -> Result<Reply> {
    if let Some(reason) = v.denial
        && !matches!(reason, Code::Land(_))
    {
        return Ok(v.request.reply(reason));
    }
    if matches!(task, Action::Claim | Action::Extend(..)) {
        tx.query_one("SELECT pg_advisory_xact_lock(hashtextextended($1,3))", &[
            &id,
        ])?;
    }
    let (mut q, mut shop, now) = read(tx, id, v, task != Action::Look)?;
    let old = q.stamp;
    let mut delta = Bill::default();
    let status = act(
        tx, id, v, task, &mut q, survey, &mut delta, &mut shop, now, op,
    )?;
    if old != q.stamp {
        tx.execute(
            "INSERT INTO orun_parcel_event(campaign,parcel,revision,operation,delta)
            VALUES($1,$2::text::uuid,$3,$4::text::uuid,$5::text::jsonb)",
            &[
                &id,
                &q.stamp.site.to_string(),
                &q.stamp.revision,
                &op,
                &serde_json::to_string(&delta)?,
            ],
        )?;
    }
    // Requests, cancellations before funding and pickups move only the
    // ticket. They cannot invalidate an unrelated accepted building bill.
    if old != q.stamp
        || matches!(
            status,
            S::Asked | S::Dropped | S::Loading | S::Posted | S::Paid
        )
    {
        q = read(tx, id, v, false)?.0;
    }
    if task == Action::Look {
        q.status = status
    }
    let mut r = v.request.reply(Code::Land(status));
    // A donation or a single machine shift does not open the store.
    // Builders see only what their next structural piece could consume.
    if !q.owner {
        q.stock = if q.helpers == 0 {
            Bill::default()
        } else {
            Bill {
                fill: q.stock.fill.min(2),
                logs: q.stock.logs.min(1),
                boards: q.stock.boards.min(2),
                cord: q.stock.cord.min(1),
                ..Default::default()
            }
        };
    }
    r.land = Some(q);
    Ok(r)
}
