import { check, checkProof, hash, lockIdentity, nameKey, networks, secret, token } from './identity.js'

import { stable, move, cancel } from './stable.js'
import { admission, directory, enter, provision, scopeWorld, setMember, wake } from './home.js'

const audience='wildbound.desktop'
const sessionValid=`s.issuer=$2 AND s.audience=$3 AND s.expires>clock_timestamp() AND s.revoked_at IS NULL`
const label = player => ({player:player.id, name:player.display_name ?? 'Keeper-'+player.id.slice(0,8), unnamed:!player.display_name})
async function one(db,sql,args) {
  const {rows}=await db.query(sql,args)
  check(rows.length===1)
  return rows[0]
}
export async function atomic(pool,fn) {
  const db=await pool.connect()
  try {
    await db.query('BEGIN')
    const value=await fn(db)
    await db.query('COMMIT')
    return value
  } catch(error) {
    await db.query('ROLLBACK')
    throw error
  } finally { db.release() }
}

export async function playerSession(db,bearer,issuer,network) {
  return one(db,`SELECT p.id,p.display_name FROM wb_session s JOIN wb_player p ON s.player=p.id
    WHERE s.digest=$1 AND ${sessionValid} AND p.network=$4 FOR SHARE OF s`,[hash(token(bearer)),issuer,audience,network])
}

// Codes and tickets can outlive their parent by a few seconds. Keep the
// parent until its last grant expires. Permanent player records stay intact.
export async function discardExpired(pool) {
  await pool.query(`
    DELETE FROM wb_ticket WHERE expires <= now();
    DELETE FROM wb_code WHERE expires <= now();
    DELETE FROM wb_session s WHERE expires <= now()
      AND NOT EXISTS (SELECT FROM wb_ticket WHERE session=s.digest);
    DELETE FROM wb_request r WHERE expires <= now()
      AND NOT EXISTS (SELECT FROM wb_code WHERE request=r.id);
  `)
}

