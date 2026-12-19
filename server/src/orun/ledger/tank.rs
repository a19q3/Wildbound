//! One row per physical kit deployment. Keep the final balance and the
//! salvage revision even when the same footprint is used again.
use super::{Command, Intent, Outcome, Receipt, Result, Uuid, record_edit, snapshot, works};
use common::orun::{
    tank::{Line, Op, Plan, SOIL, TIMBER, Tank},
    work::{Bill, Tile},
};
use postgres::Transaction;
use world::orun::terrace;

pub(super) fn read(value: Option<&str>) -> Result<Option<Tank>> {
    let tank = value.map(serde_json::from_str::<Tank>).transpose()?;
    if tank.is_some_and(|t| !t.valid()) {
        return Err("invalid tank balance or recipe".into());
    }
    Ok(tank)
}

pub(super) fn write(
    tx: &mut Transaction<'_>,
    id: &str,
    t: Tank,
    rev: i64,
    packed: bool,
) -> Result<()> {
    if !t.valid() {
        return Err("invalid cistern transition".into());
    }
    tx.query_one(
        "UPDATE orun_tanks SET balance=$3, revision=$4, packed=$5
        WHERE campaign=$1 AND unit=$2 AND NOT packed AND revision<$4 RETURNING built",
        &[
            &id,
            &t.id.to_string(),
            &serde_json::to_string(&t)?,
            &rev,
            &packed,
        ],
    )?;
    touch(tx, id, rev, t.plan.keys())
}

fn touch(
    tx: &mut Transaction<'_>,
    id: &str,
    rev: i64,
    keys: impl IntoIterator<Item = vek::Vec2<i32>>,
) -> Result<()> {
    for key in keys {
        tx.execute(
            "INSERT INTO orun_chunks(campaign,x,y,revision) VALUES($1,$2,$3,$4)
            ON CONFLICT(campaign,x,y) DO UPDATE SET revision=excluded.revision",
            &[&id, &key.x, &key.y, &rev],
        )?;
    }
    Ok(())
}

pub(super) fn act(
    tx: &mut Transaction<'_>,
    id: &str,
    actor: Uuid,
    request: Command,
    ack: &mut Receipt,
    timber_reserved: bool,
    fixed: bool,
    now: i64,
    survey: &crate::orun::works::StationSurvey,
) -> Result<Outcome> {
    use Outcome::*;
    let Intent::Tank { epoch, op } = request.intent else {
        unreachable!()
    };
    let s = snapshot(tx, id)?;
    if request.id.is_nil() || s.epoch != epoch || s.revision != request.expected {
        return Ok(Stale);
    }
    let mut jug = s.jug;
    let mut t = match op {
        Op::Place(plan) => {
            if s.tank.is_some() || !plan.valid() {
                return Ok(Stale);
            }
            if s.joinery.free_elbows(false, fixed) <= 0 {
                return Ok(NeedElbow);
            }
            if s.fill < SOIL {
                return Ok(NeedFill);
            }
            if s.logs - i64::from(timber_reserved) < TIMBER {
                return Ok(NeedTimber);
            }
            if s.yard.is_some_and(|y| {
                plan.cells()
                    .any(|(p, _, _)| y.held(p) || y.held(p - vek::Vec3::unit_z()))
                    || (-2..=1).any(|z| y.held(plan.approach() + vek::Vec3::unit_z() * z))
            }) {
                return Ok(Reserved);
            }
            let brace = works::installed(tx, id, plan.inlet() - vek::Vec3::unit_z())?
                == Some(Tile::Footing);
            let mut tank = Tank::new(request.id, plan, brace);
            tank.line = trace(tx, id, plan)?;
            tank
        },
        _ => match s.tank {
            Some(t) if Some(t.id) == op.unit() => t,
            _ => return Ok(Stale),
        },
    };
    let (event, result) = match op {
        Op::Place(_) => ("build", TankBuilt),
        Op::Fetch(_) => {
            if t.can != 0 || t.water >= t.limit() {
                return Ok(TankFull);
            }
            t.can = 2.min(common::orun::tank::CAPACITY - t.water);
            t.lifted += u64::from(t.can);
            ("lift", TankLifted)
        },
        Op::Fill(_) => {
            if t.can == 0 {
                return Ok(TankEmpty);
            }
            t.store(t.can);
            t.can = 0;
            ("fill", TankFilled)
        },
        Op::Water(_) => {
            if t.rows() == 0 {
                return Ok(TankOffline);
            }
            if t.water == 0 {
                return Ok(TankEmpty);
            }
            if t.release(&mut jug) == 0 {
                return Ok(NoHead);
            }
            ("irrigate", TankWatered)
        },
        Op::Drain(_) => {
            // The vent discharges one measured unit to the outside wash.
            // It never puts that unit back into the shallows or the kit.
            if t.water == 0 {
                return Ok(TankEmpty);
            }
            t.water -= 1;
            t.drained += 1;
            ("drain", TankDrained)
        },
        Op::Pack(_) => {
            if t.water != 0 || t.can != 0 {
                return Ok(TankNotEmpty);
            }
            if !works::accepts_soil(tx, id, SOIL)? {
                return Ok(StoreFull);
            }
            ("pack", TankPacked)
        },
    };
    let unit = t.id.to_string();
    let rev = record_edit(
        tx,
        id,
        &actor.to_string(),
        epoch,
        s.revision,
        &format!("orun.tank.{event}.{unit}"),
        &request.id.to_string(),
    )?;
    if matches!(op, Op::Place(_)) {
        works::stock(tx, id, (-SOIL, -TIMBER))?;
        tx.execute(
            "INSERT INTO orun_tanks(campaign,unit,built,revision,balance) VALUES($1,$2,$3,$3,$4)",
            &[&id, &unit, &rev, &serde_json::to_string(&t)?],
        )?;
        touch(tx, id, rev, t.plan.keys())?;
    } else {
        let packed = matches!(op, Op::Pack(_));
        write(tx, id, t, rev, packed)?;
        if packed {
            works::stock(tx, id, (SOIL, TIMBER))?;
        }
    }
    if matches!(op, Op::Place(_) | Op::Pack(_)) {
        works::after_tank(tx, id, t.plan.outlet, rev, now, survey)?;
    }
    if jug != s.jug {
        super::save_jug(tx, id, rev, jug)?;
        touch(tx, id, rev, [terrace::pool_key(), terrace::bed_key()])?;
    }
    ack.revision = rev;
    Ok(result)
}

