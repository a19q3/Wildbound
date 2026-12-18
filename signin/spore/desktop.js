// The private test issuer constructs orders and witnesses custody itself.
// No browser can select the node, provide a chain receipt or pin spending.
import { randomUUID } from 'node:crypto'
import { isDeepStrictEqual as same } from 'node:util'
import { check, hash, lockIdentity, token } from '../identity.js'
import { playerSession } from '../service.js'
import { one, record } from './custody.js'
import { uuid } from './freeport.js'

const fields=(body,names)=>check(same(Object.keys(body).sort(),names.sort()))

function observer(pool,url) {
  check(/^http:\/\/127\.0\.0\.1:[1-9]\d{0,4}$/.test(url) && new URL(url).origin===url)
  async function rpc(method,...params) {
    const response=await fetch(url,{method:'POST',redirect:'error',signal:AbortSignal.timeout(3000),
      headers:{'Content-Type':'application/json'},body:JSON.stringify({id:1,jsonrpc:'2.0',method,params})})
    check(response.ok)
    const reply=await response.json()
    check(reply.id===1 && !reply.error && reply.result)
    return reply.result
  }
  async function confirmed({txid,body,block_hash,height},indices) {
    check(block_hash && height)
    const {transaction:tx,tx_status:status}=await rpc('get_transaction',txid)
    check(status.status==='committed' && status.block_hash===block_hash &&
      tx.hash===txid && Object.keys(body).every(k=>same(tx[k],body[k])))
    for(const i of indices){
      const {cell,status}=await rpc('get_live_cell',{tx_hash:txid,index:'0x'+i.toString(16)},true)
      check(status==='live' && same(cell.output,body.outputs[i]) && cell.data.content===body.outputs_data[i])
    }
    check(await rpc('get_block_hash','0x'+BigInt(height).toString(16))===block_hash)
  }
  async function network(genesis) {
    check((await rpc('get_blockchain_info')).chain.toLowerCase().includes('dev') &&
      await rpc('get_block_hash','0x0')===genesis)
  }
  async function review(ref,player) {
    const r=await one(pool,`SELECT p.genesis,p.asset,r.phase,r.body,r.sources
      FROM wb_channel_review r JOIN wb_listing l ON l.id=r.listing JOIN wb_pair p USING(asset)
      WHERE l.id=$1 AND $2 IN (l.seller,l.buyer) AND r.phase=$3 AND r.digest=$4 AND NOT r.complete
      AND l.status='settling' AND NOT p.quarantined`,[ref.id,player,ref.phase,ref.digest])
    await network(r.genesis)
    if(r.phase==='sale'){
      await confirmed(await record(pool,r.asset,1),[0,1,2])
      return
    }
    // Include both cash contributions, both cells of the pair and fee
    // change. No body, source or node address comes from the desktop.
    for(const [i,{previous_output:out}] of r.body.inputs.entries()){
      const {tx_status:s}=await rpc('get_transaction',out.tx_hash)
      await confirmed({txid:out.tx_hash,body:r.sources[i],block_hash:s.block_hash,height:s.block_number},
        [Number(out.index)])
    }
  }
  async function live(asset,actor,op){
    const {head,genesis}=await one(pool,`SELECT p.head,p.genesis FROM wb_pair p JOIN wb_assignment a USING(asset)
      WHERE asset=$1 AND a.purpose='stable' AND NOT p.quarantined AND p.contracts->>'profile'='MORPHMX2'
      AND p.contracts->'joyid' IS NOT NULL AND (p.head=3 OR p.head=0 AND cardinality(p.players)=1)
      AND (a.principal=$2 OR ($3='hold' AND EXISTS (SELECT FROM wb_listing l
        WHERE l.asset=p.asset AND l.status='open' AND l.expires>clock_timestamp())))`,[asset,actor,op])
    await network(genesis)
    const base=await record(pool,asset,head)
    const live={genesis,tx:base.txid,body:base.body,block:base.block_hash}
    if(head===3){
      const sale=await record(pool,asset,2)
      await confirmed(sale,[2])
      await confirmed(base,[0])
      return {...live,spore:sale.txid,rna:base.txid,checkpoint:base.body.outputs_data[0]}
    }
    await confirmed(base,[0,1])
    return live
  }
  return {live,review}
}

