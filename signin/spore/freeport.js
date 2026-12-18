// Private devnet operator. Live cell observations come only from the CKB
// worker. Each port and the journal read the same PostgreSQL order.
import { isDeepStrictEqual as same } from 'node:util'
import { check, hash } from '../identity.js'
import { atomic, playerSession } from '../service.js'
import { consume, solicitAction } from './consent.js'
import { canonical, current, one, record, update } from './custody.js'
import { pendingWork } from './work.js'
import { growth, inspectGrowth } from './growth.js'
import { accountCell, owner } from './passkey.js'
import { approval, lock, script, transactionId } from './pair.js'

const domain='wildbound.dev.spore.v1\n'
const digest=message=>'0x'+hash(message).toString('hex')
export const uuid=value=>typeof value==='string' && /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/.test(value)
const price={currency:'CKB-shannons',price:'100000000000',market_fee:'0',fund_fee:'1000000',close_fee:'1000000'}
const clock=async db=>Number((await one(db,
  'SELECT floor(extract(epoch FROM clock_timestamp())*1000) AS ms',[])).ms)
const listed=(db,asset)=>one(db,`SELECT * FROM wb_listing WHERE asset=$1
  AND status IN ('open','held','settling') FOR UPDATE`,[asset])

const seller=p=>p.head===3?1:0

// Holds, timeouts and funding can change the order version without
// changing the assignment generation. Retire those browser prompts too.
const releaseChoices=(db,asset)=>db.query(`DELETE FROM wb_wallet_input w USING wb_listing l
  WHERE w.listing=l.id AND l.asset=$1 AND l.status IN ('open','cancelled','expired','invalidated')`,[asset])
async function retire(db,asset){
  await releaseChoices(db,asset)
  await db.query(`UPDATE wb_pair_consent SET expires=clock_timestamp()
  WHERE asset=$1 AND order_message IS NOT NULL AND consumed_by IS NULL AND expires>clock_timestamp()`,[asset])
}

async function available(db,p,live) {
  const resale=p.head===3
  check(growth(p) && !p.quarantined && (resale || (p.head===0 && p.players.length===1)) &&
    p.principal===p.players[seller(p)] && p.state.Young.taught && !p.state.Young.assigned)
  const base=await record(db,p.asset,p.head)
  base.work=await pendingWork(db,p)
  check(base.block_hash && live.genesis===p.genesis && live.tx===base.txid &&
    live.block===base.block_hash && same(live.body,base.body))
  if(resale){
    const sale=await record(db,p.asset,2)
    check(sale.block_hash && live.spore===sale.txid && live.rna===base.txid &&
      live.checkpoint===base.body.outputs_data[0] && p.progress.skill==='uphill_irrigation')
    const verified=inspectGrowth(p,3,base.body,sale,base.resolved)
    check(same(verified.progress,p.progress) && verified.holder===owner(p,1))
    base.resume={spore:sale.txid,rna:base.txid,checkpoint:live.checkpoint,snapshot:p.progress.snapshot}
    base.sale=sale
  }
  await one(db,`SELECT 1 WHERE NOT EXISTS (SELECT FROM wb_transfer
    WHERE asset=$1 AND status IN ('queued','transit'))`,[p.asset])
  return base
}

export function offer(p,base,id,expires) {
  const {body,txid,resume,sale}=base
  return {id,asset:p.asset,genesis:p.genesis,profile:p.contracts.profile,
    policy:p.contracts.policy,seller:p.principal,payout:owner(p,seller(p)),
    generation:p.generation,revision:p.revision,
    spore:script(resume?sale.body.outputs[2].type:body.outputs[0].type),
    rna:script(body.outputs[resume?0:1].type),checkpoint:body.outputs_data[resume?0:1],
    ...(resume?{resume}:{mint:txid}),...(base.work?{work:base.work.digests}:{}),
    ...price,disputed:p.contracts.disputed,expires}
}

function unchanged(p,base,row) {
  const t=row.terms
  check(p.reservation===p.nonce && BigInt(t.generation)+1n===BigInt(p.generation) &&
    BigInt(t.revision)+1n===BigInt(p.revision) && same(t,offer({...p,generation:t.generation,
      revision:t.revision},base,row.id,row.expires.getTime())))
}

