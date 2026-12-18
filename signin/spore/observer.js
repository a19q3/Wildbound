// Test-only bridge. Every call runs in a fresh process. The local chain
// driver supplies observations after checking them against its private node.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { readFileSync } from 'node:fs'
import pg from 'pg'
import { hash, secret } from '../identity.js'
import { service } from '../service.js'
import { registry } from './registry.js'
import { identity, steps } from './pair.js'

const {WILDBOUND_TEST_DB:database,WILDBOUND_PAIR_SCHEMA:schema}=process.env
assert.match(database,/^wildbound_test_[a-z0-9_]+$/)
assert.match(schema,/^pair_[a-f0-9]{32}$/)
const pool=new pg.Pool({database,options:'-c search_path='+schema})
const issuer='https://pair.invalid'
const game=service(pool,issuer,'testnet')
const ledger=registry(pool,issuer)
const read=async(sql,args=[])=>{
  const r=await pool.query(sql,args)
  assert.equal(r.rows.length,1)
  return r.rows[0]
}

async function run({op,network,step,tx,body,receipt,funding}) {
  const {asset,issuer:source,administrator,lineage,home}=await read(`SELECT o.*,buyer.administrator,
    buyer.campaign AS home FROM wb_origin o JOIN wb_home h ON h.campaign=o.issuer
    JOIN wb_home buyer ON buyer.campaign<>o.issuer WHERE o.kind='young'`)
  assert.notEqual(source,home)
  const destination=step==='purchase'?home:source
  const {asleep}=await read("SELECT count(*)::int AS asleep FROM wb_home WHERE phase='idle' AND instance IS NULL")
  assert.equal(asleep,2)
  const players=[lineage.owner,administrator]
  const sessions=[secret(),secret()]
  for(const [i,bearer] of sessions.entries()){
    await pool.query(`INSERT INTO wb_session(digest,player,issuer,audience,expires)
      VALUES($1,$2,$3,'wildbound.desktop',now()+interval '1 minute')`,[hash(bearer),players[i],issuer])
  }
  const item=async i=>(await game.stable({},sessions[i])).companions.find(a=>a.asset===asset)
  const request=expected=>({asset,expected,destination,ticket:randomUUID()})
  const snapshot=()=>read('SELECT * FROM wb_assignment WHERE asset=$1',[asset])
  const binding=()=>read('SELECT * FROM wb_pair WHERE asset=$1',[asset])
  if(op==='reserve'){
    const {generation}=await item(0)
    await assert.rejects(ledger.reserve(asset,generation,sessions.toReversed(),network))
    await ledger.reserve(asset,generation,sessions,network)
    await assert.rejects(ledger.cancel(asset,sessions[1]))
    await ledger.cancel(asset,sessions[0])
    const start=async()=>ledger.reserve(asset,(await item(0)).generation,sessions,network)
    const race=await Promise.allSettled([start(),start()])
    const winners=race.filter(r=>r.status==='fulfilled')
    if(!winners.length)throw race[0].reason
    assert.equal(winners.length,1)
    assert.equal((await item(0)).purpose,'reserved')
    return winners[0].value
  }
  if(op==='birth')return (await binding()).birth
  const seq=steps.indexOf(step)
  assert(seq>=0)
  if(op==='prepare'){
    const message=await ledger.quote(asset,step,body,funding)
    const short=structuredClone(body)
    short.outputs.at(-1).capacity='0x'+(BigInt(short.outputs.at(-1).capacity)-1n).toString(16)
    await assert.rejects(ledger.quote(asset,step,short,funding))
    if(seq===3){
      const underpaid=structuredClone(body)
      const [payout,change]=underpaid.outputs.slice(-2)
      payout.capacity='0x'+(BigInt(payout.capacity)-1n).toString(16)
      change.capacity='0x'+(BigInt(change.capacity)+1n).toString(16)
      await assert.rejects(ledger.quote(asset,step,underpaid,funding))
    }
    const sign=participant=>JSON.parse(execFileSync(process.env.REPLAY,['--chain'],
      {input:JSON.stringify({op:'approve',message,participant}),encoding:'utf8'}))
    const signatures=seq===0?[sign(0)]:[sign(0),sign(1)]
    await assert.rejects(ledger.prepare(asset,step,{...body,witnesses:[]},funding,sessions,signatures))
    await assert.rejects(ledger.prepare(asset,step,body,funding,sessions,[sign(1),...signatures.slice(1)]))
    await assert.rejects(ledger.prepare(asset,step,body,funding,sessions.toReversed(),signatures))
    assert.equal(await ledger.prepare(asset,step,body,funding,sessions,signatures),tx)
    await assert.rejects(ledger.cancel(asset,sessions[0]))
    await assert.rejects(ledger.prepare(asset,step,body,funding,sessions,signatures))
    const a=await snapshot()
    assert(a.reservation)
    await assert.rejects(game.move(request(a.generation),sessions[players.indexOf(a.principal)]))
    return tx
  }
  if(op==='pending'){
    const signed=await read('SELECT * FROM wb_pair_step WHERE asset=$1 AND seq=$2',[asset,seq])
    assert.equal(signed.txid,tx)
    assert.equal(signed.block_hash,null)
    assert((await snapshot()).reservation)
    return signed.body
  }
  if(op==='orphan'){
    await ledger.orphan(asset,receipt.tx,receipt.block)
    const held=await snapshot()
    assert.equal((await item(1)).purpose,'reserved')
    assert.equal(await item(0),undefined)
    await assert.rejects(ledger.confirm(asset,receipt))
    await assert.rejects(ledger.dispatch(sessions[1],request(held.generation),receipt))
    assert.deepEqual(await snapshot(),held)
    return 'quarantined'
  }
  if(op==='confirm'){
    const before=await snapshot()
    await assert.rejects(ledger.confirm(asset,{...receipt,genesis:'wrong-chain'}))
    await assert.rejects(ledger.confirm(asset,{...receipt,body:{...receipt.body,witnesses:[]}}))
    const status=await ledger.confirm(asset,receipt)
    const after=await snapshot()
    assert.equal(await ledger.confirm(asset,receipt),'duplicate')
    assert.deepEqual(await snapshot(),after)
    const owner=seq===3?1:0
    assert.equal(after.principal,players[owner])
    assert.equal(await item(1-owner),undefined)
    if(status!=='duplicate')assert.equal(BigInt(after.generation),BigInt(before.generation)+1n)
    else assert.deepEqual(before,after)
    assert.deepEqual(after.state.Young.birth,lineage)
    if(seq>=2)assert(after.state.Young.taught && !after.reservation)
    return status
  }
  if(op==='deliver'){
    const owner=seq===3?1:0
    const a=await snapshot()
    const r=request(a.generation)
    await assert.rejects(game.move(r,sessions[owner]))
    await assert.rejects(ledger.dispatch(sessions[1-owner],r,receipt))
    await assert.rejects(ledger.dispatch(sessions[owner],request(String(BigInt(a.generation)-1n)),receipt))
    await assert.rejects(ledger.dispatch(sessions[owner],r,{...receipt,block:'stale'}))
    assert.equal((await ledger.dispatch(sessions[owner],r,receipt)).status,'transit')
    await assert.rejects(ledger.dispatch(sessions[owner],r,receipt))
    execFileSync(process.env.PAIR_SERVER,['--ignored','--exact',
      'orun::crossing::home::stable::spore::registry_round_trip','--nocapture'],
      {env:{...process.env,WILDBOUND_PAIR_PHASE:step},stdio:['ignore',2,2]})
    assert.equal((await item(owner)).purpose,'stable')
    assert.deepEqual((await snapshot()).state.Young.birth,lineage)
    return 'recalled'
  }
  assert.equal(op,'summary')
  const b=await binding()
  const a=await snapshot()
  const {rows}=await pool.query(`SELECT seq,txid,block_hash,height FROM wb_pair_step
    WHERE asset=$1 AND block_hash IS NOT NULL ORDER BY seq`,[asset])
  assert.equal(rows.length,4)
  const {visits,homes}=await read(`SELECT count(DISTINCT principal)::int AS visits,
    count(DISTINCT destination)::int AS homes FROM wb_transfer
    WHERE asset=$1 AND status='delivered'`,[asset])
  assert.equal(visits,2)
  assert.equal(homes,2)
  assert.equal(b.quarantined,false)
  assert.equal(a.principal,players[1])
  assert.deepEqual(a.state.Young.birth,lineage)
  const {deliveries}=a.state.Young
  assert.equal(deliveries,1)
  const {watered}=await read('SELECT watered FROM orun_jug WHERE campaign=$1',[home])
  assert.equal(watered,2)
  const {count}=await read(`SELECT count(*)::int FROM orun_edits WHERE campaign=$1
    AND actor=$2 AND resource='orun.001.pour' AND revision>
    (SELECT max(arrival) FROM wb_transfer WHERE asset=$3 AND destination=$1)`,[home,players[1],asset])
  assert.equal(count,1)
  return {identity:identity(b.birth),same_birth:true,homes,asleep_at_sale:asleep,
    taught:a.state.Young.taught,distinct_caretakers:visits,night_deliveries:deliveries,watered,
    old_assignment:'revoked',
    generation:a.generation,purpose:a.purpose,receipts:rows,orphaned:(await read('SELECT count(*)::int AS n FROM wb_pair_orphan')).n}
}

try {
  process.stdout.write(JSON.stringify(await run(JSON.parse(readFileSync(0,'utf8')))))
} finally {await pool.end()}