// The production entry point always uses the network registry. The optional
// dependency is for isolated tests with generated credentials.
export function service(pool,issuer,network,registry) {
  check(new URL(issuer).origin===issuer && issuer.startsWith('https://') && Object.hasOwn(networks,network))
  const scope=[issuer,audience]
  const session=(db,bearer)=>playerSession(db,bearer,issuer,network)
  async function bind(db,player,name) {
    return label(await one(db,`UPDATE wb_player SET display_name=$2,name_key=$3 WHERE id=$1 AND name_key IS NULL
        RETURNING id,display_name`,[player,name,nameKey(name)]))
  }
  return {
    async start({callback,state,pkce}) {
      const url=new URL(callback)
      check(url.port && Number(url.port)>=1024 && callback===`http://127.0.0.1:${url.port}/joyid/callback`)
      const request=secret()
      await pool.query(`INSERT INTO wb_request(id,issuer,network,callback,state,pkce,expires)
          VALUES($1,$2,$3,$4,$5,$6,now()+interval '4 minutes')`,[request,issuer,network,callback,token(state),token(pkce)])
      return {request}
    },
    async challenge({request,address}) {
      lockIdentity(address,network)
      const expires=new Date(Date.now()+90000)
      const challenge=['Sign in to Wildbound',issuer,'Network '+network,'Account '+address,
        'Request '+token(request),'Nonce '+secret(),'Expires '+expires.toISOString(),
        'Sign-in only. No transaction, invoice or spending approval.'].join('\n')
      await one(pool,`UPDATE wb_request SET challenge=$2,address=$3,expires=least(expires,$4)
        WHERE id=$1 AND issuer=$5 AND network=$6 AND consumed_at IS NULL AND challenge IS NULL
        AND expires>clock_timestamp() RETURNING id`,[request,challenge,address,expires,issuer,network])
      return {challenge}
    },
    async verify({request,proof}) {
      const row=await one(pool,`SELECT network,address,challenge FROM wb_request WHERE id=$1
        AND issuer=$2 AND network=$3 AND consumed_at IS NULL AND expires>clock_timestamp()`,[token(request),issuer,network])
      const lock=await checkProof(row,proof,registry)
      return atomic(pool,async db=>{
        const {callback,state}=await one(db,`UPDATE wb_request SET consumed_at=clock_timestamp()
          WHERE id=$1 AND challenge=$2 AND consumed_at IS NULL AND expires>clock_timestamp()
          RETURNING callback,state`,[request,row.challenge])
        const player=await one(db,`INSERT INTO wb_player(network,account_lock) VALUES($1,$2)
          ON CONFLICT(network,account_lock) DO UPDATE SET account_lock=excluded.account_lock
          RETURNING id,display_name`,[network,lock])
        const code=secret(), naming=secret()
        await db.query(`INSERT INTO wb_code(digest,request,player,naming_digest,expires)
          VALUES($1,$2,$3,$4,now()+interval '90 seconds')`,[hash(code),request,player.id,hash(naming)])
        return {callback,state,code,naming,...label(player)}
      })
    },
    async choose({name},grant) {
      return atomic(pool,async db=>{
        const {player}=await one(db,`UPDATE wb_code c SET naming_digest=NULL FROM wb_request r
          WHERE c.request=r.id AND r.issuer=$2 AND r.network=$3
          AND c.naming_digest=$1 AND c.expires>clock_timestamp() RETURNING c.player`,
          [hash(token(grant)),issuer,network])
        return bind(db,player,name)
      })
    },
    async exchange({code,verifier,callback}) {
      return atomic(pool, async db=>{
        const {player}=await one(db,`DELETE FROM wb_code c USING wb_request r WHERE c.request=r.id
          AND c.digest=$1 AND r.pkce=$2 AND r.callback=$3 AND r.issuer=$4 AND r.network=$5
          AND c.expires>clock_timestamp() RETURNING c.player`,
          [hash(token(code)),hash(token(verifier)).toString('base64url'),callback,issuer,network])
        const bearer=secret()
        await db.query(`INSERT INTO wb_session(digest,player,issuer,audience,expires)
          VALUES($1,$2,$3,$4,now()+interval '8 hours')`,[hash(bearer),player,...scope])
        return {session:bearer,...label(await session(db,bearer))}
      })
    },
    async profile(_,bearer) { return label(await session(pool,bearer)) },
    async name({name},bearer) {
      return atomic(pool, async db=>bind(db,(await session(db,bearer)).id,name))
    },
    async search({name},bearer) {
      await session(pool,bearer)
      return label(await one(pool,'SELECT id,display_name FROM wb_player WHERE name_key=$1 AND network=$2',[nameKey(name),network]))
    },
    async worlds(_,bearer) {
      await session(pool,bearer)
      return directory(pool,issuer,network)
    },
    async enter(input,bearer) {
      return atomic(pool,async db=>enter(db,issuer,network,(await session(db,bearer)).id,input))
    },
    async home(_,bearer) {
      return atomic(pool,async db=>{
        const actor=await session(db,bearer)
        await scopeWorld(db,issuer,network)
        return provision(db,actor.id)
      })
    },
    async member(input,bearer) {
      return atomic(pool,async db=>{
        const actor=await session(db,bearer)
        await scopeWorld(db,issuer,network)
        return setMember(db,actor.id,network,input)
      })
    },
    async stable(input,bearer) {
      return atomic(pool,async db=>stable(db,(await session(db,bearer)).id,input))
    },
    async move(input,bearer) {
      return atomic(pool,async db=>move(db,(await session(db,bearer)).id,input))
    },
    async cancel(input,bearer) {
      return atomic(pool,async db=>cancel(db,(await session(db,bearer)).id,input))
    },
    async wake(input,bearer) {
      return atomic(pool,async db=>{
        const actor=await session(db,bearer)
        await scopeWorld(db,issuer,network)
        return wake(db,actor.id,input)
      })
    },
    async ticket({server,campaign},bearer) {
      check(typeof campaign==='string' && /^[A-Za-z0-9_-]{1,64}$/.test(campaign))
      const ticket=secret()
      return atomic(pool,async db=>{
        const player=await session(db,bearer)
        await scopeWorld(db,issuer,network,campaign)
        const generation=await admission(db,player.id,server,campaign)
        await db.query(`INSERT INTO wb_ticket(digest,session,server,campaign,expires,home_generation)
          VALUES($1,$2,$3,$4,now()+interval '20 seconds',$5)`,[hash(ticket),hash(bearer),server,campaign,generation])
        return {ticket}
      })
    },
    async admit({server,campaign},ticket) {
      return atomic(pool,async db=>{
        const params=[hash(token(ticket)),...scope,server,campaign,network]
        const player=await one(db,`SELECT p.id,p.display_name,t.home_generation FROM wb_ticket t JOIN wb_session s ON s.digest=t.session
           JOIN wb_player p ON p.id=s.player WHERE t.digest=$1 AND ${sessionValid} AND t.server=$4
           AND t.campaign=$5 AND p.network=$6 AND t.expires>clock_timestamp() FOR UPDATE OF t FOR SHARE OF s`,params)
        await scopeWorld(db,issuer,network,campaign)
        check(await admission(db,player.id,server,campaign)===player.home_generation)
        await one(db,'DELETE FROM wb_ticket WHERE digest=$1 AND expires>clock_timestamp() RETURNING digest',[params[0]])
        if(player.home_generation!==null)return {...label(player),generation:player.home_generation}
        return label(player)
      })
    },
    async revoke(_,bearer) {
      await one(pool,`UPDATE wb_session s SET revoked_at=clock_timestamp() FROM wb_player p
        WHERE s.player=p.id AND p.network=$4 AND s.digest=$1 AND ${sessionValid} RETURNING s.player`,
        [hash(token(bearer)),...scope,network])
      return {revoked:true}
    },
  }
}
