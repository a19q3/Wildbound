// Private stdin bridge for the development chain driver.
import { readFileSync } from 'node:fs'
import { passkey, signGroups } from './passkey-fixture.js'
import { check } from '../identity.js'
import { transactionId } from './pair.js'

// SDK 1.1.4 logs the placeholder witness. Keep stdout machine-readable.
console.log=()=>{}
const {op,tx,groups}=JSON.parse(readFileSync(0,'utf8'))
check(op==='accounts' || op==='sign')
const value=op==='accounts'?[0,1].map(i=>passkey(i).args):
  {id:transactionId(tx),witnesses:await signGroups(tx,groups)}
process.stdout.write(JSON.stringify(value))
