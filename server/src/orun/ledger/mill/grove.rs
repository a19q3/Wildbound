//! A free timber survey links two resident-built installations. It conveys
//! no land outside those cells, demolition right, water or common log quota.
use super::*;
use common::orun::work::{Edit, Workshop};
use common_net::msg::orun::mill::{Grove, Survey};

fn yield_logs() -> Result<i16> {
    let logs = Tile::Coppice
        .recipe()
        .ok_or("missing coppice recipe")?
        .1
        .output
        .logs;
    Ok(i16::try_from(logs)?.max(0))
}

pub(super) fn workshop(
    tx: &mut Transaction<'_>, id: &str, pos: Vec3<i32>,
) -> Result<Option<(Workshop, Uuid)>> {
    let p = common::orun::local(pos.xy());
    Ok(tx
        .query_opt(
            "SELECT east,south,level,timber,grant_id::text FROM wb_workshop WHERE campaign=$1
             AND east BETWEEN $2::integer-5 AND $2+5 AND south BETWEEN $3::integer-5 AND $3+5
             AND $4::integer BETWEEN level-3 AND level+8 FOR SHARE",
            &[&id, &p.x, &p.y, &(pos.z - common::orun::SEA)],
        )?
        .map(|r| -> Result<_> {
            Ok((
                Workshop {
                    east: r.get(0),
                    south: r.get(1),
                    level: r.get(2),
                    timber: r.get(3),
                },
                r.get::<_, &str>(4).parse()?,
            ))
        })
        .transpose()?)
}

// Only the original builder may link a public installation. Using it
// later (including harvesting a tree) does not transfer that authority.
fn built(
    tx: &mut Transaction<'_>,
    id: &str,
    actor: Uuid,
    p: Vec3<i32>,
    tile: Tile,
) -> Result<Option<i64>> {
    let row = tx.query_opt(
        "WITH current_part AS (
            SELECT revision FROM orun_work WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4 AND tile=$5
            AND revision>COALESCE((SELECT max(revision) FROM orun_work
                WHERE campaign=$1 AND x=$2 AND y=$3 AND z=$4 AND tile<>$5),-1)
        )
        SELECT max(revision) FROM current_part
        HAVING (SELECT actor FROM orun_edits WHERE campaign=$1
            AND revision=(SELECT min(revision) FROM current_part))=$6",
        &[&id, &p.x, &p.y, &p.z, &(tile as i16), &actor.to_string()],
    )?;
    Ok(row.and_then(|r| r.get(0)))
}

fn offer(tx: &mut Transaction<'_>, id: &str, v: Visit) -> Result<Option<Quote>> {
    let p = v.request.pos;
    let Some((w, grant)) = workshop(tx, id, p)? else {
        return Ok(None);
    };
    if !w.timber
        || !w.permits(Edit {
            pos: p,
            tile: Tile::Coppice,
        })
    {
        return Ok(None);
    }
    let Some(tree_revision) = built(tx, id, v.actor, p, Tile::Coppice)? else {
        return Ok(None);
    };
    let Some((_, clock)) = works::orders(tx, id, p, 0)?.pop() else {
        return Ok(None);
    };
    if !clock.valid(Tile::Coppice) {
        return Ok(None);
    }
    let x = Vec3::unit_x();
    let y = Vec3::unit_y();
    for bench in [p + x, p - x, p + y, p - y] {
        if !w.permits(Edit {
            pos: bench,
            tile: Tile::Bench,
        }) {
            continue;
        }
        let Some(bench_revision) = built(tx, id, v.actor, bench, Tile::Bench)? else {
            continue;
        };
        if !works::orders(tx, id, bench, 0)?.is_empty() || registered(tx, id, bench)? {
            continue;
        }
        let survey = Survey {
            bench,
            bench_revision,
            tree_revision,
            workshop: Vec3::new(w.east, w.south, w.level),
        };
        return Ok(Some(Quote {
            arch: None,
            reach: None,
            stamp: Stamp {
                site: Uuid::nil(),
                revision: 0,
                bin: -1,
                outlet: None,
                sheltered: false,
                survey: Some(survey),
                grant: Some(grant),
            },
            town: 0,
            logs: 0,
            boards: 0,
            allowance: 0,
            water: 0,
            floor: 0,
            rack: Rack::Empty,
            open: false,
            collect: false,
            contribute: false,
            commission: None,
            grove: Some(Grove {
                bench,
                steward: true,
                private_once: false,
                river: None,
                left_ms: clock.left_ms(v.clock),
                logs: yield_logs()?,
            }),
        }));
    }
    Ok(None)
}

