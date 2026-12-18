// Run on the operator host with the issuer's PostgreSQL search path.
// Commands are local JSON lines. There is no network listener.
import { isAbsolute } from 'node:path'
import { createInterface } from 'node:readline'
import { setTimeout as wait } from 'node:timers/promises'
import pg from 'pg'
import { check } from '../identity.js'
import { devnet } from './devnet.js'
import { operate } from './operator.js'
import { registry } from './registry.js'
import { scan } from './worker.js'

const {WILDBOUND_SIGNIN_ORIGIN:issuer,WILDBOUND_FREEPORT_GENESIS:genesis,
  WILDBOUND_FREEPORT_RPC:url,JOYID_NETWORK,REPLAY}=process.env
check(JOYID_NETWORK==='testnet' && new URL(issuer).origin===issuer && issuer.startsWith('https://') &&
  /^0x[0-9a-f]{64}$/.test(genesis) && isAbsolute(REPLAY))
const node=devnet(url)
const pool=new pg.Pool({max:4,statement_timeout:10000,connectionTimeoutMillis:4000})
const ledger=registry(pool,issuer)
const emit=data=>process.stdout.write(JSON.stringify(data)+'\n')
const single=process.argv[2]==='--request'
check(process.argv.length===(single?3:2))
const input=createInterface({input:process.stdin,terminal:false})
let stop=false
const finish=()=>{stop=true;input.close()}
process.once('SIGINT',finish)
process.once('SIGTERM',finish)
pool.on('error',()=>emit({status:'connection-lost'}))

async function commands(){
  for await(const line of input){
    try {
      check(line.length<=131072)
      const result=await operate(pool,ledger,node,genesis,JSON.parse(line))
      emit({result})
    }catch{
      emit({error:'Request rejected'})
      if(single)process.exitCode=1
    }
    if(single)break
  }
}

async function watch(){
  const last=new Map()
  const report=event=>{
    const key=event.asset??'node'
    const value=JSON.stringify(event)
    // A different worker may have confirmed and then quarantined this
    // transaction between scans. Never suppress a fresh state change.
    if(['submitted','confirmed','reconciled','quarantined'].includes(event.status)){
      last.delete(key)
      emit(event)
    }else if(last.get(key)!==value){
      last.set(key,value)
      emit(event)
    }
  }
  while(!stop){
    try {
      await scan(pool,ledger,node,genesis,report)
      last.delete('node')
    }catch{report({status:'unavailable'})}
    if(!stop)await wait(350)
  }
}

try {
  await pool.query('SELECT txid FROM wb_pair_step LIMIT 0')
  if(!single)emit({status:'ready'})
  await Promise.all([commands(),single?null:watch()])
} finally {
  finish()
  await pool.end()
}
