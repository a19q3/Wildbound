// Real database transactions, generated credentials and a disposable node.
// No winning buyer is assumed in the race. The seller cancels that order.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { generateKeyPairSync, randomUUID, sign } from 'node:crypto'
import { setTimeout as wait } from 'node:timers/promises'
import { writeFileSync } from 'node:fs'
import { hash } from '../identity.js'
import { freeport } from './freeport.js'

export async function exerciseBook({pool,issuer,asset,buyer,receipt,sessions,keys,addresses,
  wallet,signTerms,item,game,request,seller,post}) {
  const market=freeport(pool,issuer)
  const journal=freeport(pool,issuer)
  const third=generateKeyPairSync('ec',{namedCurve:'secp256k1'})
  const point=third.publicKey.export({format:'der',type:'spki'}).subarray(-65)
  const other='0x0'+(2+(point[64]&1))+point.subarray(1,33).toString('hex')
  assert.notEqual(other,buyer)
  const quote=(i,intent)=>market.request(sessions[i],intent,receipt)
  const accept=(i,intent,auth)=>market.accept(sessions[i],intent,receipt,auth)
  const approve=async(i,intent)=>{
    const {request,message}=await quote(i,intent)
    const address=addresses[i]
    const {challenge}=await wallet.review({request,address})
    assert(challenge.includes(asset) && challenge.includes(intent.id) &&
      challenge.includes('1000 test CKB') && challenge.includes(receipt.checkpoint??receipt.body.outputs_data[1]))
    await wallet.approve({address,request,proof:keys[i].proof(challenge)})
    const signature=i===2?'0x'+sign('sha256',Buffer.from(message),
      {key:third.privateKey,dsaEncoding:'ieee-p1363'}).toString('hex'):signTerms(i,message)
    return {request,signature}
  }
  const listing=ms=>({op:'list',asset,id:randomUUID(),version:0,expires:Date.now()+ms})
  const hold=(id,version,until,wallet)=>({op:'hold',asset,id,version,until,wallet})
  const cancel=(id,version)=>({op:'cancel',asset,id,version})
  // A seller can choose cells before the buyer. Cancellation and expiry
  // must free both, even when the next hold is on the same listing.
  async function reserveSeller(id){
    if(!post)return
    const pick={view:'mine',id,pick:true}
    const [{wallet:w,version}]=(await post('freeport',sessions[0],pick)).orders
    const deposit=w.coins.find(c=>c.capacity==='60000000000')
    const fee=w.coins.find(c=>c!==deposit)
    assert(deposit && fee)
    const input={id,version,match:w.match,phase:w.phase,deposit,fee}
    const choose=()=>post('portchoose',sessions[0],input)
    await choose()
    const [{wallet:reserved}]=(await post('freeport',sessions[0],pick)).orders
    assert(reserved.selected && !reserved.other && !reserved.coins)
    return async()=>{
      await assert.rejects(choose())
      assert.equal((await pool.query('SELECT FROM wb_wallet_input WHERE listing=$1',[id])).rowCount,0)
    }
  }
  const page=async(i,view)=>{
    const p=await post('freeport',sessions[i],{view})
    assert.equal(p.actions,true)
    const {WILDBOUND_PAIR_FRAMES:dir,WILDBOUND_PAIR_CYCLE:cycle}=process.env
    if(dir)writeFileSync(dir+'/'+view+'-'+(cycle??0)+'.json',JSON.stringify(p))
    return p.orders.find(r=>r.asset===asset && ['open','ready','held'].includes(r.status))
  }
  const desktop=async(i,op,row)=>{
    const key=i?buyer:seller
    const cycle=Number(process.env.WILDBOUND_PAIR_CYCLE??0)
    const local=input=>JSON.parse(execFileSync(process.env.REPLAY,['--order-wallet'],{
      input:JSON.stringify(input),encoding:'utf8',
      env:{WILDBOUND_FREEPORT_PARTICIPANT:String(cycle?1-i:i)}}))
    assert.deepEqual(local({}),{wallet:key})
    const call=(route,input)=>post(route,sessions[i],input)
    const input={op,asset,version:row.version,wallet:key,...(op==='list'?
      {generation:row.generation}:{id:row.id,expires:row.expires})}
    await assert.rejects(call('portrequest',{...input,price:'1'}))
    await assert.rejects(call('portrequest',{...input,live:receipt}))
    await assert.rejects(call('portrequest',{...input,version:row.version+1}))
    if(op==='list')await assert.rejects(call('portrequest',{...input,generation:'old'}))
    if(op==='hold'){
      const {request}=await call('portrequest',input)
      await assert.rejects(post('portdecline',null,{request,address:addresses[0]}))
      assert.deepEqual(await post('portdecline',null,{request,address:addresses[i]}),{declined:true})
      await assert.rejects(call('portstatus',{request}))
    }
    const ticket=await call('portrequest',input)
    const {request,id}=ticket
    assert.match(request,/^[\w-]{43}$/)
    const poll=()=>call('portstatus',{request})
    assert.deepEqual(await poll(),{status:'waiting'})
    await assert.rejects(post('portstatus',sessions[1-i],{request}))
    await assert.rejects(call('portaccept',{request,signature:signTerms(i,'wildbound.dev.spore.v1\nwrong')}))
    const address=addresses[i]
    const {challenge,packet}=await post('review',null,{request,address})
    assert.equal(packet,null)
    assert(challenge.includes(id) && challenge.includes(asset) && challenge.includes(key))
    await wallet.approve({address,request,proof:keys[i].proof(challenge)})
    await assert.rejects(post('portdecline',null,{request,address}))
    const {status,message}=await poll()
    assert.equal(status,'approved')
    const digest='0x'+hash(message).toString('hex')
    assert(challenge.includes(digest.slice(2)))
    const a=JSON.parse(message.split('\n')[1])
    assert.equal(a.offer.id,id)
    assert.equal(a.op,op)
    assert.equal(a.offer.expires,ticket.expires)
    assert.equal(a.until,ticket.until)
    await assert.rejects(call('portaccept',{request,signature:signTerms(1-i,message)}))
    const {signature}=local({message})
    assert.equal(signature,signTerms(i,message))
    if(process.env.WILDBOUND_PAIR_FRAMES)writeFileSync(process.env.WILDBOUND_PAIR_FRAMES+
      '/'+op+'-'+cycle+'.json',JSON.stringify({row,message,input,digest,signature}))
    const submit=()=>call('portaccept',{request,signature})
    const result=await Promise.allSettled([submit(),submit()])
    assert(result.some(r=>r.status==='fulfilled'))
    const accepted={status:'accepted',receipt:digest}
    assert.deepEqual(await poll(),accepted)
    assert.deepEqual(await submit(),accepted)
    const committed=await call('freeport',{view:'mine',id})
    assert.equal(committed.orders.length,1)
    assert.equal(committed.orders[0].status,{list:'open',hold:'held',cancel:'cancelled'}[op])
    return {id,match:digest}
  }
  const sale=listing(600000)
  await assert.rejects(quote(1,sale))
  await assert.rejects(market.request(sessions[0],sale,{...receipt,block:'stale'}))
  const list=await approve(0,sale)
  await assert.rejects(accept(0,{...sale,expires:sale.expires+1},list))
  await assert.rejects(accept(0,sale,{...list,signature:signTerms(1,'wildbound.dev.spore.v1\nwrong')}))
  await accept(0,sale,list)
  await assert.rejects(accept(0,sale,list))
  await assert.rejects(quote(0,listing(60000)))
  const [port]=await market.read(sessions[1])
  assert.equal(port.id,sale.id)
  assert.equal(port.status,'open')
  assert.equal(port.terms.price,'100000000000')
  const browse=()=>journal.journal({view:'market'},sessions[1])
  const history=async i=>(await journal.journal({view:'mine'},sessions[i])).orders
  await assert.rejects(journal.journal({view:'market'},'bad'))
  await assert.rejects(journal.journal({view:'someone'},sessions[1]))
  await assert.rejects(journal.journal({view:'mine',after:'not-an-order'},sessions[1]))
  const [entry]=(await browse()).orders
  assert.equal(entry.id,port.id)
  assert.equal(entry.role,'visitor')
  assert.equal(entry.version,port.version)
  assert.equal(entry.stamina,receipt.checkpoint?73:80)
  assert.equal(entry.skill,receipt.checkpoint?'uphill_irrigation':null)
  assert.equal((await history(0)).find(r=>r.id===entry.id).role,'seller')
  assert(!(await history(2)).some(r=>r.id===entry.id))
  assert.deepEqual(await journal.read(sessions[2],{id:sale.id}),[port])
  const reserved=await item(0)
  assert.equal(reserved.purpose,'reserved')
  await assert.rejects(game.move(request(reserved.generation),sessions[0]))
  const bids=[buyer,other].map(key=>hold(sale.id,1,Date.now()+60000,key))
  await assert.rejects(quote(0,bids[0]))
  const auth=await Promise.all(bids.map((bid,i)=>approve(i+1,bid)))
  const stale=post && await post('portrequest',sessions[1],{op:'hold',asset,id:entry.id,
    version:entry.version,wallet:buyer,expires:entry.expires})
  const race=await Promise.allSettled(bids.map((bid,i)=>accept(i+1,bid,auth[i])))
  const winner=race.findIndex(r=>r.status==='fulfilled')
  if(winner<0)throw race[0].reason
  assert.equal(race.filter(r=>r.status==='fulfilled').length,1)
  if(stale){
    await assert.rejects(post('portstatus',sessions[1],{request:stale.request}))
    await assert.rejects(post('review',null,{request:stale.request,address:addresses[1]}))
  }
  assert.deepEqual(await market.read(sessions[2-winner]),[])
  assert.deepEqual(await market.read(sessions[2-winner],{id:sale.id}),[])
  const [won]=await journal.read(sessions[1+winner],{id:sale.id})
  assert(won.buying && won.status==='held' && won.version===2)
  assert.equal((await browse()).orders.length,0)
  const held=(await history(1+winner)).find(r=>r.id===sale.id)
  assert.equal(held.status,'held')
  assert.equal(held.held_until,bids[winner].until)
  assert.equal(held.settlement,null)
  assert(!(await history(2-winner)).some(r=>r.id===sale.id))
  await assert.rejects(quote(0,cancel(sale.id,1)))
  const remove=cancel(sale.id,2)
  await assert.rejects(quote(1+winner,remove))
  if(post){
    const order=await page(0,'mine')
    const released=await reserveSeller(sale.id)
    await desktop(0,'cancel',order)
    await released()
  }
  else {
    const release=await approve(0,remove)
    await accept(0,remove,release)
    await assert.rejects(accept(0,remove,release))
  }
  assert.equal((await item(0)).purpose,'stable')
  assert.equal((await journal.read(sessions[0],{id:sale.id}))[0].status,'cancelled')
  assert.equal((await history(0)).find(r=>r.id===sale.id).status,'cancelled')

  // Exercise the real server clock. No edits to deadlines or signed terms.
  const brief=listing(1600)
  await accept(0,brief,await approve(0,brief))
  await wait(brief.expires-Date.now()+25)
  await Promise.all([market.sweep(),journal.sweep()])
  assert.equal((await journal.read(sessions[0],{id:brief.id}))[0].status,'expired')
  assert.equal((await item(0)).purpose,'stable')
  const last=post?await desktop(0,'list',await page(0,'stable')):listing(600000)
  if(post)assert.deepEqual((await post('freeport',sessions[0],{view:'stable'})).orders,[])
  else await accept(0,last,await approve(0,last))
  const timeout=hold(last.id,1,Date.now()+1600,other)
  const old=await approve(2,timeout)
  await accept(2,timeout,old)
  const expired=await reserveSeller(last.id)
  await wait(timeout.until-Date.now()+25)
  await market.sweep()
  await expired?.()
  await assert.rejects(accept(2,timeout,old))
  const [again]=await journal.read(sessions[1])
  assert(again.status==='open' && again.version===3)
  const chosen=hold(last.id,again.version,Date.now()+60000,buyer)
  const match=post?(await desktop(1,'hold',await page(1,'market'))).match:await accept(1,chosen,await approve(1,chosen))
  assert.deepEqual(await market.read(sessions[0]),[])
  return match
}
