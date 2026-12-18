// Private operator transactions. The chain observer is trusted to resolve
// canonical inclusion, finality, live cells and the signed work journal.
// No browser or public API may submit an observation.
import { isDeepStrictEqual as same } from 'node:util'
import { check, hash } from '../identity.js'
import { atomic, playerSession } from '../service.js'
import { lock, role } from '../home.js'
import { move } from '../stable.js'
import { agree, buildClose, deliveryTerms, growth, growthSteps, inspectGrowth, saleCommitment } from './growth.js'
import { collect, consume, solicit } from './consent.js'
import { approval, bytes, fee, identity, inspect, steps, transactionId } from './pair.js'
import { accountCell, owner, walletPacket } from './passkey.js'
import { invalidate, matched, pinFunding, resumeFunding, sold } from './freeport.js'
import { canonical, current, one, record, update } from './custody.js'
import { completedShift, pendingWork } from './work.js'
import { channelReviews } from './channel.js'

export function registry(pool,issuer) {
  const session=async(db,bearer)=>(await playerSession(db,bearer,issuer,'testnet')).id

  async function reserve(asset,generation,bearers,network) {
    return atomic(pool,async db=>{
      const players=[]
      for(const s of bearers)players.push(await session(db,s))
      const {genesis,contracts,wallets}=network
      check(players.length===(growth(network)?1:2) && wallets.length===players.length)
      if(contracts.joyid!==undefined){
        check(growth(network) && same(contracts.joyid,[await accountCell(db,players[0])]))
      }
      const r=await one(db,`SELECT o.*,b.birth::jsonb AS certificate FROM wb_origin o
        JOIN wb_assignment a USING(asset)
        JOIN orun_births b ON b.campaign=o.issuer AND b.individual=o.asset::text AND o.event='birth:'||b.job
        JOIN orun_rooms r ON r.campaign=o.issuer AND r.official
        JOIN wb_assignment egg ON egg.asset=b.job::uuid AND egg.purpose='hatched'
        WHERE a.asset=$1 AND a.generation=$2 AND a.principal=$3 AND a.purpose='stable'
          AND o.kind='young' AND o.species='wildbound:dewgullet' AND o.rules=1 AND o.spore IS NULL
          AND a.reservation IS NULL AND a.state#>'{Young,birth}'=o.lineage AND b.birth::jsonb=o.lineage
          AND NOT EXISTS (SELECT FROM wb_transfer WHERE asset=a.asset AND status IN ('queued','transit'))
        FOR UPDATE OF a,o`,[asset,generation,players[0]])
      const b=r.certificate
      check(b.id===asset && b.owner===players[0] && b.egg.rules===1 && b.look.resolver===1 &&
        b.look.palette>=0 && b.look.palette<=3 && hash(canonical(b)).equals(r.commitment))
      const birth={rules:r.rules,kind:'dewgullet',individual:[...Buffer.from(asset.replaceAll('-',''),'hex')],
        origin:[...hash(JSON.stringify(['wildbound.origin.v1',r.issuer,r.event,r.species]))],
        lineage:[...r.commitment],look:1+b.look.palette}
      const p=await one(db,`INSERT INTO wb_pair(asset,genesis,contracts,birth,players,wallets)
        VALUES($1,$2,$3,$4,$5,$6) RETURNING nonce`,[asset,genesis,contracts,birth,players,wallets])
      await update(db,asset,players[0],p.nonce,p.nonce)
      return birth
    })
  }

  async function cancel(asset,bearer) {
    return atomic(pool,async db=>{
      const p=await current(db,asset)
      check(p.head===-1 && p.reservation===p.nonce && p.principal===await session(db,bearer))
      await one(db,`DELETE FROM wb_pair WHERE asset=$1 AND NOT EXISTS
        (SELECT FROM wb_pair_step WHERE asset=$1) RETURNING asset`,[asset])
      await update(db,asset,p.principal,null,'cancel:'+p.nonce)
    })
  }

  const channel=channelReviews(pool,issuer,proposal,write,settleIn)
  const stageFee=(asset,body,sources)=>atomic(pool,db=>channel.stage(db,'fee',asset,body,sources))
  const pin=(asset,match,live,body,sources)=>atomic(pool,async db=>{
    const p=await current(db,asset)
    const tx=await pinFunding(db,p,match,live,body,sources)
    if(p.contracts.joyid)await channel.stage(db,'deposit',asset,body,sources)
    return tx
  })

  const stageSale=(asset,records)=>atomic(pool,db=>channel.stage(db,'sale',asset,records))

  const resume=(asset,match)=>atomic(pool,async db=>resumeFunding(db,await current(db,asset),match))

  async function proposal(db,asset,op,body,funding,unsigned=false) {
    const p=await current(db,asset)
    const paid=growth(p)
    if(op==='fee'){
      check(paid && p.contracts.joyid && !p.contracts.disputed && !p.quarantined && p.agreement &&
        p.head===1 && p.reservation===p.nonce && p.principal===p.players[0])
      const prev=await record(db,asset,1)
      const {order,terms:signed,commitment,latest}=p.agreement
      check(prev.block_hash && same(order,await matched(db,p,prev.txid)))
      await one(db,`SELECT 1 WHERE NOT EXISTS (SELECT FROM wb_pair_step
        WHERE asset=$1 AND cycle=$2 AND seq=2)`,[asset,p.cycle])
      const points=body.inputs.map(i=>i.previous_output)
      check(same(body,buildClose(p,prev,points,funding)))
      const txid=transactionId(body)
      const details={...JSON.parse(signed.split('\n')[1]),op,txid,commitment,point:points[3],
        change:BigInt(body.outputs.at(-1).capacity).toString()}
      check(details.asset===asset && same(details.order,order) && details.fee==='1000000')
      const terms='wildbound.dev.fee.v1\n'+canonical(details)
      return {p,terms,txid,seq:2,details,accepted:{latest},parties:[1]}
    }
    const seq=(paid?growthSteps:steps).indexOf(op)
    if(unsigned)check(paid && p.contracts.joyid && [0,1,3].includes(seq))
    const offer=paid && seq===2
    const buyer=paid && seq===3
    check(!p.quarantined && seq===p.head+1 && seq>=0 && p.principal===p.players[buyer?1:0])
    check(seq===3?p.reservation===null:p.reservation===p.nonce)
    const prev=seq===0?null:await record(db,asset,p.head)
    if(offer)check(!p.agreement && prev.block_hash && same(p.work,await pendingWork(db,p)))
    if(buyer)p.shift=await completedShift(db,p)
    const order=paid && (seq===1 || offer)?await matched(db,p,offer?prev.txid:transactionId(body)):null
    const desktop=Boolean(offer && p.contracts.joyid)
    const accepted=offer?{...agree(p,prev,body,desktop),order}:null
    const history=desktop?{anchor:accepted.anchor,journal:body.at(-1).journal}:null
    const pair=offer?{spore:accepted.spore,rna:accepted.rna,holder:accepted.holder,
      checkpoint:accepted.checkpoint,market:accepted.market,disputed:p.contracts.disputed}:
      paid?inspectGrowth(p,seq,body,prev,funding,{unsigned}):inspect(p,seq,body,prev)
    check(seq===0?p.spore===null:p.spore.equals(bytes(pair.spore)))
    const txid=offer?saleCommitment(p.nonce,prev.txid,order,body,history)
      :transactionId(body)
    const details={
      asset,op,txid,nonce:p.nonce,genesis:p.genesis,policy:p.contracts.policy,
      generation:p.generation,revision:p.revision,players:p.players,wallets:p.wallets,
      predecessor:prev?.txid??null,identity:identity(p.birth),...pair,
      capacity:'75700000000',carrier:seq===1 || seq===2?(paid?'220000000000':'80000000000'):'0',
      witnesses:hash(canonical(offer?body:body.witnesses)).toString('hex'),
      fee:paid?'1000000':fee(p,seq,body,funding,prev),currency:'CKB-shannons',
      price:(paid?offer:seq===3)?'100000000000':'0',payout:(paid?offer:seq===3)?owner(p,0):null,
      ...(p.contracts.joyid?{settlement_locks:p.wallets.map((_,i)=>owner(p,i))}:{}),
      ...(p.contracts.joyid && seq===1?{disputed:p.contracts.disputed}:{}),
      ...(desktop?{history,delivery:deliveryTerms(accepted.latest.progress,accepted.training)}:{}),
      ...(paid?{profile:p.contracts.profile,beneficiary:seq===0?null:owner(p,1),order}:{}),
    }
    const terms='wildbound.dev.spore.v1\n'+canonical(details)
    return {p,terms,txid,seq,details,accepted,body,fund:offer?prev:null,parties:buyer?[1]:seq===0?[0]:[0,1]}
  }

  // A browser sees only a transaction already resolved by the operator.
  // It returns the first witness of its own group, never an amended body.
  // Matched JoyID orders must use independent, durable channel reviews.
  const direct=q=>check(!q.p.contracts.joyid || ![1,2].includes(q.seq))
  async function spend(asset,op,body,funding,bearer) {
    return atomic(pool,async db=>{
      const q=await proposal(db,asset,op,body,funding,true)
      direct(q)
      const index=q.p.players.indexOf(await session(db,bearer))
      check(q.parties.includes(index))
      return solicit(db,issuer,bearer,q,index,walletPacket(q.p,q.seq,body,index))
    })
  }

  async function assemble(asset,op,body,funding,bearers,requests) {
    return atomic(pool,async db=>{
      const q=await proposal(db,asset,op,body,funding,true)
      direct(q)
      const {p,seq,terms,txid,parties}=q
      check(requests.length===parties.length)
      const tx=structuredClone(body)
      for(const [j,i] of parties.entries()){
        check(p.players[i]===await session(db,bearers[i]))
        const first=walletPacket(p,seq,body,i).witnessIndexes[0]
        tx.witnesses[first]=await collect(db,issuer,bearers[i],p.players[i],requests[j],terms,txid)
      }
      await proposal(db,asset,op,tx,funding)
      return {id:txid,witnesses:tx.witnesses}
    })
  }

  async function request(asset,op,body,funding,bearer) {
    return atomic(pool,async db=>{
      const q=await proposal(db,asset,op,body,funding)
      direct(q)
      const index=q.p.players.indexOf(await session(db,bearer))
      check(q.parties.includes(index))
      return solicit(db,issuer,bearer,q,index)
    })
  }

  async function prepare(asset,op,body,funding,bearers,signatures,consents=[]) {
    return atomic(pool,async db=>{
      const q=await proposal(db,asset,op,body,funding)
      direct(q)
      const {p,terms,txid,parties}=q
      check(signatures.length===parties.length && signatures.length===consents.length)
      for(const [j,i] of parties.entries()){
        check(p.players[i]===await session(db,bearers[i]))
        approval(p.wallets[i],terms,signatures[j])
        await consume(db,issuer,bearers[i],p.players[i],consents[j],terms,txid)
      }
      return write(db,q,body,funding,signatures)
    })
  }

  async function write(db,{p,terms,txid,seq,accepted},body,funding,signatures) {
    const asset=p.asset
    if(accepted){
      await one(db,`UPDATE wb_pair SET agreement=$2 WHERE asset=$1 AND agreement IS NULL RETURNING asset`,
        [asset,{...accepted,terms,signatures,commitment:txid}])
      return txid
    }
    await db.query(`INSERT INTO wb_pair_step(asset,seq,txid,body,terms,signatures,resolved,cycle)
      VALUES($1,$2,$3,$4,$5,$6,$7,$8)`,[asset,seq,txid,body,terms,JSON.stringify(signatures),
        growth(p)?JSON.stringify(funding):null,p.cycle])
    if(seq===3){
      if(growth(p))await db.query('UPDATE wb_pair SET shift=$2 WHERE asset=$1',[asset,p.shift])
      await update(db,asset,p.principal,p.nonce,txid)
    }
    return txid
  }

  // An already authorised sale may settle while the seller is offline.
  // Resolve the exact fee input and winning State before any broadcast.
  const settle=(asset,body,funding)=>atomic(pool,db=>settleIn(db,asset,body,funding))
  async function settleIn(db,asset,body,funding) {
    const p=await current(db,asset)
    check(growth(p) && p.head===1 && !p.quarantined && p.agreement &&
      p.reservation===p.nonce && p.principal===p.players[0])
    const prev=await record(db,asset,1)
    check(prev.block_hash && same(p.agreement.order,await matched(db,p,prev.txid)))
    const {rows:[choice]}=await db.query("SELECT point FROM wb_wallet_input WHERE match=$1 AND kind='close_fee'",
      [p.agreement.order.match])
    if(choice)check(same(body.inputs[3].previous_output,choice.point))
    const pair=inspectGrowth(p,2,body,prev,funding)
    check(p.spore.equals(bytes(pair.spore)))
    const txid=transactionId(body)
    await db.query(`INSERT INTO wb_pair_step(asset,seq,txid,body,terms,signatures,resolved,cycle,agreement)
      VALUES($1,2,$2,$3,$4,$5,$6,$7,$8)`,[asset,txid,body,p.agreement.terms,
        JSON.stringify(p.agreement.signatures),JSON.stringify(funding),p.cycle,p.agreement])
    return txid
  }

  async function confirm(asset,receipt) {
    return atomic(pool,async db=>{
      const p=await current(db,asset)
      const {tx,block,height,body,genesis}=receipt
      const step=await one(db,'SELECT * FROM wb_pair_step WHERE asset=$1 AND txid=$2',[asset,tx])
      const seq=step.seq
      check(genesis===p.genesis && same(step.body,body) && transactionId(body)===tx &&
        /^0x[0-9a-f]{64}$/.test(block) && Number.isSafeInteger(height) && height>0)
      if(step.block_hash!==null){
        check(step.block_hash===block && Number(step.height)===height)
        return 'duplicate'
      }
      check(step.cycle===p.cycle && p.reservation===p.nonce &&
        (p.quarantined?seq===p.head:seq===p.head+1))
      const prev=seq===0?null:await record(db,asset,seq-1)
      check(!prev || (prev.block_hash && Number(prev.height)<height))
      const paid=growth(p)
      const pair=paid?inspectGrowth(p,seq,body,prev,step.resolved):inspect(p,seq,body,prev)
      const spore=bytes(pair.spore)
      if(seq===0 && !p.quarantined){
        await one(db,'UPDATE wb_origin SET spore=$2 WHERE asset=$1 AND spore IS NULL RETURNING asset',[asset,spore])
      }else check(p.spore.equals(spore))
      if(seq===2)check((paid?pair.progress.skill:receipt.skill)==='uphill_irrigation')
      await one(db,`UPDATE wb_pair_step SET block_hash=$2,height=$3 WHERE txid=$1 AND NOT EXISTS
        (SELECT FROM wb_pair_orphan WHERE txid=$1 AND block_hash=$2) RETURNING txid`,[tx,block,height])
      await db.query('UPDATE wb_pair SET head=$2,quarantined=false WHERE asset=$1',[asset,seq])
      if(paid && seq>=2){
        await db.query(`UPDATE wb_pair SET progress=$2,agreement=$3 WHERE asset=$1`,
          [asset,pair.progress,seq===2?{...p.agreement,proof:pair.proof}:p.agreement])
      }
      if(paid && seq===2)await sold(db,p,tx)
      const reserved=seq===1 || (seq===0 && (!paid || p.players.length===2))
      await update(db,asset,p.players[seq>=(paid?2:3)?1:0],reserved?p.nonce:null,tx,seq===2)
      return p.quarantined?'reconciled':'confirmed'
    })
  }

  async function orphan(asset,txid,block) {
    return atomic(pool,async db=>{
      const p=await current(db,asset)
      const s=await record(db,asset,p.head)
      check(s.txid===txid && s.block_hash===block && !p.quarantined)
      await db.query('INSERT INTO wb_pair_orphan VALUES($1,$2,$3)',[txid,block,s.height])
      await db.query('UPDATE wb_pair_step SET block_hash=NULL,height=NULL WHERE txid=$1',[txid])
      await db.query('UPDATE wb_pair SET quarantined=true WHERE asset=$1',[asset])
      if(growth(p))await invalidate(db,p)
      await update(db,asset,p.principal,p.nonce,'orphan:'+txid)
    })
  }

  async function dispatch(bearer,request,live) {
    return atomic(pool,async db=>{
      const actor=await session(db,bearer)
      await role(db,await lock(db,request.destination),actor)
      const p=await current(db,request.asset)
      const issued=growth(p) && p.head===0 && p.players.length===1
      check(!p.quarantined && (p.head>=2 || issued) && p.principal===actor && p.reservation===null)
      const s=await record(db,p.asset,p.head)
      check(s.block_hash && live.genesis===p.genesis && live.tx===s.txid &&
        live.block===s.block_hash && same(live.body,s.body))
      if(growth(p) && !issued){
        const sale=await record(db,p.asset,2)
        check(p.progress?.skill==='uphill_irrigation' && live.spore===sale.txid &&
          live.rna===s.txid && live.checkpoint===s.body.outputs_data[p.head===2?3:0])
      }
      return move(db,actor,request,p.spore)
    })
  }

  return {reserve,cancel,pin,resume,spend,assemble,request,prepare,settle,confirm,orphan,dispatch,
    stageSale,stageFee,channel,
    quote:(...args)=>atomic(pool,async db=>(await proposal(db,...args)).terms)}
}
