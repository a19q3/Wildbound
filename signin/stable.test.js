// The Rust tests issue the capture through gameplay. Start the service
// tests with a deposited animal and never give the API a mint operation.
import assert from 'node:assert/strict'
import { randomUUID } from 'node:crypto'

export async function deposit(pool,player,campaign){
  const asset=randomUUID()
  const ancestry=JSON.stringify({rhythm:[0,0]})
  const state={Day:{trained:true,deliveries:4,spills:1}}
  await pool.query(`INSERT INTO wb_origin(asset,kind,species,issuer,event,rules,lineage,commitment)
    VALUES($1,'day','wildbound:dewgullet',$2,$3,1,$4::text::jsonb,sha256(convert_to($4,'UTF8')))`,
    [asset,campaign,'capture:'+asset,ancestry])
  await pool.query(`INSERT INTO wb_assignment(asset,principal,purpose,generation,revision,receipt,state)
    VALUES($1,$2,'stable',1,1,'deposit',$3)`,[asset,player.player,state])
  return asset
}

export async function stableTest(pool,api,campaign,owner,admin,removed){
  const asset=await deposit(pool,owner,campaign)
  const {session}=owner
  const request={ticket:randomUUID(),asset,expected:'1',destination:campaign}
  const list=async()=> (await api.stable({},session)).companions.find(c=>c.asset===asset)
  assert.equal((await list()).purpose,'stable')
  assert.equal((await api.stable({},admin.session)).companions.length,0)
  await assert.rejects(api.move(request,admin.session))
  await assert.rejects(api.move({...request,expected:'2'},session))
  const inaccessible=(await api.home({},removed.session)).campaign
  await assert.rejects(api.move({...request,destination:inaccessible},session))
  const [a,b]=await Promise.all([api.move(request,session),api.move(request,session)])
  assert.deepEqual(a,b)
  assert.equal(a.status,'transit')
  await assert.rejects(api.move({...request,destination:null},session))
  await assert.rejects(api.cancel(request,admin.session))
  await assert.rejects(api.move({...request,ticket:randomUUID(),expected:'2'},session))
  assert.equal((await api.cancel(request,session)).status,'stable')
  assert.equal((await api.cancel(request,session)).status,'stable')
  assert.equal((await api.move(request,session)).status,'stable')
  assert.equal((await list()).generation,'3')
  assert.equal((await list()).purpose,'stable')
  // A ledge runner uses the same owner controls as a nursery companion.
  // Keep synthetic capture identities in the API-only source world.
  // The native destination verifies every local founder against its terrain.
  const runner=randomUUID()
  const lineage=JSON.stringify({slot:5,south:false})
  await pool.query(`INSERT INTO wb_origin(asset,kind,species,issuer,event,rules,lineage,commitment)
    VALUES($1,'ledge','wildbound:dewgullet',$2,$3,1,$4::text::jsonb,sha256(convert_to($4,'UTF8')))`,
    [runner,inaccessible,'capture:'+runner,lineage])
  await pool.query(`INSERT INTO wb_assignment(asset,principal,purpose,generation,revision,receipt,state)
    VALUES($1,$2,'stable',1,1,'deposit',$3)`,[runner,owner.player,
    {Ledge:{origin:5,south:false,drops:2,full:false}}])
  const dispatch={ticket:randomUUID(),asset:runner,expected:'1',destination:campaign}
  await assert.rejects(api.move(dispatch,admin.session))
  assert.equal((await api.move(dispatch,session)).status,'transit')
  assert.equal((await api.cancel(dispatch,session)).status,'stable')
  const wing=randomUUID()
  const first=JSON.stringify({first:'Honey'})
  await pool.query(`INSERT INTO wb_origin(asset,kind,species,issuer,event,rules,lineage,commitment)
    VALUES($1,'wing','wildbound:pleatwing',$2,$3,1,$4::text::jsonb,sha256(convert_to($4,'UTF8')))`,
    [wing,inaccessible,'capture:'+wing,first])
  const cargo={Wing:{first:'Honey',trips:2,pollen:'Marsh'}}
  await pool.query(`INSERT INTO wb_assignment(asset,principal,purpose,generation,revision,receipt,state)
    VALUES($1,$2,'stable',1,1,'deposit',$3)`,[wing,owner.player,cargo])
  const flight={ticket:randomUUID(),asset:wing,expected:'1',destination:campaign}
  await assert.rejects(api.move(flight,admin.session))
  assert.equal((await api.move(flight,session)).status,'transit')
  assert.equal((await api.cancel(flight,session)).status,'stable')
  assert.deepEqual((await pool.query('SELECT state FROM wb_assignment WHERE asset=$1',[wing])).rows[0].state,cargo)
  const smith=randomUUID()
  const tools={Temper:{forged:4}}
  await pool.query(`INSERT INTO wb_origin(asset,kind,species,issuer,event,rules,lineage,commitment)
    VALUES($1,'temper','wildbound:tempertoe',$2,$3,1,'{}',sha256(convert_to('{}','UTF8')))`,
    [smith,inaccessible,'capture:'+smith])
  await pool.query(`INSERT INTO wb_assignment(asset,principal,purpose,generation,revision,receipt,state)
    VALUES($1,$2,'stable',1,1,'deposit',$3)`,[smith,owner.player,tools])
  const trip={ticket:randomUUID(),asset:smith,expected:'1',destination:campaign}
  await assert.rejects(api.move(trip,admin.session))
  assert.equal((await api.move(trip,session)).status,'transit')
  assert.equal((await api.cancel(trip,session)).status,'stable')
  assert.deepEqual((await pool.query('SELECT state FROM wb_assignment WHERE asset=$1',[smith])).rows[0].state,tools)
  // A removed visitor can recall from a closed world without being able
  // to start a game there. The host cannot cancel that recall.
  const guest=await deposit(pool,removed,campaign)
  await pool.query(`UPDATE wb_assignment SET purpose='incubation',world=$2,epoch=1 WHERE asset=$1`,[guest,campaign])
  const recall={ticket:randomUUID(),asset:guest,expected:'1',destination:null}
  await assert.rejects(api.move(recall,removed.session))
  await pool.query("UPDATE wb_assignment SET purpose='work' WHERE asset=$1",[guest])
  const race=await Promise.allSettled([api.move(recall,removed.session),
    api.move({...recall,ticket:randomUUID()},removed.session)])
  const accepted=race.filter(r=>r.status==='fulfilled')
  assert.equal(accepted.length,1)
  const queued=accepted[0].value
  assert.equal(queued.status,'queued')
  await assert.rejects(api.cancel(queued,admin.session))
  assert.equal((await api.cancel(queued,removed.session)).status,'cancelled')
  await pool.query("UPDATE wb_assignment SET purpose='stable',world=NULL,epoch=NULL WHERE asset=$1",[guest])
  return asset
}
