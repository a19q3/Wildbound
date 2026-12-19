//! Registered cuts run on the settlement clock, even without residents.
//! Only the original paid cut owns the log and any spent water measure.
use super::{Cycle, Result, Tile, Transaction};
use crate::orun::works::StationSurvey;
use common_net::msg::orun::mill::HandCut;

pub(super) fn now(tx: &mut Transaction<'_>) -> Result<i64> {
    Ok(tx
        .query_one(
            "SELECT floor(extract(epoch FROM clock_timestamp())*1000)::bigint",
            &[],
        )?
        .get(0))
}

pub(super) fn read(data: &str) -> Result<Cycle> {
    let c: Cycle = serde_json::from_str(data)?;
    if !c.valid(Tile::Bench) || c.order.is_some() {
        return Err("invalid settlement cut".into());
    }
    Ok(c)
}

// The caller holds the public edit guard. Charge work through this
// survey at the old rate. Only changed clocks invalidate a saw quote.
pub(in crate::orun::ledger) fn resurvey(
    tx: &mut Transaction<'_>,
    id: &str,
    survey: &StationSurvey,
) -> Result<()> {
    if survey.is_empty() {
        return Ok(());
    }
    let now = now(tx)?;
    for (p, &covered) in survey {
        let Some(row) = tx.query_opt(
            "SELECT c.site::text,c.cycle::text FROM orun_mill_site s
             JOIN orun_mill_cut c USING(campaign,site)
             WHERE s.campaign=$1 AND (s.x,s.y,s.z)=($2,$3,$4)
             AND c.cycle IS NOT NULL FOR UPDATE OF s,c",
            &[&id, &p.x, &p.y, &p.z],
        )?
        else {
            continue;
        };
        let old = read(row.get(1))?;
        if old.sheltered == covered || old.left_ms(now) == 0 {
            continue;
        }
        let next = old.advance(now, covered);
        let site: &str = row.get(0);
        tx.execute(
            "UPDATE orun_mill_cut SET cycle=$3::text::jsonb WHERE campaign=$1 AND \
             site=$2::text::uuid",
            &[&id, &site, &serde_json::to_string(&next)?],
        )?;
        tx.execute(
            "UPDATE orun_mill_site SET revision=revision+1 WHERE campaign=$1 AND \
             site=$2::text::uuid",
            &[&id, &site],
        )?;
    }
    Ok(())
}

impl super::Site {
    pub(super) fn uncouple(
        &self,
        tx: &mut Transaction<'_>,
        id: &str,
        op: &str,
        hand: HandCut,
    ) -> Result<()> {
        let cycle = hand.cycle(now(tx)?);
        tx.query_one(
            "UPDATE orun_mill_cut SET cycle=$5::text::jsonb,uncoupled_by=$6::text::uuid,
             stopped_at=river_end-$7::bigint
             WHERE campaign=$1 AND site=$2::text::uuid AND keeper=$3::text::uuid
             AND operation=$4::text::uuid AND cycle IS NULL AND river_end IS NOT NULL
             RETURNING operation",
            &[
                &id,
                &self.site,
                &self.keeper,
                &hand.cut.to_string(),
                &serde_json::to_string(&cycle)?,
                &op,
                &i64::from(hand.left),
            ],
        )?;
        Ok(())
    }
}
