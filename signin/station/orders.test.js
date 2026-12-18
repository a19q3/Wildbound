import test from 'node:test'
import assert from 'node:assert/strict'
import { randomBytes, randomUUID } from 'node:crypto'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { setTimeout as delay } from 'node:timers/promises'
import { fixture, database } from './fixture.js'
import { digest, one } from './orders.js'
import { ack, claim, listen } from './outbox.js'
import { hash } from '../identity.js'

const evidence=()=>'0x'+randomBytes(32).toString('hex')
const suite=(title,fn,native=false)=>test(title,{
  skip:!database || (native && !process.env.WILDBOUND_STATION_HATCH),
  timeout:15000,
},async ()=>{
  const f=await fixture()
  try {
    const payer=await f.player(),token=await f.session(payer),campaign=await f.home(payer)
    const terms={network:'devnet',context:randomUUID(),channel:randomUUID(),recipient:'merchant',issuer:'receiver',
      payer:'payer',wallet:'wallet',shannons:'100000000',state:'2',previous:evidence()}
    await f.provision(payer,terms,'5000000000')
    const input=await f.materials(payer,campaign,terms.context,terms.shannons)
    const reserve=()=>f.api.reserve(token,input)
    const advance=async (id,seconds)=>f.pool.query(`UPDATE wb_station_order SET
      created=clock_timestamp()-$2::float8*interval '1 second',approved=CASE WHEN approved IS NOT NULL THEN
      clock_timestamp()-($2::float8-1)*interval '1 second' END WHERE id=$1`,[id,seconds])
    const quote=async ()=>{
      const {id,terms:order}=await reserve()
      const local_record={terms:digest(order),invoice:evidence(),payment_hash:evidence(),
        cursor:{source_id:randomUUID(),revision:'5',outbox_id:randomUUID()},event:evidence(),status:'paid'}
      const proof={order,local_record,transition:'ordinary',signed_recovery:evidence()}
      assert.equal(await f.worker.bind(id,local_record),'quoted')
      return {id,proof,record:local_record}
    }
    const pending=async ()=>{
      const q=await quote()
      assert.equal((await f.api.approve(token,q.id,q.record.invoice)).phase,'pending')
      return q
    }
    const totals=()=>one(f.pool,`SELECT incoming,earned,reversed,outstanding FROM wb_station_reconciliation`)
    await fn({...f,payer,token,campaign,terms,input,reserve,advance,quote,pending,totals})
  } finally {await f.close()}
})

suite('consent, ownership, membership, watcher and invoice retries',async f=>{
  const {api,worker,pool,token,input}=f
  for(const patch of [{shannons:1e8},{shannons:'1'},{dayRevision:'2'},{mist:input.day},{pods:1},
    {day:randomUUID()},{stockRevision:'2'}])await assert.rejects(api.reserve(token,{...input,...patch}))
  const away=await f.home(f.payer,'visitor')
  await assert.rejects(api.reserve(token,{...input,campaign:away}))
  await pool.query("UPDATE wb_station_channel SET ready_until=now()")
  await assert.rejects(f.reserve())
  await pool.query("UPDATE wb_station_channel SET ready_until=now()+interval '1 minute',disputed=true")
  await assert.rejects(f.reserve())
  await pool.query('UPDATE wb_station_channel SET disputed=false,available=0')
  await assert.rejects(f.reserve())
  await pool.query('UPDATE wb_station_channel SET available=price')
  const other=await f.session(f.payer)
  const [a,b]=await Promise.all([f.reserve(),api.reserve(other,input)])
  assert.equal(a.id,b.id)
  assert.equal(a.phase,'creating')
  await assert.rejects(api.reserve(other,{...input,shannons:'2'}))
  await assert.rejects(api.status(await f.session(await f.player()),a.id))
  await pool.query('UPDATE wb_session SET revoked_at=now() WHERE digest=$1',[hash(other)])
  await assert.rejects(api.reserve(other,input))
  const stable=await f.game.stable({},token)
  assert(stable.companions.every(c=>c.purpose==='reserved' && c.generation==='2'))
  await assert.rejects(f.game.move({asset:input.day,expected:'2',destination:f.campaign,ticket:randomUUID()},token))
  assert.equal(await worker.ambiguous(a.id),'unresolved')
  const {record}=await f.quote()
  assert.equal(await worker.bind(a.id,record),'quoted')
  await assert.rejects(worker.bind(a.id,{...record,invoice:evidence()}))
  await assert.rejects(api.approve(token,a.id,evidence()))
  assert.equal((await api.status(token,a.id)).status,'held')
  assert.equal(await worker.definitive(a.id,'cancelled'),'released')
  assert.equal(await worker.definitive(a.id,'cancelled'),'released')
  assert.deepEqual(await one(pool,'SELECT pods,held,revision FROM wb_station_stock WHERE campaign=$1',[f.campaign]),
    {pods:6,held:0,revision:'3'})
})

