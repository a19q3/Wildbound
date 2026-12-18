import { setTimeout as delay } from 'node:timers/promises'

// No transaction spans the external handler. A stale handler cannot ack the
// new owner's lease. Consumers use the order ID and action as idempotency keys.
export async function claim(pool,actions) {
  const {rows}=await pool.query(`WITH next AS (
    SELECT ticket FROM wb_station_outbox WHERE done IS NULL AND action=ANY($1::text[])
      AND (until_at IS NULL OR until_at<=clock_timestamp())
    ORDER BY enqueued,ticket LIMIT 1 FOR UPDATE SKIP LOCKED)
    UPDATE wb_station_outbox o SET claim=gen_random_uuid(),until_at=clock_timestamp()+interval '30 seconds'
    FROM next WHERE next.ticket=o.ticket RETURNING o.id,o.ticket,o.action,o.claim`,[actions])
  return rows[0]
}

export async function ack(pool,{ticket,claim}) {
  const res=await pool.query(`UPDATE wb_station_outbox SET done=clock_timestamp() WHERE ticket=$1
    AND claim=$2 AND done IS NULL AND until_at>clock_timestamp()`,[ticket,claim])
  return res.rowCount===1
}

export async function listen(pool,handlers,signal,onError=console.error) {
  const actions=Object.keys(handlers)
  while(!signal.aborted) {
    let client,resolve,timer
    let dirty=true,broken=false
    const wake=()=>{
      dirty=true
      clearTimeout(timer)
      resolve?.()
    }
    const lost=()=>{broken=true;wake()}
    try {
      client=await pool.connect()
      client.on('error',lost).on('end',lost).on('notification',wake)
      signal.addEventListener('abort',wake)
      await client.query('LISTEN wb_station_wake')
      while(!broken && !signal.aborted) {
        if(!dirty)await new Promise(done=>{resolve=done;timer=setTimeout(done,2000)})
        if(broken || signal.aborted)break
        dirty=false
        for(;;) {
          if(broken || signal.aborted)break
          const row=await claim(pool,actions)
          if(!row)break
          try {
            await handlers[row.action](row.id)
            await ack(pool,row)
          } catch(error) {onError(error)}
        }
      }
    } catch(error) {onError(error)}
    finally {
      signal.removeEventListener('abort',wake)
      clearTimeout(timer)
      // Destroy this connection so a later pool client cannot inherit LISTEN.
      client?.release(true)
    }
    if(!signal.aborted)await delay(250)
  }
}
