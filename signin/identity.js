import { createHash, randomBytes } from 'node:crypto'
import { getJoyIDLockScript, verifySignature } from '@joyid/ckb'
import { addressToScript, scriptToAddress, serializeScript } from '@nervosnetwork/ckb-sdk-utils'
import { caseFold } from 'unicode-case-folding'

export const hash = value => createHash('sha256').update(value).digest()
export const secret = () => randomBytes(32).toString('base64url')
export const token = value => {
  check(typeof value === 'string' && /^[A-Za-z0-9_-]{43}$/.test(value) &&
    Buffer.from(value, 'base64url').toString('base64url') === value)
  return value
}
export function check(ok) {
  if (!ok) throw new Error('Request rejected')
}

export function nameKey(display) {
  check(typeof display === 'string' && Buffer.byteLength(display) <= 32 &&
    /^[\p{Letter}\p{Number}_-]{3,24}$/u.test(display) &&
    !/\p{Default_Ignorable_Code_Point}/u.test(display))
  const key = caseFold(display.normalize('NFKC')).normalize('NFKC')
  check(/^[\p{Letter}\p{Number}\p{Mark}_-]{3,32}$/u.test(key) &&
    !/^(keeper[-_]?|wildbound|joyid|admin|moderator|server|system|support|singleplayer)/u.test(key))
  return key
}

export const networks = Object.freeze({
  testnet: { app:'https://testnet.joyid.dev', api:'https://api.testnet.joyid.dev/api/v1' },
  mainnet: { app:'https://app.joy.id', api:'https://api.joy.id/api/v1' },
})

export function lockIdentity(address, network) {
  check(Object.hasOwn(networks, network) && typeof address === 'string' && address.length <= 160)
  const script = addressToScript(address)
  const mainnet = network === 'mainnet'
  const expected = getJoyIDLockScript(mainnet)
  check(script.codeHash === expected.codeHash && script.hashType === expected.hashType &&
    /^0x[0-9a-f]{44}$/.test(script.args) && scriptToAddress(script,mainnet) === address)
  return Buffer.from(serializeScript(script).slice(2),'hex')
}

// A signature proves possession. Query the network's JoyID registry for
// current membership separately. Never trust a client-supplied registry URL.
export async function authorised(network, address, pubkey) {
  const response = await fetch(networks[network].api + '/credentials/' + encodeURIComponent(address), {
    signal: AbortSignal.timeout(5000), redirect:'error', cache:'no-store',
  })
  check(response.ok)
  const {credentials} = await response.json()
  return Array.isArray(credentials) && credentials.some(c =>
    c.ckb_address === address && typeof c.public_key === 'string' &&
    /^(?:0x|04)[0-9a-f]{128}$/i.test(c.public_key) && c.public_key.slice(2).toLowerCase() === pubkey)
}

export async function checkProof(request, proof, membership=authorised) {
  const {network, address, challenge} = request
  const identity = lockIdentity(address,network)
  check(proof && proof.challenge === challenge && proof.alg === -7 &&
    ['main_key','sub_key'].includes(proof.keyType) && /^[a-f0-9]{128}$/.test(proof.pubkey))
  for (const field of [proof.signature,proof.message]) {
    check(typeof field==='string' && /^[a-z0-9_-]{1,8192}$/i.test(field))
  }
  const message=Buffer.from(proof.message,'base64url')
  const data=JSON.parse(message.subarray(37).toString('utf8'))
  const origin=networks[network].app
  check(data.type==='webauthn.get' && data.origin===origin && !data.crossOrigin &&
    (message[32]&5)===5 && data.challenge===Buffer.from(challenge).toString('base64url'))
  const host=new URL(origin).hostname
  check([host,host.split('.').slice(-2).join('.')].some(rp=>hash(rp).equals(message.subarray(0,32))))
  check(await verifySignature(proof))
  check(await membership(network,address,proof.pubkey))
  return identity
}
