import { createServer as https } from 'node:https'
import { createServer as http } from 'node:http'
import { isAbsolute } from 'node:path'
import { readFile } from 'node:fs/promises'
import pg from 'pg'
import { discardExpired, service } from './service.js'
import { check, networks } from './identity.js'

const { WILDBOUND_SIGNIN_ORIGIN:issuer, JOYID_NETWORK:network, TLS_KEY, TLS_CERT }=process.env
const url=new URL(issuer)
const socket=process.env.WILDBOUND_SIGNIN_SOCKET
if(socket)check(isAbsolute(socket))
const pool=new pg.Pool({max:12,statement_timeout:5000,connectionTimeoutMillis:4000})
const api=service(pool,issuer,network)
const approvals=process.env.WILDBOUND_SPORE_APPROVALS==='1'
let channel
const file=name=>readFile(new URL(name,import.meta.url))
const page=(await file('signin.html')).toString().replaceAll('JOYID_APP',networks[network].app)
const script=await file('dist/signin.js')
const style=await file('signin.css')
const home=(await file('index.html')).toString().replaceAll('JOYID_NETWORK',network)
await pool.query(await file('schema.sql').then(s=>s.toString()))
if(process.env.WILDBOUND_FREEPORT_JOURNAL==='1'){
  check(network==='testnet')
  const {freeport}=await import('./spore/freeport.js')
  await pool.query('SELECT l.id,s.agreement FROM wb_listing l LEFT JOIN wb_pair_step s ON s.txid=l.settlement LIMIT 0')
  const market=freeport(pool,issuer)
  api.freeport=market.journal
  if(approvals && process.env.WILDBOUND_FREEPORT_RPC){
    const {desktop}=await import('./spore/desktop.js')
    const {registry}=await import('./spore/registry.js')
    channel=registry(pool,issuer).channel
    await pool.query('SELECT listing FROM wb_channel_review JOIN wb_wallet_input USING(listing) LIMIT 0')
    Object.assign(api,desktop(pool,issuer,market,process.env.WILDBOUND_FREEPORT_RPC,channel))
  }
}
let approvalPage,approvalScript
if(approvals){
  check(network==='testnet')
  const {consent}=await import('./spore/consent.js')
  await pool.query((await file('spore/consent.sql')).toString())
  approvalPage=(await file('spore/approve.html')).toString().replaceAll('JOYID_APP',networks.testnet.app)
  approvalScript=await file('dist/approve.js')
  Object.assign(api,consent(pool,issuer,undefined,channel?.deposit))
}
setInterval(()=>{
  if(approvals)pool.query('DELETE FROM wb_pair_consent WHERE expires<=clock_timestamp() AND consumed_by IS NULL')
    .catch(()=>console.error('Expired approval cleanup failed'))
  discardExpired(pool).catch(()=>console.error('Expired sign-in cleanup failed'))
},15*60*1000).unref()

async function handle(req,res) {
  const send=(status,mime,body)=>{
    res.writeHead(status,{
      'Content-Type':mime,'Content-Length':Buffer.byteLength(body),'Cache-Control':'no-store',
      'Referrer-Policy':'no-referrer','X-Content-Type-Options':'nosniff',
      'Content-Security-Policy':"default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
    })
    res.end(body)
  }
  try {
    check(req.headers.host===url.host)
    if(req.method==='GET') {
      if(req.url==='/')return send(200,'text/html; charset=utf-8',home)
      if(req.url==='/healthz'){
        try {
          await pool.query('SELECT 1')
          return send(200,'application/json',JSON.stringify({network,ready:true}))
        }catch{
          return send(503,'application/json','{"ready":false}')
        }
      }
      if(approvals && req.url==='/approve')return send(200,'text/html; charset=utf-8',approvalPage)
      if(approvals && req.url==='/approve.js')return send(200,'text/javascript',approvalScript)
      if(req.url==='/signin.js')return send(200,'text/javascript',script)
      if(req.url==='/signin.css')return send(200,'text/css',style)
      if(/^\/signin\?request=[\w-]{43}$/.test(req.url))return send(200,'text/html; charset=utf-8',page)
    }
    const op=/^\/v1\/([a-z]+)$/.exec(req.url)?.[1]
    check(req.method==='POST' && !!op && Object.hasOwn(api,op))
    check(!req.headers.origin || req.headers.origin===issuer)
    check(req.headers['content-type']==='application/json')
    let length=0
    const parts=[]
    for await(const chunk of req){length+=chunk.length; check(length<=24576); parts.push(chunk)}
    const bearer=/^Bearer ([\w-]{43})$/.exec(req.headers.authorization)?.[1]
    const result=await api[op](JSON.parse(Buffer.concat(parts).toString('utf8')),bearer)
    send(200,'application/json',JSON.stringify(result))
  }catch(error){
    const conflict=error.code==='23505' && error.constraint==='wb_player_name_key_key'
    send(conflict?409:400,'application/json',JSON.stringify({error:conflict?'name_taken':'retry'}))
  }
}
// Only a private Unix socket may delegate TLS to the local reverse proxy.
const server=socket ? http(handle) : https({
  key:await readFile(TLS_KEY),cert:await readFile(TLS_CERT),minVersion:'TLSv1.2',
},handle)
server.requestTimeout=15000
if(socket){
  process.umask(0o007)
  server.listen(socket)
}else server.listen(Number(url.port||443),process.env.SIGNIN_BIND||'127.0.0.1')
