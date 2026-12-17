import { test } from 'node:test'
import assert from 'node:assert/strict'
import { generateKeyPairSync, randomBytes, randomUUID, sign } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import pg from 'pg'
import { getJoyIDLockScript } from '@joyid/ckb'
import { scriptToAddress } from '@nervosnetwork/ckb-sdk-utils'
import { secret, hash, nameKey, lockIdentity, checkProof } from './identity.js'
import { discardExpired, service } from './service.js'

const issuer='https://signin.example.test'
const callback='http://127.0.0.1:49363/joyid/callback'
const makeAccount=()=>scriptToAddress({...getJoyIDLockScript(false),args:'0x0001'+randomBytes(20).toString('hex')},false)
function device(){
  const {publicKey,privateKey}=generateKeyPairSync('ec',{namedCurve:'prime256v1'})
  const pubkey=publicKey.export({format:'der',type:'spki'}).subarray(-64).toString('hex')
  return {pubkey,proof(challenge){
    const auth=Buffer.concat([hash('joyid.dev'),Buffer.from([5,0,0,0,1])])
    const client=Buffer.from(JSON.stringify({type:'webauthn.get',origin:'https://testnet.joyid.dev',
      challenge:Buffer.from(challenge).toString('base64url')}))
    return {challenge,alg:-7,keyType:'main_key',pubkey,message:Buffer.concat([auth,client]).toString('base64url'),
      signature:sign('sha256',Buffer.concat([auth,hash(client)]),privateKey).toString('base64url')}
  }}
}

test('names reserve generated labels and fold Unicode independently of display spelling',()=>{
  assert.equal(nameKey('Straße'),nameKey('ＳＴＲＡＳＳＥ'))
  for(const name of ['Keeper-001','ＡＤＭＩＮ','a\u200Db','ab\u200B','xy','a b','k\u00ADw','\u3164xx']) {
    assert.throws(()=>nameKey(name))
  }
})
test('ES256 via JoyID SDK plus independent membership and network checks',async()=>{
  const key=device(), address=makeAccount(), challenge=secret()
  const request={network:'testnet',address,challenge}
  const binding=async(_,a,k)=>a===address && key.pubkey===k
  const proof=key.proof(challenge)
  assert.deepEqual(await checkProof(request,proof,binding),lockIdentity(address,'testnet'))
  await assert.rejects(checkProof(request,device().proof(challenge),binding))
  await assert.rejects(checkProof(request,{...proof,signature:device().proof(challenge).signature},binding))
  await assert.rejects(checkProof(request,{...proof,keyType:'main_session_key'},binding))
  await assert.rejects(checkProof({...request,network:'mainnet'},proof,binding))
  await assert.rejects(checkProof({...request,challenge:secret()},proof,binding))
})

