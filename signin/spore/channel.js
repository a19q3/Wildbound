// The operator supplies pinned inputs and an unsigned growth history.
// Players can only review the current phase of their own matched order.
import { isDeepStrictEqual as same } from 'node:util'
import { check, hash, token } from '../identity.js'
import { atomic, playerSession } from '../service.js'
import { consume, solicit } from './consent.js'
import { current, one } from './custody.js'
import { assembleHistory, verifyEndorsements } from './growth.js'
import { approval } from './pair.js'
import { walletPacket } from './passkey.js'

const digest=message=>'0x'+hash(message).toString('hex')
const scope=row=>({id:row.listing,phase:row.phase,digest:row.digest})
const summary=row=>({phase:row.phase,digest:row.digest,reference:row.reference})

const operation=phase=>phase==='deposit'?'fund':phase
const spend=phase=>phase==='deposit' || phase==='fee'

export function channelReviews(pool,issuer,proposal,write,settleIn) {
  const actor=async(db,bearer)=>(await playerSession(db,bearer,issuer,'testnet')).id

  async function stage(db,phase,asset,body,sources) {
    const q=await proposal(db,asset,operation(phase),body,sources,phase==='deposit')
    check(q.p.contracts.joyid && q.parties.length===(phase==='fee'?1:2) && q.details.order)
    const listing=q.details.order.id
    const signed=digest(q.terms)
    const progress=q.details.delivery
    const row=await one(db,`INSERT INTO wb_channel_review(listing,phase,reference,terms,digest,body,sources,progress)
      VALUES($1,$2,$3,$4,$5,$6,$7,$8) RETURNING *`,[listing,phase,q.txid,q.terms,signed,
      JSON.stringify(body),sources?JSON.stringify(sources):null,progress??null])
    return summary(row)
  }

  // After a restart the worker can read a completed funding assembly.
  // Only a fully authorised wb_pair_step can be queued for broadcast.
  async function assembled(asset,txid) {
    const {body}=await one(pool,`SELECT r.body FROM wb_channel_review r JOIN wb_listing l ON l.id=r.listing
      JOIN wb_pair p USING(asset) WHERE asset=$1 AND r.reference=$2 AND r.phase='fund'
      AND l.status='settling' AND l.funding=$2 AND p.head=0 AND NOT p.quarantined`,[asset,txid])
    return {id:txid,witnesses:body.witnesses}
  }

  async function describe(order) {
    const {rows:[row]}=await pool.query(`SELECT r.phase,r.reference,r.digest,r.progress,
      r.replies->>0 IS NOT NULL AS seller,r.replies->>1 IS NOT NULL AS buyer
      FROM wb_channel_review r JOIN wb_listing l ON r.listing=l.id JOIN wb_pair p USING(asset)
      JOIN wb_assignment a USING(asset) WHERE l.id=$1 AND l.version=$2 AND l.status='settling'
      AND NOT r.complete AND NOT p.quarantined AND a.reservation=p.nonce
      AND p.head=CASE WHEN r.phase IN ('sale','fee') THEN 1 ELSE 0 END`,[order.id,order.version])
    if(!row || row.phase==='fee' && order.role!=='buyer')return
    order.channel={...summary(row),approved:row[order.role],
      other:row[order.role==='buyer'?'seller':'buyer'],
      ...(row.progress?{delivery:row.progress}:{})}
  }

  // Acquire the same assignment lock as pin, quarantine and delivery before
  // the review row. Rebuild every commitment against the operator journal.
  async function pending(db,ref,player) {
    const {asset}=await one(db,`SELECT asset FROM wb_listing WHERE id=$1 AND status='settling'
      AND $2 IN (seller,buyer)`,[ref.id,player])
    const p=await current(db,asset)
    const i=p.players.indexOf(player)
    const row=await one(db,`SELECT * FROM wb_channel_review WHERE listing=$1 AND phase=$2
      AND digest=$3 AND NOT complete FOR UPDATE`,[ref.id,ref.phase,ref.digest])
    check(i>=0 && !row.replies[i] && same(ref,scope(row)))
    const q=await proposal(db,asset,operation(row.phase),row.body,row.sources,row.phase==='deposit')
    check(q.parties.includes(i) && q.details.order.id===row.listing && q.txid===row.reference && q.terms===row.terms &&
      row.digest===digest(q.terms) && p.contracts.joyid)
    return {q,row,i}
  }

  async function request(ref,bearer,wallet) {
    return atomic(pool,async db=>{
      const player=await actor(db,bearer)
      const {q,row,i}=await pending(db,ref,player)
      check(q.p.wallets[i]===wallet)
      const packet=spend(row.phase)?walletPacket(q.p,q.seq,row.body,i):null
      // Only the latest browser prompt for this player and phase is valid.
      await db.query(`UPDATE wb_pair_consent SET expires=clock_timestamp() WHERE player=$1 AND channel=$2
        AND consumed_by IS NULL AND expires>clock_timestamp()`,[player,ref])
      const {request}=await solicit(db,issuer,bearer,q,i,packet,ref)
      return {request,...summary(row)}
    })
  }

  async function recordReply(db,{q,row,i},value) {
    row.replies[i]=value
    const complete=q.parties.every(j=>row.replies[j])
    await one(db,`UPDATE wb_channel_review SET replies=$2,complete=$3
      WHERE digest=$1 AND NOT complete RETURNING listing`,[row.digest,JSON.stringify(row.replies),complete])
    if(!complete)return
    if(row.phase==='fee'){
      const body=structuredClone(row.body)
      body.witnesses[3]=value
      await settleIn(db,q.p.asset,body,row.sources)
    }else if(row.phase==='deposit'){
      const body=structuredClone(row.body)
      for(const j of q.parties){
        const first=walletPacket(q.p,1,row.body,j).witnessIndexes[0]
        body.witnesses[first]=row.replies[j]
      }
      // Stage rechecks both JoyID groups and the unchanged RNA pair.
      await stage(db,'fund',q.p.asset,body,row.sources)
    }else if(row.phase==='sale'){
      const accepted=assembleHistory(q,row.replies)
      const signatures=row.replies.map(reply=>reply.signature)
      for(const j of q.parties)approval(q.p.wallets[j],q.terms,signatures[j])
      await write(db,{...q,accepted},accepted.records,row.sources,signatures)
    }else {
      for(const j of q.parties)approval(q.p.wallets[j],q.terms,row.replies[j])
      await write(db,q,row.body,row.sources,row.replies)
    }
  }

  async function deposit(ref,requestHash,witness,save) {
    return atomic(pool,async db=>{
      check(spend(ref.phase))
      const {player}=await one(db,`SELECT player FROM wb_pair_consent WHERE request=$1`,[requestHash])
      const work=await pending(db,ref,player)
      const {q,row,i}=work
      const c=await save(db,'wallet:'+q.txid)
      check(c.player===player && c.asset===q.p.asset && same(c.channel,ref) &&
        hash(q.terms).equals(c.terms_digest) && same(c.packet,walletPacket(q.p,q.seq,row.body,i)))
      await recordReply(db,work,witness)
    })
  }

  async function lookup(db,bearer,request) {
    const player=await actor(db,bearer)
    const c=await one(db,`SELECT c.channel,c.approved_at,c.consumed_by,r.terms,r.reference,c.terms_digest,
        r.replies->(CASE WHEN c.player=l.seller THEN 0 ELSE 1 END) AS saved
      FROM wb_pair_consent c JOIN wb_channel_review r ON r.digest=c.channel->>'digest'
      JOIN wb_listing l ON l.id=r.listing AND c.player IN (l.seller,l.buyer)
      JOIN wb_pair p ON p.asset=c.asset JOIN wb_assignment a ON a.asset=c.asset
      WHERE c.request=$1 AND c.issuer=$2 AND c.session_digest=$3 AND c.player=$4
      AND (c.consumed_by IS NOT NULL OR (NOT r.complete AND NOT p.quarantined
        AND c.expires>clock_timestamp() AND c.generation=a.generation AND a.revision=c.revision
        AND a.purpose='stable' AND a.reservation=p.nonce))`,[hash(token(request)),issuer,hash(token(bearer)),player])
    check(hash(c.terms).equals(c.terms_digest))
    return {...c,player}
  }

  async function status(request,bearer) {
    const c=await lookup(pool,bearer,request)
    if(c.consumed_by)return {status:'accepted',receipt:c.channel.digest}
    if(!c.approved_at)return {status:'waiting'}
    check(!spend(c.channel.phase))
    return {status:'approved',message:c.terms}
  }

  async function accept({request,signature,endorsements},bearer,verify) {
    const draft=await lookup(pool,bearer,request)
    check(!spend(draft.channel.phase) && draft.approved_at && typeof signature==='string')
    const sale=draft.channel.phase==='sale'
    check(sale?Array.isArray(endorsements):endorsements===undefined)
    if(!draft.consumed_by)await verify(draft.channel,draft.player)
    return atomic(pool,async db=>{
      const c=await lookup(db,bearer,request)
      check(!spend(c.channel.phase) && c.approved_at && typeof signature==='string')
      const reply=sale?{signature,endorsements}:signature
      if(c.consumed_by)check(same(c.saved,reply))
      else{
        const work=await pending(db,c.channel,c.player)
        const {q,i}=work
        approval(q.p.wallets[i],q.terms,signature)
        if(sale)verifyEndorsements(q,i,endorsements)
        await consume(db,issuer,bearer,c.player,request,q.terms,q.txid,c.channel)
        await recordReply(db,work,reply)
      }
      return {status:'accepted',receipt:c.channel.digest}
    })
  }

  // The jointly signed review remains available to the original parties
  // after a resale, logout or node outage. Never export a partial response.
  async function archive(id,bearer) {
    const player=await actor(pool,bearer)
    const row=await one(pool,`SELECT r.terms AS message,r.replies FROM wb_channel_review r
      JOIN wb_listing l ON l.id=r.listing WHERE r.listing=$1 AND r.phase='sale'
      AND r.complete AND $2 IN (l.seller,l.buyer)`,[id,player])
    check(row.replies.every(r=>Array.isArray(r?.endorsements)))
    return row
  }

  return {stage,assembled,describe,deposit,request,status,accept,archive}
}
