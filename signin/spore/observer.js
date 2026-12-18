// Test-only bridge. Every call runs in a fresh process. The local chain
// driver supplies observations after checking them against its private node.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import pg from 'pg'
import { consent } from './consent.js'
import { device, makeAccount } from '../device-fixture.js'
import { hash, lockIdentity, secret } from '../identity.js'
import { service } from '../service.js'
import { registry } from './registry.js'
import { passkey, signGroups } from './passkey-fixture.js'
import { freeport } from './freeport.js'
import { exerciseBook } from './freeport-fixture.js'
import { selectCells } from './coin-fixture.js'
import { reviewChannel } from './channel-fixture.js'
import { checkJournal, withJournal } from './journal-fixture.js'
import { growthSteps } from './growth.js'
import { record } from './custody.js'
import { completedShift } from './work.js'
import { current } from './custody.js'
import { atomic } from '../service.js'
import { verifyStep } from './worker.js'
import { identity, steps } from './pair.js'

// JoyID SDK 1.1.4 prints its witness template during challenge creation.
// This fixture writes only the final JSON to stdout.
console.log=()=>{}
const {WILDBOUND_TEST_DB:database,WILDBOUND_PAIR_SCHEMA:schema}=process.env
assert.match(database,/^wildbound_test_[a-z0-9_]+$/)
assert.match(schema,/^pair_[a-f0-9]{32}$/)
const pool=new pg.Pool({database,options:'-c search_path='+schema})
const issuer='https://pair.invalid'
const native=process.env.WILDBOUND_PAIR_JOYID==='1'
const cycle=Number(process.env.WILDBOUND_PAIR_CYCLE??0)
const shifts=Number(process.env.WILDBOUND_RESALE_SHIFTS??2)
assert([1,2,3,4].includes(shifts))
const resaleStamina=[0,67,74,77,77][shifts]
assert([0,1].includes(cycle))
const signer=i=>cycle?1-i:i
const keys=native?[signer(0),signer(1),2].map(passkey):[device(),device(),device()]
const addresses=[]
const membership=async(network,address,key)=>network==='testnet' &&
  keys[addresses.indexOf(address)]?.pubkey===key
const game=service(pool,issuer,'testnet',membership)
const ledger=registry(pool,issuer)
const wallet=consent(pool,issuer,membership,ledger.channel.deposit)
const read=async(sql,args=[])=>{
  const r=await pool.query(sql,args)
  assert.equal(r.rows.length,1)
  return r.rows[0]
}

const signTerms=(participant,message)=>JSON.parse(execFileSync(process.env.REPLAY,['--chain'],
  {input:JSON.stringify({op:'approve',message,participant:signer(participant)}),encoding:'utf8'}))

