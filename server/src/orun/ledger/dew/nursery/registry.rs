//! Global provenance and one exclusive use per individual. Only the
//! operator's fenced ledger transaction may publish a family checkpoint.
use super::*;
use common_net::msg::orun::{pollen::Seed, wing::{self, Courier, Phase}};
use sha2::{Digest, Sha256};
use serde_json::{Value, json};

mod transfer;

// Only the individual travels. Position, current duty, water and food
// belong to the settlement. The original birth stays independently verifiable.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
enum Portable {
    Day {
        trained: bool,
        deliveries: u32,
        spills: u32,
    },
    Ledge { origin: u8, south: bool, drops: u32, full: bool },
    Temper { forged: u32 },
    Wing { first: Seed, trips: u32, pollen: Option<Seed> },
    Mist,
    Young {
        birth: Birth,
        #[serde(default)]
        fatigue: Fatigue,
        #[serde(default)]
        morning_rows: u32,
        taught: bool,
        deliveries: u32,
        spills: u32,
    },
    Egg(Egg),
    Builder,
}

struct Claim {
    asset: Uuid,
    keeper: Uuid,
    purpose: &'static str,
    body: Portable,
}

impl Carrier {
    fn claims(&self) -> Vec<Claim> {
        let mut out = Vec::new();
        let parent = if self.reserved() {
            "incubation"
        } else {
            "home"
        };
        if let Some(keeper) = self.owner {
            out.push(Claim {
                asset: self.individual,
                keeper,
                purpose: if self.working || self.passage.is_some() { "work" } else { parent },
                body: Portable::Day {
                    trained: self.learned_irrigation,
                    deliveries: self.deliveries,
                    spills: self.spills,
                },
            });
        }
        if let Some(n) = self.nest {
            if let Some(s) = n.kiln.smith {
                out.push(Claim {
                    asset: s.id, keeper: s.keeper,
                    purpose: if s.aboard.is_some() { "work" } else { "home" },
                    body: Portable::Temper { forged: s.forged },
                });
            }
            if let Some(c) = n.grove.courier {
                out.push(Claim {
                    asset: c.id, keeper: c.keeper,
                    purpose: if n.grove.active() { "work" } else { "home" },
                    body: Portable::Wing { first:c.first, trips:c.trips, pollen:c.pollen },
                });
            }
            for r in n.shoal.roost.iter().flatten() {
                out.push(Claim {
                    asset: r.id, keeper: r.keeper,
                    purpose: if r.trip > 0 { "work" } else { "home" },
                    body: Portable::Ledge { origin:r.origin, south:r.south, drops:r.drops, full:r.full },
                });
            }
            if let Some(keeper) = n.keeper {
                out.push(Claim {
                    asset: n.veilmist,
                    keeper,
                    purpose: if n.lane.covered { "work" } else { parent },
                    body: Portable::Mist,
                });
                if let Some(egg) = n.egg {
                    out.push(Claim {
                        asset: egg.job,
                        keeper,
                        purpose: "incubation",
                        body: Portable::Egg(egg),
                    });
                }
            }
            if let Some(y) = n.young {
                out.push(Claim {
                    asset: y.birth.id,
                    keeper: y.keeper(),
                    purpose: if y.assigned || y.relay.active() { "work" } else { "home" },
                    body: Portable::Young {
                        birth: y.birth,
                        fatigue: y.relay.fatigue,
                        morning_rows: y.relay.rows,
                        taught: y.taught,
                        deliveries: y.deliveries,
                        spills: y.spills,
                    },
                });
            }
        }
        out
    }
}