fn register(tx: &mut Transaction<'_>, id: &str, v: Visit, op: &str, q: Quote) -> Result<()> {
    let survey = q.stamp.survey.ok_or("missing timber survey")?;
    let p = v.request.pos;
    let b = survey.bench;
    let row = tx.query_one(
        "INSERT INTO orun_mill_site(campaign,town,x,y,z,contribution)
         SELECT $1,1+COALESCE(max(town),0),$2,$3,$4,true FROM orun_settlement WHERE campaign=$1
         RETURNING site::text,town",
        &[&id, &b.x, &b.y, &b.z],
    )?;
    let site: &str = row.get(0);
    let town: i32 = row.get(1);
    let w = survey.workshop;
    tx.execute(
        "INSERT INTO \
         orun_timber_plot(campaign,site,x,y,z,east,south,level,steward,registered,ready_at)
         VALUES($1,$2::text::uuid,$3,$4,$5,$6,$7,$8,$9::text::uuid,$10::text::uuid,
                clock_timestamp()+$11::bigint*interval '1 millisecond')",
        &[
            &id,
            &site,
            &p.x,
            &p.y,
            &p.z,
            &w.x,
            &w.y,
            &w.z,
            &v.actor.to_string(),
            &op,
            &q.grove.ok_or("missing growth clock")?.left_ms,
        ],
    )?;
    tx.execute(
        "INSERT INTO orun_mill_bin(campaign,town) VALUES ($1,$2)",
        &[&id, &town],
    )?;
    Ok(())
}

fn bench_at(tx: &mut Transaction<'_>, id: &str, p: Vec3<i32>) -> Result<Option<Vec3<i32>>> {
    Ok(tx
        .query_opt(
            "SELECT s.x,s.y,s.z FROM orun_timber_plot p JOIN orun_mill_site s USING(campaign,site)
         WHERE p.campaign=$1 AND p.x=$2 AND p.y=$3 AND p.z=$4",
            &[&id, &p.x, &p.y, &p.z],
        )?
        .map(|r| Vec3::new(r.get(0), r.get(1), r.get(2))))
}

fn quote(tx: &mut Transaction<'_>, id: &str, v: Visit, bench: Vec3<i32>) -> Result<(Site, Quote)> {
    let mut saw = v;
    saw.request.pos = bench;
    let site = Site::read(tx, id, saw)?.ok_or("missing timber saw")?;
    let mut q = site.quote(tx, id, v)?;
    let tree = tx.query_one(
        "SELECT east,south,level,steward::text,private_grant::text,
            greatest(0,ceil(extract(epoch FROM ready_at-clock_timestamp())*1000)::bigint)
         FROM orun_timber_plot WHERE campaign=$1 AND site=$2::text::uuid",
        &[&id, &site.site],
    )?;
    // Withdrawing the public survey pauses fresh harvests. Paid jobs,
    // destination bins and access to the rack survive.
    q.open &= workshop(tx, id, bench)?.is_some_and(|(w, grant)| {
        q.stamp.grant = Some(grant);
        w.timber && (w.east, w.south, w.level) == (tree.get(0), tree.get(1), tree.get(2))
    });
    q.grove = Some(Grove {
        bench,
        steward: tree.get::<_, &str>(3) == v.actor.to_string(),
        river: pact::board(tx, id)?,
        private_once: q.open
            && q.stamp
                .grant
                .is_some_and(|g| tree.get::<_, Option<&str>>(4) == Some(g.to_string().as_str())),
        left_ms: tree.get(5),
        logs: yield_logs()?,
    });
    Ok((site, q))
}