async function action(db,p,actor,intent,live) {
  const {op,id,expires,version}=intent
  check(uuid(id) && ['list','hold','cancel'].includes(op))
  const base=await available(db,p,live)
  const now=await clock(db)
  if(op==='list'){
    check(actor===p.principal && !p.reservation && version===0 && Number.isSafeInteger(expires) &&
      expires>now && expires<=now+86400000)
    return {op,version,offer:offer(p,base,id,expires)}
  }
  const row=await listed(db,p.asset)
  unchanged(p,base,row)
  check(row.id===id && row.version===version && row.expires.getTime()>now)
  if(op==='cancel'){
    check(actor===p.principal && ['open','held'].includes(row.status) &&
      (!row.held_until || row.held_until.getTime()>now))
    return {op,version,offer:row.terms}
  }
  const {wallet,until}=intent
  check(actor!==p.principal && row.status==='open' && /^0x0[23][0-9a-f]{64}$/.test(wallet) &&
    wallet!==p.wallets[seller(p)] && Number.isSafeInteger(until) && until>now &&
    until<=Math.min(now+90000,row.expires.getTime()))
  const destination=p.contracts.joyid?script(await accountCell(db,actor)):lock(wallet)
  check(destination!==row.terms.payout)
  return {op,version,offer:row.terms,buyer:actor,wallet,until,...(p.contracts.joyid?{destination}:{})}
}

