// A choice reserves outpoints for one hold. Neither the choice nor an
// operator retry authorises a wallet signature, a new order or a new fee.
import { isDeepStrictEqual as same } from 'node:util'
import { check } from '../identity.js'
import { atomic, playerSession } from '../service.js'
import { current, one } from './custody.js'
import { devnet } from './devnet.js'
import { uuid } from './freeport.js'
import { accountCell } from './passkey.js'

const active=`SELECT l.asset,l.seller,l.buyer,h.digest AS match,p.genesis,
  CASE WHEN l.status='held' THEN 'pledge' ELSE 'close' END AS phase
  FROM wb_listing l JOIN wb_pair p USING(asset) JOIN wb_assignment a USING(asset)
  JOIN wb_listing_action h ON h.listing=l.id AND h.version=l.version-(l.status='settling')::int
  WHERE l.id=$1 AND l.version=$2 AND $3 IN (l.seller,l.buyer) AND NOT p.quarantined
  AND p.contracts->>'profile'='MORPHMX2' AND p.contracts->'joyid' IS NOT NULL
  AND a.purpose='stable' AND a.reservation=p.nonce AND a.principal=l.seller
  AND ((l.status='held' AND l.held_until>clock_timestamp() AND l.expires>clock_timestamp())
    OR (l.status='settling' AND $3=l.buyer AND p.head=1 AND p.agreement#>>'{order,match}'=h.digest
      AND p.contracts->>'disputed'='false'
      AND NOT EXISTS (SELECT FROM wb_channel_review WHERE listing=l.id AND phase='fee')
      AND NOT EXISTS (SELECT FROM wb_pair_step s WHERE s.asset=p.asset AND s.cycle=p.cycle AND s.seq=2)))`

const plain=(o,data,lock)=>o.type===null && data==='0x' && same(o.lock,lock) && BigInt(o.capacity)>=6301000000n
const deposit=r=>r==='seller'?'60000000000':'160000000000'

export function walletChoices(pool,issuer,url) {
  const node=devnet(url)
  async function describe(order,player,pick){
    const {rows:[r]}=await pool.query(active,[order.id,order.version,player])
    if(!r)return
    const {rows}=await pool.query('SELECT DISTINCT player FROM wb_wallet_input WHERE match=$1 AND kind=$2',
      [r.match,r.phase==='close'?'close_fee':'deposit'])
    const wallet={phase:r.phase,match:r.match,selected:rows.some(x=>x.player===player),
      other:rows.some(x=>x.player!==player)}
    order.wallet=wallet
    if(!pick || wallet.selected)return
    await node.network(r.genesis)
    const script=await accountCell(pool,player)
    const {objects}=await node.rpc('get_cells',{script,script_type:'lock',script_search_mode:'exact',
      filter:{script_len_range:['0x0','0x1'],output_data_len_range:['0x0','0x1']},with_data:true},'desc','0x40')
    const {rows:reserved}=await pool.query('SELECT point FROM wb_wallet_input WHERE player=$1',[player])
    const amount=deposit(order.role)
    wallet.coins=objects.filter(({output,output_data,out_point})=>plain(output,output_data,script) &&
      !reserved.some(x=>same(x.point,out_point))).map(({out_point:point,output})=>
        ({point,capacity:BigInt(output.capacity).toString()}))
      .filter(c=>r.phase==='close' || order.role==='seller' || c.capacity===amount)
      .sort((a,b)=>Number(b.capacity===amount)-Number(a.capacity===amount)).slice(0,12)
  }

  async function choose(input,bearer){
    const {id,version,match,phase,deposit:stake,fee}=input
    check(uuid(id) && Number.isSafeInteger(version) && same(input,{id,version,match,phase,deposit:stake,fee}))
    const player=(await playerSession(pool,bearer,issuer,'testnet')).id
    const args=[id,version,player]
    const r=await one(pool,active,args)
    check(phase===r.phase && match===r.match)
    const seller=player===r.seller
    const close=phase==='close'
    check(close?stake===null:stake?.capacity===deposit(seller?'seller':'buyer'))
    check(close || seller?typeof fee?.capacity==='string':fee===null)
    const choices=[['deposit',stake],[close?'close_fee':'fund_fee',fee]].filter(([,coin])=>coin!==null)
    const points=choices.map(([,coin])=>coin.point)
    for(const point of points)check(typeof point?.tx_hash==='string' && typeof point.index==='string' &&
      same(point,{tx_hash:point.tx_hash,index:point.index}))
    await node.network(r.genesis)
    const sources=await node.resolve(points)
    return atomic(pool,async db=>{
      await current(db,r.asset)
      check(same(r,await one(db,active+' FOR UPDATE OF l',args)))
      const lock=await accountCell(db,player)
      for(const [i,[kind,coin]] of choices.entries()){
        const point=points[i],index=Number(point.index)
        const out=sources[i].outputs[index]
        check(plain(out,sources[i].outputs_data[index],lock))
        const capacity=BigInt(out.capacity).toString()
        check(same(coin,{point,capacity}))
        await one(db,`INSERT INTO wb_wallet_input(listing,match,player,kind,point,capacity)
          VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT(match,player,kind) DO UPDATE SET point=EXCLUDED.point
          WHERE wb_wallet_input.point=EXCLUDED.point RETURNING listing`,[id,match,player,kind,point,capacity])
      }
      return {selected:true,match}
    })
  }
  return {describe,choose}
}
