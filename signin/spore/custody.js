// Serialize market decisions and chain receipts on the same idle assignment.
import { check } from '../identity.js'

export async function one(db,sql,args) {
  const {rows}=await db.query(sql,args)
  check(rows.length===1)
  return rows[0]
}
export const record=(db,asset,seq)=>one(db,'SELECT * FROM wb_pair_step WHERE asset=$1 AND seq=$2',[asset,seq])
export const canonical=value=>JSON.stringify(value,(_,v)=>v && typeof v==='object' && !Array.isArray(v)
  ? Object.fromEntries(Object.keys(v).sort().map(k=>[k,v[k]])):v)

export async function current(db,asset) {
  return one(db,`SELECT p.*,a.principal,a.reservation,a.generation,a.revision,a.state,o.spore FROM wb_pair p
    JOIN wb_assignment a USING(asset) JOIN wb_origin o USING(asset)
    WHERE asset=$1 AND a.purpose='stable' AND a.world IS NULL AND a.state#>'{Young,birth}'=o.lineage FOR UPDATE OF a,p`,[asset])
}

export async function update(db,asset,holder,reservation,receipt,taught=false) {
  await one(db,`UPDATE wb_assignment SET principal=$2,reservation=$3,receipt=$4,
    generation=generation+1,revision=revision+1,
    state=CASE WHEN $5 THEN jsonb_set(state,'{Young,taught}','true',false) ELSE state END
    WHERE asset=$1 AND purpose='stable' RETURNING generation`,[asset,holder,reservation,receipt,taught])
}