export function freeport(pool,issuer) {
  const session=async(db,bearer)=>(await playerSession(db,bearer,issuer,'testnet')).id

  async function request(bearer,intent,live,desktop=false) {
    return atomic(pool,async db=>{
      const actor=await session(db,bearer)
      const p=await current(db,intent.asset)
      const a=await action(db,p,actor,intent,live)
      const {op,version,offer:t}=a
      const key=a.wallet??p.wallets[seller(p)]
      if(desktop)check(p.contracts.joyid && key===intent.wallet &&
        (op==='list'?p.generation===intent.generation:t.expires===intent.expires))
      const message=domain+canonical(a)
      const deadline=desktop && op==='cancel'?(await listed(db,p.asset)).held_until?.getTime():a.until
      const title={list:'List',hold:'Reserve',cancel:'Cancel listing for'}[op]
      const consent=await solicitAction(db,issuer,bearer,p,actor,message,[
        title+' Dewgullet '+p.asset,
        'Freeport order '+t.id+' / revision '+version,
        'Channel key '+key,
        ...(t.resume?['Uphill irrigation. Stamina '+p.progress.stamina+'. Jobs '+p.progress.jobs+
          '. RNA revision '+p.progress.revision+'.','Previous settlement '+t.resume.spore,
          'Last rest '+t.resume.rna]:['Uncheckpointed home training.']),
        'Pending home evidence '+t.work.join(' '),
        'RNA checkpoint '+t.checkpoint,
        'Spore '+t.spore,'Policy '+t.policy,'Genesis '+t.genesis,
        'Price including capacity 1000 test CKB. No market fee.',
        'Seller receives 1000 test CKB at lock '+t.payout,
        'Funding fee 0.01 test CKB from seller. Closing fee 0.01 from buyer.',
        t.disputed?'Disputed exit. Publication fees are separate.':'Cooperative exit.',
        'Listing expires '+new Date(t.expires).toISOString(),
        ...(op==='hold'?['Buyer lock '+(a.destination??lock(a.wallet)),'Hold until '+new Date(a.until).toISOString()]:[]),
        'Separate signatures are required for funding and settlement.',
      ],null,desktop?deadline??t.expires:null)
      return {...consent,message}
    })
  }

  async function accept(bearer,intent,live,{request,signature}) {
    return atomic(pool,async db=>{
      const actor=await session(db,bearer)
      const p=await current(db,intent.asset)
      const a=await action(db,p,actor,intent,live)
      const {offer:t,op}=a
      const message=domain+canonical(a)
      const receipt=digest(message)
      approval(a.wallet??p.wallets[seller(p)],message,signature)
      await consume(db,issuer,bearer,actor,request,message,receipt)
      if(op==='list'){
        await one(db,`INSERT INTO wb_listing(id,asset,seller,terms,expires)
          SELECT $1,$2,$3,$4,$5 WHERE $5::timestamptz>clock_timestamp() RETURNING id`,
          [t.id,p.asset,actor,t,new Date(t.expires)])
        await update(db,p.asset,actor,p.nonce,receipt)
      }else if(op==='hold'){
        await one(db,`UPDATE wb_listing SET status='held',version=version+1,buyer=$2,wallet=$3,
          held_until=$4 WHERE id=$1 AND $4::timestamptz>clock_timestamp() RETURNING id`,
          [t.id,actor,a.wallet,new Date(a.until)])
      }else{
        await one(db,`UPDATE wb_listing SET status='cancelled',version=version+1,
          held_until=NULL,buyer=NULL,wallet=NULL WHERE id=$1 AND least(expires,held_until)>clock_timestamp()
          RETURNING id`,[t.id])
        await update(db,p.asset,actor,null,receipt)
      }
      await db.query('INSERT INTO wb_listing_action(listing,version,digest,message,signature) VALUES($1,$2,$3,$4,$5)',
        [t.id,a.version+1,receipt,message,signature])
      await retire(db,p.asset)
      return receipt
    })
  }

  // A delayed worker can only release an unsigned reservation. Pinning
  // funding and sweeping a timeout take the same locks in the same order.
  async function sweep() {
    const {rows}=await pool.query(`SELECT asset,id FROM wb_listing WHERE status IN ('open','held')
      AND least(expires,held_until)<=clock_timestamp() ORDER BY expires LIMIT 64`)
    for(const {asset,id} of rows)await atomic(pool,async db=>{
      // Another worker may already have released it and dispatched the asset.
      const active=await db.query(`SELECT FROM wb_assignment a JOIN wb_pair p USING(asset) JOIN wb_listing l USING(asset)
        WHERE a.asset=$1 AND l.id=$2 AND l.status IN ('open','held')
        AND a.purpose='stable' FOR UPDATE OF a,p`,[asset,id])
      if(!active.rowCount)return
      const p=await current(db,asset)
      const {rows:[r]}=await db.query(`UPDATE wb_listing SET version=version+1,
        status=CASE WHEN expires<=clock_timestamp() THEN 'expired' ELSE 'open' END,
        held_until=NULL,buyer=NULL,wallet=NULL WHERE id=$1 AND status IN ('open','held')
        AND least(expires,held_until)<=clock_timestamp() RETURNING status`,[id])
      if(r)await retire(db,asset)
      if(r?.status==='expired'){
        check(!p.quarantined && [0,3].includes(p.head) && p.reservation===p.nonce)
        await update(db,asset,p.principal,null,'expired:'+id)
      }
    })
  }

  async function read(bearer,{id=null,after=null,mine=false}={}) {
    check((id===null || uuid(id)) && (after===null || uuid(after)) && typeof mine==='boolean')
    await session(pool,bearer)
    await sweep()
    return atomic(pool,async db=>{
      const actor=await session(db,bearer)
      const {rows}=await db.query(`SELECT l.id,l.version,l.terms-'seller' AS terms,l.held_until,l.settlement,
        CASE WHEN p.quarantined AND (l.status='settling' OR l.settlement=s.txid AND s.cycle=p.cycle)
          THEN 'quarantined' ELSE l.status END AS status,
        s.agreement#>'{latest,progress}' AS delivery,s.agreement->'training' AS training,(p.birth->>'look')::int AS look,
        l.seller=$1 AS selling,coalesce(l.buyer=$1,false) AS buying
        FROM wb_listing l JOIN wb_pair p USING(asset) JOIN wb_assignment a USING(asset)
        LEFT JOIN wb_pair_step s ON s.txid=l.settlement
        WHERE ($2::uuid IS NULL OR l.id=$2) AND ($3::uuid IS NULL OR l.id>$3)
        AND ((NOT $4 AND l.status='open' AND l.expires>clock_timestamp() AND NOT p.quarantined
          AND p.head IN (0,3) AND a.reservation=p.nonce AND a.purpose='stable' AND a.principal=l.seller)
          OR (($4 OR $2 IS NOT NULL) AND $1 IN (l.seller,l.buyer)))
        ORDER BY l.id LIMIT 20`,[actor,id,after,mine])
      return rows
    })
  }

  // Project historical data at listing or delivery time. A later rest or
  // sale must not rewrite the description on an existing receipt.
  async function journal({view,after=null,id=null},bearer) {
    check(['market','mine'].includes(view) && (id===null || view==='mine' && after===null))
    const rows=await read(bearer,{id,after,mine:view==='mine'})
    const orders=rows.slice(0,6).map(({id,version,terms:t,selling,buying,status,settlement,delivery,training,look,held_until})=>{
      const snapshot=t.resume && Buffer.from(t.resume.snapshot.slice(2),'hex')
      const revision=Buffer.from(t.checkpoint.slice(2),'hex').readBigUInt64LE()
      const sold=status==='sold'
      const progress=sold?delivery:{
        revision:Number(revision),stamina:snapshot?snapshot[3]:80,
        jobs:snapshot?snapshot.readUInt32LE(4):0,skill:snapshot?'uphill_irrigation':null,
      }
      check(Number.isSafeInteger(progress.revision))
      check(look>=1 && look<=4)
      return {id,version,status,asset:t.asset,look,role:selling?'seller':buying?'buyer':'visitor',
        currency:t.currency,price:t.price,market_fee:t.market_fee,fund_fee:t.fund_fee,close_fee:t.close_fee,
        disputed:t.disputed,expires:t.expires,held_until:held_until?.getTime()??null,
        settlement:sold?settlement:null,...(t.work?{work:t.work}:{}),
        ...(sold && training?{history:{revision:Number(revision),stamina:snapshot?snapshot[3]:80,
          jobs:snapshot?snapshot.readUInt32LE(4):0,training}}:{}),
        revision:progress.revision,stamina:progress.stamina,skill:progress.skill,jobs:progress.jobs}
    })
    return {network:'dev',view,orders,next:rows.length>6?orders.at(-1).id:null}
  }

  // These are stable candidates, never historical or fictitious orders.
  // The private node must still confirm custody before review and commit.
  async function stable({after=null},bearer) {
    check(after===null || uuid(after))
    const actor=await session(pool,bearer)
    await sweep()
    const orders=[]
    let cursor=after
    while(orders.length<7){
      const {rows}=await pool.query(`SELECT p.asset,a.generation,a.state,(p.birth->>'look')::int AS look,
      p.contracts->'disputed' AS disputed,p.progress FROM wb_pair p JOIN wb_assignment a USING(asset)
      JOIN wb_origin o USING(asset) JOIN wb_pair_step s ON s.asset=p.asset AND s.cycle=p.cycle AND s.seq=p.head
      WHERE a.principal=$1 AND a.purpose='stable' AND a.reservation IS NULL AND a.world IS NULL
      AND ($2::uuid IS NULL OR p.asset>$2) AND NOT p.quarantined AND s.block_hash IS NOT NULL
      AND p.contracts->>'profile'='MORPHMX2' AND p.contracts->'joyid' IS NOT NULL
      AND a.state#>'{Young,birth}'=o.lineage AND coalesce(a.state#>'{Young,assigned}','false')='false'
      AND (a.state#>>'{Young,deliveries}')::bigint-coalesce((p.progress->>'jobs')::bigint,0)
        BETWEEN 1 AND CASE WHEN p.head=0 THEN 3 ELSE 4 END
      AND ((p.head=0 AND cardinality(p.players)=1 AND p.players[1]=$1 AND a.state#>>'{Young,taught}'='true')
        OR (p.head=3 AND p.players[2]=$1 AND a.state#>>'{Young,taught}'='true'))
      AND NOT EXISTS(SELECT FROM wb_transfer t WHERE t.asset=p.asset AND t.status IN ('queued','transit'))
      ORDER BY p.asset LIMIT 7`,[actor,cursor])
      for(const {progress,state,...entry} of rows){
        // An incomplete trip cannot be listed. Keep paging past it without
        // exposing the other residents, the hosted edits or the room.
        cursor=entry.asset
        const work=await pendingWork(pool,{asset:entry.asset,principal:actor,state,progress},true)
        if(!work)continue
        orders.push({...entry,...price,work:work.digests,
          status:'ready',role:'seller',version:0,id:null,expires:0,revision:progress?.revision??0,
          stamina:progress?.stamina??80,jobs:progress?.jobs??0,skill:progress?.skill??null})
        if(orders.length===7)break
      }
      if(rows.length<7)break
    }
    return {network:'dev',view:'stable',orders:orders.slice(0,6),next:orders.length>6?orders[5].asset:null}
  }

  return {request,accept,sweep,read,journal,stable}
}

