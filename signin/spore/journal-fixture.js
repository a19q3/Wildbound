// Verify the desktop route on a private socket inside the two-home exercise.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { existsSync, mkdtempSync, rmSync } from 'node:fs'
import { request } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'

export async function checkJournal({issuer,database,schema,bearer,page}) {
  const dir=mkdtempSync(join(tmpdir(),'wb-book-'))
  const socketPath=join(dir,'api.sock')
  const server=spawn(process.execPath,[fileURLToPath(new URL('../server.js',import.meta.url))],{
    stdio:['ignore','ignore','inherit'],env:{...process.env,PGDATABASE:database,PGOPTIONS:'-c search_path='+schema,
      WILDBOUND_SIGNIN_ORIGIN:issuer,JOYID_NETWORK:'testnet',WILDBOUND_SIGNIN_SOCKET:socketPath,
      WILDBOUND_FREEPORT_JOURNAL:'1',WILDBOUND_SPORE_APPROVALS:'0'}})
  const closed=once(server,'close')
  const post=(path,token)=>new Promise((resolve,reject)=>{
    const query=request({socketPath,path,method:'POST',headers:{host:new URL(issuer).host,
      'content-type':'application/json',...(token?{authorization:'Bearer '+token}:{})}},res=>{
      const chunks=[]
      res.on('data',chunk=>chunks.push(chunk))
      res.on('end',()=>resolve([res.statusCode,Buffer.concat(chunks)]))
      res.on('error',reject)
    })
    query.on('error',reject)
    query.setTimeout(4000,()=>query.destroy(new Error('journal timed out')))
    query.end('{"view":"mine"}')
  })
  try {
    for(let i=0;i<100 && server.exitCode===null && !existsSync(socketPath);i++)await wait(50)
    assert(existsSync(socketPath))
    for(const [path,token] of [['/v1/freeport',null],['/v1/settle',bearer],['/v1/pin',bearer]]){
      assert.equal((await post(path,token))[0],400)
    }
    const [status,body]=await post('/v1/freeport',bearer)
    assert.equal(status,200)
    assert(body.length<=16384)
    assert.deepEqual(JSON.parse(body),page)
  } finally {
    server.kill()
    await closed
    rmSync(dir,{recursive:true,force:true})
  }
}