suite('different requests cannot bypass either pending limit with another login or settlement',async f=>{
  const {api,terms,payer,campaign,pool}=f
  const alt=await f.materials(payer,await f.home(payer,'resident'),terms.context,terms.shannons)
  const other=await f.session(payer)
  const race=await Promise.allSettled([f.reserve(),api.reserve(other,alt)])
  assert.equal(race.filter(r=>r.status==='fulfilled').length,1)
  assert.equal(race.find(r=>r.status==='rejected').reason.constraint,'wb_station_one_payer')
  const {campaign:occupied}=await one(pool,'SELECT campaign FROM wb_station_order')
  const neighbor=await f.player()
  await pool.query("INSERT INTO wb_member(campaign,player,seat,role) VALUES($1,$2,2,'resident')",[occupied,neighbor])
  const ctx=randomUUID()
  await f.provision(neighbor,{...terms,context:ctx},'5000000000')
  const theirs=await f.materials(neighbor,occupied,ctx,terms.shannons)
  await assert.rejects(api.reserve(await f.session(neighbor),{...theirs,stockRevision:'2'}),
    {constraint:'wb_station_one_home'})
  const {n}=await one(pool,'SELECT count(*)::int n FROM wb_assignment WHERE reservation IS NOT NULL')
  assert.equal(n,2)
})

suite('repeated abandonment is rate limited across sessions',async f=>{
  for(let i=0;i<3;i++) {
    const {id}=await f.api.reserve(await f.session(f.payer),{...f.input,request:randomUUID(),
      dayRevision:String(i*2+1),mistRevision:String(i*2+1),stockRevision:String(i*2+1)})
    await f.worker.definitive(id,'failed')
  }
  await assert.rejects(f.api.reserve(f.token,{...f.input,dayRevision:'7',mistRevision:'7',stockRevision:'7'}))
})

suite('quote clock never resets and ambiguous issuance stays quarantined',async f=>{
  const {id,record}=await f.quote()
  await f.advance(id,181)
  assert.equal((await f.reserve()).approve_seconds,0)
  await assert.rejects(f.api.approve(f.token,id,record.invoice))
  await f.worker.sweep()
  assert.equal((await f.reserve()).status,'released')
  const input={...f.input,dayRevision:'3',mistRevision:'3',stockRevision:'3',request:randomUUID()}
  await assert.rejects(f.api.reserve(f.token,input))
  await f.worker.definitive(id,'failed')
  const b=await f.api.reserve(f.token,input)
  await f.worker.ambiguous(b.id)
  await f.advance(b.id,181)
  assert.equal(await f.worker.expire(b.id),'unresolved')
  await f.advance(b.id,301)
  assert.equal(await f.worker.expire(b.id),'released')
  assert.equal(await f.worker.bind(b.id,{terms:digest(b.terms),invoice:evidence(),payment_hash:evidence()}),'released')
})
suite('a local paid event never grants, signed ordinary credit and delivery replay once',async f=>{
  const {id,record,proof}=await f.pending()
  const {worker:w,pool}=f
  await Promise.all([w.observe(id,record),w.observe(id,record)])
  await assert.rejects(w.observe(id,{...record,event:evidence()}))
  assert.equal((await w.cursor(record.cursor.source_id)).revision,'5')
  assert.equal(await w.deliver(id,'1'),'pending')
  await assert.rejects(w.credit(id,{...proof,transition:'conditional'}))
  await assert.rejects(w.credit(id,{...proof,signed_recovery:undefined}))
  await assert.rejects(w.credit(id,{...proof,signed_recovery:proof.order.previous}))
  for(const field of Object.keys(proof.order))await assert.rejects(
    w.credit(id,{...proof,order:{...proof.order,[field]:'wrong'}}))
  await assert.rejects(w.credit(id,{...proof,local_record:{...record,invoice:randomUUID()}}))
  await f.advance(id,181)
  assert.equal(await w.expire(id),'pending')
  await pool.query('UPDATE wb_station_channel SET disputed=true')
  await pool.query('UPDATE wb_session SET revoked_at=now()')
  await Promise.all([w.credit(id,proof),w.credit(id,proof)])
  await assert.rejects(w.credit(id,{...proof,signed_recovery:evidence()}))
  assert.deepEqual(await f.totals(),{incoming:'100000000',earned:'0',reversed:'0',outstanding:'100000000'})
  await Promise.all([w.deliver(id,'1'),w.deliver(id,'1'),w.expire(id)])
  const again=await f.api.status(await f.session(f.payer),id)
  assert.equal(again.phase,'delivered')
  assert.equal(again.version,'2')
  assert.equal(await w.credit(id,proof),'delivered')
  await assert.rejects(w.refund(id,randomUUID()))
  await assert.rejects(w.definitive(id,'failed'))
  assert.deepEqual(await one(pool,'SELECT pods,held FROM wb_station_stock'),{pods:4,held:0})
  assert.deepEqual(await one(pool,'SELECT available,state_number FROM wb_station_channel'),
    {available:'4900000000',state_number:'2'})
  assert.equal((await f.totals()).earned,'100000000')
})