// Called before the first CKB signature. A transaction with live inputs
// can remain executable past both deadlines, including during a crash.
export async function pinFunding(db,p,match,live,body,sources) {
  const base=await available(db,p,live)
  const row=await listed(db,p.asset)
  unchanged(p,base,row)
  check(row.status==='held')
  const signed=await one(db,'SELECT message FROM wb_listing_action WHERE listing=$1 AND version=$2 AND digest=$3',
    [row.id,row.version,match])
  const players=[p.principal,row.buyer],wallets=[p.wallets[seller(p)],row.wallet]
  const contracts={...p.contracts}
  if(contracts.joyid){
    const {rows}=await db.query('SELECT player,kind,point FROM wb_wallet_input WHERE match=$1',[match])
    for(const {player,kind,point} of rows){
      const i=kind==='fund_fee'?4:players.indexOf(player)
      check(same(body.inputs[i].previous_output,point))
    }
    const buyer=await accountCell(db,row.buyer)
    check(JSON.parse(signed.message.slice(domain.length)).destination===script(buyer))
    contracts.joyid=[contracts.joyid[seller(p)],buyer]
  }
  const resume=base.resume??null
  inspectGrowth({...p,players,wallets,contracts,resume},1,body,base,sources,{unsigned:true})
  const tx=transactionId(body)
  check(body.witnesses.every(w=>w==='0x'))
  await one(db,`UPDATE wb_listing SET version=version+1,status='settling',funding=$2,held_until=NULL,
    unsigned=$3 WHERE id=$1 AND held_until>clock_timestamp() AND expires>clock_timestamp()
    RETURNING id`,[row.id,tx,body])
  // Rotate the parties only once cancellation is no longer possible.
  // Keep the old steps and the signed agreement for offline verification.
  await db.query(`UPDATE wb_pair SET players=$2,wallets=$3,contracts=$4,resume=$5,
    cycle=$6,head=0,agreement=NULL,work=$7,shift=NULL WHERE asset=$1`,
    [p.asset,players,wallets,contracts,resume,p.cycle+(resume?1:0),base.work])
  await retire(db,p.asset)
  return tx
}

