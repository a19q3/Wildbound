// Experimental JoyID main-key profile. Public testnet Type scripts identify
// accounts. The private chain uses the pinned code bytes under Data2.
import { createPublicKey, verify } from 'node:crypto'
import { getJoyIDLockScript } from '@joyid/ckb'
import { serializeScript, serializeWitnessArgs } from '@nervosnetwork/ckb-sdk-utils'
import { check, hash, networks } from '../identity.js'
import { bytes, digest, lock, script, sdkTransaction, transactionId } from './pair.js'
import { one } from './custody.js'

const program='0x7821abbf9119f9accc9ba81c4f5d90b69afc4efeaf5886ecf31b2198b10806b7'
const profile=args=>({code_hash:program,hash_type:'data2',args})

export async function accountCell(db,actor) {
  const {account_lock:account}=await one(db,
    "SELECT account_lock FROM wb_player WHERE id=$1 AND network='testnet' FOR SHARE",[actor])
  const args='0x'+account.subarray(-22).toString('hex')
  check(/^0x0001[0-9a-f]{40}$/.test(args) &&
    bytes(serializeScript({...getJoyIDLockScript(false),args})).equals(account))
  return profile(args)
}

export function owner(p,i) {
  const cells=p.contracts.joyid
  if(cells===undefined)return lock(p.wallets[i])
  check(Array.isArray(cells) && cells.length===p.wallets.length)
  const cell=cells[i]
  check(cell.code_hash===program && cell.hash_type==='data2' && /^0x0001[0-9a-f]{40}$/.test(cell.args))
  return script(cell)
}

function lengthPrefixed(data) {
  const size=Buffer.alloc(8)
  size.writeBigUInt64LE(BigInt(data.length))
  return Buffer.concat([size,data])
}

// Independently reconstruct the SDK's SighashAll challenge. The RNA
// input_type field and the rest of the group remain in the preimage.
function verifyGroup(tx,indices,cell) {
  const [first,...others]=indices
  const w=bytes(tx.witnesses[first])
  check(w.length>186 && w.readUInt32LE()===w.length && w.readUInt32LE(4)===16)
  const end=w.readUInt32LE(8)
  check(end>186 && end===20+w.readUInt32LE(16) && end<=w.length && w[20]===1)
  const key=w.subarray(21,85),sig=w.subarray(85,149),auth=w.subarray(149,186),client=w.subarray(186,end)
  check(cell.args==='0x0001'+digest(key).slice(2,42))
  const offset=w.readUInt32LE(12)
  check(offset>=end && offset<=w.length)
  const field=(a,b)=>{
    if(a===b)return '0x'
    check(b-a>=4 && w.readUInt32LE(a)===b-a-4)
    return '0x'+w.subarray(a+4,b).toString('hex')
  }
  const template=bytes(serializeWitnessArgs({lock:'0x'+'00'.repeat(129),
    inputType:field(end,offset),outputType:field(offset,w.length)}))
  const tail=[...others.map(i=>tx.witnesses[i]),...tx.witnesses.slice(tx.inputs.length)]
  const message=digest(Buffer.concat([bytes(transactionId(tx)),lengthPrefixed(template),
    ...tail.map(hex=>lengthPrefixed(bytes(hex)))])).slice(2)
  const data=JSON.parse(client.toString('utf8'))
  const site=networks.testnet.app
  const rp=auth.subarray(0,32)
  check(data.type==='webauthn.get' && data.origin===site && !data.crossOrigin &&
    (auth[32]&5)===5 && [new URL(site).hostname,'joyid.dev'].some(host=>hash(host).equals(rp)) &&
    data.challenge===Buffer.from(message).toString('base64url'))
  const publicKey=createPublicKey({format:'jwk',key:{kty:'EC',crv:'P-256',
    x:key.subarray(0,32).toString('base64url'),y:key.subarray(32).toString('base64url')}})
  check(verify('sha256',Buffer.concat([auth,hash(client)]),{key:publicKey,dsaEncoding:'ieee-p1363'},sig))
  return key.toString('hex')
}

const indices=[[[0],[]],[[0,2,3,4],[1]],[[],[3]],[[],[0,1]]]

export function walletPacket(p,seq,body,party) {
  // Only the registry can create requests, after resolving inputs and
  // checking the transaction. Dispute fee inputs stay with the closer.
  check(p.contracts.joyid && ([0,1,3].includes(seq) || seq===2 && party===1 && !p.contracts.disputed))
  const witnessIndexes=indices[seq][party]
  check(witnessIndexes?.length)
  const tx=sdkTransaction(body)
  const first=witnessIndexes[0]
  if(tx.witnesses[first]==='0x')tx.witnesses[first]=serializeWitnessArgs({})
  return {tx,witnessIndexes,cell:p.contracts.joyid[party]}
}

export function checkedWitness({tx,witnessIndexes,cell},witness) {
  check(typeof witness==='string' && /^0x(?:[0-9a-f]{2})+$/.test(witness) && witness.length<=16384)
  const first=witnessIndexes[0]
  const previous=bytes(tx.witnesses[first]),next=bytes(witness)
  check(next.length>=16 && previous.length>=16 && previous.readUInt32LE(8)===16)
  // Only WitnessArgs.lock may change, including when the first input
  // carries a signed RNA event. Preserve both optional type fields.
  for(const offset of [8,12])check(next.readUInt32LE(offset)-previous.readUInt32LE(offset)===
    next.length-previous.length)
  check(previous.subarray(16).equals(next.subarray(next.readUInt32LE(8))))
  const witnesses=tx.witnesses.slice()
  witnesses[first]=witness
  return verifyGroup({...tx,witnesses},witnessIndexes,cell)
}

export function verifyPasskeys(p,seq,tx,sources) {
  const groups=p.contracts.joyid.map(()=>[])
  for(const [i,{previous_output:point}] of tx.inputs.entries()){
    const holder=script(sources[i].outputs[Number(point.index)].lock)
    const party=groups.findIndex((_,j)=>owner(p,j)===holder)
    if(party>=0)groups[party].push(i)
  }
  const expected=indices[seq]
  for(const [i,group] of groups.entries()){
    check(group.join()===expected[i].join())
    if(group.length)verifyGroup(tx,group,p.contracts.joyid[i])
  }
}
