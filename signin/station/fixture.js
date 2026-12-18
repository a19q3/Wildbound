// Synthetic identities and materials exist only inside a fresh test schema.
import pg from 'pg'
import { randomUUID } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { check, hash, secret } from '../identity.js'
import { service } from '../service.js'
import { orders, one } from './orders.js'
import { receiver } from './receiver.js'

const issuer='https://station.invalid'
export const database=process.env.WILDBOUND_TEST_DB
export async function fixture() {
  check(/^wildbound_test_[a-z0-9_]+$/.test(database))
  const schema='station_'+randomUUID().replaceAll('-','')
  const pool=new pg.Pool({database,application_name:schema,options:'-c search_path='+schema})
  const close=async ()=>{
    try {await pool.query('DROP SCHEMA IF EXISTS '+schema+' CASCADE')}
    finally {await pool.end()}
  }
  try {
    await pool.query('CREATE SCHEMA '+schema)
    for(const file of ['../schema.sql','schema.sql'])await pool.query(await readFile(new URL(file,import.meta.url),'utf8'))
  } catch(error) {await close();throw error}

  async function session(payer) {
    const bearer=secret()
    await pool.query(`INSERT INTO wb_session(digest,player,issuer,audience,expires)
      VALUES($1,$2,$3,'wildbound.desktop',now()+interval '1 hour')`,[hash(bearer),payer,issuer])
    return bearer
  }
  async function player() {
    const {id}=await one(pool,"INSERT INTO wb_player(network,account_lock) VALUES('testnet',$1) RETURNING id",[hash(secret())])
    return id
  }
  async function home(payer,member='administrator') {
    const admin=member==='administrator'?payer:await player()
    const {campaign}=await one(pool,'INSERT INTO wb_home(administrator) VALUES($1) RETURNING campaign',[admin])
    if(admin!==payer)await pool.query('INSERT INTO wb_member(campaign,player,seat,role) VALUES($1,$2,1,$3)',[campaign,payer,member])
    await pool.query('INSERT INTO wb_station_stock(campaign,pods) VALUES($1,6)',[campaign])
    return campaign
  }
  async function provision(payer,terms,available) {
    await pool.query(`INSERT INTO wb_station_channel(context,channel,genesis,payer,recipient,issuer,wallet,
      peer,price,available,state_number,previous,ready_until)
      VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,clock_timestamp()+interval '1 minute')
      ON CONFLICT(context) DO UPDATE SET price=excluded.price,ready_until=excluded.ready_until
      WHERE wb_station_channel.payer=excluded.payer`,
      [terms.context,terms.channel,terms.network,payer,terms.recipient,terms.issuer,terms.wallet,terms.payer,
        terms.shannons,available,String(BigInt(terms.state)-1n),terms.previous])
  }
  async function materials(payer,campaign,context,shannons) {
    const day=randomUUID(),mist=randomUUID()
    for(const [asset,kind,species,lineage,state] of [
      [day,'day','wildbound:dewgullet',{rhythm:[0,0]},{Day:{trained:true,deliveries:4,spills:1}}],
      [mist,'mist','wildbound:veilmist',{rhythm:[1,1]},'Mist'],
    ]) {
      await pool.query(`INSERT INTO wb_origin(asset,kind,species,issuer,event,rules,lineage,commitment)
        VALUES($1,$2,$3,$4,$5,1,$6,$7)`,[asset,kind,species,campaign,asset,lineage,hash(JSON.stringify(lineage))])
      await pool.query(`INSERT INTO wb_assignment(asset,principal,purpose,generation,revision,receipt,state)
        VALUES($1,$2,'stable',1,1,$3,$4)`,[asset,payer,asset,JSON.stringify(state)])
    }
    return {request:randomUUID(),campaign,context,day,mist,dayRevision:'1',mistRevision:'1',stockRevision:'1',pods:2,shannons}
  }
  return {schema,pool,close,session,player,home,provision,materials,
    api:orders(pool,issuer),worker:receiver(pool),game:service(pool,issuer,'testnet')}
}
