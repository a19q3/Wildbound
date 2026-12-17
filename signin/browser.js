import { initConfig, connect, signChallenge } from '@joyid/ckb'

initConfig({name:'Wildbound',joyidAppURL:document.documentElement.dataset.joyid, requestNetwork:'nervos'})
const node=id=>document.getElementById(id)
const request=new URL(location.href).searchParams.get('request')
const go=node('go')
const skip=node('skip')
async function send(action,data,key) {
  const headers={'Content-Type':'application/json'}
  if(key) headers.Authorization='Bearer '+key
  const res=await fetch('/v1/'+action,{method:'POST',headers,body:JSON.stringify(data),redirect:'error'})
  if(!res.ok)throw new Error(res.status===409?'taken':'retry')
  return res.json()
}
let account,challenge,verified
function finish() {
  const callback=new URL(verified.callback)
  callback.searchParams.set('code',verified.code)
  callback.searchParams.set('state',verified.state)
  location.replace(callback)
}
skip.onclick=finish
go.onclick=async()=>{
  node('error').textContent=''
  go.disabled=true
  try {
    if(verified) {
      await send('choose',{name:node('name').value},verified.naming)
      return finish()
    }
    if(!challenge){
      account=await connect()
      ;({challenge}=await send('challenge',{request,address:account.address}))
      node('request').textContent=challenge
      node('request').hidden=false
      node('help').textContent='Check the sign-in request before you sign.'
      go.textContent='Sign in with JoyID'
    }else{
      const proof=await signChallenge(challenge,account.address)
      verified=await send('verify',{request,proof})
      if(!verified.unnamed)return finish()
      node('request').hidden=true
      node('help').textContent='Signed in as '+verified.name+' · Player ID '+verified.player
      node('account').hidden=false
      skip.hidden=false
      go.textContent='Save name and continue'
      node('name').focus()
    }
  }catch(error){
    node('error').textContent=verified ?
      (error.message==='taken'?'That name is taken. Try another, or skip for now.':'Check your name or skip for now.') :
      'Sign-in did not finish. Retry, or return to the game to start a fresh request.'
  }finally{go.disabled=false}
}
