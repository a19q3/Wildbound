import { test } from 'node:test'
import assert from 'node:assert/strict'
import { serializeWitnessArgs } from '@nervosnetwork/ckb-sdk-utils'
import { lockIdentity } from '../identity.js'
import { passkey, signGroups } from './passkey-fixture.js'
import { accountCell, checkedWitness, owner, verifyPasskeys, walletPacket } from './passkey.js'

const db={query:async(_,args)=>({rows:[
  {account_lock:lockIdentity(passkey(args[0]).address,'testnet')},
]})}

async function setup(parties) {
  const joyid=await Promise.all([0,1].map(i=>accountCell(db,i)))
  const p={contracts:{joyid},wallets:['channel-seller','channel-buyer']}
  const sources=parties.map(i=>({outputs:[{lock:joyid[i]}]}))
  const tx={version:'0x0',header_deps:[],cell_deps:[],outputs_data:['0x'],
    outputs:[{capacity:'0x174876e800',lock:joyid[1],type:null}],
    inputs:parties.map((_,i)=>({since:'0x0',previous_output:{index:'0x0',tx_hash:'0x'+String(i+1).repeat(64)}})),
    witnesses:parties.map(()=>'0x')}
  return {p,sources,tx}
}

test('two main keys sign distinct funding groups without sharing a signing key',async t=>{
  t.mock.method(console,'log',()=>{})
  const {p,sources,tx}=await setup([0,1,0,0,0])
  const seller=walletPacket(p,1,tx,0),buyer=walletPacket(p,1,tx,1)
  assert.notEqual(owner(p,0),owner(p,1))
  assert.deepEqual(seller.witnessIndexes,[0,2,3,4])
  assert.deepEqual(buyer.witnessIndexes,[1])
  const witnesses=await signGroups(tx,[seller.witnessIndexes,buyer.witnessIndexes])
  assert.equal(checkedWitness(seller,witnesses[0]),passkey(0).pubkey)
  assert.equal(checkedWitness(buyer,witnesses[1]),passkey(1).pubkey)
  assert.throws(()=>checkedWitness(seller,witnesses[1]))
  verifyPasskeys(p,1,{...tx,witnesses},sources)
  const swapped=[sources[1],sources[0],...sources.slice(2)]
  assert.throws(()=>verifyPasskeys(p,1,{...tx,witnesses},swapped))
  const changed=structuredClone(buyer)
  changed.tx.outputs[0].capacity='0x174876e801'
  assert.throws(()=>checkedWitness(changed,witnesses[1]))
})

test('standalone RNA signing preserves the event and commits to trailing witnesses',async t=>{
  t.mock.method(console,'log',()=>{})
  const {p,tx}=await setup([1,1])
  tx.witnesses[0]=serializeWitnessArgs({inputType:'0x010204'})
  tx.witnesses.push('0xaabb')
  const packet=walletPacket(p,3,tx,1)
  const sign=async body=>(await signGroups(body,[[],packet.witnessIndexes]))[0]
  const w=await sign(tx)
  assert.equal(checkedWitness(packet,w),passkey(1).pubkey)
  const changed=structuredClone(tx)
  changed.witnesses[0]=serializeWitnessArgs({inputType:'0x010203'})
  const other=await sign(changed)
  assert.throws(()=>checkedWitness(packet,other))
  packet.tx.witnesses[2]='0xaaaa'
  assert.throws(()=>checkedWitness(packet,w))
})
