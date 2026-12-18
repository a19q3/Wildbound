import { initConfig, connect, signChallenge, signRawTransaction } from '@joyid/ckb'

initConfig({name:'Wildbound',joyidAppURL:document.documentElement.dataset.joyid,requestNetwork:'nervos'})
const node=id=>document.getElementById(id)
const request=location.hash.slice(1)
history.replaceState(null,'','/approve')
const go=node('go'),skip=node('skip')
let address,challenge,packet,channel
function finish(text){
  go.hidden=skip.hidden=node('request').hidden=true
  node('title').textContent='Wildbound'
  node('help').classList.remove('spend')
  node('help').textContent=text
  node('error').textContent=''
}
async function post(op,fields){
  const response=await fetch('/v1/'+op,{method:'POST',headers:{'Content-Type':'application/json'},
    redirect:'error',body:JSON.stringify({request,address,...fields})})
  if(!response.ok)throw new Error('Request declined')
  return response.json()
}
if(!/^[A-Za-z0-9_-]{43}$/.test(request))finish('Open a fresh approval request from the game.')
skip.onclick=async()=>{
  if(channel || (challenge && /^(List|Reserve|Cancel listing for) Dewgullet /.test(challenge.split('\n')[2]))){
    go.disabled=skip.disabled=true
    try {await post('portdecline',{})}
    catch {finish('Check My orders in Wildbound for the latest status.');return}
  }
  finish('No approval sent. You can close this tab.')
  window.close()
}
go.onclick=async()=>{
  go.disabled=skip.disabled=true
  node('error').textContent=''
  try {
    if(!challenge){
      address=(await connect()).address
      const result=await post('review',{})
      challenge=result.challenge
      packet=result.packet
      channel=result.channel
      const lines=challenge.split('\n')
      const heading=lines[2]?.match(/^(.+ Dewgullet) ([0-9a-f-]{36})$/)
      node('title').textContent=heading?.[1]??'Review with JoyID'
      const amounts=lines.filter(line=>/^(Your role |Your input |Your change |Both wallet |Freeport order |Price |Seller |Buyer |Pair capacity |State capacity |Fee |Funding fee |Listing expires |Hold until |Stamina |Uphill |Disputed |Cooperative )/.test(line))
      node('summary').textContent=[heading?'Individual '+heading[2]:lines[2],...amounts].join('\n')
      node('terms').textContent=challenge
      node('request').hidden=false
      node('help').classList.toggle('spend',!!packet)
      node('help').textContent=packet?
        'This signs a test CKB transaction. It can still be submitted after the request expires.':
        'This approves a game action. It cannot spend CKB. Check the individual and the full terms before signing.'
      go.textContent=packet?'Sign test CKB transaction':'Approve this operation with JoyID'
    }else if(packet){
      const {tx,witnessIndexes}=packet
      const signed=await signRawTransaction(structuredClone(tx),address,{witnessIndexes})
      await post('approve',{witness:signed.witnesses[witnessIndexes[0]]})
      finish('Test transaction signed. Return to Wildbound to check the order.')
    }else{
      const proof=await signChallenge(challenge,address)
      await post('approve',{proof})
      finish('Approval recorded. Return to Wildbound to check the result.')
    }
  } catch {
    node('error').textContent='Unable to confirm approval. Check your account and the request status in Wildbound.'
  } finally {
    go.disabled=skip.disabled=false
  }
}
