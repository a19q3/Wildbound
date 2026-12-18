// Internal devnet API. There is deliberately no HTTP route to these methods.
import { randomUUID } from 'node:crypto'
import { check, hash } from '../identity.js'
import { atomic, playerSession } from '../service.js'
import { lock, role } from '../home.js'

export const digest = obj => hash(JSON.stringify(obj,Object.keys(obj).sort())).toString('hex')
const uuid = id => typeof id==='string' && /^[a-f0-9]{8}-(?:[a-f0-9]{4}-){3}[a-f0-9]{12}$/.test(id)
const integer = n => typeof n==='string' && /^[1-9][0-9]{0,18}$/.test(n)

export async function one(db,sql,args) {
  const {rows}=await db.query(sql,args)
  check(rows.length===1)
  return rows[0]
}
export async function enqueue(db,id,action) {
  await db.query('INSERT INTO wb_station_outbox(id,action) VALUES($1,$2) ON CONFLICT DO NOTHING',[id,action])
}

async function view(db,id,payer) {
  return one(db,`SELECT o.id,o.phase,o.invoice,o.terms,o.reason,h.status,h.version,
    CASE WHEN o.phase='quoted' THEN greatest(0,ceil(extract(epoch FROM
      o.created+interval '180 seconds'-clock_timestamp())))::int ELSE 0 END AS approve_seconds,
    CASE WHEN h.status='held' THEN greatest(0,ceil(extract(epoch FROM o.created+
      CASE WHEN o.phase IN ('creating','quoted') THEN interval '180 seconds'
        ELSE interval '300 seconds' END-clock_timestamp())))::int ELSE 0 END AS hold_seconds,
    j.finish,j.child,j.failure,r.confirmed,
    round(1000*extract(epoch FROM j.started-c.received),3) AS schedule_ms
    FROM wb_station_order o JOIN wb_station_hold h USING(id)
    LEFT JOIN wb_station_credit c USING(id) LEFT JOIN wb_station_job j USING(id)
    LEFT JOIN wb_station_refund r USING(id) WHERE o.id=$1 AND o.payer=$2`,[id,payer])
}

async function reserve(db,payer,input) {
  const {request,campaign,day,mist,dayRevision,mistRevision,stockRevision,pods,context,shannons}=input
  check([request,day,mist].every(uuid) && day!==mist && pods===2 &&
    [dayRevision,mistRevision,stockRevision,shannons].every(integer) &&
    typeof campaign==='string' && typeof context==='string')
  const consent={request,campaign,day,mist,dayRevision,mistRevision,stockRevision,pods,context,shannons}
  const fingerprint=digest(consent)
  await db.query('SELECT pg_advisory_xact_lock(hashtextextended($1,9))',[payer])
  const {rows:[prior]}=await db.query('SELECT id,digest FROM wb_station_order WHERE payer=$1 AND request=$2',
    [payer,request])
  if(prior) {
    check(prior.digest===fingerprint)
    return prior.id
  }
  const {abandoned}=await one(db,`SELECT count(*)::int AS abandoned FROM wb_station_order
    WHERE payer=$1 AND phase='released' AND created>clock_timestamp()-interval '10 minutes'`,[payer])
  check(abandoned<3)
  check(await role(db,await lock(db,campaign),payer)!=='visitor')
  const channel=await one(db,`SELECT * FROM wb_station_channel WHERE context=$1 AND payer=$2
    AND price=$3 AND available>=price FOR UPDATE`,[context,payer,shannons])
  // A second quote must never claim the same as-yet unresolved channel transition.
  const unresolved=await db.query(`SELECT 1 FROM wb_station_order WHERE context=$1
    AND phase='released' AND reason='reconcile'`,[context])
  check(!unresolved.rowCount)
  await one(db,`SELECT 1 FROM wb_station_stock WHERE campaign=$1 AND revision=$2 AND pods-held>=$3
    FOR UPDATE`,[campaign,stockRevision,pods])
  const busy=await db.query(`SELECT 1 FROM wb_station_job WHERE campaign=$1 AND child IS NULL
    AND failure IS NULL`,[campaign])
  check(!busy.rowCount)
  const parents=await db.query(`SELECT a.asset FROM wb_assignment a JOIN wb_origin o USING(asset)
    WHERE a.principal=$1 AND a.purpose='stable' AND a.reservation IS NULL AND o.rules=1 AND (
      (a.asset=$2 AND a.revision=$3 AND o.kind='day' AND o.species='wildbound:dewgullet'
        AND o.lineage='{"rhythm":[0,0]}' AND a.state->'Day'->'trained'='true') OR
      (a.asset=$4 AND a.revision=$5 AND o.kind='mist' AND o.species='wildbound:veilmist'
        AND o.lineage='{"rhythm":[1,1]}' AND a.state='"Mist"'))
    ORDER BY a.asset FOR UPDATE OF a`,[payer,day,dayRevision,mist,mistRevision])
  check(parents.rowCount===2)
  await one(db,`SELECT 1 FROM wb_station_channel WHERE context=$1 AND NOT disputed
    AND ready_until>clock_timestamp()`,[context])
  const id=randomUUID()
  const terms={service:'nursery-slot-devnet',asset:'ckb',shannons,context,order:id,consent:fingerprint,
    network:channel.genesis,channel:channel.channel,issuer:channel.issuer,recipient:channel.recipient,
    payer:channel.peer,wallet:channel.wallet,previous:channel.previous,state:String(BigInt(channel.state_number)+1n)}
  await db.query(`INSERT INTO wb_station_order(id,payer,campaign,request,digest,context,terms,shannons)
    VALUES($1,$2,$3,$4,$5,$6,$7,$8)`,[id,payer,campaign,request,fingerprint,context,terms,shannons])
  await db.query(`UPDATE wb_assignment SET reservation=$1,generation=generation+1,revision=revision+1
    WHERE asset IN ($2,$3)`,[id,day,mist])
  await db.query('UPDATE wb_station_stock SET held=held+$2,revision=revision+1 WHERE campaign=$1',[campaign,pods])
  await db.query(`INSERT INTO wb_station_hold(id,day_parent,mist_parent,day_revision,mist_revision,stock_revision,pods)
    VALUES($1,$2,$3,$4::bigint+1,$5::bigint+1,$6::bigint+1,$7)`,
    [id,day,mist,dayRevision,mistRevision,stockRevision,pods])
  await enqueue(db,id,'invoice')
  return id
}

export function orders(pool,issuer) {
  const run=(bearer,op)=>atomic(pool,async db=>{
    const {id:payer}=await playerSession(db,bearer,issuer,'testnet')
    return view(db,await op(db,payer),payer)
  })
  return {
    reserve:(bearer,input)=>run(bearer,(db,payer)=>reserve(db,payer,input)),
    status:(bearer,id)=>run(bearer,()=>id),
    // Records approval of the quote. Only the separate wallet can authorise a spend.
    approve:(bearer,id,invoice)=>run(bearer,async (db,payer)=>{
      const o=await one(db,`SELECT phase,approved FROM wb_station_order
        WHERE id=$1 AND payer=$2 AND invoice=$3 FOR UPDATE`,[id,payer,invoice])
      if(!o.approved) {
        check(o.phase==='quoted')
        await one(db,`UPDATE wb_station_order SET phase='pending',approved=clock_timestamp()
          WHERE id=$1 AND clock_timestamp()<created+interval '180 seconds' RETURNING id`,[id])
        await enqueue(db,id,'pending')
      }
      return id
    }),
  }
}