fn harvest(
    tx: &mut Transaction<'_>,
    id: &str,
    site: &Site,
    private: bool,
    grove: Grove,
    op: &str,
    cost: &mut Change,
) -> Result<Status> {
    if private && !grove.private_once {
        return Ok(Status::NoShare);
    }
    if grove.left_ms > 0 {
        return Ok(Status::Regrowing);
    }
    if grove.logs <= 0 {
        return Err("invalid coppice yield".into());
    }
    let duration = Cycle::start(Tile::Coppice, 0, false).left_ms(0);
    tx.query_one(
        "UPDATE orun_timber_plot SET ready_at=clock_timestamp()+$3::bigint*interval '1 \
         millisecond',
           private_grant=NULL WHERE campaign=$1 AND site=$2::text::uuid AND \
         ready_at<=clock_timestamp()
         RETURNING site::text",
        &[&id, &site.site, &duration],
    )?;
    // An empty personal locker has no common-store import allowance.
    tx.execute(
        "INSERT INTO orun_mill_bin(campaign,town,keeper,revision) VALUES($1,$2,$3::text::uuid,1)
         ON CONFLICT(campaign,town,keeper) DO UPDATE SET revision=orun_mill_bin.revision+1",
        &[&id, &site.town, &site.keeper],
    )?;
    let lots = tx.execute(
        "INSERT INTO orun_mill_lot(campaign,town,keeper,lot,boards,origin,piece,entered)
         SELECT $1,$2,$3::text::uuid,gen_random_uuid(),false,$4::text::uuid,n,$2
         FROM generate_series(0,$5::smallint-1) n",
        &[&id, &site.town, &site.keeper, &op, &grove.logs],
    )?;
    if lots != grove.logs as u64 {
        return Err("incomplete coppice batch".into());
    }
    cost.log = grove.logs;
    Ok(Status::Harvested)
}

pub(super) fn visit(
    tx: &mut Transaction<'_>,
    id: &str,
    v: Visit,
    op: &str,
    cost: &mut Change,
) -> Result<Reply> {
    use Action::*;
    let req = v.request;
    let p = req.pos;
    let mut reply = req.reply(Status::Unlisted);
    if works::installed(tx, id, p)? != Some(Tile::Coppice) {
        return Ok(reply);
    }
    if req.action == Register {
        // Only registration allocates an address. This serializes conflicting
        // surveys without diverting harvests or saw cuts to the world writer.
        tx.query_one("SELECT pg_advisory_xact_lock(hashtextextended($1,3))", &[
            &id,
        ])?;
    }
    let Some(bench) = bench_at(tx, id, p)? else {
        if !req.private || !matches!(req.action, Inspect | Register) {
            return Ok(reply);
        }
        if req.action == Register {
            reply.result = Status::SurveyChanged
        }
        let Some(q) = offer(tx, id, v)? else {
            return Ok(reply);
        };
        reply.quote = Some(q);
        if req.action == Inspect {
            reply.result = Status::Quoted;
        } else if req.accepted == Some(q.stamp) {
            let bench = q.grove.unwrap().bench;
            register(tx, id, v, op, q)?;
            reply.result = Status::Registered;
            reply.quote = Some(quote(tx, id, v, bench)?.1);
        }
        return Ok(reply);
    };
    let (site, q) = quote(tx, id, v, bench)?;
    reply.quote = Some(q);
    let grove = q.grove.unwrap();
    reply.result = match req.action {
        Inspect => Status::Quoted,
        Register => Status::SurveyChanged,
        SignRiver(_) if !req.private || !grove.steward => Status::Closed,
        SignRiver(_) if req.accepted != Some(q.stamp) => Status::Changed,
        SignRiver(change) => pact::apply(tx, id, q, change, op)?,
        _ if !q.open => Status::Closed,
        _ if req.accepted != Some(q.stamp) => Status::Changed,
        ToggleShare if !grove.steward => Status::Closed,
        ToggleShare => {
            let grant = q
                .stamp
                .grant
                .filter(|_| !grove.private_once)
                .map(|g| g.to_string());
            tx.execute(
                "UPDATE orun_timber_plot SET private_grant=$3::text::uuid
                        WHERE campaign=$1 AND site=$2::text::uuid",
                &[&id, &site.site, &grant],
            )?;
            if grove.private_once {
                Status::ShareClosed
            } else {
                Status::ShareOpened
            }
        },
        Harvest => harvest(tx, id, &site, req.private, grove, op, cost)?,
        _ => Status::Changed,
    };
    if matches!(
        reply.result,
        Status::Harvested | Status::ShareClosed | Status::ShareOpened |
        Status::RiverSigned | Status::RiverOpened | Status::RiverWithdrew | Status::RiverClosed
    ) {
        tx.query_one(
            "UPDATE orun_mill_site SET revision=revision+1
            WHERE campaign=$1 AND site=$2::text::uuid RETURNING revision",
            &[&id, &site.site],
        )?;
        reply.quote = Some(quote(tx, id, v, bench)?.1);
    }
    Ok(reply)
}
