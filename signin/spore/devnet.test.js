import assert from 'node:assert/strict'
import { test } from 'node:test'
import { devnet } from './devnet.js'
import { transactionId } from './pair.js'

const url='http://127.0.0.1:28114'
const id=n=>'0x'+String(n).repeat(64)

test('the private operator pins a local development node and genesis',async t=>{
  for(const other of ['http://127.0.0.1','http://localhost:8114',url+'/rpc','https://example.org:8114']){
    assert.throws(()=>devnet(other))
  }
  let chain='ckb_dev'
  t.mock.method(globalThis,'fetch',async (where,{body,redirect})=>{
    assert.equal(where,url)
    assert.equal(redirect,'error')
    const {method}=JSON.parse(body)
    return Response.json({id:1,result:method==='get_blockchain_info'?{chain}:id(1)})
  })
  const node=devnet(url)
  await node.network(id(1))
  await assert.rejects(node.network(id(2)))
  chain='ckb_testnet'
  await assert.rejects(node.network(id(1)))
})

test('a confirmed step must match its witnesses, canonical block and each live output',async t=>{
  const lock={code_hash:id(1),hash_type:'data2',args:'0x01'}
  const cell={lock,type:null,capacity:'0x174876e800'}
  const body={version:'0x0',header_deps:[],cell_deps:[],outputs_data:['0x','0x'],
    outputs:[cell,cell],inputs:[{since:'0x0',previous_output:{index:'0x0',tx_hash:id(2)}}],witnesses:['0x12']}
  const txid=transactionId(body),block_hash=id(3)
  const row={txid,body,block_hash,height:4}
  const info={transaction:{hash:txid,...body},tx_status:{status:'committed',block_number:'0x4',block_hash}}
  let block=block_hash,spent=false,offline=false
  t.mock.method(globalThis,'fetch',async (_,opts)=>{
    const {method,params}=JSON.parse(opts.body)
    if(offline)return new Response(null,{status:503})
    if(method==='get_block_hash'){
      assert.equal(params[0],'0x4')
      return Response.json({id:1,result:block})
    }
    if(method==='get_transaction')return Response.json({id:1,result:info})
    assert.equal(method,'get_live_cell')
    const status=spent && params[0].index==='0x1'?'dead':'live'
    return Response.json({id:1,result:{status,cell:{output:cell,data:{content:'0x'}}}})
  })
  const node=devnet(url)
  const points=['0x0','0x1'].map(index=>({index,tx_hash:txid}))
  await node.confirmed(row,[0,1])
  assert.deepEqual(await node.resolve(points),[info.transaction,info.transaction])
  await assert.rejects(node.resolve([points[0],points[0]]))
  info.transaction.witnesses=['0x34']
  assert.equal(transactionId(info.transaction),txid)
  await assert.rejects(node.confirmed(row,[0,1]))
  info.transaction.witnesses=body.witnesses
  spent=true
  await assert.rejects(node.resolve(points))
  assert.equal((await node.resolve(points,false)).length,2)
  block=id(4)
  await assert.rejects(node.resolve(points,false))
  offline=true
  await assert.rejects(node.rpc('get_block_hash','0x4'))
})
