// Testnet JoyID authorises a specific game action. The CKB input groups
// still require their own transaction signatures. Never use a login proof.
import { checkedWitness } from './passkey.js'
import { authorised, check, checkProof, hash, lockIdentity, secret, token } from '../identity.js'

const ckb=value=>{
  const n=BigInt(value)
  return String(n/100000000n)+('.'+String(n%100000000n).padStart(8,'0')).replace(/\.?0+$/,'')
}
const roles=[['Mint'],['Deposit','Accept deposit'],['Settle','Confirm settlement'],['Sell','Buy']]
async function one(db,sql,args){
  const {rows}=await db.query(sql,args)
  check(rows.length===1)
  return rows[0]
}

// Called by the internal registry after it has resolved the birth, current
// assignment, both scripts, input values, change, seller payout and fee.
export async function solicit(db,issuer,bearer,proposal,index,packet=null,channel=null){
  const {p,seq,terms,details:d}=proposal
  const paid=d.profile==='MORPHMX2'
  const progress=proposal.accepted?.latest.progress
  const role=(paid?[['Mint'],['Fund','Fund'],['Sell','Buy'],[null,'Rest']]:roles)[seq][index]
  check(role)
  return solicitAction(db,issuer,bearer,p,p.players[index],terms,[
    (channel?.phase==='fee'?'Pay closing fee for':channel?.phase==='fund'?'Confirm signed funding for':role)+' Dewgullet '+d.asset,
    ...(channel?['Your role '+(index?'buyer':'seller')+'.',
      ...(channel.phase==='fund'?['Both wallet groups signed. Confirm the funding record for broadcast.']:[])]:[]),
    'Spore '+d.spore,
    ...(packet?['Sign CKB inputs '+packet.witnessIndexes.join(', ')+' with the connected JoyID account.']:[]),
    ...(channel?.phase==='deposit'?[
      ...packet.witnessIndexes.map(i=>{
        const point=proposal.body.inputs[i].previous_output
        return 'Your input '+i+' '+point.tx_hash+' #'+Number(point.index)
      }),
      ...index?[]:['Your change '+ckb(BigInt(proposal.body.outputs.at(-1).capacity))+' test CKB.'],
    ]:[]),
    ...(d.op==='fee'?['Agreement '+d.commitment,'Fee input '+d.point.tx_hash+' #'+Number(d.point.index),
      'Your change '+ckb(d.change)+' test CKB.']:[]),
    ...(channel?.phase==='sale'?[
      'Your channel wallet signs '+d.delivery.training.length+' publishable states'+
        (d.disputed?'.':' and the cooperative exit.'),
      'Both signatures can settle this sale without a further login.']:[]),
    ...(d.delivery?.training??[]).map(t=>t.action+' / RNA '+t.revision+' / stamina '+t.stamina+' / jobs '+t.jobs),
    'Generation '+p.generation+' / revision '+p.revision,
    'Destination lock '+d.holder,
    ...(d.settlement_locks?['JoyID development cell lock '+d.settlement_locks[index],
      'Channel key '+p.wallets[index]]:[]),
    'Pair capacity '+ckb(d.capacity)+' test CKB',
    ...((paid?seq===2:seq===3)?['Price including capacity '+ckb(d.price)+' test CKB',
      'Seller receives '+ckb(d.price)+' test CKB at lock '+d.payout]:[]),
    ...(seq===1 || seq===2?['State capacity '+ckb(d.carrier)+' test CKB '+(seq===1?'reserved':'refunded')]:[]),
    ...(paid && seq===1?['Seller deposits 600 test CKB. Buyer deposits 1600 test CKB.',
      'Price 1000 test CKB. Challenge period 24 blocks.',
      d.disputed?'Disputed exit. Publication fees are separate.':'Cooperative exit.']:[]),
    ...(paid && seq===2?['Seller payout 1600 test CKB including returned deposit.',
      'Buyer receives 600 test CKB and the trained pair.',
      'Uphill irrigation, '+progress.stamina+' stamina, '+progress.jobs+
        (progress.jobs===1?' job.':' jobs.')+' RNA revision '+progress.revision+'.',
      'Market '+d.market,'Checkpoint '+d.checkpoint,
      d.disputed?'Disputed exit after 24 blocks. Publication fees are separate.':'Cooperative exit.']:[]),
    ...(d.shift?['Hosted irrigation and rest. Jobs '+p.progress.jobs+' to '+d.progress.jobs+'.',
      'Home receipt '+d.shift]:[]),
    ...(paid && seq===3?['Stamina '+p.progress.stamina+' to '+d.progress.stamina+
      '. RNA revision '+d.progress.revision+'.']:[]),
    'Fee '+ckb(d.fee)+' test CKB paid by '+((paid?seq>=2:seq===3)?'buyer':paid && seq===1?'seller':'breeder'),
    ...(d.order?['Freeport order '+d.order.id+' / match '+d.order.match]:[]),
    'Genesis '+d.genesis,
    (paid && seq===2 && d.op!=='fee'?'Agreement ':'Transaction ')+d.txid,
  ],packet,null,channel)
}

