import { check } from './identity.js'
import { lock, role } from './home.js'

const uuid=id=>typeof id==='string'&&/^[a-f0-9]{8}-(?:[a-f0-9]{4}-){3}[a-f0-9]{12}$/.test(id)
const fields='ticket,asset,expected,source,destination,status,departure,arrival,water_returned,reason'

export async function stable(db,player,{after=null}) {
  check(after===null||uuid(after))
  const {rows}=await db.query(`SELECT a.asset,o.kind,o.species,o.issuer,
    CASE WHEN a.reservation IS NULL THEN a.purpose ELSE 'reserved' END AS purpose,a.world,
    a.generation,a.revision,a.receipt,t.ticket,t.status,t.destination,t.water_returned,t.reason
    FROM wb_assignment a JOIN wb_origin o USING(asset)
    LEFT JOIN LATERAL (SELECT * FROM wb_transfer WHERE asset=a.asset AND principal=a.principal
      ORDER BY requested_at DESC,ticket DESC LIMIT 1) t ON true
    WHERE a.principal=$1 AND a.purpose<>'hatched' AND ($2::uuid IS NULL OR a.asset>$2) ORDER BY a.asset LIMIT 21`,[player,after])
  return {companions:rows.slice(0,20),next:rows.length>20?rows[19].asset:null}
}

// Only the authenticated owner can request a change. An expelled visitor
// keeps recall rights. The destination also checks membership on arrival.
export async function move(db,player,{ticket,asset,expected,destination},verifiedSpore=null) {
  check(uuid(ticket)&&uuid(asset)&&typeof expected==='string'&&/^[1-9][0-9]{0,18}$/.test(expected))
  check(destination===null||typeof destination==='string')
  await db.query('SELECT pg_advisory_xact_lock(hashtextextended($1,2))',[ticket])
  const {rows:[prior]}=await db.query(`SELECT ${fields} FROM wb_transfer
    WHERE ticket=$1 AND principal=$2`,[ticket,player])
  if(prior){
    check(prior.asset===asset&&prior.expected===expected&&prior.destination===destination)
    return prior
  }
  if(destination!==null)await role(db,await lock(db,destination),player)
  const {rows:[a]}=await db.query(`SELECT world,purpose,kind,spore FROM wb_assignment JOIN wb_origin USING(asset)
    WHERE asset=$1 AND principal=$2 AND generation=$3 AND reservation IS NULL FOR UPDATE OF wb_assignment`,[asset,player,expected])
  check(a&&['home','work','stable'].includes(a.purpose)&&['day','mist','young','ledge','wing','temper'].includes(a.kind))
  check(a.world!==destination)
  // Bound individuals can always be recalled. Dispatch requires the
  // registry worker to recheck both live cells under the assignment lock.
  if(a.spore && destination!==null)check(a.world===null && a.spore.equals(verifiedSpore ?? Buffer.alloc(0)))
  const status=a.world===null?'transit':'queued'
  const {rows:[job]}=await db.query(`INSERT INTO wb_transfer(ticket,asset,principal,expected,source,destination,status)
    VALUES($1,$2,$3,$4,$5,$6,$7) RETURNING ${fields}`,[ticket,asset,player,expected,a.world,destination,status])
  if(status==='transit'){
    await db.query(`UPDATE wb_assignment SET purpose='travel',generation=generation+1,
      revision=revision+1,receipt=$2 WHERE asset=$1`,[asset,ticket])
  }
  return job
}

export async function cancel(db,player,{ticket}) {
  check(uuid(ticket))
  const args=[ticket,player]
  const {rows:[job]}=await db.query(`SELECT ${fields} FROM wb_transfer
    WHERE ticket=$1 AND principal=$2 FOR UPDATE`,args)
  check(job)
  if(!['queued','transit'].includes(job.status))return job
  if(job.status==='transit'){
    const result=await db.query(`UPDATE wb_assignment SET purpose='stable',generation=generation+1,
      revision=revision+1 WHERE receipt=$1 AND principal=$2 AND asset=$3 AND purpose='travel'
      AND generation=$4::bigint+1`,[ticket,player,job.asset,job.expected])
    check(result.rowCount===1)
  }
  const {rows:[result]}=await db.query(`UPDATE wb_transfer SET reason='cancelled',
    status=CASE WHEN status='queued' THEN 'cancelled' ELSE 'stable' END
    WHERE ticket=$1 AND principal=$2 RETURNING ${fields}`,args)
  return result
}
