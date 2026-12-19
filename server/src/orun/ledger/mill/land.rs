//! Spatial ownership and workshop stock on listed worlds. Only physical
//! edits still advance the old overlay cursor for terrain subscribers.
use super::{
    super::super::works::StationSurvey, Change, Reply, Result, Stamp, Status as Code, Visit,
    record_edit, snapshot, works,
};
use common::{
    orun::{
        self, Outcome,
        work::{Bill, Edit},
    },
    terrain::CoordinateConversions,
    uuid::Uuid,
};
use common_net::msg::orun::parcel::{self, Action, Area, Status as S, View};
use postgres::Transaction;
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

fn read(tx: &mut Transaction<'_>, id: &str, v: Visit, lock: bool) -> Result<View> {
    let p = v.request.pos;
    let yard = tx
        .query_opt(
            "SELECT east,south,level FROM wb_workshop WHERE campaign=$1 FOR SHARE",
            &[&id],
        )?
        .map(|r| {
            orun::world(vek::Vec2::new(r.get(0), r.get(1))).with_z(orun::SEA + r.get::<_, i32>(2))
        });
    let mut q = View {
        area: Area::new(p),
        town: 0,
        owner: false,
        helpers: 0,
        stock: Bill::default(),
        capacity: 0,
        common: yard,
        status: S::Available,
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
    let mut sql = "SELECT a.parcel::text,town,keeper::text,revision,a.x,a.y,z,radius,height,\
                   helpers,stock::text
        FROM orun_parcel a JOIN orun_parcel_column c USING(campaign,parcel)
        WHERE campaign=$1 AND c.x=$2 AND c.y=$3"
        .to_owned();
    if lock {
        sql.push_str(" FOR UPDATE OF a")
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
    q.capacity = capacity(tx, id, q.area)?;
    Ok(q)
}

// The home lease excludes concurrent terrain writes. Among surveys only
// allocation and enlargement need the address lock. Existing lots do not.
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
    cost: &mut Change,
    survey: &StationSurvey,
    delta: &mut Bill,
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
        Action::Work(tile) => {
            if !q.owner && (q.helpers == 0 || !parcel::helper(tile)) {
                return Ok(S::Closed);
            }
            if !parcel::allowed(tile) {
                return Ok(S::Station);
            }
            if let Some(Code::Land(reason)) = v.denial {
                return Ok(reason);
            }
            let edit = Edit { pos: p, tile };
            let (outcome, bill) = works::quote_at(tx, id, edit, q.stock, v.clock, false)?;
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
            let s = snapshot(tx, id)?;
            if s.tank.is_some_and(|t| t.plan.holds(p)) || s.yard.is_some_and(|y| y.held(p)) {
                return Ok(S::Protected);
            }
            let revision = record_edit(
                tx,
                id,
                &v.actor.to_string(),
                s.epoch,
                s.revision,
                "orun.parcel.v1",
                &v.request.id.to_string(),
            )?;
            works::record(tx, id, edit, revision, bill, v.clock, survey, outcome)?;
            let key = p.xy().wpos_to_cpos();
            tx.execute(
                "INSERT INTO orun_chunks(campaign,x,y,revision) VALUES($1,$2,$3,$4)
                ON CONFLICT(campaign,x,y) DO UPDATE SET revision=excluded.revision",
                &[&id, &key.x, &key.y, &revision],
            )?;
            cost.common = Some(revision);
            *delta = bill;
            if !q.owner {
                q.helpers -= 1;
            }
            S::Applied(outcome)
        },
        _ => return Ok(S::Closed),
    };
    charge(&mut q.stock, *delta)?;
    q.stamp.revision = tx
        .query_one(
            "UPDATE orun_parcel SET revision=revision+1,helpers=$3,radius=$4,height=$5,
        stock=$6::text::jsonb WHERE campaign=$1 AND parcel=$2::text::uuid RETURNING revision",
            &[
                &id,
                &q.stamp.site.to_string(),
                &q.helpers,
                &q.area.radius,
                &q.area.height,
                &serde_json::to_string(&q.stock)?,
            ],
        )?
        .get(0);
    Ok(result)
}

pub(super) fn visit(
    tx: &mut Transaction<'_>,
    id: &str,
    v: Visit,
    task: Action,
    op: &str,
    cost: &mut Change,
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
    let mut q = read(tx, id, v, task != Action::Look)?;
    let old = q.stamp;
    let mut delta = Bill::default();
    let status = act(tx, id, v, task, &mut q, cost, survey, &mut delta)?;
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
        q = read(tx, id, v, false)?;
    }
    if task == Action::Look {
        q.status = status
    }
    let mut r = v.request.reply(Code::Land(status));
    r.land = Some(q);
    Ok(r)
}