export async function solicitAction(db,issuer,bearer,p,player,terms,lines,packet=null,orderDeadline=null,channel=null){
  const request=secret(),expires=new Date(Math.min(Date.now()+180000,orderDeadline??Infinity))
  const digest=hash(terms)
  const text=[
    'Wildbound • development chain only',
    issuer,
    ...lines,
    'Terms '+digest.toString('hex'),
    'Nonce '+secret(),
    'Expires '+expires.toISOString(),
    packet?'This signature authorises spending test cells. The signed transaction can outlive this request.':
      'Approve one game operation. This message alone cannot spend CKB.',
  ].join('\n')
  await db.query(`INSERT INTO wb_pair_consent(request,issuer,session_digest,player,asset,generation,
    revision,terms_digest,challenge,expires,packet,order_message,channel) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)`,
    [hash(request),issuer,hash(token(bearer)),player,p.asset,p.generation,p.revision,digest,text,expires,packet,
      orderDeadline===null?null:terms,channel])
  return {request,url:issuer+'/approve#'+request}
}

const valid=`c.request=$1 AND c.issuer=$2 AND c.consumed_by IS NULL AND c.expires>clock_timestamp()
  AND EXISTS(SELECT FROM wb_assignment a WHERE a.asset=c.asset AND a.purpose='stable'
    AND a.generation=c.generation AND a.revision=c.revision)
  AND EXISTS(SELECT FROM wb_session s WHERE s.digest=c.session_digest AND s.player=c.player
    AND s.issuer=c.issuer AND s.audience='wildbound.desktop'
    AND s.revoked_at IS NULL AND s.expires>clock_timestamp())`

// Consume all parties in the very transaction that stores the signed body.
// Failed preparation leaves all approvals untouched.
export async function consume(db,issuer,bearer,player,request,terms,txid,channel=null){
  await one(db,`UPDATE wb_pair_consent c SET consumed_by=$6 WHERE ${valid}
    AND c.packet IS NULL AND c.approved_at IS NOT NULL AND c.player=$3 AND c.session_digest=$4
    AND c.terms_digest=$5 AND c.channel IS NOT DISTINCT FROM $7::jsonb RETURNING c.asset`,
    [hash(token(request)),issuer,player,hash(token(bearer)),hash(terms),txid,channel])
}

export async function collect(db,issuer,bearer,player,request,terms,txid) {
  const {witness}=await one(db,`UPDATE wb_pair_consent c SET consumed_by=$6 WHERE ${valid}
    AND c.channel IS NULL AND c.packet IS NOT NULL AND c.witness IS NOT NULL AND c.player=$3 AND c.session_digest=$4
    AND c.terms_digest=$5 RETURNING c.witness`,
    [hash(token(request)),issuer,player,hash(token(bearer)),hash(terms),'wallet:'+txid])
  return witness
}

// The only two functions exposed to the approval page. The production
// issuer never takes a credential registry URL or a verifier from the caller.
export function consent(pool,issuer,membership=authorised,deposit=null){
  async function review({request,address}){
    const lock=lockIdentity(address,'testnet')
    return one(pool,`SELECT c.challenge,c.packet,c.channel FROM wb_pair_consent c JOIN wb_player p ON p.id=c.player
      WHERE ${valid} AND c.approved_at IS NULL AND p.network='testnet' AND p.account_lock=$3`,
      [hash(token(request)),issuer,lock])
  }

  async function approve({request,address,proof,witness}){
    const {challenge,packet,channel}=await review({request,address})
    const lock=lockIdentity(address,'testnet')
    if(packet){
      check(proof===undefined)
      const pubkey=checkedWitness(packet,witness)
      check(await membership('testnet',address,pubkey))
    }else{
      check(witness===undefined)
      await checkProof({address,challenge,network:'testnet'},proof,membership)
    }
    // Avoid holding a database lock across the credential lookup.
    const save=(db,receipt=null)=>one(db,`UPDATE wb_pair_consent c SET approved_at=clock_timestamp(),witness=$5,
      consumed_by=$6
      FROM wb_player p WHERE ${valid} AND c.approved_at IS NULL AND c.challenge=$3
      AND c.player=p.id AND p.network='testnet' AND p.account_lock=$4
      RETURNING c.asset,c.player,c.terms_digest,c.packet,c.channel`,
      [hash(token(request)),issuer,challenge,lock,witness??null,receipt])
    // Persist a signed input group immediately, even if its desktop closes
    // before the browser returns. Only the pinned operator accepts it.
    if(channel && packet)await deposit(channel,hash(request),witness,save)
    else await save(pool)
    return {approved:true}
  }

  return {review,approve}
}