impl Claim {
    fn origin(&self) -> (&'static str, &'static str, Value) {
        let species = common_net::msg::orun::species::DEWGULLET;
        match self.body {
            Portable::Day { .. } => ("day", species, json!({"rhythm":[0,0]})),
            Portable::Ledge { origin,south,.. } => ("ledge", species, json!({"slot":origin,"south":south})),
            Portable::Temper { .. } => ("temper", "wildbound:tempertoe", json!({})),
            Portable::Wing {first,..} => ("wing", "wildbound:pleatwing", json!({"first":first})),
            Portable::Mist => ("mist", "wildbound:veilmist", json!({"rhythm":[1,1]})),
            Portable::Young { birth, .. } => ("young", species, json!(birth)),
            Portable::Egg(egg) => ("egg", species, json!(egg)),
            Portable::Builder => ("builder", "wildbound:wedgeknuckle", json!({})),
        }
    }

    // Upgrade an older hosted checkpoint only if the original action
    // proves the issuer and owner. Never derive ownership from the host.
    fn evidence(&self, tx: &mut Transaction<'_>, id: &str) -> Result<String> {
        let key = self.asset.to_string();
        let keeper = self.keeper.to_string();
        match self.body {
            Portable::Temper { .. } => {
                use common_net::msg::orun::temper;
                let row = tx.query_one(
                    "SELECT revision,carrier_request FROM orun_edits WHERE campaign=$1
                     AND actor=$2 AND resource='orun.083.tempertoe' AND carrier_request::jsonb->>'individual'=$3",
                    &[&id, &keeper, &key],
                )?;
                let saved: Talk = serde_json::from_str(row.get(1))?;
                if self.asset != temper::identity(id) || !matches!(saved.care, Some(Care::Temper(temper::Task::Bond { .. }))) {
                    return Err("missing original vent capture".into());
                }
                Ok(format!("capture:{}", row.get::<_, i64>(0)))
            },
            Portable::Wing {first,..} => {
                let row = tx.query_one(
                    "SELECT revision,carrier_request FROM orun_edits WHERE campaign=$1
                     AND actor=$2 AND resource='orun.003.wing' AND carrier_request::jsonb->>'individual'=$3",
                    &[&id, &keeper, &key],
                )?;
                let saved: Talk = serde_json::from_str(row.get(1))?;
                if self.asset != wing::identity(id) || saved.care != Some(Care::Wing(wing::Task::Bond(first))) {
                    return Err("missing original wing capture".into());
                }
                Ok(format!("capture:{}", row.get::<_, i64>(0)))
            },
            Portable::Ledge { origin,south,.. } => {
                use common_net::msg::orun::wild::{self,Call,Gesture};
                let row = tx.query_one(
                    "SELECT revision,carrier_request FROM orun_edits WHERE campaign=$1
                     AND actor=$2 AND resource='orun.001.ledge' AND carrier_request::jsonb->>'individual'=$3",
                    &[&id, &keeper, &key],
                )?;
                let saved: Talk = serde_json::from_str(row.get(1))?;
                if self.asset != wild::identity(id,origin)
                    || saved.care != Some(Care::Wild(Call{slot:origin,south,gesture:Gesture::Bond})) {
                    return Err("missing original ledge capture".into());
                }
                Ok(format!("capture:{}", row.get::<_, i64>(0)))
            },
            Portable::Day { .. } | Portable::Mist => {
                let resource = if matches!(self.body, Portable::Mist) {
                    "orun.001.mist"
                } else {
                    "orun.001.befriend"
                };
                let row = tx.query_one(
                    "SELECT revision FROM orun_edits WHERE campaign=$1
                   AND actor=$2 AND resource=$3 AND carrier_request::jsonb->>'individual'=$4",
                    &[&id, &keeper, &resource, &key],
                )?;
                Ok(format!("capture:{}", row.get::<_, i64>(0)))
            },
            Portable::Egg(egg) => {
                tx.query_one(
                    "SELECT 1 FROM orun_incubations WHERE campaign=$1 AND owner_id=$2
                   AND job=$3 AND egg=$4",
                    &[&id, &keeper, &key, &serde_json::to_string(&egg)?],
                )?;
                Ok(format!("egg:{key}"))
            },
            Portable::Young { birth, .. } => {
                tx.query_one(
                    "SELECT 1 FROM orun_births WHERE campaign=$1 AND individual=$2 AND birth=$3",
                    &[&id, &key, &serde_json::to_string(&birth)?],
                )?;
                Ok(format!("birth:{}", birth.egg.job))
            },
            Portable::Builder => {
                let row = tx.query_one(
                    "SELECT min(e.revision) FROM orun_edits e WHERE e.campaign=$1
                     AND ((e.actor=$2 AND e.resource='orun.002.pitch')
                       OR (e.resource='orun.002.public_pitch' AND EXISTS (
                            SELECT 1 FROM wb_world w JOIN wb_home h USING(campaign)
                            JOIN orun_rooms r USING(campaign)
                            WHERE w.campaign=e.campaign AND r.official AND r.wedge_id=$3
                              AND h.administrator::text=$2 AND r.host=$2)))
                     HAVING count(*)>0",
                    &[&id, &keeper, &key],
                )?;
                Ok(format!("yard:{}", row.get::<_, i64>(0)))
            },
        }
    }

