//! The wheel's public bin can sponsor one missing tread on a loaded trip.
//! Only the world writer proposes a route. The player submits ordinary work.
use super::{Proposal, Result, Run, Step, Tile, Trail, Transaction, Uuid, Vec3, touch, works};
use common::orun::crew::caravan::Gap;

fn interruption(tx: &mut Transaction<'_>, id: &str, p: &Proposal) -> Result<Option<Gap>> {
    let (lo, hi) = rtsim::rule::orun::caravan::limits(p.run);
    for r in tx.query(
        "SELECT w.x,w.y,w.z,w.revision FROM orun_visible_work w
         WHERE w.campaign=$1 AND w.parcel IS NULL AND w.revision>$2 AND w.tile=$3
           AND w.x BETWEEN $4 AND $5 AND w.y BETWEEN $6 AND $7 AND w.z BETWEEN $8 AND $9
           AND NOT EXISTS (SELECT FROM orun_work n WHERE n.campaign=w.campaign
             AND (n.x,n.y,n.z)=(w.x,w.y,w.z) AND n.revision>w.revision)
         ORDER BY w.revision DESC",
        &[
            &id,
            &p.run.surveyed,
            &(Tile::Cut as i16),
            &lo.x,
            &hi.x,
            &lo.y,
            &hi.y,
            &(lo.z - 1),
            &hi.z,
        ],
    )? {
        let pos = Vec3::new(r.get(0), r.get(1), r.get(2));
        if p.decisive(pos, Tile::Fill) {
            return Ok(Some(Gap {
                pos,
                damage: r.get(3),
                log: None,
            }));
        }
    }
    Ok(None)
}

fn reserve(tx: &mut Transaction<'_>, id: &str, run: Run, demand: &str) -> Result<Option<Uuid>> {
    let Some(row) = tx.query_opt(
        "UPDATE orun_mill_lot SET spent_by=$2::text::uuid WHERE campaign=$1 AND spent_by IS NULL
         AND lot=(SELECT l.lot FROM orun_spring_route r
           JOIN orun_mill_lot l ON l.campaign=r.campaign AND l.town=r.mill
           WHERE r.campaign=$1 AND l.keeper=$3::text::uuid AND NOT l.boards
             AND l.spent_by IS NULL AND NOT EXISTS(SELECT FROM orun_spring_repair
                WHERE campaign=$1 AND demand=$4::text::uuid)
           ORDER BY l.lot LIMIT 1 FOR UPDATE OF l)
         RETURNING lot::text,town",
        &[&id, &run.order.to_string(), &Uuid::nil().to_string(), &demand],
    )?
    else {
        return Ok(None);
    };
    touch(tx, id, row.get(1))?;
    Ok(Some(row.get::<_, &str>(0).parse()?))
}

/// The first and only change to the advertised cell must be another resident's
/// support. Removing it from today's terrain must strand the same carrier
/// again.
fn repair(
    tx: &mut Transaction<'_>,
    id: &str,
    gap: Gap,
    p: &Proposal,
) -> Result<Option<(String, i64)>> {
    let at = gap.pos;
    let Some(row) = tx.query_opt(
        "SELECT e.actor,w.revision,w.tile FROM orun_visible_work w
         JOIN orun_edits e USING(campaign,revision)
         JOIN wb_world_resident m ON m.campaign=e.campaign AND m.player::text=e.actor
         JOIN orun_edits d ON d.campaign=e.campaign AND d.revision=$5
         WHERE w.campaign=$1 AND w.x=$2 AND w.y=$3 AND w.z=$4
           AND w.parcel IS NULL AND w.revision>$5 AND d.actor<>e.actor
           AND NOT EXISTS (SELECT FROM orun_work n WHERE n.campaign=$1
             AND n.x=$2 AND n.y=$3 AND n.z=$4 AND n.revision>$5 AND n.revision<>w.revision)
         FOR SHARE OF m",
        &[&id, &at.x, &at.y, &at.z, &gap.damage],
    )?
    else {
        return Ok(None);
    };
    let tile = works::tile(row.get(2))?;
    if matches!(
        tile,
        Tile::Fill | Tile::Footing | Tile::Deck | Tile::Floor | Tile::Stair
    ) && p.decisive(at, tile)
    {
        return Ok(Some((row.get(0), row.get(1))));
    }
    Ok(None)
}