export function desktop(pool,issuer,market,url,channel) {
  const {live,review}=observer(pool,url)
  async function freeport(input,bearer) {
    const page=await (input.view==='stable'?market.stable:market.journal)(input,bearer)
    for(const order of page.orders)if(order.status==='settling')await channel.describe(order)
    return {...page,actions:true}
  }

  async function portrequest(input,bearer) {
    const {id,asset,op,version,wallet,expires,generation}=input
    const list=op==='list'
    fields(input,['asset','op','version','wallet',...(list?['generation']:['id','expires'])])
    check(uuid(asset) && ['list','cancel','hold'].includes(op) && Number.isSafeInteger(version) &&
      typeof wallet==='string' && /^0x0[23][0-9a-f]{64}$/.test(wallet))
    check(list?version===0 && typeof generation==='string':
      uuid(id) && version>0 && Number.isSafeInteger(expires))
    const actor=await playerSession(pool,bearer,issuer,'testnet')
    await market.sweep()
    const observation=await live(asset,actor.id,op)
    const now=Date.now()
    const intent={...input,...(list?{id:randomUUID(),expires:now+600000}:{}),
      ...(op==='hold'?{until:Math.min(expires,now+90000)}:{})}
    const {request}=await market.request(bearer,intent,observation,true)
    return {request,id:intent.id,expires:intent.expires,until:intent.until}
  }

  // Only the initiating desktop sees the exact message after JoyID review.
  // A lost HTTP response can be reconciled by the same handle after commit.
  async function lookup(request,bearer) {
    const {id}=await playerSession(pool,bearer,issuer,'testnet')
    const row=await one(pool,`SELECT c.consumed_by,c.approved_at,c.order_message,c.terms_digest
      FROM wb_pair_consent c JOIN wb_assignment a USING(asset) JOIN wb_pair p USING(asset)
      WHERE c.request=$1 AND c.issuer=$2 AND c.player=$3 AND c.session_digest=$4
      AND c.packet IS NULL AND c.order_message IS NOT NULL
      AND (c.consumed_by IS NOT NULL OR (c.expires>clock_timestamp() AND NOT p.quarantined
        AND a.generation=c.generation AND a.revision=c.revision AND a.purpose='stable'))`,
      [hash(token(request)),issuer,id,hash(token(bearer))])
    const message=row.order_message
    check(hash(message).equals(row.terms_digest))
    if(row.consumed_by){
      check(row.consumed_by==='0x'+row.terms_digest.toString('hex'))
      return {status:'accepted',receipt:row.consumed_by}
    }
    return row.approved_at?{status:'approved',message}:{status:'waiting'}
  }
  async function portstatus(input,bearer) {
    fields(input,['request'])
    return lookup(input.request,bearer)
  }
  // The review page can dismiss its own unsigned order. This never
  // cancels a listing, retracts an approval or changes a wallet request.
  async function portdecline({request,address}) {
    await one(pool,`UPDATE wb_pair_consent c SET expires=clock_timestamp() FROM wb_player p
      WHERE c.request=$1 AND c.issuer=$2 AND (c.order_message IS NOT NULL OR c.channel IS NOT NULL)
      AND c.player=p.id AND p.account_lock=$3 AND p.network='testnet'
      AND c.approved_at IS NULL AND c.expires>clock_timestamp() RETURNING c.asset`,
      [hash(token(request)),issuer,lockIdentity(address,'testnet')])
    return {declined:true}
  }
  async function portaccept(input,bearer) {
    fields(input,['request','signature'])
    const state=await lookup(input.request,bearer)
    if(state.status==='accepted')return state
    check(state.status==='approved')
    const {op,offer:{id,asset,expires,seller},version,wallet,until,buyer}=JSON.parse(state.message.split('\n')[1])
    const observation=await live(asset,buyer??seller,op)
    const receipt=await market.accept(bearer,{op,id,asset,expires,version,wallet,until},observation,input)
    return {status:'accepted',receipt}
  }
  async function channelrequest(input,bearer) {
    fields(input,['id','phase','digest','wallet'])
    check(uuid(input.id) && ['deposit','fund','sale'].includes(input.phase) &&
      typeof input.digest==='string' && /^0x[0-9a-f]{64}$/.test(input.digest))
    const player=await playerSession(pool,bearer,issuer,'testnet')
    await review(input,player.id)
    const {wallet,...ref}=input
    return channel.request(ref,bearer,wallet)
  }
  async function channelstatus(input,bearer) {
    fields(input,['request'])
    return channel.status(input.request,bearer)
  }
  async function channelaccept(input,bearer) {
    fields(input,['request','signature'])
    return channel.accept(input,bearer,review)
  }
  return {freeport,portrequest,portstatus,portaccept,portdecline,channelrequest,channelstatus,channelaccept}
}
