//! Receipt import shares the official writer and generation fence with
//! ordinary saves, commodity handoffs and trades.
use super::*;
use common::comp::{SkillSet, skillset::SkillGroupKind};
use common_net::msg::orun::pump::{Reed, Service};

pub(crate) struct Delivery {
    pub page: Reed,
    pub credit: Vec<(i64, u32)>,
}

fn add(skills: &mut SkillSet, amount: u32) -> Result<()> {
    let earned = |s: &SkillSet| {
        s.skill_groups()
            .find(|g| g.skill_group_kind == SkillGroupKind::General)
            .map(|g| g.earned_exp)
            .ok_or(Invalid)
    };
    let expected = earned(skills)?.checked_add(amount).ok_or(Invalid)?;
    // None usually means no skill point crossed this time.
    let _ = skills.add_experience(SkillGroupKind::General, amount);
    if earned(skills)? != expected {
        return Err(Invalid);
    }
    Ok(())
}

impl Delivery {
    pub(crate) fn apply(&self, skills: &mut SkillSet) -> Result<()> {
        for &(number, xp) in &self.credit {
            if number > skills.rescue_through {
                add(skills, xp)?;
                skills.rescue_through = number;
            }
        }
        Ok(())
    }
}

/// A queued snapshot can predate the acknowledgement. Merge only the
/// difference into its native skill tree, preserving other earned XP.
pub(super) fn merge(tx: &mut Tx<'_>, campaign: &str, id: i64, skills: &mut SkillSet) -> Result<()> {
    let missing: i64 = tx
        .query_one(
            "SELECT COALESCE(sum(xp),0) FROM orun_rescue_grant
         WHERE campaign=$1 AND keeper=$2 AND incident>$3 AND xp_at IS NOT NULL",
            &[&campaign, &id, &skills.rescue_through],
        )?
        .get(0);
    if missing > 0 {
        add(skills, missing.try_into().map_err(|_| Invalid)?)?;
    }
    Ok(())
}

impl Store {
    fn import_reed(&mut self, player: &str, id: CharacterId) -> Result<()> {
        self.transaction(true, |tx, s, _| {
            let c = &s.campaign;
            let row = tx.query_one(
                "SELECT header::text FROM wb_keeper WHERE campaign=$1 AND character_id=$2
                 AND player=$3::text::uuid FOR UPDATE",
                &[c, &id.0, &player],
            )?;
            let grants = tx.query(
                "SELECT grant_id::text,xp FROM orun_rescue_grant WHERE campaign=$1
                 AND keeper=$2 AND player=$3::text::uuid AND xp_at IS NULL
                 ORDER BY incident LIMIT 32 FOR UPDATE",
                &[c, &id.0, &player],
            )?;
            if grants.is_empty() {
                return Ok(());
            }
            let mut header: Header = serde_json::from_str(row.get(0))?;
            let (mut skills, error) = convert_skill_set_from_database(&header.skills);
            if error.is_some() {
                return Err(Invalid);
            }
            for grant in grants {
                let amount: i32 = grant.get(1);
                add(&mut skills, amount.try_into().map_err(|_| Invalid)?)?;
                tx.query_one(
                    "UPDATE orun_rescue_grant SET xp_at=clock_timestamp()
                     WHERE campaign=$1 AND grant_id=$2::text::uuid AND xp_at IS NULL
                     RETURNING incident",
                    &[c, &grant.get::<_, &str>(0)],
                )?;
            }
            header.skills = convert_skill_groups_to_database(id, skills.skill_groups());
            revise(tx, s, &header)
        })
    }

    pub(super) fn reconcile(&mut self, player: &str, id: CharacterId) -> Result<()> {
        loop {
            let pending = self.transaction(false, |tx, s, _| {
                Ok(tx
                    .query_opt(
                        "SELECT 1 FROM orun_rescue_grant WHERE campaign=$1 AND keeper=$2
                     AND player=$3::text::uuid AND xp_at IS NULL LIMIT 1",
                        &[&s.campaign, &id.0, &player],
                    )?
                    .is_some())
            })?;
            if !pending {
                break;
            }
            self.import_reed(player, id)?;
        }
        Ok(())
    }

    pub(crate) fn recognition(
        &mut self,
        player: &str,
        id: CharacterId,
        through: i64,
    ) -> Result<Option<Delivery>> {
        self.reconcile(player, id)?;
        self.transaction(false, |tx, s, _| {
            let c = &s.campaign;
            let Some(row) = tx.query_opt(
                "WITH moment AS (SELECT clock_timestamp() AS t)
                 SELECT g.incident,g.method,to_char(g.stamp_at AT TIME ZONE \
                 'UTC','YYYY-MM-DD'),g.xp,
                    EXISTS (SELECT FROM orun_rescue_grant b WHERE b.campaign=g.campaign
                        AND b.keeper=g.keeper AND b.consumed IS NULL),
                    COALESCE(floor(extract(epoch FROM k.expires-m.t)*1000)::bigint,0)
                 FROM orun_rescue_grant g CROSS JOIN moment m
                 JOIN wb_keeper w ON w.campaign=g.campaign AND w.character_id=g.keeper AND \
                 w.player=g.player
                 LEFT JOIN orun_response k ON k.campaign=g.campaign AND k.player=g.player
                    AND k.body=g.body AND k.cue=g.cue AND k.keeper=g.keeper
                    AND k.starts<=m.t AND m.t<k.expires
                 WHERE g.campaign=$1 AND g.keeper=$2 AND g.player=$3::text::uuid
                    AND g.xp_at IS NOT NULL ORDER BY g.incident DESC LIMIT 1",
                &[c, &id.0, &player],
            )?
            else {
                return Ok(None);
            };
            let page = Reed {
                keeper: id.0,
                incident: row.get(0),
                service: match row.get::<_, &str>(1) {
                    "support" => Service::Support,
                    "dredge" => Service::Dredge,
                    "siphon" => Service::Siphon,
                    _ => return Err(Invalid),
                },
                date: row.get(2),
                xp: row.get::<_, i32>(3).try_into().map_err(|_| Invalid)?,
                clay: row.get(4),
                remaining_ms: row.get::<_, i64>(5).try_into().map_err(|_| Invalid)?,
            };
            let credit = tx
                .query(
                    "SELECT incident,xp FROM orun_rescue_grant WHERE campaign=$1
                 AND keeper=$2 AND incident>$3 AND xp_at IS NOT NULL ORDER BY incident",
                    &[c, &id.0, &through],
                )?
                .iter()
                .map(|r| (r.get(0), r.get::<_, i32>(1) as u32))
                .collect();
            Ok(Some(Delivery { page, credit }))
        })
    }
}

impl Store {
    pub(crate) fn reed_holders(&mut self, keepers: &[i64]) -> Result<Vec<i64>> {
        self.transaction(false, |tx, s, _| {
            Ok(tx
                .query(
                    "SELECT DISTINCT keeper FROM orun_rescue_grant
               WHERE campaign=$1 AND keeper=ANY($2)",
                    &[&s.campaign, &keepers],
                )?
                .into_iter()
                .map(|r| r.get(0))
                .collect())
        })
    }
}