suite('late credit leaves a moved parent untouched and a linked refund open until confirmed',async f=>{
  const {id,proof}=await f.pending()
  const {worker:w,pool,input}=f
  await w.ambiguous(id)
  await f.advance(id,301)
  await w.sweep()
  assert.equal((await f.reserve()).phase,'released')
  const move=await f.game.move({asset:input.day,expected:'3',destination:f.campaign,ticket:randomUUID()},f.token)
  assert.equal(move.status,'transit')
  assert.equal(await w.credit(id,proof),'obligation')
  assert.equal(await w.deliver(id,'1'),'obligation')
  const {purpose}=await one(pool,'SELECT purpose FROM wb_assignment WHERE asset=$1',[input.day])
  assert.equal(purpose,'travel')
  assert.deepEqual(await one(pool,'SELECT pods,held FROM wb_station_stock'),{pods:6,held:0})
  const approval=randomUUID()
  const reverse={approval,original:proof.signed_recovery,receipt:evidence(),asset:'ckb',shannons:input.shannons,
    context:input.context,from:proof.order.recipient,to:proof.order.payer}
  await assert.rejects(w.confirm(id,reverse))
  assert.equal(await w.refund(id,approval),'refunding')
  await assert.rejects(w.refund(id,randomUUID()))
  for(const field of Object.keys(reverse))await assert.rejects(w.confirm(id,{...reverse,[field]:'wrong'}))
  assert.equal((await f.totals()).outstanding,input.shannons)
  await Promise.all([w.confirm(id,reverse),w.confirm(id,reverse)])
  await assert.rejects(w.confirm(id,{...reverse,receipt:evidence()}))
  assert.equal(await w.credit(id,proof),'refunded')
  assert.equal(await w.deliver(id,'1'),'refunded')
  assert.deepEqual(await f.totals(),{incoming:input.shannons,earned:'0',reversed:input.shannons,outstanding:'0'})
})

suite('deadline crossed behind a stock lock and concurrent expiry cannot consume',async f=>{
  const {id,proof}=await f.pending()
  await f.worker.credit(id,proof)
  const blocker=await f.pool.connect()
  try {
    await blocker.query('BEGIN')
    await blocker.query('SELECT * FROM wb_station_stock FOR UPDATE')
    await f.advance(id,299.6)
    const attempt=f.worker.deliver(id,'1')
    await blocker.query('SELECT pg_sleep(0.5)')
    const expiry=f.worker.expire(id)
    await blocker.query('COMMIT')
    assert.deepEqual(await Promise.all([attempt,expiry]),['obligation','obligation'])
  } finally {blocker.release(true)}
  assert.equal((await f.reserve()).reason,'late')
  assert.deepEqual(await one(f.pool,'SELECT pods,held FROM wb_station_stock'),{pods:6,held:0})
})

suite('stale reservation version cannot consume even before release',async f=>{
  const {id,proof}=await f.pending()
  await f.worker.credit(id,proof)
  await f.pool.query('UPDATE wb_station_hold SET version=version+1')
  assert.equal(await f.worker.deliver(id,'1'),'obligation')
  assert.equal((await f.reserve()).reason,'stale')
  assert.equal((await f.totals()).outstanding,f.input.shannons)
})

