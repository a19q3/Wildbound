//! One hosted world lease per JoyID home. Local rooms never enter the
//! scheduler namespace. The control service and worker share the same
//! PostgreSQL row lock, always taken before locking the settlement.
use super::ledger::{Phase, Result};
use common::{orun::work::Workshop, uuid::Uuid};
use postgres::{Client, NoTls, Transaction};
use std::{collections::HashSet, time::Duration};

pub(super) const PREFIX: &str = "wb-home-";

#[derive(Clone, Debug)]
pub(super) struct Lease {
    pub instance: Uuid,
    pub generation: i64,
    pub roster: i64,
    pub resident_seq: i64,
    pub resident_ready: i64,
    pub members: HashSet<Uuid>,
    pub residents: HashSet<Uuid>,
    /// Public simulation has an operator lease even with no observers.
    pub always_on: bool,
    /// A maintenance lease still opens the same manifests when temporarily unlisted.
    pub world: bool,
    workshop: Option<Workshop>,
    pub draining: bool,
}

pub(super) fn administrator(dsn: &str, id: &str, instance: Uuid) -> Result<Uuid> {
    let mut db = dsn
        .parse::<postgres::Config>()?
        .connect_timeout(Duration::from_secs(3))
        .connect(NoTls)?;
    let row = db.query_one(
        "SELECT administrator::text FROM wb_home WHERE campaign=$1 AND instance=$2::text::uuid
         AND lease_until>clock_timestamp() AND phase='pending'",
        &[&id, &instance.to_string()],
    )?;
    Ok(row.get::<_, &str>(0).parse()?)
}

/// Broken Arch is a public crossing outside the workshop plots. The caller
/// holds the campaign writer lock. Recheck the live directory and, for a
/// refund, bind the actor to the edit that consumed this particular log.
pub(super) fn can_change_tread(
    tx: &mut Transaction<'_>, id: &str, actor: &str, fitting: bool,
) -> Result<bool> {
    Ok(tx.query_opt(
        "SELECT 1 FROM wb_world w JOIN wb_world_resident r USING(campaign)
         WHERE campaign=$1 AND w.listed AND r.player=$2::text::uuid
           AND ($3 OR EXISTS (
               SELECT FROM orun_plank p JOIN orun_edits e USING(campaign,revision)
               WHERE p.campaign=$1 AND e.actor=$2))
         FOR SHARE OF w,r",
        &[&id, &actor, &fitting],
    )?.is_some())
}

fn read(tx: &mut Transaction<'_>, id: &str, instance: Uuid) -> Result<Lease> {
    let row = tx.query_one(
        "SELECT generation,roster,resident_seq,resident_ready,
                NOT settling AND EXISTS (SELECT 1 FROM wb_world WHERE campaign=$1 AND listed),
                EXISTS (SELECT 1 FROM wb_world WHERE campaign=$1)
         FROM wb_home WHERE campaign=$1
         AND instance=$2::text::uuid AND lease_until>clock_timestamp()
         AND phase IN ('starting','ready','active','grace') FOR UPDATE",
        &[&id, &instance.to_string()],
    )?;
    let workshop = tx.query_opt(
        "SELECT east,south,level,timber FROM wb_workshop JOIN wb_world USING(campaign)
         WHERE campaign=$1 AND listed",
        &[&id],
    )?.map(|r| Workshop { east: r.get(0), south: r.get(1), level: r.get(2), timber: r.get(3) });
    let mut home = Lease {
        workshop,
        resident_seq: row.get(2),
        resident_ready: row.get(3),
        always_on: row.get(4),
        world: row.get(5),
        instance,
        generation: row.get(0),
        roster: row.get(1),
        members: HashSet::new(),
        residents: HashSet::new(),
        draining: false,
    };
    for member in tx.query(
        "SELECT player::text,role FROM wb_member WHERE campaign=$1
           AND NOT EXISTS (SELECT FROM wb_world WHERE campaign=$1)
         UNION ALL
         SELECT player::text,'resident' FROM wb_world_resident WHERE campaign=$1",
        &[&id],
    )? {
        let actor = member.get::<_, &str>(0).parse()?;
        home.members.insert(actor);
        if member.get::<_, &str>(1) == "resident" {
            home.residents.insert(actor);
        }
    }
    Ok(home)
}

pub(super) fn claim(
    tx: &mut Transaction<'_>,
    id: &str,
    host: &str,
    instance: Uuid,
    recovering: bool,
) -> Result<Lease> {
    if !recovering {
        tx.query_one(
            "UPDATE wb_home SET phase='starting' WHERE campaign=$1
          AND administrator=$2::text::uuid AND instance=$3::text::uuid AND phase='pending'
          AND lease_until>clock_timestamp() RETURNING generation",
            &[&id, &host, &instance.to_string()],
        )?;
    }
    read(tx, id, instance)
}

