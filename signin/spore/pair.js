// Check the exact experimental Spore v3 + RNA envelope independently of
// the transaction builder. Only the private development policy is supported.
import { createPublicKey, verify } from 'node:crypto'
import { blake160, blake2b, PERSONAL, rawTransactionToHash, scriptToHash, systemScripts } from '@nervosnetwork/ckb-sdk-utils'
import { isDeepStrictEqual as same } from 'node:util'
import { check } from '../identity.js'

export const steps=['mint','enter','retire','purchase']
export const bytes=x=>Buffer.from(x.slice(2),'hex')
export const digest=b=>'0x'+blake2b(32,null,null,PERSONAL).update(b).digest('hex')
export const lock=pub=>scriptToHash({codeHash:systemScripts.SECP256K1_BLAKE160.codeHash,
  hashType:'type',args:'0x'+blake160(pub,'hex')})
export const script=s=>scriptToHash({codeHash:s.code_hash,hashType:s.hash_type,args:s.args})
const capacity=o=>BigInt(o.capacity)
const ckb=100_000_000n

export function approval(publicKey,message,signature) {
  check(/^0x0[23][0-9a-f]{64}$/.test(publicKey) && /^0x[0-9a-f]{128}$/.test(signature))
  const key=createPublicKey({format:'der',type:'spki',key:Buffer.concat([
    Buffer.from('3036301006072a8648ce3d020106052b8104000a032200','hex'),bytes(publicKey)])})
  check(verify('sha256',Buffer.from(message),{key,dsaEncoding:'ieee-p1363'},bytes(signature)))
}

export function identity(b) {
  const look=Buffer.alloc(2)
  look.writeUInt16LE(b.look)
  check(b.kind==='dewgullet' && b.rules===1)
  return digest(Buffer.concat([Buffer.from('wildbound.birth.v1'),Buffer.from([1,0,0]),
    Buffer.from(b.individual),Buffer.from(b.origin),Buffer.from(b.lineage),look]))
}

// The SDK uses camel case and the CKB JSON RPC uses snake case.
export function sdkTransaction(body) {
  const convert=v=>{
    if(Array.isArray(v))return v.map(convert)
    if(!v || typeof v!=='object')return v==='dep_group'?'depGroup':v
    return Object.fromEntries(Object.entries(v).map(([k,value])=>
      [k.replace(/_([a-z])/g,(_,c)=>c.toUpperCase()),convert(value)]))
  }
  return convert(body)
}

export function transactionId(body) {
  return rawTransactionToHash(sdkTransaction(body))
}

// Recompute the funding outpoint from the resolved transaction, including
// its exact wallet change. All monetary values stay in integer shannons.
export function fee(pair,seq,body,funding,previous) {
  const pos=seq<2?0:body.inputs.length-1
  const {tx_hash,index}=body.inputs[pos].previous_output
  check(transactionId(funding)===tx_hash)
  const coin=funding.outputs[Number(index)]
  const change=body.outputs.at(-1)
  for(const cell of [coin,change])check(cell.type===null && script(cell.lock)===lock(pair.wallets[seq===3?1:0]))
  check(funding.outputs_data[Number(index)]==='0x' && body.outputs_data.at(-1)==='0x')
  const incoming=body.inputs.reduce((sum,input,i)=>{
    if(i===pos)return sum+capacity(coin)
    const p=input.previous_output
    check(p.tx_hash===previous.txid)
    return sum+capacity(previous.body.outputs[Number(p.index)])
  },0n)
  const difference=incoming-body.outputs.reduce((sum,output)=>sum+capacity(output),0n)
  check(difference===1_000_000n)
  return String(difference)
}

// The observer resolves all funding inputs and checks CKB script execution.
// The registry enforces the operation, native identity, payout and succession.
export function inspect(pair,seq,body,previous) {
  const {contracts:c,wallets,birth}=pair
  check(same(body.cell_deps,[c.secp,...c.dependencies.map(out_point=>({out_point,dep_type:'code'}))]))
  const [first,second]=wallets.map(lock)
  const i=seq===1 || seq===2?1:0
  const [native,rna]=body.outputs.slice(i,i+2)
  const [data,raw]=body.outputs_data.slice(i,i+2)
  const tag=bytes(data)
  const checkpoint=bytes(raw)
  const spore=script(native.type)
  check(body.outputs.length===(seq===0?3:4) && body.inputs.length===[1,3,4,3][seq])
  check(native.type.code_hash===c.spore && native.type.hash_type==='type' &&
    rna.type.code_hash===c.rna && rna.type.hash_type==='data1' && rna.type.args===spore+c.policy.slice(2))
  check(capacity(native)===407n*ckb && capacity(rna)===350n*ckb)
  check(tag.length===185 && tag.subarray(20,117).toString()==='application/x-morph-rna;mutant[]='+c.rule.slice(2) &&
    tag.subarray(121).equals(Buffer.concat([bytes(c.policy),bytes(identity(birth))])))
  check(checkpoint.length===96 && checkpoint.readUInt16LE()===2 && checkpoint.readUInt16LE(2)===(seq===1?1:0)
    && checkpoint.readBigUInt64LE(4)===BigInt(seq) && checkpoint.readBigUInt64LE(12)===(seq>=2?3n:0n)
    && checkpoint.readUInt16LE(20)===(seq>=2?63:80))
  const holder=script(native.lock)
  check(holder===script(rna.lock))
  if(seq===1){
    const config=bytes(body.outputs_data[0])
    check(native.lock.code_hash===c.vault && native.lock.hash_type==='data1' &&
      body.outputs[0].lock.code_hash===c.state && capacity(body.outputs[0])===800n*ckb &&
      config.subarray(0,8).toString()==='MORPHSP1' && config.subarray(8,40).equals(bytes(pair.genesis)) &&
      config.subarray(72,138).equals(Buffer.concat(wallets.map(bytes))))
  }else check(holder===(seq===3?second:first))
  if(seq===2)check(capacity(body.outputs[0])===800n*ckb && script(body.outputs[0].lock)===first)
  if(seq>0){
    const prev=seq===1?0:1
    for(const j of [0,1]){
      const p=body.inputs[(seq===3?0:1)+j].previous_output
      check(p.tx_hash===previous.txid && Number(p.index)===prev+j)
    }
    check(script(previous.body.outputs[prev].type)===spore && previous.body.outputs_data[prev]===data)
    if(seq===2){
      const state=body.inputs[0].previous_output
      check(state.tx_hash===previous.txid && Number(state.index)===0)
    }
    if(seq===3){
      const unchanged=bytes(previous.body.outputs_data[2])
      unchanged.writeBigUInt64LE(3n,4)
      const payout=body.outputs[2]
      check(unchanged.equals(checkpoint) && script(payout.lock)===first &&
        capacity(payout)===1000n*ckb && payout.type===null && body.outputs_data[2]==='0x')
    }
  }
  return {spore,rna:script(rna.type),holder,index:i,checkpoint:raw}
}