suite('an unfinishable job needs its own compensation record',async f=>{
  const {id,proof}=await f.pending()
  const w=f.worker
  await w.credit(id,proof)
  await w.deliver(id,'1')
  assert.equal(await w.failJob(id,'incubator lost'),'obligation')
  assert.equal(await w.refund(id,'separate approval'),'refunding')
  assert.equal((await one(f.pool,'SELECT failed_job FROM wb_station_refund')).failed_job,id)
  assert.equal((await f.totals()).earned,'0')
  assert.equal(await w.deliver(id,'1'),'refunding')
  assert((await f.game.stable({},f.token)).companions.every(c=>c.purpose==='stable'))
})
suite('leased notifications retry after abandonment and reject stale acknowledgements',async f=>{
  const {id}=await f.reserve()
  const take=()=>claim(f.pool,['invoice'])
  const claims=(await Promise.all([take(),take()])).filter(Boolean)
  assert.equal(claims.length,1)
  await f.pool.query('UPDATE wb_station_outbox SET until_at=now()')
  const retry=await take()
  assert.equal(retry.id,id)
  assert.equal(await ack(f.pool,claims[0]),false)
  assert.equal(await ack(f.pool,retry),true)
  assert.equal(await take(),undefined)
})

suite('listen rescans at startup and after connection loss and polls a missed wakeup',async f=>{
  const {pool}=f
  const {id}=await f.reserve()
  const stop=new AbortController()
  const seen=[]
  const task=listen(pool,{invoice:()=>seen.push('scan'),quoted:()=>seen.push('wake'),
    retry:()=>seen.push('retry'),pending:()=>seen.push('reconnected')},stop.signal)
  async function waitFor(action) {
    for(let i=0;i<180 && !seen.includes(action);i++)await delay(25)
    assert(seen.includes(action),action)
  }
  try {
    await waitFor('scan')
    await f.quote()
    await waitFor('wake')
    const row=await one(pool,`SELECT pid FROM pg_stat_activity WHERE datname=current_database()
      AND query='LISTEN wb_station_wake' AND pid<>pg_backend_pid()
      AND application_name=$1`,[f.schema])
    await pool.query('SELECT pg_terminate_backend($1)',[row.pid])
    await pool.query("INSERT INTO wb_station_outbox(id,action) VALUES($1,'pending')",[id])
    await waitFor('reconnected')
    await pool.query("INSERT INTO wb_station_outbox(id,action,until_at) VALUES($1,'retry',now()+interval '0.3 seconds')",[id])
    await waitFor('retry')
    assert.deepEqual(seen,['scan','wake','reconnected','retry'])
  } finally {stop.abort();await task}
})

suite('the native nursery creates a single portable birth and releases both parents once',async f=>{
  const {id,proof}=await f.pending()
  await f.worker.credit(id,proof)
  await f.worker.deliver(id,'1')
  const env={...process.env,WILDBOUND_STATION_SCHEMA:f.schema}
  const hatch=async ()=>(await promisify(execFile)(env.WILDBOUND_STATION_HATCH,[id],{env})).stdout.trim()
  await assert.rejects(hatch(),/job not due/)
  await f.pool.query("UPDATE wb_station_job SET started=started-interval '91s',finish=finish-interval '91s'")
  const [child,retry]=await Promise.all([hatch(),hatch()])
  assert.equal(child,retry)
  await assert.rejects(f.worker.failJob(id,'already born'))
  const {companions}=await f.game.stable({},f.token)
  assert.equal(companions.length,3)
  assert(companions.every(c=>c.purpose==='stable'))
  const {lineage,state}=await one(f.pool,"SELECT lineage,state FROM wb_origin JOIN wb_assignment USING(asset) WHERE kind='young'")
  assert.deepEqual(state.Young.birth,lineage)
  assert.equal(lineage.owner,f.payer)
  assert.deepEqual(lineage.egg.parents,[f.input.day,f.input.mist])
  assert.deepEqual(lineage.rhythm,[0,1])
  const moved=await f.game.move({asset:child,ticket:randomUUID(),destination:f.campaign,expected:'1'},f.token)
  assert.equal(moved.status,'transit')
  assert.equal(await hatch(),child)
},true)