async function run({op,network,step,tx,body,receipt,funding,buyer,match}) {
  const {asset,issuer:source,administrator,lineage,home}=await read(`SELECT o.*,buyer.administrator,
    buyer.campaign AS home FROM wb_origin o JOIN wb_home h ON h.campaign=o.issuer
    JOIN wb_home buyer ON buyer.campaign<>o.issuer WHERE o.kind='young'`)
  assert.notEqual(source,home)
  const paid=!!process.env.WILDBOUND_PAIR_SALE
  const destination=['purchase','sale','rest'].includes(step)!==Boolean(cycle)?home:source
  const seq=(paid?growthSteps:steps).indexOf(step)
  const owner=seq>=(paid?2:3)?1:0
  const {asleep}=await read("SELECT count(*)::int AS asleep FROM wb_home WHERE phase='idle' AND instance IS NULL")
  assert.equal(asleep,2)
  const players=cycle?[administrator,lineage.owner]:[lineage.owner,administrator]
  if(op==='freeport' || op==='replicas'){
    const id=(cycle && native || op==='replicas')?(await read("SELECT id FROM wb_player WHERE account_lock=$1",
      [lockIdentity(keys[2].address,'testnet')])).id:randomUUID()
    if(op==='freeport' && (!cycle || !native))await pool.query("INSERT INTO wb_player(id,network,account_lock) VALUES($1,'testnet',uuid_send($1))",[id])
    players.push(id)
  }
  // These generated identities replace the native test UUID placeholders
  // once, inside this random schema. Use the ordinary PKCE flow thereafter.
  if(op==='work' || op==='shift'){
    return atomic(pool,async db=>{
      const p=await current(db,asset)
      assert(!p.quarantined && p.cycle===cycle)
      if(op==='shift')return (await completedShift(db,p)).digest
      assert(p.head===1 && p.reservation===p.nonce && !p.agreement)
      return p.work.digests
    })
  }
  const sessions=[]
  const loginProofs=[]
  const noLogin=paid && ['settle','pending','confirm','summary'].includes(op)
  for(const [i,player] of players.entries()){
    if(noLogin)break
    const address=keys[i].address??makeAccount(hash('wildbound.dev.account:'+player).subarray(0,20))
    addresses.push(address)
    await pool.query(`UPDATE wb_player SET account_lock=$2 WHERE id=$1 AND account_lock=uuid_send(id)`,
      [player,lockIdentity(address,'testnet')])
    const verifier=secret(),callback='http://127.0.0.1:47253/joyid/callback'
    const {request}=await game.start({state:secret(),callback,pkce:hash(verifier).toString('base64url')})
    const {challenge}=await game.challenge({address,request})
    const proof=keys[i].proof(challenge)
    loginProofs.push(proof)
    const {code}=await game.verify({request,proof})
    const result=await game.exchange({code,verifier,callback})
    assert.equal(result.player,player)
    sessions.push(result.session)
  }
  if(op==='replicas'){
    assert(native && paid && step==='sale')
    const copies=[]
    for(const i of [0,1]){
      await withJournal({issuer,database,schema,actions:true},async post=>{
        const fetch=(session,id)=>post('channelarchive',session,{id})
        await assert.rejects(fetch(sessions[2],body.id))
        await assert.rejects(fetch(sessions[i],randomUUID()))
        const copy=await fetch(sessions[i],body.id)
        assert.equal('0x'+hash(copy.message).toString('hex'),body.digest)
        copies[signer(i)]=copy
        if(cycle){
          const first=await read("SELECT id FROM wb_listing WHERE asset=$1 AND status='sold'",[asset])
          assert.notEqual((await fetch(sessions[i],first.id)).message,copy.message)
        }
      })
    }
    return copies
  }
  const item=async i=>(await game.stable({},sessions[i])).companions.find(a=>a.asset===asset)
  const request=expected=>({asset,expected,destination,ticket:randomUUID()})
  const snapshot=()=>read('SELECT * FROM wb_assignment WHERE asset=$1',[asset])
  const binding=()=>read('SELECT * FROM wb_pair WHERE asset=$1',[asset])
  const market=freeport(pool,issuer)
  const review=(phase,reference,terms)=>reviewChannel({issuer,database,schema,phase,reference,terms,
    asset,addresses,sessions,keys,wallet,signer,signTerms,loginProofs,cycle,ledger,read})
  if(op==='freeport'){
    assert.equal((await binding()).players.length,cycle?2:1)
    if(cycle){
      const first=(await binding()).agreement.order
      assert.equal((await market.read(sessions[0],{id:first.id}))[0].status,'sold')
      const resale={op:'list',asset,id:randomUUID(),version:0,expires:Date.now()+10000}
      for(const field of ['spore','rna','checkpoint']){
        await assert.rejects(market.request(sessions[0],resale,{...receipt,[field]:'0x'}))
      }
    }
    const seller=(await binding()).wallets[cycle]
    const run=post=>exerciseBook({pool,issuer,asset,seller,buyer,receipt,sessions,keys,addresses,wallet,
      signTerms,item,game,request,post})
    return native?withJournal({issuer,database,schema,actions:true},run):run()
  }
  const choose=close=>selectCells({issuer,database,schema,sessions,players,cycle,read},body,close)
  if(op==='beforePin' || op==='pin' && !native){
    await assert.rejects(ledger.quote(asset,step,body,funding))
    await assert.rejects(ledger.pin(asset,'wrong',receipt,body,funding))
    await assert.rejects(ledger.pin(asset,match,{...receipt,genesis:'foreign'},body,funding))
    const different=structuredClone(body)
    different.outputs[0].capacity='0x1'
    await assert.rejects(ledger.pin(asset,match,receipt,different,funding))
    if(cycle){
      const old=await read('SELECT body FROM wb_pair_step WHERE asset=$1 AND seq=0',[asset])
      const reset=structuredClone(body)
      reset.outputs_data[2]=old.body.outputs_data[1]
      await assert.rejects(ledger.pin(asset,match,receipt,reset,funding))
      const stale=structuredClone(body)
      stale.inputs[3].previous_output={tx_hash:receipt.spore,index:'0x3'}
      await assert.rejects(ledger.pin(asset,match,receipt,stale,funding.with(3,funding[2])))
    }
    if(op==='beforePin')return choose(false)
  }
  if(op==='pin'){
    const txid=native?tx:await ledger.pin(asset,match,receipt,body,funding)
    await assert.rejects(ledger.pin(asset,match,receipt,body,funding))
    await assert.rejects(ledger.resume(asset,'wrong'))
    assert.deepEqual(await registry(pool,issuer).resume(asset,match),body)
    const {id,version}=await read("SELECT * FROM wb_listing WHERE status='settling'")
    await assert.rejects(market.request(sessions[0],{op:'cancel',id,asset,version},receipt))
    assert.equal((await market.read(sessions[1],{id}))[0].status,'settling')
    const page=await market.journal({view:'mine'},sessions[1])
    assert.equal(page.orders.find(o=>o.id===id).status,'settling')
    assert.deepEqual((await binding()).players,players)
    return txid
  }
  if(op==='reserve'){
    const parties=paid?sessions.slice(0,1):sessions
    assert.equal(Boolean(network.contracts.joyid),native)
    const {generation}=await item(0)
    await assert.rejects(ledger.reserve(asset,generation,paid?[sessions[1]]:sessions.toReversed(),network))
    if(native){
      const wrong=structuredClone(network)
      wrong.contracts.joyid[0].args=keys[1].args
      await assert.rejects(ledger.reserve(asset,generation,parties,wrong))
    }
    await ledger.reserve(asset,generation,parties,network)
    await assert.rejects(ledger.cancel(asset,sessions[1]))
    await ledger.cancel(asset,sessions[0])
    const start=async()=>ledger.reserve(asset,(await item(0)).generation,parties,network)
    const race=await Promise.allSettled([start(),start()])
    const winners=race.filter(r=>r.status==='fulfilled')
    if(!winners.length)throw race[0].reason
    assert.equal(winners.length,1)
    assert.equal((await item(0)).purpose,'reserved')
    return winners[0].value
  }
  if(op==='birth')return (await binding()).birth
  if(op==='settle'){
    assert(paid && step==='sale' && !sessions.length)
    const invalid=structuredClone(body)
    invalid.outputs[0].capacity='0x'+(BigInt(body.outputs[0].capacity)-1n).toString(16)
    invalid.outputs[1].capacity='0x'+(BigInt(body.outputs[1].capacity)+1n).toString(16)
    await assert.rejects(ledger.settle(asset,invalid,funding))
    await assert.rejects(ledger.settle(asset,{...body,witnesses:[]},funding))
    const stale=structuredClone(body)
    stale.outputs_data[3]=(await read('SELECT body FROM wb_pair_step WHERE asset=$1 AND seq=1 AND cycle=$2',[asset,cycle])).body.outputs_data[2]
    await assert.rejects(ledger.settle(asset,stale,funding))
    if(!native)assert.equal(await ledger.settle(asset,body,funding),tx)
    else assert.equal((await read('SELECT txid FROM wb_pair_step WHERE asset=$1 AND cycle=$2 AND seq=2',[asset,cycle])).txid,tx)
    await assert.rejects(ledger.settle(asset,body,funding))
    return tx
  }
  assert(seq>=0)
  if(op==='wallet'){
    assert(native && paid && [0,1,2,3].includes(seq))
    if(seq===2){
      const id=await choose(true)
      await review('fee',id)
      const step=await read('SELECT txid,body FROM wb_pair_step WHERE asset=$1 AND seq=2 AND cycle=$2',[asset,cycle])
      assert.equal(step.txid,id)
      return {id,witnesses:step.body.witnesses}
    }
    if(seq===1){
      const {funding:id}=await read("SELECT funding FROM wb_listing WHERE status='settling'")
      await assert.rejects(ledger.spend(asset,step,body,funding,sessions[0]))
      await review('deposit',id)
      return registry(pool,issuer).channel.assembled(asset,id)
    }
    const parties=seq===3?[1]:seq===0?[0]:[0,1]
    const requests=[]
    const spend=i=>ledger.spend(asset,step,body,funding,sessions[i])
    const assemble=ids=>ledger.assemble(asset,step,body,funding,sessions,ids)
    if(parties.length===1)await assert.rejects(spend(1-parties[0]))
    for(const i of parties){
      const {request}=await spend(i)
      const address=addresses[i]
      await assert.rejects(wallet.review({request,address:addresses[1-i]}))
      const {challenge,packet}=await wallet.review({request,address})
      assert(challenge.includes('authorises spending test cells') && challenge.includes(asset))
      const {tx,witnessIndexes}=packet
      const first=witnessIndexes[0]
      const signatures=await signGroups(tx,signer(i)===0?[witnessIndexes]:[[],witnessIndexes])
      const witness=signatures[first]
      await assert.rejects(wallet.approve({request,address,proof:keys[i].proof(challenge)}))
      await assert.rejects(wallet.approve({request,address,witness:witness.slice(0,-2)}))
      const other=await signGroups(tx,signer(i)===1?[witnessIndexes]:[[],witnessIndexes])
      await assert.rejects(wallet.approve({request,address,witness:other[first]}))
      if(seq===3){
        const wrong=structuredClone(tx)
        wrong.witnesses[first]='0x'
        const signed=await signGroups(wrong,cycle?[witnessIndexes]:[[],witnessIndexes])
        await assert.rejects(wallet.approve({request,address,witness:signed[first]}))
      }
      const response={request,address,witness}
      await wallet.approve(response)
      await assert.rejects(wallet.approve(response))
      requests.push(request)
    }
    if(parties.length>1)await assert.rejects(assemble(requests.toReversed()))
    await assert.rejects(assemble([...requests.slice(0,-1),secret()]))
    const signed=await assemble(requests)
    await assert.rejects(assemble(requests))
    return signed
  }
  if(op==='prepare'){
    const message=await ledger.quote(asset,step,body,funding)
    if(native && step!=='sale'){
      const bad=structuredClone(body)
      const i=step==='rest'?0:step==='fund'?1:0
      const witness=Buffer.from(bad.witnesses[i].slice(2),'hex')
      witness[85]^=1
      bad.witnesses[i]='0x'+witness.toString('hex')
      await assert.rejects(ledger.quote(asset,step,bad,funding))
    }
    const offer=paid && seq===2
    const parties=paid && seq===3?[1]:seq===0?[0]:[0,1]
    const short=structuredClone(body)
    if(offer){
      tx=JSON.parse(message.split('\n')[1]).txid
      short.at(-1).publish='0x'
      await assert.rejects(ledger.quote(asset,step,body.slice(0,-1),funding))
      if(cycle){
        const first=await read('SELECT agreement FROM wb_pair_step WHERE asset=$1 AND cycle=0 AND seq=2',[asset])
        await assert.rejects(ledger.quote(asset,step,first.agreement.records,funding))
      }
    }else short.outputs.at(-1).capacity='0x'+(BigInt(short.outputs.at(-1).capacity)-1n).toString(16)
    await assert.rejects(ledger.quote(asset,step,short,funding))
    if(!paid && seq===3){
      const underpaid=structuredClone(body)
      const [payout,change]=underpaid.outputs.slice(-2)
      payout.capacity='0x'+(BigInt(payout.capacity)-1n).toString(16)
      change.capacity='0x'+(BigInt(change.capacity)+1n).toString(16)
      await assert.rejects(ledger.quote(asset,step,underpaid,funding))
    }
    const sign=participant=>signTerms(participant,message)
    if(paid && [1,2].includes(seq)){
      const {order}=JSON.parse(message.split('\n')[1])
      const [entry]=await market.read(sessions[1],{id:order.id})
      assert(entry.status==='settling' && entry.buying && entry.terms.price===order.price)
    }
    const signatures=parties.map(sign)
    await assert.rejects(ledger.prepare(asset,step,body,funding,sessions,signatures))
    if(native && [1,2].includes(seq)){
      await assert.rejects(ledger.request(asset,step,body,funding,sessions[0]))
      if(offer){
        await assert.rejects(ledger.stageSale(asset,short))
        assert.equal((await read("SELECT reference FROM wb_channel_review WHERE listing=$1 AND phase='sale'",
          [JSON.parse(message.split('\n')[1]).order.id])).reference,tx)
        await assert.rejects(ledger.stageSale(asset,body))
      }
      const approval=await review(step,tx,message)
      const b=await binding()
      assert((await snapshot()).reservation)
      if(offer){
        assert.equal(b.agreement.commitment,tx)
        assert.deepEqual(b.agreement.records.map(r=>r.journal),body.map(r=>r.journal))
        assert(body.every(r=>r.publish==='' && r.close===null))
        return {commitment:tx,approval}
      }
      assert.equal((await read('SELECT txid FROM wb_pair_step WHERE asset=$1 AND cycle=$2 AND seq=1',
        [asset,cycle])).txid,tx)
      return tx
    }
    const approvals=[]
    for(const i of parties){
      const {request,url}=await ledger.request(asset,step,body,funding,sessions[i])
      assert.equal(new URL(url).hash,'#'+request)
      const address=addresses[i]
      await assert.rejects(wallet.review({request,address:addresses[1-i]}))
      const {challenge}=await wallet.review({request,address})
      assert(challenge.includes(asset) && challenge.includes(tx))
      assert(challenge.includes('Fee 0.01 test CKB'))
      if(offer || (!paid && seq===3))assert(challenge.includes('Seller receives 1000 test CKB'))
      if(offer)assert(challenge.includes('Agreement '+tx) && challenge.includes('Uphill irrigation'))
      if(paid && seq===3)assert(challenge.includes(cycle?'Stamina '+resaleStamina+' to '+Math.min(resaleStamina+7,80):'Stamina 63 to 70'))
      await assert.rejects(wallet.approve({address,request,proof:loginProofs[i]}))
      await assert.rejects(wallet.approve({address,request,proof:keys[1-i].proof(challenge)}))
      const response={address,request,proof:keys[i].proof(challenge)}
      const race=await Promise.allSettled([wallet.approve(response),wallet.approve(response)])
      assert.equal(race.filter(r=>r.status==='fulfilled').length,1)
      await assert.rejects(wallet.approve(response))
      approvals.push(request)
    }
    if(seq===0){
      const {request}=await ledger.request(asset,step,body,funding,sessions[0])
      const address=addresses[0]
      const {challenge}=await wallet.review({request,address})
      await pool.query('UPDATE wb_pair_consent SET expires=now() WHERE request=$1',[hash(request)])
      await assert.rejects(wallet.approve({request,address,proof:keys[0].proof(challenge)}))
    }
    if(parties.length===2){
      await assert.rejects(ledger.prepare(asset,step,body,funding,sessions,signatures,approvals.toReversed()))
      await assert.rejects(ledger.prepare(asset,step,body,funding,sessions,signatures,[approvals[0],secret()]))
    }
    await assert.rejects(ledger.prepare(asset,step,{...body,witnesses:[]},funding,sessions,signatures,approvals))
    await assert.rejects(ledger.prepare(asset,step,body,funding,sessions,[sign(1-parties[0]),...signatures.slice(1)],approvals))
    await assert.rejects(ledger.prepare(asset,step,body,funding,sessions.toReversed(),signatures,approvals))
    assert.equal(await ledger.prepare(asset,step,body,funding,sessions,signatures,approvals),tx)
    await assert.rejects(ledger.cancel(asset,sessions[0]))
    await assert.rejects(ledger.prepare(asset,step,body,funding,sessions,signatures,approvals))
    const a=await snapshot()
    assert(a.reservation)
    await assert.rejects(game.move(request(a.generation),sessions[players.indexOf(a.principal)]))
    return tx
  }
  if(op==='pending'){
    const signed=await read('SELECT * FROM wb_pair_step WHERE asset=$1 AND seq=$2 AND cycle=$3',[asset,seq,cycle])
    assert.equal(signed.txid,tx)
    assert.equal(signed.block_hash,null)
    if(native){
      const p=await binding()
      const prev=seq?await record(pool,asset,seq-1):null
      verifyStep(p,signed,prev)
      assert.throws(()=>verifyStep(p,{...signed,signatures:[]},prev))
      const corrupt=structuredClone(signed)
      corrupt.body.witnesses[seq===2?3:0]='0x'
      assert.throws(()=>verifyStep(p,corrupt,prev))
      assert.throws(()=>verifyStep({...p,nonce:randomUUID()},signed,prev))
    }
    if(paid && seq===1){
      const {order}=JSON.parse(signed.terms.split('\n')[1])
      await assert.rejects(ledger.resume(asset,order.match))
    }
    assert((await snapshot()).reservation)
    return signed.body
  }
  if(op==='orphan'){
    if(native)assert((await binding()).quarantined)
    else await ledger.orphan(asset,receipt.tx,receipt.block)
    const held=await snapshot()
    if(paid){
      const {id}=(await binding()).agreement.order
      assert.equal((await market.read(sessions[1],{id}))[0].status,'quarantined')
      const page=await market.journal({view:'mine'},sessions[1])
      const pending=page.orders.find(o=>o.id===id)
      assert.equal(pending.status,'quarantined')
      assert.equal(pending.settlement,null)
      assert.deepEqual(await market.read(sessions[0]),[])
    }
    assert.equal((await item(1)).purpose,'reserved')
    assert.equal(await item(0),undefined)
    await assert.rejects(ledger.confirm(asset,receipt))
    await assert.rejects(ledger.dispatch(sessions[1],request(held.generation),receipt))
    assert.deepEqual(await snapshot(),held)
    return 'quarantined'
  }
  if(op==='confirm'){
    const before=await snapshot()
    await assert.rejects(ledger.confirm(asset,{...receipt,genesis:'wrong-chain'}))
    await assert.rejects(ledger.confirm(asset,{...receipt,body:{...receipt.body,witnesses:[]}}))
    const status=await ledger.confirm(asset,receipt)
    const after=await snapshot()
    assert.equal(await ledger.confirm(asset,receipt),'duplicate')
    assert.deepEqual(await snapshot(),after)
    assert.equal(after.principal,players[owner])
    if(!noLogin)assert.equal(await item(1-owner),undefined)
    if(paid && seq<2)assert(after.state.Young.taught && !!after.reservation===(seq===1))
    if(paid && seq===2){
      const {id}=(await binding()).agreement.order
      const order=await read('SELECT * FROM wb_listing WHERE id=$1',[id])
      assert.equal(order.status,'sold')
      assert.equal(order.buyer,after.principal)
      assert.equal(order.settlement,receipt.tx)
      if(status!=='duplicate')assert.equal(order.version,status==='confirmed'?6:8)
    }
    if(status!=='duplicate')assert.equal(BigInt(after.generation),BigInt(before.generation)+1n)
    else assert.deepEqual(before,after)
    assert.deepEqual(after.state.Young.birth,lineage)
    if(seq>=2)assert(after.state.Young.taught && !after.reservation)
    return status
  }
  if(op==='deliver'){
    const a=await snapshot()
    if(paid){
      const page=await market.journal({view:'mine'},sessions[1])
      const {id}=(await binding()).agreement.order
      const sold=page.orders.find(o=>o.id===id)
      assert.equal(sold.status,'sold')
      assert.equal(sold.role,'buyer')
      assert.equal(sold.settlement,receipt.spore)
      assert.equal(sold.revision,cycle?3+shifts*2:3)
      assert.equal(sold.stamina,cycle?resaleStamina:63)
      assert.equal(sold.history.revision,cycle?4:0)
      assert.deepEqual(sold.history.training,(await binding()).agreement.training)
      assert.equal(page.next,null)
      if(cycle){
        const earlier=page.orders.find(o=>o.id!==id && o.status==='sold')
        assert.equal(earlier.look,sold.look)
        assert.equal(earlier.role,'seller')
        assert.equal(earlier.history.training.at(-1).revision,3)
        assert.equal(earlier.history.training[0].action,'carry')
        assert.equal(earlier.revision,3)
        assert.equal(earlier.stamina,63)
        const after=page.orders[0].id
        const tail=await market.journal({view:'mine',after},sessions[1])
        assert.deepEqual(tail.orders,page.orders.slice(1))
        if(seq===3)await checkJournal({issuer,database,schema,bearer:sessions[1],page})
      }
      if(process.env.WILDBOUND_PAIR_FRAMES)writeFileSync(process.env.WILDBOUND_PAIR_FRAMES+
        '/journal-'+cycle+'.json',JSON.stringify(page))
      assert.equal(await item(0),undefined)
      assert.equal((await item(1)).purpose,'stable')
      await assert.rejects(ledger.dispatch(sessions[1],request(a.generation),{...receipt,checkpoint:'0x'}))
      if(seq===3){
        const sale=await read('SELECT txid FROM wb_pair_step WHERE asset=$1 AND seq=2 AND cycle=$2',[asset,cycle])
        await assert.rejects(ledger.dispatch(sessions[1],request(a.generation),{...receipt,rna:sale.txid}))
      }
    }
    const r=request(a.generation)
    await assert.rejects(game.move(r,sessions[owner]))
    await assert.rejects(ledger.dispatch(sessions[1-owner],r,receipt))
    await assert.rejects(ledger.dispatch(sessions[owner],request(String(BigInt(a.generation)-1n)),receipt))
    await assert.rejects(ledger.dispatch(sessions[owner],r,{...receipt,block:'stale'}))
    assert.equal((await ledger.dispatch(sessions[owner],r,receipt)).status,'transit')
    await assert.rejects(ledger.dispatch(sessions[owner],r,receipt))
    execFileSync(process.env.PAIR_SERVER,['--ignored','--exact',
      'orun::crossing::home::stable::spore::registry_round_trip','--nocapture'],
      {env:{...process.env,WILDBOUND_PAIR_PHASE:step==='sale'?'purchase':step},stdio:['ignore',2,2]})
    assert.equal((await item(owner)).purpose,'stable')
    assert.deepEqual((await snapshot()).state.Young.birth,lineage)
    return 'recalled'
  }
  assert.equal(op,'summary')
  const b=await binding()
  const a=await snapshot()
  const {rows}=await pool.query(`SELECT seq,txid,block_hash,height FROM wb_pair_step
    WHERE asset=$1 AND cycle=$2 AND block_hash IS NOT NULL ORDER BY seq`,[asset,cycle])
  assert.equal(rows.length,cycle?3:4)
  assert.equal(b.cycle,cycle)
  const {visits,homes}=await read(`SELECT count(DISTINCT principal)::int AS visits,
    count(DISTINCT source)::int AS homes FROM wb_transfer
    WHERE asset=$1 AND status='stable' AND destination IS NULL AND departure IS NOT NULL`,[asset])
  assert.equal(visits,2)
  assert.equal(homes,2)
  assert.equal(b.quarantined,false)
  assert.equal(a.principal,players[1])
  assert.deepEqual(a.state.Young.birth,lineage)
  const {deliveries}=a.state.Young
  const beforeResale=!cycle && process.env.WILDBOUND_PAIR_RESALE==='1'
  assert.equal(deliveries,paid?(cycle?3+shifts:beforeResale?2+shifts:2):1)
  const {watered}=await read('SELECT watered FROM orun_jug WHERE campaign=$1',[destination])
  assert.equal(watered,2)
  const {count}=await read(`SELECT count(*)::int FROM orun_edits WHERE campaign=$1
    AND actor=$2 AND resource='orun.001.pour' AND revision>
    (SELECT min(arrival) FROM wb_transfer WHERE asset=$3 AND destination=$1)`,[destination,players[1],asset])
  assert.equal(count,paid && beforeResale?1+shifts:1)
  const {approvals}=await read(`SELECT count(*)::int AS approvals FROM wb_pair_consent c
    WHERE c.asset=$1 AND (c.consumed_by IN (SELECT txid FROM wb_pair_step WHERE asset=$1 AND cycle=$3)
    OR c.consumed_by=$2)`,[asset,b.agreement?.commitment??null,cycle])
  assert.equal(approvals,paid?6-cycle:7)
  let freeportReceipt,archive
  const {groups}=await read(`SELECT count(*)::int AS groups FROM wb_pair_consent
    WHERE asset=$1 AND witness IS NOT NULL AND consumed_by IN
    (SELECT 'wallet:'||txid FROM wb_pair_step WHERE asset=$1 AND cycle=$2)`,[asset,cycle])
  assert.equal(groups,native?(b.contracts.disputed?4:5)-cycle:0)
  if(paid){
    assert.equal(b.progress.revision,cycle?4+shifts*2:4)
    assert.equal(b.progress.stamina,cycle?Math.min(resaleStamina+7,80):70)
    assert.equal(b.progress.jobs,cycle?3+shifts:2)
    assert.equal(b.progress.skill,'uphill_irrigation')
    const count=await read(`SELECT count(*)::int AS n FROM wb_transfer WHERE asset=$1
      AND destination=$2 AND principal=$3 AND status='delivered'`,[asset,destination,players[1]])
    assert.equal(count.n,2)
    const {id,match}=b.agreement.order
    const {version,status,funding,settlement,terms}=await read('SELECT * FROM wb_listing WHERE id=$1',[id])
    assert.equal(funding,rows.at(-3).txid)
    assert.equal(settlement,rows.at(-2).txid)
    const {actions}=await read(`SELECT count(*)::int AS actions FROM wb_listing_action l
      JOIN wb_pair_consent c ON l.digest=c.consumed_by WHERE c.asset=$1`,[asset])
    assert.equal(actions,7*(1+cycle))
    let reviews
    if(native){
      const result=await pool.query(`SELECT phase,reference,digest FROM wb_channel_review
        WHERE listing=$1 AND complete AND (replies->>0 IS NULL)=(phase='fee') AND replies->>1 IS NOT NULL
        ORDER BY CASE phase WHEN 'deposit' THEN 1 WHEN 'fund' THEN 2 WHEN 'sale' THEN 3 ELSE 4 END`,[id])
      reviews=result.rows
      assert.deepEqual(reviews.map(r=>r.phase),['deposit','fund','sale',...b.contracts.disputed?[]:['fee']])
      assert.deepEqual(reviews.map(r=>r.reference),[funding,funding,b.agreement.commitment,...b.contracts.disputed?[]:[settlement]])
    }
    const {rows:actionsSigned}=await pool.query(`SELECT message,signature FROM wb_listing_action
      WHERE listing=$1 AND (version=1 OR digest=$2) ORDER BY version`,[id,match])
    const {rows:steps}=await pool.query(`SELECT body,terms,signatures,resolved FROM wb_pair_step
      WHERE asset=$1 AND cycle=$2 ORDER BY seq`,[asset,cycle])
    const rest=steps.pop()
    archive={schema:cycle?'wildbound.freeport.resale.v1':'wildbound.freeport.v1',
      contracts:b.contracts,actions:actionsSigned,steps,rest,work:b.work.records,shift:b.shift.events}
    freeportReceipt={id,version,status,match,funding,settlement,price:terms.price,
      currency:terms.currency,market_fee:terms.market_fee,actions,competing_buyers:2,hold_winners:1,reviews}
  }
  return {archive,identity:identity(b.birth),same_birth:true,homes,asleep_at_sale:asleep,
    ...(paid?{profile:b.contracts.profile,disputed:b.contracts.disputed,progress:b.progress,
      previously_taught:true,work:b.work.digests,shift:b.shift.digest,freeport:freeportReceipt,agreement:b.agreement.commitment,delivered_after_rest:true}:{}),
    joyid:{approvals,credentials:native?'public-p256-fixtures':'generated',membership:'fixture',
      ...(native?{settlement:'joyid-data2',signed_groups:groups,program:b.contracts.joyid[0].code_hash}:{})},
    taught:a.state.Young.taught,distinct_caretakers:visits,night_deliveries:deliveries,watered,
    old_assignment:'revoked',
    generation:a.generation,purpose:a.purpose,receipts:rows,orphaned:(await read('SELECT count(*)::int AS n FROM wb_pair_orphan')).n}
}

try {
  process.stdout.write(JSON.stringify(await run(JSON.parse(readFileSync(0,'utf8')))))
} finally {await pool.end()}