fn release(
    tx: &mut Transaction<'_>,
    id: &str,
    order: Uuid,
    gap: Gap,
    award: Option<(String, i64)>,
) -> Result<()> {
    let Some(log) = gap.log else { return Ok(()) };
    let lot = log.to_string();
    let op = order.to_string();
    let public = Uuid::nil().to_string();
    let keeper = award.as_ref().map_or(&public, |(actor, _)| actor);
    let town: i32 = tx
        .query_one(
            "SELECT r.mill FROM orun_spring_route r JOIN orun_mill_lot l
           ON r.campaign=l.campaign AND r.mill=l.town
         WHERE r.campaign=$1 AND l.lot=$2::text::uuid AND l.spent_by=$3::text::uuid
           AND l.keeper=$4::text::uuid AND NOT l.boards FOR UPDATE OF l",
            &[&id, &lot, &op, &public],
        )?
        .get(0);
    if let Some((_, revision)) = &award {
        tx.execute(
            "INSERT INTO orun_mill_bin(campaign,town,keeper) VALUES($1,$2,$3::text::uuid)
             ON CONFLICT DO NOTHING",
            &[&id, &town, keeper],
        )?;
        tx.execute(
            "INSERT INTO \
             orun_spring_repair(campaign,operation,demand,damage,revision,keeper,town,lot)
             SELECT campaign,operation,demand,$3,$4,$5::text::uuid,$6,$7::text::uuid
             FROM orun_spring_freight WHERE campaign=$1 AND operation=$2::text::uuid",
            &[&id, &op, &gap.damage, revision, keeper, &town, &lot],
        )?;
    }
    tx.query_one(
        "UPDATE orun_mill_lot SET keeper=$3::text::uuid,spent_by=NULL
         WHERE campaign=$1 AND lot=$2::text::uuid AND spent_by=$4::text::uuid RETURNING 1",
        &[&id, &lot, keeper, &op],
    )?;
    tx.execute(
        "UPDATE orun_mill_bin SET revision=revision+1
         WHERE campaign=$1 AND town=$2 AND keeper=$3::text::uuid",
        &[&id, &town, keeper],
    )?;
    Ok(())
}

pub(super) fn cancel(tx: &mut Transaction<'_>, id: &str, run: &mut Run) -> Result<()> {
    if let Trail::Gap(gap) = run.trail {
        release(tx, id, run.order, gap, None)?;
    }
    run.trail = Trail::Clear;
    Ok(())
}

pub(super) fn observe(
    tx: &mut Transaction<'_>,
    id: &str,
    run: &mut Run,
    p: &Proposal,
    demand: &str,
) -> Result<()> {
    if let Step::Turn(ceiling) = p.step {
        // A restored floor alone has not reopened the route.
        cancel(tx, id, run)?;
        run.trail = Trail::Turn(ceiling);
    } else if p.step == Step::Broken {
        let gap = match run.trail {
            Trail::Gap(gap) => Some(gap),
            _ if p.inspecting() => interruption(tx, id, p)?,
            _ => None,
        };
        run.trail = Trail::Broken;
        if let Some(mut gap) = gap {
            // A second break or an unrelated change to this cell must
            // never keep a paid claim alive after its target disappears.
            let at = gap.pos;
            let latest = tx.query_opt(
                "SELECT revision,parcel IS NULL FROM orun_visible_work
                 WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4 ORDER BY revision DESC LIMIT 1",
                &[&id, &at.x, &at.y, &at.z],
            )?;
            if !latest.is_some_and(|r| r.get::<_, i64>(0) == gap.damage && r.get::<_, bool>(1)) {
                release(tx, id, run.order, gap, None)?;
            } else {
                if gap.log.is_none() {
                    gap.log = reserve(tx, id, *run, demand)?;
                }
                run.trail = Trail::Gap(gap);
            }
        }
    } else {
        if let Trail::Gap(gap) = run.trail
            && gap.log.is_some()
        {
            let award = repair(tx, id, gap, p)?;
            release(tx, id, run.order, gap, award)?;
        }
        run.surveyed = p.revision;
        run.trail = if p.step == Step::Hold {
            Trail::Occupied
        } else {
            Trail::Clear
        };
    }
    Ok(())
}
