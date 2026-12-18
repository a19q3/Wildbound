// Private worker boundary for the disposable chain. Only call credit after
// validating the live, ordinary two-signature recovery package in devnet.py.
import { check } from '../identity.js'
import { atomic } from '../service.js'
import { digest, enqueue, one } from './orders.js'

const ref = v => typeof v==='string' && v.length>0 && v.length<=256
const evidence = v => typeof v==='string' && /^0x[a-f0-9]{64}$/.test(v)
const orderLock = (db,id) => one(db,'SELECT * FROM wb_station_order WHERE id=$1 FOR UPDATE',[id])
const holdLock = (db,id) => one(db,'SELECT * FROM wb_station_hold WHERE id=$1 FOR UPDATE',[id])
const inTime = async (db,id,seconds) => (await one(db,`SELECT clock_timestamp()<
  created+$2::int*interval '1 second' AS ok FROM wb_station_order WHERE id=$1`,[id,seconds])).ok

async function change(db,id,phase,reason=null) {
  await db.query('UPDATE wb_station_order SET phase=$2,reason=$3 WHERE id=$1',[id,phase,reason])
  await enqueue(db,id,phase)
  return phase
}

async function unlock(db,id) {
  await db.query(`UPDATE wb_assignment SET reservation=NULL,revision=revision+1,generation=generation+1
    WHERE reservation=$1`,[id])
}

async function release(db,o,h,reason) {
  if(h.status==='held') {
    await one(db,`UPDATE wb_station_stock SET held=held-$2,revision=revision+1 WHERE campaign=$1 RETURNING pods`,
      [o.campaign,h.pods])
    await unlock(db,o.id)
    await db.query("UPDATE wb_station_hold SET status='released',version=version+1 WHERE id=$1",[o.id])
  }
  return change(db,o.id,o.phase==='credited'?'obligation':'released',reason)
}

async function expire(db,o) {
  const h=await holdLock(db,o.id)
  if(h.status!=='held')return o.phase
  const short=['creating','quoted'].includes(o.phase)
  if(await inTime(db,o.id,short?180:300))return o.phase
  return release(db,o,h,o.phase==='credited'?'late':'reconcile')
}

async function bind(db,o,record) {
  check(ref(record.invoice) && ref(record.payment_hash) && record.terms===digest(o.terms))
  if(o.invoice) {
    check(o.invoice===record.invoice && o.payment_hash===record.payment_hash)
    return o.phase
  }
  check(['creating','unresolved','released'].includes(o.phase))
  await db.query('UPDATE wb_station_order SET invoice=$2,payment_hash=$3 WHERE id=$1',
    [o.id,record.invoice,record.payment_hash])
  if(o.phase==='released')return o.phase
  // A recovered invoice can use only the original remaining approval time.
  if(!await inTime(db,o.id,180))return expire(db,o)
  return change(db,o.id,'quoted')
}

async function observe(db,o,record) {
  check(o.invoice && record.invoice===o.invoice && record.payment_hash===o.payment_hash
    && record.terms===digest(o.terms) && ref(record.event))
  const {source_id,revision,outbox_id}=record.cursor
  check([source_id,outbox_id,revision].every(ref))
  const args=[record.event,o.id,o.invoice,source_id,revision,outbox_id]
  await db.query(`INSERT INTO wb_station_event(event,id,invoice,source,revision,cursor_id)
    VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING`,args)
  await one(db,`SELECT 1 FROM wb_station_event WHERE event=$1 AND id=$2 AND invoice=$3
    AND source=$4 AND revision=$5 AND cursor_id=$6`,args)
  return o.phase
}

async function credit(db,o,proof) {
  const {order,local_record:record,signed_recovery:packageId}=proof
  check(proof.transition==='ordinary' && evidence(packageId) && digest(order)===digest(o.terms)
    && packageId!==o.terms.previous)
  await observe(db,o,record)
  const {rows:[prior]}=await db.query('SELECT * FROM wb_station_credit WHERE id=$1',[o.id])
  if(prior) {
    check(prior.evidence===packageId && prior.event===record.event)
    return o.phase
  }
  check(['quoted','pending','unresolved','released'].includes(o.phase))
  const h=await holdLock(db,o.id)
  // A cryptographically valid state can advance the channel once. Readiness
  // only gates new orders, never accounting for an existing liability.
  await one(db,`UPDATE wb_station_channel SET previous=$2,state_number=state_number+1,available=available-$3
    WHERE context=$1 AND previous=$4 AND state_number+1=$5 RETURNING channel`,
    [o.context,packageId,o.shannons,order.previous,order.state])
  await db.query(`INSERT INTO wb_station_credit(id,event,evidence,context,state_number)
    VALUES($1,$2,$3,$4,$5)`,[o.id,record.event,packageId,o.context,order.state])
  if(!o.approved || h.status!=='held' || !await inTime(db,o.id,300)) {
    return release(db,{...o,phase:'credited'},h,o.approved?'late':'no-approval')
  }
  return change(db,o.id,'credited')
}