// Every write path, even a carrier checkpoint, holds this lock to commit.
// A newer wake can evict a worker whose old DB socket is still connected.
pub(super) fn write<'a>(
    db: &'a mut Client,
    id: &str,
    lease: Option<&Lease>,
) -> Result<Transaction<'a>> {
    let mut tx = db.transaction()?;
    if let Some(h) = lease {
        tx.query_one(
            "SELECT 1 FROM wb_home WHERE campaign=$1 AND instance=$2::text::uuid
          AND generation=$3 AND roster=$4 AND lease_until>clock_timestamp()
          AND phase IN ('starting','ready','active','grace') FOR UPDATE",
            &[&id, &h.instance.to_string(), &h.generation, &h.roster],
        )?;
    }
    Ok(tx)
}

impl super::ledger::Ledger {
    // Only the listener can acknowledge a roster it actually installed.
    // A stale completion can neither publish later arrivals nor cross a lease.
    pub(super) fn publish_residents(&mut self, seen: i64) -> Result<()> {
        let Some(h) = self.home.as_ref() else { return Ok(()) };
        if h.always_on && seen > h.resident_ready && seen <= h.resident_seq {
            self.db.execute(
                "UPDATE wb_home SET resident_ready=$4
                 WHERE campaign=$1 AND instance=$2::text::uuid AND generation=$3
                   AND phase='active' AND lease_until>clock_timestamp()
                   AND resident_ready<$4 AND resident_seq>=$4",
                &[&self.id, &h.instance.to_string(), &h.generation, &seen],
            )?;
        }
        Ok(())
    }

    pub(super) fn refresh_members(&mut self) -> Result<bool> {
        let Some(last) = &self.home else {
            return Ok(false);
        };
        let mut tx = self.db.transaction()?;
        let next = read(&mut tx, &self.id, last.instance)?;
        tx.commit()?;
        if next.generation != last.generation {
            return Err("home generation changed".into());
        }
        let changed = last.roster != next.roster;
        self.home = Some(next);
        Ok(changed)
    }
}

impl Lease {
    pub(super) fn runs(&self, present: &[Uuid]) -> bool {
        self.always_on || present.iter().any(|p| self.residents.contains(p))
    }

    pub(super) fn workshop(&self, actor: Uuid) -> Option<Workshop> {
        self.workshop.filter(|_| self.residents.contains(&actor))
    }

    // A sign can move while a preview or a command is in flight. Recheck
    // both membership and the address under the same lock as the bill.
    pub(super) fn can_build(
        &self, tx: &mut Transaction<'_>, id: &str, actor: Uuid, edit: common::orun::work::Edit,
    ) -> Result<bool> {
        Ok(self.verified_workshop(tx, id, actor)?.is_some_and(|site| site.permits(edit)))
    }

    pub(super) fn verified_workshop(
        &self, tx: &mut Transaction<'_>, id: &str, actor: Uuid,
    ) -> Result<Option<Workshop>> {
        let Some(site) = self.workshop(actor) else { return Ok(None) };
        Ok(tx.query_opt(
            "SELECT 1 FROM wb_workshop s JOIN wb_world w USING(campaign)
             JOIN wb_world_resident r USING(campaign)
             WHERE campaign=$1 AND w.listed AND r.player=$2::text::uuid
               AND (s.east,s.south,s.level,s.timber)=($3,$4,$5,$6)
             FOR SHARE OF s,w,r",
            &[&id, &actor.to_string(), &site.east, &site.south, &site.level, &site.timber],
        )?.is_some().then_some(site))
    }

    pub(super) fn renew(&self, tx: &mut Transaction<'_>, id: &str, phase: Phase) -> Result<bool> {
        // A first empty heartbeat means the listener is ready. It is not a
        // wake of the production clocks. End an abandoned join separately.
        let state = match phase {
            Phase::Active => "active",
            Phase::Grace(_) => "grace",
            Phase::Suspended => "ready",
        };
        let row = tx.query_one(
            "UPDATE wb_home SET
            phase=CASE WHEN $2='ready' AND (phase IN ('active','grace')
                 OR join_until<=clock_timestamp()) THEN 'draining' ELSE $2 END,
            join_until=CASE WHEN $2='ready' THEN COALESCE(join_until,clock_timestamp()+interval \
             '90 s') END,
            lease_until=clock_timestamp()+interval '6 s'
            WHERE campaign=$1 AND instance=$3::text::uuid AND generation=$4
              AND lease_until>clock_timestamp() RETURNING phase",
            &[&id, &state, &self.instance.to_string(), &self.generation],
        )?;
        Ok(row.get::<_, &str>(0) == "draining")
    }

    pub(super) fn release(&self, tx: &mut Transaction<'_>, id: &str) -> Result<()> {
        tx.query_one(
            "UPDATE wb_home SET phase='idle',settling=false,instance=NULL,lease_until=NULL,join_until=NULL
            WHERE campaign=$1 AND instance=$2::text::uuid AND generation=$3
              AND lease_until>clock_timestamp() RETURNING generation",
            &[&id, &self.instance.to_string(), &self.generation],
        )?;
        Ok(())
    }
}
