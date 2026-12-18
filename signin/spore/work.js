// Only committed hosted edits can back Wildbound's development issuer.
// Keep locations and account IDs private. The RNA action contains one
// domain-separated digest, checked against the archived source on replay.
import { hash } from '../identity.js'
import { canonical } from './custody.js'

class IncompleteShift extends Error {}
function check(ok){
  if(!ok)throw new IncompleteShift('Request rejected')
}

const commit=(lesson,events)=>'0x'+hash('wildbound.orun.work.v1\n'+canonical({lesson,events})).toString('hex')

function checked(events,asset,keeper,job){
  check(Array.isArray(events) && events.length===4)
  const expected=['teach','feed','pour','off_duty']
  for(const [i,e] of events.entries()){
    const prev=events[i-1]
    check(e && e.asset===asset && e.keeper===keeper && e.resource==='orun.001.'+expected[i] &&
      e.deliveries===job-Number(i<2) && e.watered===(i===2?2:0) &&
      (i!==2 || e.planked===true) && typeof e.command==='string' &&
      e.command.startsWith(i===1 || i===2?'carrier:':'dew:') &&
      /^[1-9][0-9]{0,18}$/.test(e.epoch) && /^[1-9][0-9]{0,18}$/.test(e.revision) &&
      (!prev || e.campaign===prev.campaign && BigInt(e.epoch)>=BigInt(prev.epoch) &&
        BigInt(e.revision)>BigInt(prev.revision)))
  }
  return events
}

export async function episode(db,asset,keeper,job){
  // Find a specific full uphill pour, its most recent assignment, the
  // corresponding departure and the first release. Reject partial trips.
  const {rows}=await db.query(`SELECT w.individual::text AS asset,w.campaign,w.revision,
    e.epoch,e.actor AS keeper,e.command_id AS command,e.resource,
    w.deliveries::text,w.watered,w.planked
    FROM orun_companion_work w JOIN orun_edits e USING(campaign,revision)
    JOIN orun_rooms r USING(campaign) JOIN wb_home h USING(campaign)
    WHERE w.individual=$1 AND e.actor=$2 AND r.official AND w.deliveries IN ($3,$4)
    ORDER BY h.campaign,w.revision`,[asset,keeper,job-1,job])
  for(const e of rows)e.deliveries=Number(e.deliveries)
  const pours=rows.filter(e=>e.resource==='orun.001.pour' && e.deliveries===job)
  check(pours.length===1)
  const home=rows.filter(e=>e.campaign===pours[0].campaign)
  const i=home.indexOf(pours[0])
  check(i>=2)
  return checked(home.slice(i-2,i+2),asset,keeper,job)
}

// One shift contributes one job. Each subsequent assignment follows a
// recorded release. Reserve two initial events for learning the route.
export function lessons(episodes,asset,keeper,jobs){
  check(Array.isArray(episodes) && episodes.length>=1 && episodes.length<=(jobs?4:3))
  const result=[]
  let last
  for(const [i,episode] of episodes.entries()){
    const trip=checked(episode,asset,keeper,jobs+i+1)
    if(last){
      check(last[0].campaign===trip[0].campaign && BigInt(last[3].epoch)<=BigInt(trip[0].epoch) &&
        BigInt(last[3].revision)<BigInt(trip[0].revision))
      result.push(commit('rest',last.slice(2)))
    }else if(!jobs){
      result.push(commit('carry',trip.slice(0,2)),commit('lift',trip.slice(0,3)))
    }
    result.push(commit('irrigate',trip))
    last=trip
  }
  return result
}

export function shift(events,asset,keeper,job){
  return commit('work_and_rest',checked(events,asset,keeper,job))
}

export async function pendingWork(db,p,preview=false){
  try{return await collect(db,p)}
  catch(error){
    if(preview && error instanceof IncompleteShift)return null
    throw error
  }
}

async function collect(db,p){
  const jobs=p.progress?.jobs??0
  const count=p.state.Young.deliveries-jobs
  check(p.state.Young.taught && Number.isInteger(count) && count>=1 && count<=(jobs?4:3))
  const records=[]
  for(let i=1;i<=count;i++)records.push(await episode(db,p.asset,p.principal,jobs+i))
  return {records,digests:lessons(records,p.asset,p.principal,jobs)}
}

export async function completedShift(db,p){
  const keeper=p.players[1],job=p.agreement.latest.progress.jobs+1
  check(p.head===2 && p.principal===keeper && p.state.Young.deliveries===job)
  const events=await episode(db,p.asset,keeper,job)
  return {events,digest:shift(events,p.asset,keeper,job)}
}
