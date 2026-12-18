// Operator-side settlement of one MORPHMX2 Dewgullet. Resolve inputs from
// the private node, bind the approval to the signed history, and accept
// either the agreed close or the same allocation after its challenge.
import { execFileSync } from 'node:child_process'
import { isDeepStrictEqual as same } from 'node:util'
import { check } from '../identity.js'
import { bytes, digest, identity, script, transactionId } from './pair.js'
import { owner, verifyPasskeys } from './passkey.js'

export const growth=p=>p.contracts.profile==='MORPHMX2'
export const growthSteps=['mint','fund','sale','rest']
export function deliveryTerms({revision,skill,jobs,stamina},training) {
  return {revision,skill,jobs,stamina,...(training?{training}:{})}
}
const unit=100_000_000n
const point=(tx_hash,i)=>({tx_hash,index:'0x'+i.toString(16)})
const packed=(tx,i)=>tx+Buffer.from([i,0,0,0]).toString('hex')
const role=(c,tag,id)=>({code_hash:c.market,hash_type:'data2',args:'0x'+Buffer.from(tag).toString('hex')+id.slice(2)})
const plain=(o,data,owner,amount)=>check(o.type===null && data==='0x' && script(o.lock)===owner &&
  (amount===undefined||BigInt(o.capacity)===BigInt(amount)*unit))

function replay(phase,anchor,extra={}) {
  // The binary and its mode are selected locally. Never forward a client op.
  check(['genesis','open','plan','review','verify_rest'].includes(phase))
  const input=JSON.stringify({...anchor,...extra,op:'growth',phase})
  check(input.length<131072)
  return JSON.parse(execFileSync(process.env.REPLAY,['--chain'],{input,encoding:'utf8',
    timeout:10000,stdio:['pipe','pipe','pipe']}))
}

function anchor(p,tx,i) {
  const c=p.contracts
  const [native,rna]=tx.outputs.slice(i,i+2)
  const spore=script(native.type)
  check(native.type.code_hash===c.spore && native.type.hash_type==='type' &&
    /^0x[0-9a-f]{64}$/.test(native.type.args) && digest(bytes(c.manifest))===c.policy &&
    rna.type.code_hash===c.rna && rna.type.hash_type==='data1' && rna.type.args===spore+c.policy.slice(2))
  // MORPHRN2 wraps a 200-byte native descriptor after its eight-byte tag.
  const descriptor=bytes(c.manifest).subarray(8,208)
  check(descriptor.subarray(136,168).equals(bytes(c.rule)) && descriptor.subarray(8,40).equals(bytes(c.spore)))
  return {kind:'dewgullet',keys:p.wallets,birth:p.birth,manifest:c.manifest,program:c.program,
    ...(p.resume?{resume:p.resume}:{}),
    ...(c.joyid?{owners:p.wallets.map((_,j)=>owner(p,j))}:{}),
    spore,rna:script(rna.type),native:tx.outputs_data[i],disputed:c.disputed}
}

function funded(p,fund) {
  return {...anchor(p,fund.body,1),...(p.work?{work:p.work.digests}:{}),opening:fund.body.outputs_data[0],identity:identity(p.birth),
    state_point:packed(fund.txid,0),frozen:packed(fund.txid,2),market:script(fund.body.outputs[0].type)}
}

// Only the local development issuer can draft from a pinned, funded order.
// No participant approval is included in these records.
export function draftWork(p,fund) {
  check(p.work && fund.block_hash)
  const anchor=funded(p,fund)
  return {anchor,records:replay('plan',anchor)}
}

// The seller and buyer approve this commitment before either starts a
// dispute. The final fee input and the winning State outpoint may change.
export function agree(p,fund,records) {
  const a=funded(p,fund)
  const versions=replay('review',a,{records})
  const latest=versions.at(-1)
  const {progress}=latest
  const snapshot=p.resume && bytes(p.resume.snapshot)
  const revision=p.resume?Number(bytes(p.resume.checkpoint).readBigUInt64LE()):0
  check(progress.owner===1 && progress.sequence===4 && progress.revision===revision+3 &&
    same(progress.balances,[160000000000,60000000000]) && progress.skill==='uphill_irrigation' &&
    progress.stamina===(snapshot?Math.min(snapshot[3]+7,80)-3:63) &&
    progress.jobs===(snapshot?snapshot.readUInt32LE(4)+2:1))
  // The replay program verifies this exact lesson order and each signed head.
  const actions=[...p.resume?['irrigate','rest']:['carry','lift'],
    ...p.work?['irrigate','handover']:['handover','irrigate']]
  const training=versions.map(({progress:{revision,stamina,jobs}},i)=>({action:actions[i],revision,stamina,jobs}))
  return {anchor:a,latest,records,training,spore:a.spore,rna:a.rna,checkpoint:latest.checkpoint,
    holder:owner(p,1),market:a.market}
}

