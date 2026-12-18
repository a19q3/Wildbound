// No production schema, chain, account or wallet participates in this run.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { mkdirSync, readFileSync } from 'node:fs'
import pg from 'pg'

const {WILDBOUND_TEST_DB:database,PGHOST:host,PGPORT:port,PAIR_SERVER}=process.env
assert.match(database,/^wildbound_test_[a-z0-9_]+$/)
assert.match(host,/^(?:\/[a-zA-Z0-9_./-]+|localhost|127\.0\.0\.1|::1)$/)
assert.match(port,/^[0-9]+$/)
const schema='pair_'+randomUUID().replaceAll('-','')
const pool=new pg.Pool({database,options:'-c search_path='+schema})
const user=process.env.PGUSER||process.env.USER
assert.match(user,/^[a-zA-Z0-9_-]+$/)
const sale=process.env.WILDBOUND_PAIR_SALE
assert([undefined,'cooperate','final'].includes(sale))
const profile=process.env.WILDBOUND_PAIR_JOYID==='1'?'growth-joyid':'growth'
const suffix=process.env.WILDBOUND_PAIR_RESALE==='1'?'-resale':''
const frames=process.cwd()+'/target/orun-evidence/spore/'+(sale?profile+'-'+sale+suffix+'-frames':'frames')
mkdirSync(frames,{recursive:true})
const env={...process.env,WILDBOUND_PAIR_SCHEMA:schema,WILDBOUND_PAIR_FRAMES:frames,
  ORUN_TEST_DATABASE:`host=${host} port=${port} user=${user} dbname=${database} options=-csearch_path=${schema}`}
try {
  await pool.query('CREATE SCHEMA '+schema)
  execFileSync(PAIR_SERVER,['--ignored','--exact','orun::crossing::home::stable::spore::registry_round_trip',
    '--nocapture'],{stdio:'inherit',env:{...env,WILDBOUND_PAIR_PHASE:'hatch'}})
  for(const file of ['schema.sql','consent.sql','freeport.sql','wallet.sql'])await pool.query(readFileSync(new URL(file,import.meta.url),'utf8'))
  execFileSync('./wildbound/spore/run',[sale?'--growth':'--devnet'],{stdio:'inherit',env})
} finally {
  try {await pool.query('DROP SCHEMA IF EXISTS '+schema+' CASCADE')}
  finally {await pool.end()}
}
