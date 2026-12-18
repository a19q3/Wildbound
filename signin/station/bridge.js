// Private stdio child of the development chain verifier. No network listener.
// The report is output only. Never import an earlier run as proof.
import assert from 'node:assert/strict'
import { createInterface } from 'node:readline'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { setTimeout as delay } from 'node:timers/promises'
import { fixture } from './fixture.js'
import { claim, ack, listen } from './outbox.js'
import { digest, one } from './orders.js'

const f=await fixture()
const {pool,api,worker}=f
const stop=new AbortController()
const tasks=new Map()
const errors=[]
const delivery=listen(pool,{credited:id=>worker.deliver(id,'1')},stop.signal,e=>errors.push(e))

async function run() {
  const payer=await f.player()
  const bearer=await f.session(payer)
  const input=createInterface({input:process.stdin})
  for await(const line of input) {
    const {cmd,terms,binding,proof,available}=JSON.parse(line)
    if(errors.length)throw errors[0]
    let result
    if(cmd==='reserve') {
      await f.provision(payer,terms,available)
      const campaign=await f.home(payer,'resident')
      const materials=await f.materials(payer,campaign,terms.context,terms.shannons)
      const order=await api.reserve(bearer,materials)
      assert.deepEqual(order.terms,{...terms,order:order.id,consent:digest(materials)})
      const request=await claim(pool,['invoice'])
      assert.equal(request.id,order.id)
      tasks.set(order.id,request)
      result=order.terms
    } else if(cmd==='local') {
      const id=terms.order
      assert.equal(await worker.bind(id,binding),'quoted')
      assert(await ack(pool,tasks.get(id)))
      const quoted=await api.status(bearer,id)
      assert(quoted.approve_seconds>0)
      await api.approve(bearer,id,binding.invoice)
      assert.equal(await worker.observe(id,binding),'pending')
      const cursor=await worker.cursor(binding.cursor.source_id)
      assert.equal(cursor.cursor_id,binding.cursor.outbox_id)
      assert.equal((await api.status(bearer,id)).finish,null)
      result={local_jobs:0,approval_seconds:quoted.approve_seconds}
    } else if(cmd==='verified') {
      const id=proof.order.order
      await worker.credit(id,proof)
      // Drop the original session. Replay after commit and read the same
      // order from a fresh session, measuring receiver-to-visible latency.
      await worker.credit(id,proof)
      const reconnect=await f.session(payer)
      let status
      for(let i=0;i<200;i++) {
        status=await api.status(reconnect,id)
        if(status.phase==='delivered')break
        await delay(25)
      }
      assert.equal(status.phase,'delivered')
      const row=await one(pool,`SELECT round(extract(epoch FROM clock_timestamp()-received)*1000,3) ms
        FROM wb_station_credit WHERE id=$1`,[id])
      assert.equal((await worker.deliver(id,'1')),'delivered')
      assert.equal((await api.status(reconnect,id)).finish.getTime(),status.finish.getTime())
      result={id,finish:status.finish,schedule_ms:status.schedule_ms,visible_ms:row.ms}
    } else if(cmd==='hatch') {
      const jobs=[]
      for(const id of tasks.keys()) {
        const {seconds}=await one(pool,`SELECT greatest(0,ceil(extract(epoch FROM finish-clock_timestamp())))::int
          AS seconds FROM wb_station_job WHERE id=$1`,[id])
        assert(seconds<=90)
        if(seconds)await delay(seconds*1000)
        const env={...process.env,WILDBOUND_STATION_SCHEMA:f.schema}
        const hatch=async ()=>(await promisify(execFile)(env.WILDBOUND_STATION_HATCH,[id],{env})).stdout.trim()
        const [child,replayed]=await Promise.all([hatch(),hatch()])
        assert.equal(child,replayed)
        assert.equal((await api.status(bearer,id)).child,child)
        jobs.push({id,child})
      }
      const {rows:daily}=await pool.query(`SELECT day::text,context,asset,incoming,earned,reversed,outstanding
        FROM wb_station_reconciliation ORDER BY day,context`)
      assert.equal(jobs.length,4)
      assert.equal(new Set(jobs.map(j=>j.child)).size,4)
      assert.equal(daily.reduce((sum,r)=>sum+BigInt(r.earned),0n),600000000n)
      assert(daily.every(r=>r.incoming===r.earned && r.outstanding==='0' && r.reversed==='0'))
      result={jobs,daily}
    } else throw new Error('unknown station command')
    console.log(JSON.stringify(result))
  }
}
try {await run()}
finally {
  stop.abort()
  await delivery
  await f.close()
}