function resolve(p,seq,tx,sources,extra) {
  const c=p.contracts
  const inputs=[1,5,4,2][seq]
  check(tx.inputs.length===inputs && tx.witnesses.length===inputs && sources.length===inputs &&
    tx.outputs.length===[3,4,5,2][seq] && tx.outputs.length===tx.outputs_data.length)
  check(tx.version==='0x0' && tx.header_deps.length===0 &&
    same(tx.cell_deps,[c.secp,...[...c.dependencies,...extra].map(out_point=>({out_point,dep_type:'code'}))]))
  let sum=0n
  const payer=owner(p,seq>=2?1:0)
  for(const [i,input] of tx.inputs.entries()){
    const {tx_hash,index}=input.previous_output
    const source=sources[i]
    check(transactionId(source)===tx_hash)
    const cell=source.outputs[Number(index)]
    if(i===inputs-1)plain(cell,source.outputs_data[Number(index)],payer)
    if(seq===1 && i<2)plain(cell,source.outputs_data[Number(index)],owner(p,i),i===0?600:1600)
    check(input.since===(seq===2 && c.disputed && i===0?'0x8000000000000018':'0x0'))
    sum+=BigInt(cell.capacity)
  }
  plain(tx.outputs.at(-1),tx.outputs_data.at(-1),payer)
  check(sum-tx.outputs.reduce((n,o)=>n+BigInt(o.capacity),0n)===1_000_000n)
}

export function inspectGrowth(p,seq,tx,prev,sources,{unsigned=false}={}) {
  const c=p.contracts
  const [seller,buyer]=p.wallets.map((_,i)=>owner(p,i))
  const spends=(i,j)=>check(same(tx.inputs[i].previous_output,point(prev.txid,j)))
  resolve(p,seq,tx,sources,seq===3?[point(prev.txid,2)]:[])
  if(c.joyid && !unsigned)verifyPasskeys(p,seq,tx,sources)
  if(seq===3){
    spends(0,3)
    const {anchor:a,proof}=p.agreement
    check(same(tx.outputs[0],prev.body.outputs[3]))
    const checkpoint=tx.outputs_data[0]
    const progress=replay('verify_rest',a,{shift:p.shift?.digest,point:packed(prev.txid,3),witness:tx.witnesses[0],checkpoint,proof})
    const prior=p.agreement.latest.progress
    const jobs=a.work?1:0
    check(progress.revision===prior.revision+1 && progress.stamina===Math.min(80,prior.stamina+10-jobs*3) &&
      progress.jobs===prior.jobs+jobs && progress.skill===prior.skill)
    return {spore:a.spore,rna:a.rna,holder:buyer,checkpoint,progress,...(a.work?{shift:p.shift.digest}:{})}
  }
  const i=[0,1,2][seq]
  const a=anchor(p,tx,i)
  const [native,rna]=tx.outputs.slice(i,i+2)
  const checkpoint=tx.outputs_data[i+1]
  const holder=script(native.lock)
  check(holder===script(rna.lock) && BigInt(native.capacity)===407n*unit && BigInt(rna.capacity)===350n*unit)
  const pair={spore:a.spore,rna:a.rna,holder,checkpoint}
  if(seq<2){
    const open=replay(seq===0?'genesis':'open',a)
    check((seq?open.checkpoint:open.genesis)===checkpoint && open.identity===identity(p.birth))
    if(!seq)check(holder===seller)
    else {
      if(p.resume){
        check(prev.txid===p.resume.rna && same(tx.inputs[2].previous_output,point(p.resume.spore,2)))
        spends(3,0)
        const sale=sources[2],rest=sources[3]
        check(same(rest.outputs,prev.body.outputs) && same(rest.inputs[0].previous_output,point(p.resume.spore,3))
          && same(sale.outputs[2].type,native.type) && same(rest.outputs[0].type,rna.type)
          && script(sale.outputs[2].lock)===seller && script(rest.outputs[0].lock)===seller
          && sale.outputs_data[2]===a.native && rest.outputs_data[0]===checkpoint)
      }else{
        spends(2,0)
        spends(3,1)
        check(same(anchor(p,prev.body,0),a))
      }
      const state=tx.outputs[0],market=script(state.type)
      check(state.type.code_hash===c.market && state.type.hash_type==='data2' &&
        same(state.lock,role(c,'RNAMKT01',market)) && same(native.lock,role(c,'RNAVLT01',market)) &&
        BigInt(state.capacity)===2200n*unit && tx.outputs_data[0]===open.state)
    }
    return pair
  }

  const {latest,anchor:opened}=p.agreement
  spends(1,1)
  spends(2,2)
  check(same(opened,funded(p,prev)) && same(a,anchor(p,prev.body,1)))
  check(holder===buyer && latest.checkpoint===checkpoint && latest.witness===tx.witnesses[2])
  plain(tx.outputs[0],tx.outputs_data[0],seller,1600)
  plain(tx.outputs[1],tx.outputs_data[1],buyer,600)
  const proof={checkpoint,witness:tx.witnesses[2],authorization:latest.close}
  if(c.disputed){
    const challenge=sources[0]
    check(tx.inputs[0].previous_output.index==='0x0' && same(challenge.outputs[0],prev.body.outputs[0])
      && challenge.outputs_data[0]===latest.state && challenge.witnesses[0]===latest.publish
      && challenge.witnesses[2]===latest.witness && tx.witnesses[0]===latest.finalize)
    Object.assign(proof,{publication:latest.state,authorization:latest.publish,finalize:latest.finalize})
  }else {
    spends(0,0)
    check(tx.witnesses[0]===latest.close)
  }
  return {...pair,progress:latest.progress,proof}
}

