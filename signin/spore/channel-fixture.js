// Drive the authenticated desktop API. Restart the issuer between players
// and leave the first party offline while the second finishes the phase.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { hash } from '../identity.js'
import { signGroups } from './passkey-fixture.js'
import { withJournal } from './journal-fixture.js'

export async function reviewChannel({issuer,database,schema,phase,reference,terms,asset,
  addresses,sessions,keys,wallet,signer,signTerms,loginProofs,cycle,ledger,read}) {
  const {id}=await read("SELECT id FROM wb_listing WHERE status='settling'")
  const fee=phase==='fee'
  const spend=phase==='deposit' || fee
  const dir=process.env.WILDBOUND_PAIR_FRAMES
  const parties=fee?[1]:cycle?[1,0]:[0,1]
  let receipt
  for(const [index,i] of parties.entries()){
    await withJournal({issuer,database,schema,actions:true},async post=>{
      const call=(op,input)=>post(op,sessions[i],input)
      const page=await call('freeport',{view:'mine',id})
      const [row]=page.orders
      assert.equal(page.orders.length,1)
      assert.equal(row.asset,asset)
      assert.equal(row.role,i?'buyer':'seller')
      assert.equal(row.status,'settling')
      assert.equal(row.channel.phase,phase)
      assert.equal(row.channel.approved,false)
      assert.equal(row.channel.other,index===1)
      assert.equal(row.channel.reference,reference)
      if(phase==='sale' || fee){
        const shifts=Number(process.env.WILDBOUND_RESALE_SHIFTS??2)
        const work=Array(shifts).fill(['irrigate','rest']).flat().slice(0,-1)
        assert.deepEqual(row.channel.delivery.training.map(t=>t.action),
          cycle?[...work,'handover']:['carry','lift','irrigate','handover'])
        assert.equal(row.channel.delivery.revision,cycle?3+shifts*2:3)
        assert.equal(row.channel.delivery.skill,'uphill_irrigation')
      }
      if(phase==='sale')await assert.rejects(call('channelarchive',{id}))
      const {digest}=row.channel
      const ref={id,phase,digest}
      const detail=JSON.parse((await read('SELECT terms FROM wb_channel_review WHERE digest=$1',[digest])).terms.split('\n')[1])
      const input={...ref,wallet:detail.wallets[i]}
      const ask=()=>call('channelrequest',input)
      await assert.rejects(call('channelrequest',{...input,body:{}}))
      await assert.rejects(call('channelrequest',{...input,wallet:detail.wallets[1-i]}))
      await assert.rejects(call('channelrequest',{...input,digest:'0x'+'00'.repeat(32)}))
      await assert.rejects(call('channelrequest',{...input,phase:spend?'fund':'deposit'}))
      const old=await ask()
      const ticket=await ask()
      assert.equal(ticket.reference,reference)
      assert.equal(ticket.digest,digest)
      const {request}=ticket
      const address=addresses[i]
      const poll=()=>call('channelstatus',{request})
      await assert.rejects(post('review',null,{request:old.request,address}))
      await assert.rejects(post('review',null,{request,address:addresses[1-i]}))
      await assert.rejects(post('channelstatus',sessions[1-i],{request}))
      await assert.rejects(call('portstatus',{request}))
      await assert.rejects(call('channelaccept',{request,signature:'0x'}))
      assert.deepEqual(await poll(),{status:'waiting'})
      const {challenge,packet,channel}=await post('review',null,{request,address})
      assert.deepEqual(channel,ref)
      assert(challenge.includes(asset) && challenge.includes(reference) && challenge.includes(id) &&
        challenge.includes(digest.slice(2)) && challenge.includes('Fee 0.01 test CKB'))
      assert(challenge.includes(i?'Your role buyer':'Your role seller'))
      assert.equal(Boolean(packet),spend)
      const evidence={page,input,player:detail.players[i]}
      if(spend){
        assert(challenge.includes('authorises spending test cells'))
        const {tx,witnessIndexes:group}=packet
        if(!fee){
          for(const j of group)assert(challenge.includes('Your input '+j+' '+tx.inputs[j].previousOutput.txHash))
          assert.equal(challenge.includes('Your change '),!i)
        }
        if(fee){
          assert(challenge.includes('Your change ') && challenge.includes(detail.point.tx_hash))
          await assert.rejects(post('channelrequest',sessions[0],{...input,wallet:detail.wallets[0]}))
        }
        assert.deepEqual(group,fee?[3]:i?[1]:[0,2,3,4])
        const sign=party=>signGroups(tx,signer(party)===0?[group]:[[],group])
        const witness=(await sign(i))[group[0]]
        await assert.rejects(wallet.approve({request,address,proof:keys[i].proof(challenge)}))
        await assert.rejects(wallet.approve({request,address,witness:witness.slice(0,-2)}))
        await assert.rejects(wallet.approve({request,address,witness:(await sign(1-i))[group[0]]}))
        const response={request,address,witness}
        const race=await Promise.allSettled([wallet.approve(response),wallet.approve(response)])
        assert.equal(race.filter(r=>r.status==='fulfilled').length,1)
        await assert.rejects(wallet.approve(response))
        await assert.rejects(call('channelaccept',{request,signature:'0x'}))
      }else{
        assert(challenge.includes(phase==='sale'?'Uphill irrigation':'Both wallet groups signed'))
        await assert.rejects(wallet.approve({address,request,proof:loginProofs[i]}))
        await assert.rejects(wallet.approve({address,request,proof:keys[1-i].proof(challenge)}))
        const response={address,request,proof:keys[i].proof(challenge)}
        const race=await Promise.allSettled([wallet.approve(response),wallet.approve(response)])
        assert.equal(race.filter(r=>r.status==='fulfilled').length,1)
        const {message,status}=await poll()
        assert.equal(status,'approved')
        assert.equal(message,terms)
        assert.equal(digest,'0x'+hash(message).toString('hex'))
        const submit=(signature,endorsements)=>call('channelaccept',{request,signature,endorsements})
        await assert.rejects(submit(signTerms(1-i,message)))
        const {signature,endorsements}=JSON.parse(execFileSync(process.env.REPLAY,['--channel-wallet'],{
          input:JSON.stringify({message}),encoding:'utf8',
          env:{WILDBOUND_FREEPORT_PARTICIPANT:String(signer(i))}}))
        assert.equal(signature,signTerms(i,message))
        if(phase==='sale'){
          assert.equal(endorsements.length,row.work.length+1+Number(!row.disputed))
          assert(challenge.includes('publishable states'))
          await assert.rejects(submit(signature))
          await assert.rejects(submit(signature,endorsements.slice(1)))
          await assert.rejects(submit(signature,endorsements.toReversed()))
          assert.equal((await poll()).status,'approved')
        }else{
          assert.equal(endorsements,undefined)
          await assert.rejects(submit(signature,[]))
        }
        Object.assign(evidence,{message,signature,endorsements})
        const expected={status:'accepted',receipt:digest}
        const replies=await Promise.allSettled([submit(signature,endorsements),submit(signature,endorsements)])
        assert(replies.some(r=>r.status==='fulfilled' && r.value.receipt===digest))
        const accepted=await submit(signature,endorsements)
        assert.deepEqual(accepted,expected)
        if(phase==='sale'){
          if(receipt)assert.equal(accepted.receipt,receipt.digest)
          receipt={id,digest:accepted.receipt}
        }
        await assert.rejects(submit(signTerms(1-i,message),endorsements))
        if(phase==='sale')await assert.rejects(submit(signature,endorsements.toReversed()))
      }
      assert.deepEqual(await poll(),{status:'accepted',receipt:digest})
      await assert.rejects(ask())
      const [updated]=(await call('freeport',{view:'mine',id})).orders
      if(fee)assert.equal(updated.channel,undefined)
      else if(index===0){
        assert(updated.channel.approved && !updated.channel.other)
        assert.deepEqual(await call('revoke',{}),{revoked:true})
        await assert.rejects(poll())
        await assert.rejects(call('freeport',{view:'mine',id}))
        if(spend)await assert.rejects(ledger.channel.assembled(asset,reference))
        else if(phase==='sale')assert.equal((await read('SELECT agreement FROM wb_pair WHERE asset=$1',[asset])).agreement,null)
        else assert.equal((await read('SELECT count(*)::int AS n FROM wb_pair_step WHERE asset=$1 AND cycle=$2 AND seq=1',
          [asset,cycle])).n,0)
      }else if(spend)assert.equal(updated.channel.phase,'fund')
      else assert.equal(updated.channel,undefined)
      if(dir)writeFileSync(dir+'/'+phase+'-'+cycle+'-'+i+'.json',JSON.stringify(evidence))
    })
  }
  return receipt
}
