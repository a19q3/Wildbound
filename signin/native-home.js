// Optional native run of the generated-account test. Start an actual
// server, verify the reserved audience and let an empty listener drain.
import assert from 'node:assert/strict'
import { randomUUID } from 'node:crypto'
import { deposit } from './stable.test.js'
import { spawn } from 'node:child_process'
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, isAbsolute } from 'node:path'
import { fileURLToPath } from 'node:url'
import { setTimeout as wait } from 'node:timers/promises'

export async function nativeHome(pool,api,campaign,resident,observer,asset) {
  const {PGHOST:host,PGPORT:port,WILDBOUND_TEST_DB:db}=process.env
  assert.match(db,/^wildbound_test[_a-z0-9]*$/)
  assert(isAbsolute(host))
  const root=await mkdtemp(join(tmpdir(),'wildbound-home-'))
  const database='postgresql:///'+db+'?host='+encodeURIComponent(host)+'&port='+(port||5432)
  const job=await api.wake({campaign},resident.session)
  const run=world=>spawn(process.execPath,[fileURLToPath(new URL('worker.js',import.meta.url)),'--once'],{
    env:{...process.env,WILDBOUND_HOME_SLOT:world,WILDBOUND_HOME_ROOT:root,
      WILDBOUND_HOME_DATABASE:database,WILDBOUND_SIGNIN_ORIGIN:'https://signin.example.test'},
    stdio:['ignore','inherit','inherit']
  })
  const proc=run(campaign)
  const exited=new Promise(resolve=>proc.once('exit',resolve))
  const phase=async()=>(await pool.query('SELECT phase FROM wb_home WHERE campaign=$1',[campaign])).rows[0].phase
  try{
    for(let n=0;n<600&&proc.exitCode===null&&await phase()!=='ready';n++)await wait(150)
    assert.equal(await phase(),'ready')
    const join=await api.ticket(job,resident.session)
    const who=await api.admit(job,join.ticket)
    assert.equal(who.player,resident.player)
    assert.equal(who.generation,job.epoch)
    await assert.rejects(api.ticket(job,observer.session))
    const {rows:[room]}=await pool.query('SELECT state,epoch,publisher,official FROM orun_rooms WHERE campaign=$1',[campaign])
    assert.deepEqual(room,{state:'suspended',epoch:job.epoch,publisher:job.server,official:true})
    await pool.query("UPDATE wb_home SET join_until=now()-interval '1 second' WHERE campaign=$1",[campaign])
    const timer=new AbortController()
    try {
      assert.equal(await Promise.race([exited,wait(30000,'timeout',{signal:timer.signal})]),0)
    } finally {timer.abort()}
    assert.equal(await phase(),'idle')
    const settle=async world=>{
      const worker=run(world)
      assert.equal(await new Promise(resolve=>worker.once('exit',resolve)),0)
      assert.equal((await pool.query("SELECT phase FROM wb_home WHERE campaign=$1",[world])).rows[0].phase,'idle')
    }
    const {session}=resident
    const list=async id=>(await api.stable({},session)).companions.find(c=>c.asset===id)
    const move=async(id,destination)=>api.move({asset:id,destination,ticket:randomUUID(),
      expected:(await list(id)).generation},session)
    const clocks=async()=>(await pool.query('SELECT state,last_tick,pulse_ms FROM orun_rooms WHERE campaign=$1',[campaign])).rows[0]
    const before=await clocks()
    const inbound=await move(asset,campaign)
    await settle(campaign)
    assert.equal((await list(asset)).world,campaign)
    assert.equal((await api.cancel(inbound,session)).status,'delivered')
    const second=await deposit(pool,resident,campaign)
    await move(second,campaign)
    await settle(campaign)
    assert.equal((await list(second)).purpose,'stable')
    assert.equal((await list(second)).reason,'no_slot')
    const other=(await api.home({},session)).campaign
    const transfer=await move(asset,other)
    assert.equal(transfer.status,'queued')
    await settle(campaign)
    assert.equal((await list(asset)).status,'transit')
    assert.deepEqual(await clocks(),before)
    await settle(other)
    assert.equal((await list(asset)).world,other)
    assert.equal((await api.cancel(transfer,session)).status,'delivered')
    const recall=await move(asset,null)
    await settle(other)
    assert.equal((await list(asset)).purpose,'stable')
    assert.equal((await api.move(recall,session)).status,'stable')
    console.log('Native sleeping transfer, occupied slot, recall and clock preservation passed')
  } finally {
    if(proc.exitCode===null)proc.kill('SIGTERM')
    await exited
    await rm(root,{recursive:true,force:true})
  }
}