// Reconstruct the installed graph under the campaign lock. A cut supersedes
// the last section even after other components reuse its coordinates.
pub(super) fn trace(tx: &mut Transaction<'_>, id: &str, plan: Plan) -> Result<Line> {
    if plan.connected() || !(1..=2).contains(&plan.head()) {
        return Ok(Line::Detached);
    }
    let mut parts = std::collections::HashMap::new();
    for r in tx.query(
        "SELECT x,y,z,tile FROM (
            SELECT DISTINCT ON (x,y,z) x,y,z,tile FROM orun_work
            WHERE campaign=$1 ORDER BY x,y,z,revision DESC
        ) AS latest WHERE tile IN ($2,$3,$4,$5)",
        &[
            &id,
            &(Tile::Gutter as i16),
            &(Tile::Sleeve as i16),
            &(Tile::Valve as i16),
            &(Tile::ShutValve as i16),
        ],
    )? {
        let p = vek::Vec3::new(r.get(0), r.get(1), r.get(2));
        parts.insert(p, works::tile(r.get(3))?);
    }
    Ok(Line::trace(plan, &parts))
}

pub(super) fn after_work(
    tx: &mut Transaction<'_>,
    id: &str,
    prior: Option<Tank>,
    rev: i64,
    bill: Bill,
    outcome: Outcome,
) -> Result<()> {
    let Some(mut tank) = prior else {
        return if bill.can == 0 {
            Ok(())
        } else {
            Err("missing water can".into())
        };
    };
    if bill.can != 0 {
        let cost = u8::try_from(-bill.can)?;
        tank.can = tank.can.checked_sub(cost).ok_or("can already empty")?;
        tank.fired = tank
            .fired
            .checked_add(u64::from(cost))
            .ok_or("kiln water overflow")?;
    }
    if bill.gutters != 0
        || bill.sleeves != 0
        // A sleeve-to-valve exchange reuses the sleeve. A closed valve
        // changes the line even though only a copper blank moves.
        || (outcome == Outcome::Refitted && bill.blanks != 0)
        || matches!(
            outcome,
            Outcome::OpenedValve | Outcome::ClosedValve | Outcome::FittedValve
        )
    {
        tank.line = trace(tx, id, tank.plan)?;
    }
    if Some(tank) != prior {
        write(tx, id, tank, rev, false)?;
    }
    Ok(())
}

pub(super) fn collect(
    tx: &mut Transaction<'_>,
    id: &str,
    s: &mut common::orun::Snapshot,
    previous: i64,
    ms: i64,
    gauge: Option<crate::orun::tank::Gauge>,
) -> Result<bool> {
    let Some(mut t) = s.tank else { return Ok(false) };
    // Retire an outdated observation when work was committed in flight.
    let surface = gauge.filter(|g| g.unit == t.id && g.revision == s.revision)
        .map(|g| g.catchment).unwrap_or_default();
    if !t.collect(previous, ms, surface)? {
        return Ok(false);
    }
    let rev = record_edit(tx, id, "weather", s.epoch, s.revision,
        &format!("orun.tank.rain.{}", t.id), &format!("rain:{}:{}", t.id, s.revision))?;
    write(tx, id, t, rev, false)?;
    s.revision = rev;
    s.tank = Some(t);
    Ok(true)
}
