// One operator slot. The native process owns lease renewal, gameplay and
// final drain. A dead dispatcher can never extend a reservation or grace.
import { spawn } from 'node:child_process'
import { isAbsolute } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'
import pg from 'pg'

const {WILDBOUND_HOME_DATABASE:database,WILDBOUND_HOME_ROOT:root}=process.env
if(!database?.startsWith('postgresql://')||!isAbsolute(root??''))throw Error('Set the home PostgreSQL URI and absolute home root')
const once=process.argv.includes('--once')
const pool=new pg.Pool({connectionString:database,max:1,connectionTimeoutMillis:4000,statement_timeout:4000})
const play=fileURLToPath(new URL('../wildbound/play',import.meta.url))
let stopping=false, child
for(const signal of ['SIGINT','SIGTERM']){
  process.on(signal,()=>{
    stopping=true
    child?.kill('SIGTERM')
  })
}
async function dispatch(){
  const {rows:[job]}=await pool.query(`WITH next AS (
      SELECT campaign FROM wb_home WHERE phase='pending' AND NOT dispatched
        AND lease_until>clock_timestamp() AND ($1::text IS NULL OR campaign=$1)
        ORDER BY lease_until,campaign LIMIT 1 FOR UPDATE SKIP LOCKED)
    UPDATE wb_home h SET dispatched=true FROM next WHERE h.campaign=next.campaign
    RETURNING h.campaign,h.instance,h.generation`,[process.env.WILDBOUND_HOME_SLOT||null])
  if(!job||stopping)return false
  console.log('Starting home',job.campaign,'generation',job.generation)
  const status=await new Promise((resolve,reject)=>{
    child=spawn(play,['serve-home'],{
      stdio:'inherit',env:{...process.env,ORUN_CAMPAIGN:job.campaign,WILDBOUND_HOME_INSTANCE:job.instance}
    })
    child.once('error',reject)
    child.once('exit',resolve)
  })
  child=null
  if(status!==0&&!stopping)throw Error('Native home stopped unexpectedly')
  return true
}
try {
  do {
    try {
      if(!await dispatch()&&!once)await delay(1000)
    } catch {
      console.error('Home dispatch unavailable. Unclaimed work keeps its original deadline.')
      if(once)process.exitCode=1
      else await delay(2000)
    }
  } while(!once&&!stopping)
} finally { await pool.end() }
