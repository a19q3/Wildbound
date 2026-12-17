// One foreground slot plus a short-lived ledger worker. Both take the same
// exclusive home lease. Only the foreground slot opens a game listener.
import { spawn } from 'node:child_process'
import { isAbsolute } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'
import pg from 'pg'

const {WILDBOUND_HOME_DATABASE:database,WILDBOUND_HOME_ROOT:root}=process.env
if(!database?.startsWith('postgresql://')||!isAbsolute(root??''))throw Error('Set the home PostgreSQL URI and absolute home root')
const once=process.argv.includes('--once')
const pool=new pg.Pool({connectionString:database,max:2,connectionTimeoutMillis:4000,statement_timeout:4000})
const play=fileURLToPath(new URL('../wildbound/play',import.meta.url))
let stopping=false
const children=new Set()
for(const signal of ['SIGINT','SIGTERM']){
  process.on(signal,()=>{
    stopping=true
    for(const child of children)child.kill('SIGTERM')
  })
}

const foreground=`WITH next AS (
    SELECT campaign FROM wb_home WHERE phase='pending' AND NOT dispatched
      AND lease_until>clock_timestamp() AND ($1::text IS NULL OR campaign=$1)
      ORDER BY lease_until,campaign LIMIT 1 FOR UPDATE SKIP LOCKED)
  UPDATE wb_home h SET dispatched=true FROM next WHERE h.campaign=next.campaign
  RETURNING h.campaign,h.instance,h.generation`
const maintenance=`WITH next AS (
    SELECT h.campaign FROM wb_home h JOIN wb_transfer t ON
      ((t.status='queued' AND t.source=h.campaign) OR
       (t.status='transit' AND t.destination=h.campaign))
    WHERE (phase='idle' OR lease_until<=clock_timestamp())
      AND ($1::text IS NULL OR h.campaign=$1)
    ORDER BY t.requested_at,t.ticket LIMIT 1 FOR UPDATE OF h SKIP LOCKED)
  UPDATE wb_home h SET phase='pending',dispatched=true,settling=true,
    generation=generation+1,instance=gen_random_uuid(),join_until=NULL,
    lease_until=clock_timestamp()+interval '2 minutes'
  FROM next WHERE h.campaign=next.campaign
  RETURNING h.campaign,h.instance,h.generation`

async function dispatch(settle){
  const {rows:[job]}=await pool.query(settle?maintenance:foreground,[process.env.WILDBOUND_HOME_SLOT||null])
  if(!job||stopping)return false
  console.log(settle?'Settling home':'Starting home',job.campaign,'generation',job.generation)
  const child=spawn(play,[settle?'settle-home':'serve-home'],{
    stdio:'inherit',env:{...process.env,ORUN_CAMPAIGN:job.campaign,WILDBOUND_HOME_INSTANCE:job.instance}
  })
  children.add(child)
  try{
    const status=await new Promise((resolve,reject)=>{
      child.once('error',reject)
      child.once('exit',resolve)
    })
    if(status!==0&&!stopping)throw Error('Native home stopped unexpectedly')
  }finally{ children.delete(child) }
  return true
}
async function run(settle){
  do {
    try {
      if(!await dispatch(settle)){
        if(once)await dispatch(true)
        else await delay(1000)
      }
    } catch {
      console.error('Home dispatch unavailable. Unclaimed work keeps its original deadline.')
      if(once)process.exitCode=1
      else await delay(2000)
    }
  } while(!once&&!stopping)
}
try {
  await Promise.all(once?[run(false)]:[run(false),run(true)])
} finally { await pool.end() }
