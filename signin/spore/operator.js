// Private operator input. Only outpoints, signed history or the fee witness
// enter here. No caller supplies transactions, confirmations or identities.
import { isDeepStrictEqual as same } from 'node:util'
import { check } from '../identity.js'
import { one, record } from './custody.js'
import { buildClose, buildFunding, draftWork } from './growth.js'
import { pendingWork } from './work.js'
import { transactionId } from './pair.js'

const point=(tx_hash,index)=>({tx_hash,index:'0x'+index})
const fields=(input,...names)=>check(same(Object.keys(input).sort(),['op','match',...names].sort()))
const coin=value=>{
  check(value && same(Object.keys(value).sort(),['index','tx_hash']))
  return value
}

export async function operate(pool,ledger,node,genesis,input) {
  const {op,match}=input
  check(/^0x[0-9a-f]{64}$/.test(match))
  await node.network(genesis)
  // A reply can disappear after commit, even across a resale. Return only
  // the original acceptance for that exact match, outpoint and witness.
  if(op==='seal' || op==='observe'){
    if(op==='seal')fields(input,'fee','txid','witness')
    else fields(input,'txid')
    check(/^0x[0-9a-f]{64}$/.test(input.txid))
    const {rows:[saved]}=await pool.query(`SELECT s.txid,s.body,s.agreement#>'{anchor,disputed}' AS disputed
      FROM wb_pair_step s JOIN wb_pair p USING(asset)
      WHERE s.txid=$1 AND p.genesis=$2 AND s.seq=2 AND s.agreement#>>'{order,match}'=$3
        AND p.contracts->'joyid' IS NOT NULL`,[input.txid,genesis,match])
    if(saved){
      check(saved.disputed===(op==='observe'))
      if(op==='seal')check(same(saved.body.inputs[3].previous_output,input.fee) &&
        saved.body.witnesses[3]===input.witness)
      return saved.txid
    }
  }
  const row=await one(pool,`SELECT l.*,p.head,p.contracts,p.wallets,p.birth,p.agreement,p.work,p.progress,p.resume
    FROM wb_listing_action h JOIN wb_listing l ON l.id=h.listing JOIN wb_pair p USING(asset)
    WHERE h.digest=$1 AND p.genesis=$2 AND p.contracts->>'profile'='MORPHMX2'
    AND p.contracts->'joyid' IS NOT NULL AND NOT p.quarantined
    AND ((l.status='held' AND h.version=l.version)
      OR (l.status='settling' AND h.version=l.version-1))`,[match,genesis])
  const {asset,terms:t,contracts:c}=row
  if(op==='fund'){
    fields(input,'seller','buyer','fee')
    const {mint,resume}=t
    const points=[coin(input.seller),coin(input.buyer),
      resume?point(resume.spore,2):point(mint,0),resume?point(resume.rna,0):point(mint,1),coin(input.fee)]
    if(row.funding){
      check(same(row.unsigned.inputs.map(i=>i.previous_output),points))
      return row.funding
    }
    const base=await record(pool,asset,row.head)
    const sources=await node.resolve(points)
    const index=resume?1:0
    const p={birth:row.birth,wallets:[row.wallets[index],row.wallet],resume,
      contracts:{...c,joyid:[c.joyid[index],sources[1].outputs[Number(points[1].index)].lock]}}
    const body=buildFunding(p,points,sources)
    await node.confirmed(base,resume?[0]:[0,1])
    if(resume)await node.confirmed(await record(pool,asset,2),[2])
    const live={genesis,tx:base.txid,block:base.block_hash,body:base.body,...resume}
    return ledger.pin(asset,match,live,body,sources)
  }
  check(row.head===1 && row.funding)
  const fund=await record(pool,asset,1)
  check(fund.txid===row.funding)
  if(op==='observe'){
    check(row.agreement?.order.match===match && c.disputed)
    const {body}=await node.transaction(input.txid,[2,3])
    const sources=await node.resolve(body.inputs.map(i=>i.previous_output),false)
    return ledger.settle(asset,body,sources)
  }
  await node.confirmed(fund,[0,1,2])
  if(op==='draft'){
    fields(input)
    const assignment=await one(pool,`SELECT principal,state FROM wb_assignment
      WHERE asset=$1 AND purpose='stable' AND world IS NULL AND reservation IS NOT NULL`,[asset])
    check(!row.agreement && assignment.principal===t.seller &&
      same(t.work,row.work.digests) && same(row.work,await pendingWork(pool,{...row,...assignment})))
    return draftWork(row,fund)
  }
  if(op==='stage'){
    fields(input,'records')
    const result=await pool.query("SELECT body,reference FROM wb_channel_review WHERE listing=$1 AND phase='sale'",[row.id])
    if(result.rowCount){
      check(same(input.records,result.rows[0].body))
      return result.rows[0].reference
    }
    return (await ledger.stageSale(asset,input.records)).reference
  }
  check(row.agreement?.order.match===match && !c.disputed && ['close','seal'].includes(op))
  if(op==='close')fields(input,'fee')
  const p=await one(pool,`SELECT * FROM wb_pair p WHERE asset=$1 AND head=1 AND NOT quarantined
    AND NOT EXISTS (SELECT FROM wb_pair_step s WHERE s.asset=p.asset AND s.cycle=p.cycle AND s.seq=2)`,[asset])
  const points=[0,1,2].map(i=>point(fund.txid,i)).concat(coin(input.fee))
  const sources=await node.resolve(points)
  const body=buildClose(p,fund,points,sources)
  const txid=transactionId(body)
  if(op==='close')return {body,txid,witnessIndexes:[3]}
  check(input.txid===txid && typeof input.witness==='string' && input.witness.length<=16384 &&
    /^0x(?:[a-f0-9]{2})+$/.test(input.witness))
  body.witnesses[3]=input.witness
  return ledger.settle(asset,body,sources)
}
