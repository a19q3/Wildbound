// A lost response never creates a replacement spend. The private registry
// is the outbox. Only the signed step for the current cycle may be sent.
import { isDeepStrictEqual as same } from 'node:util'
import { check, hash } from '../identity.js'
import { atomic } from '../service.js'
import { canonical, one, record } from './custody.js'
import { agree, draftWork, growthSteps, inspectGrowth, saleCommitment, saleWitnesses } from './growth.js'
import { operate } from './operator.js'
import { lessons, shift } from './work.js'
import { approval, bytes, transactionId } from './pair.js'

const live=[[0,1],[0,1,2],[2,3],[0]]
const domain='wildbound.dev.spore.v1\n'

export function verifyStep(p,step,prev) {
  const {seq,body,terms,txid,signatures}=step
  const sale=seq===2
  const d=JSON.parse(terms.slice(domain.length))
  check(terms===domain+canonical(d) && d.op===growthSteps[seq] && d.nonce===p.nonce &&
    d.profile==='MORPHMX2' && d.asset===p.asset && d.genesis===p.genesis &&
    d.predecessor===(prev?.txid??null) && same(d.wallets,p.wallets) && same(d.players,p.players) &&
    d.policy===p.contracts.policy && transactionId(body)===txid)
  const keys=seq===3?[p.wallets[1]]:p.wallets
  check(keys.length===signatures.length)
  keys.forEach((key,i)=>approval(key,terms,signatures[i]))
  if(seq===1 || sale){
    const jobs=p.resume?bytes(p.resume.snapshot).readUInt32LE(4):0
    check(same(d.order.work,p.work.digests) &&
      same(p.work.digests,lessons(p.work.records,p.asset,p.players[0],jobs)))
  }
  if(seq===3)check(d.shift===p.shift.digest &&
    d.shift===shift(p.shift.events,p.asset,p.players[1],p.agreement.latest.progress.jobs+1))
  if(sale){
    const {order,records,commitment,latest}=p.agreement
    check(commitment===d.txid && same(order,d.order) && p.agreement.terms===terms &&
      d.txid===saleCommitment(p.nonce,prev.txid,order,records,d.history)
      && same(agree(p,prev,records).latest,latest))
  }else check(d.txid===txid)
  const witnesses=sale?saleWitnesses(d,p.agreement.anchor,p.agreement.records):body.witnesses
  check(d.witnesses===hash(canonical(witnesses)).toString('hex'))
  const pair=inspectGrowth(p,seq,body,prev,step.resolved)
  check(d.spore===pair.spore && d.rna===pair.rna && d.checkpoint===pair.checkpoint && d.holder===pair.holder)
}

export async function advance(node,ledger,p,step,prev) {
  const {asset,genesis}=p
  const {txid,body,seq}=step
  verifyStep(p,step,prev)
  const info=await node.rpc('get_transaction',txid)
  const status=info?.tx_status
  if(status?.status==='committed'){
    const {block_hash,block_number}=status
    await node.confirmed({txid,body,block_hash,height:block_number},live[seq])
    if(seq===3)await node.confirmed(prev,[2])
    await node.network(genesis)
    return ledger.confirm(asset,{tx:txid,block:block_hash,height:Number(block_number),body,genesis})
  }
  if(['pending','proposed'].includes(status?.status))return 'pending'
  if(status?.status==='rejected')return 'rejected'
  check(info===null || status?.status==='unknown')
  if(seq===2 && p.contracts.disputed){
    const {block_number}= (await node.rpc('get_transaction',body.inputs[0].previous_output.tx_hash)).tx_status
    check(block_number)
    if(BigInt((await node.rpc('get_tip_header')).number)<BigInt(block_number)+24n)return 'immature'
  }
  const sources=await node.resolve(body.inputs.map(i=>i.previous_output))
  check(same(sources,step.resolved))
  await node.network(genesis)
  check(await node.rpc('send_transaction',body,'passthrough')===txid)
  return 'submitted'
}