// Construct the two transactions from outpoints and approved terms. The
// registry independently inspects the result before any wallet can sign.
function draft(c,points,sources,outputs,outputs_data,witnesses) {
  const fee=points.at(-1)
  const coin=sources.at(-1).outputs[Number(fee.index)]
  const change=BigInt(coin.capacity)-1_000_000n
  check(change>=63n*unit)
  return {version:'0x0',header_deps:[],
    inputs:points.map(previous_output=>({previous_output,since:'0x0'})),
    cell_deps:[c.secp,...c.dependencies.map(out_point=>({out_point,dep_type:'code'}))],
    outputs:[...outputs,{...coin,capacity:'0x'+change.toString(16)}],
    outputs_data:[...outputs_data,'0x'],witnesses}
}

export function buildFunding(p,points,sources) {
  const c=p.contracts
  const [seller]=points
  const index=Buffer.alloc(4)
  index.writeUInt32LE(Number(seller.index))
  // CKB Type ID commits to the first serialized CellInput and output zero.
  const args=digest(Buffer.concat([Buffer.alloc(8),bytes(seller.tx_hash),index,Buffer.alloc(8)]))
  const type={code_hash:c.market,hash_type:'data2',args}
  const id=script(type)
  const shell={type,lock:role(c,'RNAMKT01',id),capacity:'0x'+(2200n*unit).toString(16)}
  const lock=role(c,'RNAVLT01',id)
  const pair=[2,3].map(i=>({...sources[i].outputs[Number(points[i].index)],lock}))
  const data=[2,3].map(i=>sources[i].outputs_data[Number(points[i].index)])
  const tx=draft(c,points,sources,[shell,...pair],['0x',...data],Array(5).fill('0x'))
  tx.outputs_data[0]=replay('open',anchor(p,tx,1)).state
  return tx
}

export function buildClose(p,fund,points,sources) {
  const c=p.contracts
  const {latest}=p.agreement
  check(!c.disputed && same(agree(p,fund,p.agreement.records).latest,latest))
  const [seller,buyer]=c.joyid
  const pay=(amount,lock)=>({capacity:'0x'+(amount*unit).toString(16),lock,type:null})
  const pair=fund.body.outputs.slice(1,3).map(o=>({...o,lock:buyer}))
  const tx=draft(c,points,sources,[pay(1600n,seller),pay(600n,buyer),...pair],
    ['0x','0x',fund.body.outputs_data[1],latest.checkpoint],[latest.close,'0x',latest.witness,'0x'])
  inspectGrowth(p,2,tx,fund,sources,{unsigned:true})
  return tx
}