    fn persist(&self, tx: &mut Transaction<'_>, id: &str, epoch: i64, revision: i64) -> Result<()> {
        let asset = self.asset.to_string();
        let actor = self.keeper.to_string();
        let (kind, species, lineage) = self.origin();
        let lineage = lineage.to_string();
        let digest = Sha256::digest(lineage.as_bytes());
        let state = serde_json::to_string(&self.body)?;
        if let Some(row) = tx.query_opt(
            "SELECT kind,commitment,species FROM wb_origin WHERE asset=$1::text::uuid",
            &[&asset],
        )? {
            if row.get::<_, &str>(0) != kind
                || row.get::<_, &[u8]>(1) != &digest[..]
                || row.get::<_, &str>(2) != species
            {
                return Err("companion ancestry mismatch".into());
            }
            // Travel, stable and terminal eggs cannot be resurrected by loading a save.
            tx.query_opt(
                "UPDATE wb_assignment SET epoch=$4,
                generation=generation+CASE WHEN purpose<>$5 THEN 1 ELSE 0 END,
                revision=revision+CASE WHEN purpose<>$5 OR state<>$6::text::jsonb THEN 1 ELSE 0 \
                 END,
                receipt=CASE WHEN purpose<>$5 OR state<>$6::text::jsonb THEN $7 ELSE receipt END,
                purpose=$5,state=$6::text::jsonb
                WHERE asset=$1::text::uuid AND principal=$2::text::uuid AND world=$3
                AND mode='registry' AND purpose IN ('work','home','incubation','construction')
                AND epoch<=$4 RETURNING generation",
                &[
                    &asset,
                    &actor,
                    &id,
                    &epoch,
                    &self.purpose,
                    &state,
                    &format!("{id}:{revision}"),
                ],
            )?.ok_or("companion assignment revoked")?;
        } else {
            let event = self.evidence(tx, id)?;
            if let Portable::Young { birth, .. } = self.body {
                if self.keeper != birth.owner {
                    return Err("missing original nursery entitlement".into());
                }
                // Pre-registry homes can already contain a hatched child.
                // Prove its original egg before consuming the reservation.
                let job = birth.egg.job.to_string();
                if tx
                    .query_opt("SELECT 1 FROM wb_origin WHERE asset=$1::text::uuid", &[
                        &job,
                    ])?
                    .is_none()
                {
                    Claim {
                        asset: birth.egg.job,
                        keeper: self.keeper,
                        purpose: "incubation",
                        body: Portable::Egg(birth.egg),
                    }
                    .persist(tx, id, epoch, revision)?;
                }
                tx.query_one(
                    "UPDATE wb_assignment SET world=NULL,epoch=NULL,purpose='hatched',
                    generation=generation+1,revision=revision+1,receipt=$3
                    WHERE asset=$1::text::uuid AND world=$2 AND purpose='incubation'
                    AND principal=$4::text::uuid AND state=$5::text::jsonb RETURNING generation",
                    &[
                        &job,
                        &id,
                        &format!("birth:{}", birth.id),
                        &actor,
                        &serde_json::to_string(&Portable::Egg(birth.egg))?,
                    ],
                )?;
            }
            tx.execute(
                "INSERT INTO wb_origin(asset,kind,species,issuer,event,rules,lineage,commitment)
                VALUES($1::text::uuid,$2,$3,$4,$5,1,$6::text::jsonb,$7)",
                &[&asset, &kind, &species, &id, &event, &lineage, &&digest[..]],
            )?;
            tx.execute(
                "INSERT INTO \
                 wb_assignment(asset,principal,world,epoch,purpose,state,generation,revision,\
                 receipt)
                VALUES($1::text::uuid,$2::text::uuid,$3,$4,$5,$6::text::jsonb,1,1,$7)",
                &[
                    &asset,
                    &actor,
                    &id,
                    &epoch,
                    &self.purpose,
                    &state,
                    &format!("{id}:{event}"),
                ],
            )?;
        }
        Ok(())
    }
}

