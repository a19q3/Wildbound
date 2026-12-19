// A dedicated slot can start its listed world without a wake request.
// The same row lock arbitrates a resident wake, a retry and simultaneous
// launchers. Never replace a live reservation or extend its startup deadline.
export async function claimForeground(db,slot) {
  const {rows:[job]}=await db.query(`WITH next AS (
      SELECT h.campaign, (phase='idle' OR lease_until<=statement_timestamp()) AS boot
      FROM wb_home h LEFT JOIN wb_world w USING(campaign)
      WHERE ($1::text IS NULL OR h.campaign=$1)
        AND (w.campaign IS NULL OR w.listed)
        AND ((phase='pending' AND NOT settling AND NOT dispatched AND lease_until>statement_timestamp())
          OR ($1 IS NOT NULL AND w.listed AND (phase='idle' OR lease_until<=statement_timestamp())))
      ORDER BY lease_until,h.campaign LIMIT 1 FOR UPDATE OF h SKIP LOCKED)
    UPDATE wb_home h SET dispatched=true,phase='pending',settling=false,
      generation=CASE WHEN boot THEN generation+1 ELSE generation END,
      instance=CASE WHEN boot THEN gen_random_uuid() ELSE instance END,
      join_until=NULL,
      lease_until=CASE WHEN boot THEN clock_timestamp()+interval '2 minutes' ELSE lease_until END
    FROM next WHERE h.campaign=next.campaign
    RETURNING h.campaign,h.instance,h.generation`,[slot])
  return job
}
