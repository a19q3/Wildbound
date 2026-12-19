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

async function nativeSlot() {
  const {PGHOST:host,PGPORT:port,WILDBOUND_TEST_DB:db}=process.env
  assert.match(db,/^wildbound_test[_a-z0-9]*$/)
  assert(isAbsolute(host))
  const root=await mkdtemp(join(tmpdir(),'wildbound-home-'))
  const database='postgresql:///'+db+'?host='+encodeURIComponent(host)+'&port='+(port||5432)
  const run=world=>spawn(process.execPath,[fileURLToPath(new URL('worker.js',import.meta.url)),'--once'],{
    env:{...process.env,WILDBOUND_HOME_SLOT:world,WILDBOUND_HOME_ROOT:root,
      WILDBOUND_HOME_DATABASE:database,WILDBOUND_SIGNIN_ORIGIN:'https://signin.example.test'},
    stdio:['ignore','inherit','inherit']
  })
  return {run,root}
}

// Boot empty, then enroll a crowd against the same running listener.
export async function nativeWorld(pool,campaign,api,players) {
  const {run,root}=await nativeSlot()
  const proc=run(campaign)
  const exited=new Promise(resolve=>proc.once('exit',resolve))
  const clock=async()=>(await pool.query(`SELECT h.instance,h.generation,r.last_tick
    FROM wb_home h JOIN orun_rooms r USING(campaign)
    WHERE h.campaign=$1 AND h.phase='active' AND r.state='active'
      AND h.instance::text=r.publisher AND h.generation=r.epoch AND h.join_until IS NULL
      AND NOT EXISTS(SELECT FROM wb_world_resident WHERE campaign=$1)`,[campaign])).rows[0]
  try {
    let first
    for(let n=0;n<600&&proc.exitCode===null;n++){
      const current=await clock()
      if(current){
        first??=current
        assert.equal(current.instance,first.instance)
        if(BigInt(current.last_tick)>BigInt(first.last_tick)){
          console.log('Listed native world advanced before its first resident')
          await admitWaves(pool,api,campaign,first,players)
          return
        }
      }
      await wait(150)
    }
    assert.fail('Empty world did not advance')
  } finally {
    if(proc.exitCode===null)proc.kill('SIGTERM')
    await exited
    await rm(root,{recursive:true,force:true})
  }
}

async function admitWaves(pool,api,campaign,first,players){
  assert.equal(new Set(players.map(p=>p.player)).size,128)
  const enter=p=>api.enter({campaign},p.session)
  let count=0
  for(const size of [32,64,128]){
    const wave=players.slice(count,size)
    const start=Date.now()
    const initial=await Promise.all(wave.map(enter))
    for(const job of initial){
      assert.equal(job.server,first.instance)
      assert.equal(job.phase,'starting')
    }
    if(count)assert.equal((await enter(players[0])).phase,'active')
    // Poll the service once per wave until the native listener has
    // installed the last registration, then exercise every ticket.
    for(let n=0;n<80;n++){
      const {rows:[h]}=await pool.query(
        'SELECT resident_seq,resident_ready FROM wb_home WHERE campaign=$1',[campaign])
      assert.equal(Number(h.resident_seq),size)
      if(h.resident_ready===h.resident_seq)break
      await wait(100)
    }
    await Promise.all(wave.map(async player=>{
      const job=await enter(player)
      assert.equal(job.phase,'active')
      assert.equal(job.server,first.instance)
      const {ticket}=await api.ticket(job,player.session)
      const who=await api.admit(job,ticket)
      assert.equal(who.player,player.player)
      assert.equal(who.generation,first.generation)
    }))
    count=size
    console.log('Listed residents',count,'new tickets',wave.length,'elapsed_ms',Date.now()-start)
  }
}

export async function nativeHome(pool,api,campaign,resident,observer,asset) {
  const job=await api.wake({campaign},resident.session)
  const {run,root}=await nativeSlot()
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
