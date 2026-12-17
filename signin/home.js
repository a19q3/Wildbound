import { check } from './identity.js'

// Lock the world first in every control operation. Workers take the same
// lock before changing the settlement, including on a cold restore.
export async function lock(db,campaign) {
  const {rows:[home]}=await db.query(`SELECT *,lease_until>clock_timestamp() AS live
    FROM wb_home WHERE campaign=$1 FOR UPDATE`,[campaign])
  check(home)
  return home
}
export async function role(db,home,player) {
  if(home.administrator===player)return 'administrator'
  const {rows:[member]}=await db.query(
    'SELECT role FROM wb_member WHERE campaign=$1 AND player=$2',[home.campaign,player])
  check(member)
  return member.role
}

export async function provision(db,actor) {
  const {rows:[home]}=await db.query(`INSERT INTO wb_home(administrator) VALUES($1)
    ON CONFLICT(administrator) DO UPDATE SET administrator=excluded.administrator
    RETURNING campaign,administrator`,[actor])
  const {rows:members}=await db.query(
    'SELECT player,role FROM wb_member WHERE campaign=$1 ORDER BY seat',[home.campaign])
  return {...home,members}
}

export async function setMember(db,actor,network,{campaign,player,role}) {
  const home=await lock(db,campaign)
  check(home.administrator===actor && ['resident','visitor','remove'].includes(role))
  const {rows:[target]}=await db.query(
    'SELECT id FROM wb_player WHERE id=$1 AND network=$2 AND id<>$3',[player,network,actor])
  check(target)
  const {rows}=await db.query('SELECT seat,role FROM wb_member WHERE campaign=$1 AND player=$2',
    [campaign,target.id])
  const prior=rows[0]
  if((prior?.role??'remove')!==role){
    if(role==='remove'){
      await db.query('DELETE FROM wb_member WHERE campaign=$1 AND player=$2',[campaign,target.id])
    }else if(prior){
      await db.query('UPDATE wb_member SET role=$3 WHERE campaign=$1 AND player=$2',[campaign,target.id,role])
    }else{
      const result=await db.query(`INSERT INTO wb_member(campaign,player,role,seat)
        SELECT $1,$2,$3,n FROM generate_series(1,3) n
        WHERE NOT EXISTS (SELECT FROM wb_member WHERE campaign=$1 AND seat=n)
        ORDER BY n LIMIT 1`,[campaign,target.id,role])
      check(result.rowCount===1)
    }
    await db.query('UPDATE wb_home SET roster=roster+1 WHERE campaign=$1',[campaign])
  }
  return {campaign,player:target.id,role}
}

export async function wake(db,actor,{campaign}) {
  const home=await lock(db,campaign)
  check(await role(db,home,actor)!=='visitor')
  // A second caller observes the same reservation and cannot prolong it.
  if(!home.live||home.settling){
    const {rows:[next]}=await db.query(`UPDATE wb_home SET generation=generation+1,
      instance=gen_random_uuid(),dispatched=false,settling=false,phase='pending',lease_until=clock_timestamp()+interval '2 minutes',
      join_until=NULL WHERE campaign=$1 RETURNING *`,[campaign])
    Object.assign(home,next)
  }
  return {campaign,server:home.instance,epoch:home.generation,phase:home.phase}
}

export async function admission(db,actor,server,campaign) {
  if(!campaign.startsWith('wb-home-'))return null
  const home=await lock(db,campaign)
  check(!home.settling && home.live && home.instance===server && ['ready','active','grace'].includes(home.phase))
  const access=await role(db,home,actor)
  check(access!=='visitor'||home.phase==='active')
  return home.generation
}
