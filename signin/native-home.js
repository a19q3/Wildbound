// Optional native run of the generated-account test. Start an actual
// server, verify the reserved audience and let an empty listener drain.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, isAbsolute } from 'node:path'
import { fileURLToPath } from 'node:url'
import { setTimeout as wait } from 'node:timers/promises'

export async function nativeHome(pool,api,campaign,resident,observer) {
  const {PGHOST:host,PGPORT:port,WILDBOUND_TEST_DB:db}=process.env
  assert.match(db,/^wildbound_test[_a-z0-9]*$/)
  assert(isAbsolute(host))
  const root=await mkdtemp(join(tmpdir(),'wildbound-home-'))
  const database='postgresql:///'+db+'?host='+encodeURIComponent(host)+'&port='+(port||5432)
  const job=await api.wake({campaign},resident.session)
  const proc=spawn(process.execPath,[fileURLToPath(new URL('worker.js',import.meta.url)),'--once'],{
    env:{...process.env,WILDBOUND_HOME_SLOT:campaign,WILDBOUND_HOME_ROOT:root,
      WILDBOUND_HOME_DATABASE:database,WILDBOUND_SIGNIN_ORIGIN:'https://signin.example.test'},
    stdio:['ignore','inherit','inherit']
  })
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
  } finally {
    if(proc.exitCode===null)proc.kill('SIGTERM')
    await exited
    await rm(root,{recursive:true,force:true})
  }
}
