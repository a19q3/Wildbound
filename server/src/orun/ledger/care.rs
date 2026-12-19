//! Join physically effective work to the keeper who made the edit. Neither
//! names nor the currently connected roster determine who gets a page.
use super::Result;
use common::{
    character::CharacterId,
    orun::sill::{LIMIT, Siphon, recovery::Outcome},
    uuid::Uuid,
};
use postgres::Transaction;
use rtsim::rule::orun::seam::Seam;
use std::sync::LazyLock;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    version: i32,
    body: String,
    family: String,
    responses: [String; 3],
    resolving_pulses: u8,
    minimum_units: u8,
    group: String,
    xp: i32,
    supplies: String,
    cue: String,
    seconds: i32,
}

static POLICY: LazyLock<Policy> = LazyLock::new(|| {
    let p: Policy = ron::from_str(include_str!("../../../../assets/common/orun/recovery.ron"))
        .expect("Spring Cut service policy");
    assert_eq!(p.responses.each_ref().map(String::as_str), [
        "support", "dredge", "siphon"
    ]);
    assert_eq!(
        (p.resolving_pulses, p.minimum_units, p.seconds),
        (1, 1, 604800)
    );
    assert_eq!(p.group, "general");
    assert!(p.xp > 0);
    p
});

pub(super) fn observe(
    tx: &mut Transaction<'_>,
    id: &str,
    revision: i64,
    actor: Uuid,
    keeper: Option<CharacterId>,
    before: Seam,
    after: Seam,
) -> Result<()> {
    let load = |s: Seam| s.trial.load(s.load);
    let incident = after.restoration.next();
    // Discard only uncommitted exposure debt from a fully recovered quiet
    // period. Work already sealed in an incident is never reassigned.
    if before.restoration.open.is_none()
        && before.rinsed
        && before.irritation == 0
        && before.mineral == 0
        && load(before) <= LIMIT
    {
        tx.execute(
            "DELETE FROM orun_spring_effort WHERE campaign=$1 AND incident=$2 AND harm",
            &[&id, &incident],
        )?;
    }
    let harm = (!before.exposed
        && after.exposed
        && (after.irritation > before.irritation || !after.rinsed || load(after) > LIMIT))
        || (before.rinsed && !after.rinsed && after.exposed)
        || (load(before) <= LIMIT && load(after) > LIMIT && after.exposed);
    let helpful = after.restoration.open.is_some()
        && ((load(before) > LIMIT && load(after) <= LIMIT)
            || (before.mineral >= 4 && after.mineral < 4)
            || (before.bank.siphon == Siphon::Empty && after.bank.siphon == Siphon::Filling));
    if harm || helpful {
        tx.execute(
            "INSERT INTO orun_spring_effort(campaign,revision,incident,player,keeper,harm)
             SELECT $1,$2,$3,$4::text::uuid,k.character_id,$6
             FROM (SELECT 1) v LEFT JOIN wb_keeper k ON k.campaign=$1 AND k.character_id=$5
                AND k.player=$4::text::uuid",
            &[
                &id,
                &revision,
                &incident,
                &actor.to_string(),
                &keeper.map(|k| k.0),
                &harm,
            ],
        )?;
    }
    Ok(())
}

pub(super) fn settle(tx: &mut Transaction<'_>, id: &str, outcome: Outcome) -> Result<()> {
    let p = &*POLICY;
    // One revision per supported method. A role never pays a replacement
    // keeper if the first character has since been retired.
    let n = outcome.start.number;
    tx.execute(
        "DELETE FROM orun_response WHERE campaign=$1 AND grant_id IN (
        SELECT grant_id FROM orun_response WHERE campaign=$1 AND expires<=clock_timestamp()
        ORDER BY expires LIMIT 32)",
        &[&id],
    )?;
    let eligible = tx.query(
        "SELECT DISTINCT ON(e.player) e.player::text,e.keeper,e.revision,
            CASE e.revision WHEN h.support THEN 0 WHEN h.dredge THEN 1 ELSE 2 END
         FROM orun_spring_restoration h JOIN orun_spring_effort e USING(campaign,incident)
         WHERE h.campaign=$1 AND h.incident=$2 AND e.keeper IS NOT NULL AND NOT e.harm
           AND e.revision IN (h.support,h.dredge,h.siphon)
           AND NOT EXISTS (SELECT 1 FROM orun_spring_effort d
             WHERE d.campaign=h.campaign AND d.incident=h.incident AND d.player=e.player AND \
         d.harm)
         ORDER BY e.player,e.revision,e.keeper",
        &[&id, &n],
    )?;
    for row in eligible {
        let actor: &str = row.get(0);
        let keeper: i64 = row.get(1);
        let work: i64 = row.get(2);
        let role = &p.responses[row.get::<_, i32>(3) as usize];
        let grant = tx.query_one(
            "INSERT INTO orun_rescue_grant(campaign,incident,player,family,body,policy,
                  keeper,work,method,xp,stamp_at,supplies,cue)
             SELECT campaign,incident,$3::text::uuid,$4,$5,$6,$7,$8,$9,$10,resolved_at,$11,$12
             FROM orun_spring_restoration WHERE campaign=$1 AND incident=$2 RETURNING \
             grant_id::text",
            &[
                &id,
                &n,
                &actor,
                &p.family,
                &p.body,
                &p.version,
                &keeper,
                &work,
                &role,
                &p.xp,
                &p.supplies,
                &p.cue,
            ],
        )?;
        let key: &str = grant.get(0);
        let applied = tx.execute(
            "INSERT INTO orun_response(campaign,body,cue,player,keeper,grant_id,starts,expires)
             SELECT campaign,body,cue,player,keeper,grant_id,stamp_at,
                    stamp_at + $3::int * interval '1 second'
             FROM orun_rescue_grant WHERE campaign=$1 AND grant_id=$2::text::uuid
             ON CONFLICT(campaign,body,cue,player) DO UPDATE SET keeper=excluded.keeper,
               grant_id=excluded.grant_id,starts=excluded.starts,expires=excluded.expires
             WHERE orun_response.expires <= excluded.starts",
            &[&id, &key, &p.seconds],
        )?;
        if applied == 1 {
            tx.execute(
                "UPDATE orun_rescue_grant SET activated=true WHERE campaign=$1 AND \
                 grant_id=$2::text::uuid",
                &[&id, &key],
            )?;
        }
    }
    Ok(())
}

/// Spend one portion on a listening head or an actual leak. Clay never
/// enters shared stock and cannot be recovered by dismantling.
pub(super) fn use_clay(
    tx: &mut Transaction<'_>,
    id: &str,
    actor: Uuid,
    keeper: Option<CharacterId>,
    next: i64,
) -> Result<bool> {
    let Some(k) = keeper else { return Ok(false) };
    Ok(tx.execute(
        "UPDATE orun_rescue_grant SET consumed=$4 WHERE campaign=$1 AND grant_id=(
         SELECT grant_id FROM orun_rescue_grant WHERE campaign=$1 AND player=$2::text::uuid
           AND keeper=$3 AND supplies=$5 AND consumed IS NULL ORDER BY incident LIMIT 1 FOR UPDATE)",
        &[&id,&actor.to_string(),&k.0,&next,&POLICY.supplies])? == 1)
}
