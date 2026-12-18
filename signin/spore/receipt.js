// Offline Freeport receipt verification. The caller must retain a trusted
// funding anchor. Neither the operator nor a local CKB node is consulted.
import { isDeepStrictEqual as same } from 'node:util'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { check, hash } from '../identity.js'
import { canonical } from './custody.js'
import { offer } from './freeport.js'
import { agree, growth, inspectGrowth } from './growth.js'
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

function verify(anchor,proof,records,{schema,contracts,actions,steps}) {
  check(schema==='wildbound.freeport.v1' && actions.length===2 && steps.length===3)
  const {keys,birth}=anchor
  const [listing,hold]=actions.map(({message,signature},i)=>signed(message,[signature],[keys[i]]))
  const t=listing.offer
  check(listing.op==='list' && listing.version===0 && hold.op==='hold' && hold.version>0 &&
    same(hold.offer,t) && hold.buyer!==t.seller && hold.wallet===keys[1] && hold.until<=t.expires)
  const p={contracts,birth,wallets:keys,genesis:t.genesis,asset:t.asset,principal:t.seller,
    generation:t.generation,revision:t.revision}
  check(growth(p) && Buffer.from(birth.individual).toString('hex')===t.asset.replaceAll('-',''))
  if(contracts.joyid)check(hold.destination===owner(p,1))
  const [mint,fund,sale]=steps.map(s=>({...s,txid:transactionId(s.body)}))
  const [issue,deposit,trade]=steps.map((s,i)=>signed(s.terms,s.signatures,i===0?[keys[0]]:keys))
  const initial=inspectGrowth(p,0,mint.body,null,mint.resolved)
  const opening=inspectGrowth(p,1,fund.body,mint,fund.resolved)
  check(same(t,offer(p,mint,t.id,t.expires)) && t.checkpoint===initial.checkpoint &&
    t.spore===initial.spore && t.rna===initial.rna)
  const order={id:t.id,match:id(actions[1].message),price:t.price,payout:t.payout}
  const players=[t.seller,hold.buyer]
  for(const [i,d] of [issue,deposit,trade].entries()){
    if(contracts.joyid)check(same(d.settlement_locks,anchor.owners.slice(0,i===0?1:2)))
    check(d.asset===p.asset && d.genesis===p.genesis && d.nonce===issue.nonce &&
      d.policy===contracts.policy && d.profile===contracts.profile && d.identity===identity(birth) &&
      d.op===['mint','fund','sale'][i] && d.spore===t.spore && d.rna===t.rna &&
      same(d.players,i===0?[players[0]]:players) && same(d.wallets,i===0?[keys[0]]:keys) &&
      d.predecessor===[null,mint.txid,fund.txid][i] && same(d.order,i===0?null:order) &&
      d.witnesses===hash(canonical(i===2?records:steps[i].body.witnesses)).toString('hex'))
  }
  check(issue.txid===mint.txid && issue.checkpoint===initial.checkpoint &&
    deposit.txid===fund.txid && deposit.checkpoint===opening.checkpoint &&
    deposit.fee===t.fund_fee && trade.fee===t.close_fee &&
    trade.txid===id('wildbound.growth.sale.v1\n'+canonical([trade.nonce,fund.txid,order,records])) &&
    trade.price===t.price && trade.payout===t.payout && trade.currency===t.currency &&
    trade.beneficiary===owner(p,1) && trade.market===anchor.market)
  p.agreement=agree(p,fund,records)
  const delivered=inspectGrowth(p,2,sale.body,fund,sale.resolved)
  check(same(p.agreement.anchor,anchor) && same(delivered.proof,proof) &&
    trade.checkpoint===delivered.checkpoint && trade.holder===delivered.holder)
  return {id:t.id,match:order.match,asset:t.asset,genesis:t.genesis,price:t.price,currency:t.currency,
    market_fee:t.market_fee,funding:fund.txid,agreement:trade.txid,settlement:sale.txid,
    ...(contracts.joyid?{passkey_groups_verified:4,settlement_locks:anchor.owners}:{}),
    progress:delivered.progress,canonical_inclusion_checked:false}
}

const folder=process.argv[2]
const load=name=>JSON.parse(readFileSync(join(folder,name+'.json'),'utf8'))
const anchor=readFileSync(join(folder,'anchor.json'))
const {anchor_hash,...proof}=load('settlement')
check(anchor_hash===digest(anchor))
const party=process.argv[3]
check(['alice','bob'].includes(party))
console.log(JSON.stringify(verify(JSON.parse(anchor),proof,load(party),load('freeport')),null,2))
