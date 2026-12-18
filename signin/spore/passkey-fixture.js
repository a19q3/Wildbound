// Public P-256 test scalars. Only the isolated devnet uses these accounts.
import { createECDH, createPrivateKey, createPublicKey } from 'node:crypto'
import { buildSignedTx, calculateChallenge } from '@joyid/ckb'
import { serializeWitnessArgs } from '@nervosnetwork/ckb-sdk-utils'
import { device, makeAccount } from '../device-fixture.js'
import { check } from '../identity.js'
import { digest, sdkTransaction } from './pair.js'

export function passkey(i) {
  check([0,1,2].includes(i))
  const scalar=Buffer.alloc(32,11+i)
  const ecdh=createECDH('prime256v1')
  ecdh.setPrivateKey(scalar)
  const xy=ecdh.getPublicKey().subarray(1)
  const privateKey=createPrivateKey({format:'jwk',key:{
    kty:'EC',crv:'P-256',d:scalar.toString('base64url'),
    x:xy.subarray(0,32).toString('base64url'),y:xy.subarray(32).toString('base64url')}})
  const account=Buffer.from(digest(xy).slice(2,42),'hex')
  return {...device({privateKey,publicKey:createPublicKey(privateKey)}),
    address:makeAccount(account),args:'0x0001'+account.toString('hex')}
}

export async function signGroups(body,groups) {
  const tx=sdkTransaction(body)
  for(const [i,indexes] of groups.entries()){
    if(!indexes.length)continue
    if(tx.witnesses[indexes[0]]==='0x')tx.witnesses[indexes[0]]=serializeWitnessArgs({})
    const challenge=await calculateChallenge(tx,indexes)
    const proof=passkey(i).proof(challenge,'ieee-p1363')
    const hex=s=>Buffer.from(s,'base64url').toString('hex')
    buildSignedTx(tx,{...proof,signature:hex(proof.signature),message:hex(proof.message)},indexes)
  }
  return tx.witnesses
}
