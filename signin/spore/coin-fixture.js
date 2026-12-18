// Use the same indexer and authenticated routes as the diary. Only the
// fixture knows which cells the independent chain builder expects.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { setTimeout as wait } from 'node:timers/promises'
import { isDeepStrictEqual as same } from 'node:util'
import { withJournal } from './journal-fixture.js'

export async function selectCells({issuer,database,schema,sessions,players,cycle,read},body,close=false){
  const {id}=await read("SELECT id FROM wb_listing WHERE status=$1",[close?'settling':'held'])
  const dir=process.env.WILDBOUND_PAIR_FRAMES
  const parties=close?[1]:cycle?[1,0]:[0,1]
  for(const [index,i] of parties.entries()){
    await withJournal({issuer,database,schema,actions:true},async post=>{
      const pick={id,view:'mine',pick:true}
      await assert.rejects(post('freeport',sessions[i],{...pick,view:'market'}))
      const page=await post('freeport',sessions[i],pick)
      const [{wallet,version}]=page.orders
      assert.equal(wallet.phase,close?'close':'pledge')
      assert.equal(wallet.other,index===1)
      assert(!wallet.selected)
      const coin=k=>{
        const point=body.inputs[k].previous_output
        const found=wallet.coins.find(c=>same(c.point,point))
        assert(found,'expected input '+k+' missing from '+JSON.stringify(wallet))
        return found
      }
      const input={id,version,match:wallet.match,phase:wallet.phase,
        deposit:close?null:coin(i),fee:close?coin(3):i?null:coin(4)}
      const choose=args=>post('portchoose',sessions[i],args)
      await assert.rejects(choose({...input,version:version-1}))
      await assert.rejects(choose({...input,match:'0x'+'00'.repeat(32)}))
      await assert.rejects(choose({...input,player:players[i]}))
      await assert.rejects(post('portchoose',sessions[1-i],input))
      if(!close && !i)await assert.rejects(choose({...input,fee:input.deposit}))
      if(input.fee){
        await assert.rejects(choose({...input,fee:{...input.fee,capacity:'6400000000'}}))
        await assert.rejects(choose({...input,fee:{...input.fee,point:body.inputs[2].previous_output}}))
      }
      assert.deepEqual(await choose(input),{selected:true,match:input.match})
      if(!index && !close){
        await choose(input)
        const [r]=(await post('freeport',sessions[i],pick)).orders
        assert(r.wallet.selected && !r.wallet.coins && !r.channel)
      }
      if(dir)writeFileSync(dir+'/'+(close?'closing':'choose')+'-'+cycle+'-'+i+'.json',
        JSON.stringify({page,input,player:players[i]}))
    })
  }
  for(let n=0;n<100;n++){
    const {reference}=await read(`SELECT (SELECT reference FROM wb_channel_review
      WHERE listing=$1 AND phase=$2) AS reference`,[id,close?'fee':'deposit'])
    if(reference)return reference
    await wait(100)
  }
  assert.fail('worker did not prepare the selected inputs')
}