async function deliver(db,o,version) {
  if(o.phase!=='credited')return o.phase
  const h=await holdLock(db,o.id)
  const stock=await one(db,'SELECT * FROM wb_station_stock WHERE campaign=$1 FOR UPDATE',[o.campaign])
  const parents=await db.query(`SELECT asset FROM wb_assignment WHERE reservation=$1 AND principal=$2
    AND purpose='stable' AND ((asset=$3 AND revision=$4) OR (asset=$5 AND revision=$6))
    ORDER BY asset FOR UPDATE`,[o.id,o.payer,h.day_parent,h.day_revision,h.mist_parent,h.mist_revision])
  if(h.status!=='held' || h.version!==version || stock.revision!==h.stock_revision
    || parents.rowCount!==2 || stock.held<h.pods)return release(db,o,h,'stale')
  // The SQL write itself checks the deadline after all contended locks.
  const consumed=await db.query(`UPDATE wb_station_hold h SET status='consumed',version=version+1
    FROM wb_station_order o WHERE h.id=o.id AND o.id=$1 AND h.version=$2 AND
    clock_timestamp()<o.created+interval '300 seconds'`,[o.id,version])
  if(!consumed.rowCount)return release(db,o,h,'late')
  await db.query(`UPDATE wb_station_stock SET held=held-$2,pods=pods-$2,revision=revision+1
    WHERE campaign=$1`,[o.campaign,h.pods])
  await db.query(`INSERT INTO wb_station_job(id,campaign,started,finish)
    SELECT $1,$2,t,t+interval '90 seconds' FROM (SELECT clock_timestamp() t) at_delivery`,[o.id,o.campaign])
  return change(db,o.id,'delivered')
}

async function failJob(db,o,reason) {
  check(ref(reason))
  if(o.phase==='delivered') {
    await one(db,`UPDATE wb_station_job SET failure=$2 WHERE id=$1 AND child IS NULL
      AND failure IS NULL RETURNING id`,[o.id,reason])
    await unlock(db,o.id)
    return change(db,o.id,'obligation','failed-job')
  }
  await one(db,'SELECT id FROM wb_station_job WHERE id=$1 AND failure=$2',[o.id,reason])
  return o.phase
}

async function refund(db,o,approval) {
  check(ref(approval))
  if(o.phase!=='obligation') {
    await one(db,'SELECT id FROM wb_station_refund WHERE id=$1 AND approval_ref=$2',[o.id,approval])
    return o.phase
  }
  await db.query(`INSERT INTO wb_station_refund(id,approval_ref,failed_job)
    VALUES($1,$2,(SELECT id FROM wb_station_job WHERE id=$1 AND failure IS NOT NULL))`,[o.id,approval])
  return change(db,o.id,'refunding',o.reason)
}

// Confirmation comes from a separate reverse-payment verifier. No automatic
// signing authority or fee debit is conferred by a delivery failure.
async function confirm(db,o,reverse) {
  const {approval,original,receipt,shannons,asset,context,from,to}=reverse
  check(evidence(receipt) && receipt!==original && shannons===o.shannons && asset==='ckb' &&
    context===o.context && from===o.terms.recipient && to===o.terms.payer)
  const r=await one(db,`SELECT r.reverse_evidence FROM wb_station_refund r JOIN wb_station_credit c USING(id)
    WHERE id=$1 AND approval_ref=$2 AND evidence=$3`,[o.id,approval,original])
  if(r.reverse_evidence) {
    check(r.reverse_evidence===receipt)
    return o.phase
  }
  check(o.phase==='refunding')
  await one(db,`UPDATE wb_station_refund SET confirmed=clock_timestamp(),reverse_evidence=$2
    WHERE id=$1 AND NOT EXISTS(SELECT 1 FROM wb_station_credit WHERE evidence=$2) RETURNING id`,[o.id,receipt])
  return change(db,o.id,'refunded',o.reason)
}

export function receiver(pool) {
  const run=fn=>(id,arg)=>atomic(pool,async db=>fn(db,await orderLock(db,id),arg))
  return {
    bind:run(bind),observe:run(observe),credit:run(credit),expire:run(expire),deliver:run(deliver),
    failJob:run(failJob),refund:run(refund),confirm:run(confirm),
    ambiguous:run(async (db,o)=>{
      if(!['creating','pending'].includes(o.phase))return o.phase
      return change(db,o.id,'unresolved')
    }),
    definitive:run(async (db,o,reason)=>{
      check(['cancelled','failed'].includes(reason))
      if(o.phase==='released' && o.reason===reason)return o.phase
      check(['creating','quoted','pending','unresolved','released'].includes(o.phase))
      return release(db,o,await holdLock(db,o.id),reason)
    }),
    async sweep() {
      const {rows}=await pool.query(`SELECT id FROM wb_station_order WHERE
        (phase IN ('creating','quoted') AND created<=clock_timestamp()-interval '180 seconds') OR
        (phase IN ('pending','unresolved','credited') AND created<=clock_timestamp()-interval '300 seconds')`)
      for(const {id} of rows)await run(expire)(id)
    },
    async cursor(source) {
      const {rows}=await pool.query(`SELECT revision,cursor_id FROM wb_station_event
        WHERE source=$1 ORDER BY revision DESC LIMIT 1`,[source])
      return rows[0]
    },
  }
}
