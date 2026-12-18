import { initConfig, connect, signChallenge } from '@joyid/ckb'

initConfig({name:'Wildbound',joyidAppURL:document.documentElement.dataset.joyid,requestNetwork:'nervos'})
const node=id=>document.getElementById(id)
const request=location.hash.slice(1)
history.replaceState(null,'','/approve')
const go=node('go'),skip=node('skip')
let address,challenge
function finish(text){
  go.hidden=skip.hidden=node('request').hidden=true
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
skip.onclick=()=>{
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
      node('request').textContent=challenge
      node('request').hidden=false
      node('help').textContent='Check the individual, destination and amounts. Only sign if they match your request.'
      go.textContent='Approve this operation with JoyID'
    }else{
      const proof=await signChallenge(challenge,address)
      await post('approve',{proof})
      finish('Approval recorded. Return to Wildbound to check settlement.')
    }
  } catch {
    node('error').textContent='Unable to confirm approval. Check your account and the request status in Wildbound.'
  } finally {
    go.disabled=skip.disabled=false
  }
}
