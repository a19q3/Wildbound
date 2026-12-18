// Offline Freeport receipt verification. The caller must retain a trusted
// funding anchor. Neither the operator nor a local CKB node is consulted.
import { isDeepStrictEqual as same } from 'node:util'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { check, hash } from '../identity.js'
import { canonical } from './custody.js'
import { lessons, shift } from './work.js'
import { offer } from './freeport.js'
import { agree, deliveryTerms, growth, inspectGrowth, saleCommitment, saleWitnesses } from './growth.js'
import { approval, digest, identity, transactionId } from './pair.js'
import { owner } from './passkey.js'

const domain='wildbound.dev.spore.v1\n'
const id=text=>'0x'+hash(text).toString('hex')

function signed(message,signatures,keys) {
  check(message.startsWith(domain) && keys.length===signatures.length)
  for(const [index,key] of keys.entries())approval(key,message,signatures[index])
  const parsed=JSON.parse(message.slice(domain.length))
  check(domain+canonical(parsed)===message)
  return parsed
}

function verify(anchor,proof,records,{schema,contracts,actions,steps,rest,work,shift:events},prior,restProof) {
  check(schema===(prior?'wildbound.freeport.resale.v1':'wildbound.freeport.v1') &&
    actions.length===2 && steps.length===(prior?2:3))
  const {keys,birth}=anchor
  const [listing,hold]=actions.map(({message,signature},i)=>signed(message,[signature],[keys[i]]))
  const t=listing.offer
  check(listing.op==='list' && listing.version===0 && hold.op==='hold' && hold.version>0 &&
    same(hold.offer,t) && hold.buyer!==t.seller && hold.wallet===keys[1] && hold.until<=t.expires)
  const p={contracts,birth,wallets:keys,genesis:t.genesis,asset:t.asset,principal:t.seller,
    generation:t.generation,revision:t.revision}
  check(growth(p) && Buffer.from(birth.individual).toString('hex')===t.asset.replaceAll('-',''))
  if(contracts.joyid)check(hold.destination===owner(p,1))
  const resolved=s=>({...s,txid:transactionId(s.body)})
  const [fund,sale]=steps.slice(-2).map(resolved)
  let base,issue
  if(prior){
    base=prior.base
    p.resume=base.resume
    check(prior.buyer===t.seller && prior.key===keys[0] && prior.lock===owner(p,0) &&
      prior.genesis===t.genesis && prior.asset===t.asset && prior.identity===identity(birth) &&
      prior.market!==anchor.market && prior.id!==t.id && same(anchor.resume,base.resume))
  }else{
    base=resolved(steps[0])
    issue=signed(base.terms,base.signatures,[keys[0]])
    const initial=inspectGrowth(p,0,base.body,null,base.resolved)
    check(issue.txid===base.txid && issue.checkpoint===initial.checkpoint)
  }
  if(t.work){
    const digests=lessons(work,p.asset,t.seller,prior?.receipt.after_rest.jobs??0)
    check(same(digests,t.work) && same(digests,anchor.work))
    p.work=base.work={digests}
  }else check(!work && !anchor.work && !events)
  const deposit=signed(fund.terms,fund.signatures,keys)
  const trade=signed(sale.terms,sale.signatures,keys)
  const opening=inspectGrowth(p,1,fund.body,base,fund.resolved)
  check(same(t,offer(p,base,t.id,t.expires)) && t.checkpoint===opening.checkpoint &&
    t.spore===opening.spore && t.rna===opening.rna)
  const order={id:t.id,match:id(actions[1].message),price:t.price,payout:t.payout,...(t.work?{work:t.work}:{})}
  const players=[t.seller,hold.buyer]
  const nonce=prior?prior.nonce:issue.nonce
  for(const [i,d] of [issue,deposit,trade].entries()){
    if(!i && prior)continue
    if(contracts.joyid)check(same(d.settlement_locks,anchor.owners.slice(0,i===0?1:2)))
    check(d.asset===p.asset && d.genesis===p.genesis && d.nonce===nonce &&
      d.policy===contracts.policy && d.profile===contracts.profile && d.identity===identity(birth) &&
      d.op===['mint','fund','sale'][i] && d.spore===t.spore && d.rna===t.rna &&
      same(d.players,i===0?[players[0]]:players) && same(d.wallets,i===0?[keys[0]]:keys) &&
      d.predecessor===[null,base.txid,fund.txid][i] && same(d.order,i===0?null:order) &&
      d.witnesses===hash(canonical(i===2?saleWitnesses(trade,anchor,records):(i?fund:base).body.witnesses)).toString('hex'))
  }
  check(deposit.txid===fund.txid && deposit.checkpoint===opening.checkpoint &&
    deposit.fee===t.fund_fee && trade.fee===t.close_fee &&
    trade.txid===saleCommitment(trade.nonce,fund.txid,order,records,trade.history) &&
    trade.price===t.price && trade.payout===t.payout && trade.currency===t.currency &&
    trade.beneficiary===owner(p,1) && trade.market===anchor.market)
  p.agreement=agree(p,fund,records)
  const delivered=inspectGrowth(p,2,sale.body,fund,sale.resolved)
  // Earlier archives committed to the checkpoint alone. New desktop
  // agreements also sign the individual values shown in the diary.
  if(deposit.disputed!==undefined || trade.delivery!==undefined){
    check(deposit.disputed===t.disputed && trade.disputed===t.disputed &&
      same(trade.delivery,deliveryTerms(delivered.progress,trade.delivery?.training===undefined?undefined:p.agreement.training)))
  }
  check(same(p.agreement.anchor,anchor) && same(delivered.proof,proof) &&
    trade.checkpoint===delivered.checkpoint && trade.holder===delivered.holder)
  const receipt={id:t.id,match:order.match,asset:t.asset,genesis:t.genesis,price:t.price,currency:t.currency,
    market_fee:t.market_fee,funding:fund.txid,agreement:trade.txid,settlement:sale.txid,
    ...(contracts.joyid?{passkey_groups_verified:prior?3:4,settlement_locks:anchor.owners}:{}),
    ...(t.work?{work:t.work}:{}),progress:delivered.progress,training:p.agreement.training,canonical_inclusion_checked:false}
  if(!restProof)return receipt

  p.agreement.proof=proof
  const update=resolved(rest)
  const d=signed(rest.terms,rest.signatures,[keys[1]])
  if(t.work)p.shift={digest:shift(events,p.asset,hold.buyer,delivered.progress.jobs+1)}
  const verified=inspectGrowth(p,3,rest.body,sale,rest.resolved)
  check(d.op==='rest' && d.shift===verified.shift && d.txid===update.txid && d.predecessor===sale.txid && d.asset===p.asset &&
    d.genesis===p.genesis && d.nonce===nonce && d.identity===identity(birth) &&
    d.policy===contracts.policy && d.profile===contracts.profile &&
    same(d.players,players) && same(d.wallets,keys) && d.spore===t.spore && d.rna===t.rna &&
    d.holder===owner(p,1) && d.checkpoint===verified.checkpoint && same(d.progress,verified.progress) &&
    d.witnesses===hash(canonical(rest.body.witnesses)).toString('hex') &&
    same(restProof,{...(t.work?{shift:p.shift.digest}:{}),point:sale.txid+'03000000',checkpoint:d.checkpoint,witness:rest.body.witnesses[0]}))
  const resume={spore:sale.txid,rna:update.txid,checkpoint:d.checkpoint,snapshot:verified.progress.snapshot}
  return {id:t.id,asset:t.asset,genesis:t.genesis,nonce,identity:identity(birth),market:anchor.market,
    buyer:hold.buyer,key:keys[1],lock:owner(p,1),base:{...update,sale,resume},
    receipt:{...receipt,...(t.work?{shift:p.shift.digest}:{}),rest:update.txid,after_rest:verified.progress,
      ...(contracts.joyid?{passkey_groups_verified:receipt.passkey_groups_verified+1}:{})}}
}

function read(folder,party,prior,lineage){
  const load=name=>JSON.parse(readFileSync(join(folder,name+'.json'),'utf8'))
  const anchor=readFileSync(join(folder,'anchor.json'))
  const {anchor_hash,...proof}=load('settlement')
  check(anchor_hash===digest(anchor))
  return verify(JSON.parse(anchor),proof,load(party),load('freeport'),prior,lineage?load('rest'):null)
}

const party=process.argv[3]
check(['alice','bob'].includes(party))
const lineage=process.argv[4]==='lineage'
const first=read(process.argv[2],party,null,lineage)
if(lineage){
  const next=read(join(process.argv[2],'resale'),party,first,true)
  console.log(JSON.stringify({identity:first.identity,orders:[first.receipt,next.receipt],
    canonical_inclusion_checked:false},null,2))
}else console.log(JSON.stringify(first,null,2))
