// Generated testnet-shaped credentials for isolated issuer tests only.
import { generateKeyPairSync, randomBytes, sign } from 'node:crypto'
import { hash } from './identity.js'
import { getJoyIDLockScript } from '@joyid/ckb'
import { scriptToAddress } from '@nervosnetwork/ckb-sdk-utils'

export const makeAccount=(args=randomBytes(20))=>scriptToAddress({...getJoyIDLockScript(false),args:'0x0001'+args.toString('hex')},false)
export function device({publicKey,privateKey}=generateKeyPairSync('ec',{namedCurve:'prime256v1'})){
  const pubkey=publicKey.export({format:'der',type:'spki'}).subarray(-64).toString('hex')
  return {pubkey,proof(challenge,dsaEncoding='der'){
    const auth=Buffer.concat([hash('joyid.dev'),Buffer.from([5,0,0,0,1])])
    const client=Buffer.from(JSON.stringify({type:'webauthn.get',origin:'https://testnet.joyid.dev',
      challenge:Buffer.from(challenge).toString('base64url')}))
    return {challenge,alg:-7,keyType:'main_key',pubkey,message:Buffer.concat([auth,client]).toString('base64url'),
      signature:sign('sha256',Buffer.concat([auth,hash(client)]),{key:privateKey,dsaEncoding}).toString('base64url')}
  }}
}
