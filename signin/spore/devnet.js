// The desktop and private worker share the same canonical cell checks.
import { isDeepStrictEqual as same } from 'node:util'
import { check } from '../identity.js'
import { transactionId } from './pair.js'

export function devnet(url) {
  check(/^http:\/\/127\.0\.0\.1:[1-9]\d{0,4}$/.test(url) && new URL(url).origin===url)
  async function rpc(method,...params) {
    const response=await fetch(url,{method:'POST',redirect:'error',signal:AbortSignal.timeout(3000),
      headers:{'Content-Type':'application/json'},body:JSON.stringify({id:1,jsonrpc:'2.0',method,params})})
    check(response.ok)
    const reply=await response.json()
    check(reply.id===1 && !reply.error && reply.result!==undefined)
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
  async function transaction(txid,indices=[]) {
    const info=await rpc('get_transaction',txid)
    check(info?.tx_status.status==='committed' && info.transaction?.hash===txid)
    const {block_hash,block_number}=info.tx_status
    const {hash,...body}=info.transaction
    check(transactionId(body)===txid)
    const row={txid,block_hash,height:block_number,body}
    await confirmed(row,indices)
    return row
  }
  async function resolve(points,live=true) {
    const rows=new Map()
    for(const {tx_hash,index} of points){
      check(/^0x[0-9a-f]{64}$/.test(tx_hash) && /^0x(0|[1-9a-f][0-9a-f]{0,7})$/.test(index))
      if(!rows.has(tx_hash))rows.set(tx_hash,[])
      const list=rows.get(tx_hash)
      check(!list.includes(Number(index)))
      list.push(Number(index))
    }
    const bodies=new Map()
    for(const [id,indices] of rows){
      const {body}=await transaction(id,live?indices:[])
      bodies.set(id,{...body,hash:id})
    }
    return points.map(o=>bodies.get(o.tx_hash))
  }
  return {network,rpc,confirmed,transaction,resolve}
}