// Choose only a complete set for this match. The ledger serializes against
// cancellation and rechecks the order and all cells before staging a review.
async function selected(pool,ledger,node,p){
  if(p.head===1 && !p.agreement){
    const {rowCount}=await pool.query(`SELECT 1 FROM wb_listing l JOIN wb_channel_review r ON r.listing=l.id
      WHERE l.asset=$1 AND l.status='settling' AND r.phase='sale'`,[p.asset])
    if(rowCount)return
    const fund=await record(pool,p.asset,1)
    await node.confirmed(fund,[0,1,2])
    const {records}=draftWork(p,fund)
    const {reference}=await ledger.stageSale(p.asset,records)
    return {status:'history_prepared',tx:reference}
  }
  const {rows:[r]}=await pool.query(`SELECT l.status,h.digest AS match,s.point AS seller,b.point AS buyer,f.point AS fee
    FROM wb_listing l JOIN wb_listing_action h ON h.listing=l.id AND h.version=l.version-(l.status='settling')::int
    JOIN wb_wallet_input s ON s.match=h.digest AND s.player=l.seller AND s.kind='deposit'
    JOIN wb_wallet_input b ON b.match=h.digest AND b.player=l.buyer AND b.kind='deposit'
    JOIN wb_wallet_input f ON f.match=h.digest AND f.kind=CASE WHEN l.status='held' THEN 'fund_fee' ELSE 'close_fee' END
    WHERE l.asset=$1 AND ((l.status='held' AND l.held_until>clock_timestamp() AND l.expires>clock_timestamp())
      OR (l.status='settling' AND $2=1 AND NOT EXISTS
        (SELECT FROM wb_channel_review WHERE listing=l.id AND phase='fee')))`,[p.asset,p.head])
  if(!r)return
  const {match,seller,buyer,fee}=r
  const run=input=>operate(pool,ledger,node,p.genesis,{match,...input})
  if(r.status==='held')return {status:'inputs_prepared',tx:await run({op:'fund',seller,buyer,fee})}
  const {body,txid}=await run({op:'close',fee})
  await ledger.stageFee(p.asset,body,await node.resolve(body.inputs.map(i=>i.previous_output)))
  return {status:'fee_prepared',tx:txid}
}

const active=`FROM wb_pair p JOIN wb_assignment a USING(asset)
  WHERE p.genesis=$1 AND p.contracts->>'profile'='MORPHMX2' AND p.contracts->'joyid' IS NOT NULL
  AND a.purpose='stable' AND a.world IS NULL`

export async function scan(pool,ledger,node,genesis,emit) {
  await node.network(genesis)
  const {rows}=await pool.query('SELECT p.asset '+active+' ORDER BY p.asset',[genesis])
  for(const {asset} of rows){
    try {
      const event=await atomic(pool,async db=>{
        // The database releases the lease even if the worker is killed.
        const {leased}=await one(db,'SELECT pg_try_advisory_xact_lock(hashtextextended($1,0)) AS leased',
          ['wildbound.freeport:'+asset])
        if(!leased)return
        const {rows:[p]}=await db.query('SELECT p.*,a.reservation '+active+' AND p.asset=$2',[genesis,asset])
        if(!p)return
        const prev=p.head>=0?await record(db,asset,p.head):null
        if(prev?.block_hash){
          const block=await node.rpc('get_block_hash','0x'+BigInt(prev.height).toString(16))
          if(block!==prev.block_hash){
            // A temporarily unreachable node is not evidence of a rollback.
            check(block===null?BigInt((await node.rpc('get_tip_header')).number)<BigInt(prev.height):
              /^0x[0-9a-f]{64}$/.test(block))
            await node.network(genesis)
            await ledger.orphan(asset,prev.txid,prev.block_hash)
            return {status:'quarantined',tx:prev.txid}
          }
        }
        if(p.reservation!==p.nonce)return
        const seq=p.quarantined?p.head:p.head+1
        const {rows:[step]}=await db.query(`SELECT * FROM wb_pair_step
          WHERE asset=$1 AND cycle=$2 AND seq=$3 AND block_hash IS NULL`,[asset,p.cycle,seq])
        if(!step)return p.quarantined?undefined:selected(pool,ledger,node,p)
        const before=seq===0?null:p.quarantined?await record(db,asset,seq-1):prev
        if(before)await node.confirmed(before,[])
        const status=await advance(node,ledger,p,step,before)
        return {status,tx:step.txid}
      })
      if(event)emit({asset,...event})
    }catch(error){
      emit({asset,status:'retry',reason:error.code??error.name})
    }
  }
}
