import assert from 'node:assert/strict'
import test from 'node:test'
import { lessons, pendingWork, shift } from './work.js'

function trip(job){
  return ['teach','feed','pour','off_duty'].map((name,i)=>({
    asset:'young',keeper:'owner',campaign:'garden',epoch:String(job),
    revision:String(4*job+i),deliveries:job-Number(i<2),resource:'orun.001.'+name,
    watered:i===2?2:0,planked:true,command:(i===0 || i===3?'dew:':'carrier:')+job+'-'+i,
  }))
}

test('home commitments bind the lesson, keeper, assignment and completed shift',()=>{
  const first=trip(1)
  const digests=lessons([first],'young','owner',0)
  assert.equal(new Set([...digests,shift(first,'young','owner',1)]).size,4)
  const changed=trip(1)
  changed[3].revision='20'
  const again=lessons([changed],'young','owner',0)
  assert.deepEqual(again.slice(0,2),digests.slice(0,2))
  assert.notEqual(again[2],digests[2])
  for(const fault of [{asset:'other'},{keeper:'previous'},{campaign:'another'},
    {watered:1},{planked:false},{deliveries:2},{revision:'5'},{epoch:'0'}]){
    const bad=trip(1)
    Object.assign(bad[2],fault)
    assert.throws(()=>lessons([bad],'young','owner',0),/Request rejected/)
  }
  const third=trip(3),fourth=trip(4)
  assert.equal(lessons([third,fourth],'young','owner',2).length,3)
  assert.throws(()=>lessons([third,third],'young','owner',2),/Request rejected/)
  assert.throws(()=>lessons([third,fourth.map(e=>({...e,epoch:'2'}))],'young','owner',2),/Request rejected/)
})

test('an incomplete stable candidate is skipped only during preview',async()=>{
  const p={asset:'young',principal:'owner',state:{Young:{taught:true,deliveries:1}}}
  const db={query:async()=>({rows:trip(1).slice(0,3)})}
  assert.equal(await pendingWork(db,p,true),null)
  await assert.rejects(pendingWork(db,p),/Request rejected/)
  const offline={query:async()=>{throw new Error('offline')}}
  await assert.rejects(pendingWork(offline,p,true),/offline/)
})