// Recover the exact unsigned transaction after a crash. Once the signed
// step exists the broadcast journal is the sole source for retries.
export async function resumeFunding(db,p,match) {
  check(growth(p) && p.head===0 && !p.quarantined && p.reservation===p.nonce)
  const row=await listed(db,p.asset)
  const order=await matched(db,p,row.funding)
  check(order.match===match && transactionId(row.unsigned)===row.funding)
  await one(db,'SELECT 1 WHERE NOT EXISTS (SELECT FROM wb_pair_step WHERE asset=$1 AND cycle=$2 AND seq=1)',[p.asset,p.cycle])
  return row.unsigned
}

export async function matched(db,p,funding) {
  check(p.players.length===2)
  const r=await one(db,`SELECT l.id,l.terms,h.digest AS match FROM wb_listing l
    JOIN wb_listing_action h ON h.listing=l.id AND h.version=l.version-1
    WHERE l.asset=$1 AND l.status='settling' AND l.seller=$2 AND l.buyer=$3 AND l.wallet=$4
    AND l.funding=$5 FOR UPDATE OF l`,[p.asset,...p.players,p.wallets[1],funding])
  check(same(r.terms.work,p.work.digests))
  return {id:r.id,match:r.match,price:r.terms.price,payout:r.terms.payout,work:r.terms.work}
}

export async function sold(db,p,tx) {
  await one(db,`UPDATE wb_listing SET status='sold',settlement=$2,version=version+1
    WHERE asset=$1 AND buyer=$3 AND seller=$4 AND id=$5
    AND (CASE WHEN $6 THEN status='sold' AND settlement=$2 ELSE status='settling' END)
    RETURNING id`,[p.asset,tx,p.players[1],p.players[0],p.agreement.order.id,p.quarantined])
}

export async function invalidate(db,p) {
  if(p.head===2)await db.query(`UPDATE wb_listing SET version=version+1
    WHERE asset=$1 AND status='sold' AND id=$2`,[p.asset,p.agreement.order.id])
  if([0,3].includes(p.head))await db.query(`UPDATE wb_listing SET status='invalidated',version=version+1,
    held_until=NULL,buyer=NULL,wallet=NULL WHERE asset=$1 AND status IN ('open','held')`,[p.asset])
  await releaseChoices(db,p.asset)
}