test('PostgreSQL sign-in, identity races, PKCE and ticket lifecycle',async t=>{
  const db=process.env.WILDBOUND_TEST_DB
  assert.match(db||'',/^wildbound_test[_a-z0-9]*$/,'set WILDBOUND_TEST_DB to a disposable test database')
  const pool=new pg.Pool({database:db})
  t.after(()=>pool.end())
  await pool.query(await readFile(new URL('schema.sql',import.meta.url),'utf8'))
  const a=makeAccount(), b=makeAccount(), key1=device(), key2=device(), other=device()
  const membership=new Map([[a,new Set([key1.pubkey,key2.pubkey])],[b,new Set([other.pubkey])]])
  const api=service(pool,issuer,'testnet',async (network,addr,key)=>network==='testnet' && membership.get(addr)?.has(key))
  const wrongIssuer=service(pool,'https://other.example.test','testnet')
  const wrongNetwork=service(pool,issuer,'mainnet')
  async function begin(address=a,key=key1){
    const verifier=secret(), state=secret(),pkce=hash(verifier).toString('base64url')
    const {request}=await api.start({state,callback,pkce})
    const {challenge}=await api.challenge({address,request})
    return {request,proof:key.proof(challenge),state,verifier}
  }
  async function login(login){
    const result=await api.verify(login)
    assert.equal(result.state,login.state)
    const exchange={code:result.code,callback,verifier:login.verifier}
    await assert.rejects(api.exchange({...exchange,verifier:secret()}))
    const player=await api.exchange(exchange)
    await assert.rejects(api.exchange(exchange))
    return player
  }
  await assert.rejects(api.start({state:secret(),pkce:secret(),callback:'http://127.0.0.1:12345/other'}))
  const first=await begin(), second=await begin(a,key2)
  const [one,two]=await Promise.all([login(first),login(second)])
  assert.equal(one.player,two.player)
  assert.match(one.name,/^Keeper-/)
  assert.ok(one.unnamed)
  await assert.rejects(wrongNetwork.revoke({},one.session))
  await assert.rejects(wrongIssuer.profile({},one.session))
  await assert.rejects(api.verify(first))
  const expired=await begin()
  await pool.query("UPDATE wb_request SET expires=now()-interval '1s' WHERE id=$1",[expired.request])
  await assert.rejects(api.verify(expired))
  const three=await login(await begin(b,other))
  assert.notEqual(one.player,three.player)
  await t.test('two residents share a wake and tickets follow current membership and instance',async t=>{
    async function joiner(){
      const address=makeAccount()
      membership.set(address,new Set([key1.pubkey]))
      return login(await begin(address,key1))
    }
    const resident=await joiner(), visitor=await joiner(), spare=await joiner()
    const {campaign}=await api.home({},one.session)
    assert.equal((await api.home({},two.session)).campaign,campaign)
    const set=(p,role,s=one.session)=>api.member({campaign,player:p.player,role},s)
    const wake=p=>api.wake({campaign},p.session)
    await assert.rejects(wake(three))
    await assert.rejects(set(one,'resident'))
    await assert.rejects(set(three,'resident',three.session))
    await set(three,'resident')
    await set(resident,'resident')
    await set(visitor,'visitor')
    await assert.rejects(set(spare,'resident'))
    await assert.rejects(wake(visitor))
    const [a,b]=await Promise.all([wake(three),wake(resident)])
    assert.deepEqual(a,b)
    assert.equal(a.epoch,'1')
    assert.equal(a.phase,'pending')
    const grant=(p,scope=a)=>api.ticket(scope,p.session)
    await assert.rejects(grant(one))
    const update=sql=>pool.query('UPDATE wb_home SET '+sql+' WHERE campaign=$1',[campaign])
    await update("phase='ready'")
    await assert.rejects(grant(visitor))
    await assert.rejects(grant(one,{...a,server:randomUUID()}))
    const live=await grant(resident)
    assert.equal((await api.admit(a,live.ticket)).player,resident.player)
    await assert.rejects(api.admit(a,live.ticket))
    await update("phase='active'")
    const guest=await grant(visitor)
    await set(visitor,'remove')
    await assert.rejects(api.admit(a,guest.ticket))
    await set(spare,'visitor')
    assert.equal((await api.home({},one.session)).members.length,3)
    const old=await grant(three)
    await update("lease_until=clock_timestamp()-interval '1 second'")
    await assert.rejects(api.admit(a,old.ticket))
    const fresh=await wake(resident)
    assert.equal(fresh.epoch,'2')
    assert.notEqual(fresh.server,a.server)
    await update("phase='ready'")
    await assert.rejects(api.admit(fresh,old.ticket))
    await assert.rejects(grant(three,a))
    await assert.rejects(wrongNetwork.wake({campaign},one.session))
    await assert.rejects(wrongIssuer.wake({campaign},three.session))
    await update("phase='idle',lease_until=NULL,instance=NULL")
    let asset
    await t.test('exclusive assignment, recall after expulsion and cancellation',async()=>{
      const {stableTest}=await import('./stable.test.js')
      asset=await stableTest(pool,api,campaign,resident,one,visitor)
    })
    if(process.env.WILDBOUND_TEST_NATIVE==='1'){
      const {nativeHome}=await import('./native-home.js')
      await nativeHome(pool,api,campaign,resident,spare,asset)
    }
  })
  const name='Yarrow'+randomBytes(5).toString('hex')
  const names=await Promise.allSettled([api.name({name},one.session),api.name({name:name.toUpperCase()},three.session)])
  assert.equal(names.filter(r=>r.status==='fulfilled').length,1)
  const winner=names[0].status==='fulfilled'?one:three
  const loser=winner===one?three:one
  // A lookup preserves the bound spelling, discloses only public profile
  // fields and is never a substitute for admission.
  const match=await api.search({name:'Ｙ'+name.slice(1).toLowerCase()},loser.session)
  assert.deepEqual(match,{name:winner===one?name:name.toUpperCase(),player:winner.player,unnamed:false})
  await assert.rejects(api.search({name}))
  await assert.rejects(api.search({name:loser.name},winner.session))
  await assert.rejects(api.search({name:name.slice(0,-1)},winner.session))
  await assert.rejects(wrongNetwork.search({name},winner.session))
  await assert.rejects(wrongIssuer.search({name},winner.session))
  assert.equal((await api.profile({},loser.session)).unnamed,true)
  await api.name({name:name+'2'},loser.session)
  const again=await login(await begin(a,key2))
  assert.equal(again.player,one.player)
  assert.ok(!again.unnamed)
  await t.test('solo startup and in-process join consume different tickets for the same player',async()=>{
    const slot=player=>'orun-solo-'+hash(Buffer.from(player.replaceAll('-',''),'hex')).toString('hex').slice(0,48)
    assert.equal(slot(one.player),slot(again.player))
    assert.notEqual(slot(one.player),slot(three.player))
    const campaign=slot(one.player)
    const open={server:randomUUID(),campaign}
    const join={server:randomUUID(),campaign}
    const start=await api.ticket(open,two.session)
    assert.equal((await api.admit(open,start.ticket)).player,one.player)
    await assert.rejects(api.admit(open,start.ticket))
    const next=await api.ticket(join,two.session)
    assert.notEqual(start.ticket,next.ticket)
    await assert.rejects(api.admit(open,next.ticket))
    assert.equal((await api.admit(join,next.ticket)).player,again.player)
    const pending=await api.ticket(join,two.session)
    await api.revoke({},two.session)
    await assert.rejects(api.admit(join,pending.ticket))
    await assert.rejects(api.ticket(open,two.session))
  })
  const scope={server:randomUUID(),campaign:'orchard'}
  const timedOut=await api.ticket(scope,again.session)
  await pool.query("UPDATE wb_ticket SET expires=now()-interval '1s' WHERE digest=$1",[hash(timedOut.ticket)])
  await assert.rejects(api.admit(scope,timedOut.ticket))
  await assert.rejects(api.ticket(scope,'OrunHost'))
  await assert.rejects(api.admit(scope,'singleplayer'))
  const {ticket}=await api.ticket(scope,again.session)
  await assert.rejects(api.admit({...scope,server:randomUUID()},ticket))
  await assert.rejects(api.admit({...scope,campaign:'other'},ticket))
  const attempts=await Promise.allSettled([api.admit(scope,ticket),api.admit(scope,ticket)])
  assert.equal(attempts.filter(r=>r.status==='fulfilled').length,1)
  assert.equal(attempts.find(r=>r.status==='fulfilled').value.player,one.player)
  const beforeRevoke=await api.ticket(scope,again.session)
  await api.revoke({},again.session)
  await assert.rejects(api.search({name},again.session))
  await assert.rejects(api.admit(scope,beforeRevoke.ticket))
  await assert.rejects(api.ticket(scope,again.session))
  const fresh=makeAccount()
  membership.set(fresh,new Set([other.pubkey]))
  const pending=await begin(fresh,other)
  const verification=await Promise.allSettled([api.verify(pending),api.verify(pending)])
  assert.equal(verification.filter(r=>r.status==='fulfilled').length,1)
  const grant=verification.find(r=>r.status==='fulfilled').value
  const label=name+'3'
  await assert.rejects(wrongIssuer.choose({name:label},grant.naming))
  await assert.rejects(wrongNetwork.choose({name:label},grant.naming))
  await assert.rejects(api.choose({name},grant.naming))
  assert.equal((await api.choose({name:label},grant.naming)).player,grant.player)
  await assert.rejects(api.choose({name:label+'4'},grant.naming))
  const named=await api.exchange({code:grant.code,verifier:pending.verifier,callback})
  assert.equal(named.name,label)
  assert.equal(named.player,grant.player)
  await pool.query("UPDATE wb_session SET expires=now()-interval '1s' WHERE digest=$1",[hash(named.session)])
  await assert.rejects(api.ticket(scope,named.session))
  await assert.rejects(api.search({name},named.session))
  const denied=await begin()
  membership.get(a).delete(key1.pubkey)
  await assert.rejects(api.verify(denied))
  const live=await begin(a,key2)
  const code=await api.verify(live)
  await pool.query("UPDATE wb_request SET expires=now()-interval '1s' WHERE id IN ($1,$2)",[denied.request,live.request])
  await discardExpired(pool)
  assert.equal((await pool.query('SELECT id FROM wb_request WHERE id=$1',[denied.request])).rowCount,0)
  const recovered=await api.exchange({code:code.code,verifier:live.verifier,callback})
  assert.equal(recovered.player,one.player)
  await discardExpired(pool)
  assert.equal((await pool.query('SELECT id FROM wb_request WHERE id=$1',[live.request])).rowCount,0)
  assert.equal((await api.profile({},recovered.session)).player,one.player)
})