pub(in crate::orun::ledger) fn verify(tx: &mut Transaction<'_>, id: &str) -> Result<()> {
    tx.query_one(
        "SELECT 1 FROM wb_home h JOIN orun_rooms r USING(campaign)
        WHERE campaign=$1 AND r.official AND (h.family_digest IS NULL
        OR h.family_digest=sha256(convert_to(r.dew,'UTF8')))",
        &[&id],
    )?;
    Ok(())
}

pub(in crate::orun::ledger) fn builder(tx: &mut Transaction<'_>, id: &str) -> Result<()> {
    if !id.starts_with(crate::orun::home::PREFIX) {
        return Ok(());
    }
    let Some(row) = tx.query_opt(
        "SELECT wedge_id,host,epoch,revision,yard::jsonb->>'job' IS NOT NULL
           OR EXISTS (SELECT FROM orun_arch_freight WHERE campaign=$1 AND NOT finished)
        FROM orun_rooms WHERE campaign=$1 AND official AND wedge_id IS NOT NULL
          AND (yard IS NOT NULL OR NOT EXISTS (
            SELECT FROM wb_assignment WHERE asset=wedge_id::uuid
              AND (world IS DISTINCT FROM $1 OR principal::text<>host OR purpose<>'home')))",
        &[&id],
    )?
    else {
        return Ok(());
    };
    Claim {
        asset: row.get::<_, &str>(0).parse()?,
        keeper: row.get::<_, &str>(1).parse()?,
        purpose: if row.get(4) { "construction" } else { "home" },
        body: Portable::Builder,
    }
    .persist(tx, id, row.get(2), row.get(3))
}

impl Carrier {
    pub(in crate::orun::ledger) fn checkpoint(
        &self,
        tx: &mut Transaction<'_>,
        id: &str,
    ) -> Result<()> {
        if !id.starts_with(crate::orun::home::PREFIX) {
            return Ok(());
        }
        let row = tx.query_one(
            "UPDATE wb_home h SET family_digest=sha256(convert_to(r.dew,'UTF8'))
            FROM orun_rooms r WHERE h.campaign=$1 AND h.campaign=r.campaign
            AND r.official AND r.epoch=h.generation RETURNING r.epoch,r.revision",
            &[&id],
        )?;
        let claims = self.claims();
        for claim in &claims {
            claim.persist(tx, id, row.get(0), row.get(1))?;
        }
        let count: i64 = tx
            .query_one(
                "SELECT count(*) FROM wb_assignment JOIN wb_origin USING(asset)
            WHERE world=$1 AND kind<>'builder'",
                &[&id],
            )?
            .get(0);
        if count != claims.len() as i64 {
            return Err("companion missing from home checkpoint".into());
        }
        Ok(())
    }
}
