//! Public timber follows one paid lot from the settlement to the sockets.
//! The live trip is independent of yard orders and shares their one worker.
use super::*;
use crate::orun::crew::Step;
use common::orun::{
    PLANK_ID,
    crew::{self, ArchLeg, ArchRun, TAPS},
};
use common_net::msg::orun::mill::ArchOffer;

pub(in crate::orun::ledger) fn booked(tx: &mut Transaction<'_>, id: &str) -> Result<bool> {
    Ok(tx
        .query_opt(
            "SELECT FROM orun_arch_freight WHERE campaign=$1 AND NOT finished",
            &[&id],
        )?
        .is_some())
}

fn crossing(tx: &mut Transaction<'_>, id: &str) -> Result<i64> {
    Ok(tx
        .query_one(
            "SELECT COALESCE(max(revision),0) FROM orun_edits WHERE campaign=$1 AND resource=$2",
            &[&id, &PLANK_ID],
        )?
        .get(0))
}

pub(super) fn offer(tx: &mut Transaction<'_>, id: &str, v: Visit) -> Result<Option<ArchOffer>> {
    let Some((site, grant)) = grove::workshop(tx, id, v.request.pos)? else {
        return Ok(None);
    };
    if !site.timber || !site.permits_flag(v.request.pos) {
        return Ok(None);
    }
    let Some(row) = tx.query_opt(
        "SELECT r.yard,a.generation,m.enrollment FROM orun_rooms r
         JOIN wb_world_resident m USING(campaign)
         JOIN wb_assignment a ON a.asset=r.wedge_id::uuid AND a.world=r.campaign
          AND a.principal=r.host::uuid AND a.epoch=r.epoch
         WHERE r.campaign=$1 AND m.player=$2::text::uuid AND a.purpose='home'
          AND a.reservation IS NULL AND r.yard IS NOT NULL
          AND NOT EXISTS (SELECT FROM orun_plank WHERE campaign=$1)
          AND NOT EXISTS (SELECT FROM orun_arch_freight WHERE campaign=$1 AND NOT finished)",
        &[&id, &v.actor.to_string()],
    )?
    else {
        return Ok(None);
    };
    let Some(y) = super::super::crew::read(row.get(0))? else {
        return Ok(None);
    };
    if y.job.is_some()
        || y.grant.is_some()
        || !site.permits_flag(y.source)
        || !y.contains(v.request.pos)
        || !crew::arch_service(y.source, v.request.pos)
    {
        return Ok(None);
    }
    Ok(Some(ArchOffer {
        grant,
        worker: y.worker,
        generation: row.get(1),
        enrollment: row.get(2),
        crossing: crossing(tx, id)?,
    }))
}

impl Site {
    pub(super) fn dispatch(
        &self,
        tx: &mut Transaction<'_>,
        id: &str,
        v: Visit,
        q: Quote,
        permit: ArchOffer,
        op: &str,
        cost: &mut Change,
    ) -> Result<Status> {
        if v.request.private || q.arch != Some(permit) {
            return Ok(Status::Changed);
        }
        if q.boards < 2 {
            return Ok(Status::NeedBoards);
        }
        let Some(row) = tx.query_opt(
            "UPDATE wb_assignment a SET purpose='construction',generation=a.generation+1,
             revision=a.revision+1,receipt=$4 FROM orun_rooms r
             WHERE r.campaign=$1 AND a.world=$1 AND a.asset=$2::text::uuid AND a.generation=$3
             AND a.purpose='home' AND a.principal=r.host::uuid AND a.epoch=r.epoch
             AND a.reservation IS NULL AND r.wedge_id=$2 RETURNING r.yard",
            &[&id, &permit.worker.to_string(), &permit.generation, &op],
        )?
        else {
            return Ok(Status::Changed);
        };
        let y = super::super::crew::read(row.get(0))?.ok_or("missing public yard")?;
        let trip = ArchRun {
            order: op.parse()?,
            actor: v.actor,
            worker: y.worker,
            bench: v.request.pos,
            feet: y.feet,
            leg: ArchLeg::Fetch,
            cursor: 0,
            taps: 0,
            pause: None,
            axis: crew::LoadAxis::Free,
        };
        let lot = self.spend(tx, id, op, true)?;
        // Keep the original provenance even after the plank is salvaged.
        let manifest = super::cargo::waybill(tx, id, &lot, trip.order)?;
        tx.execute(
            "INSERT INTO orun_arch_freight(campaign,operation,site,town,lot,permit,trip,manifest)
             VALUES($1,$2::text::uuid,$3::text::uuid,$4,$5::text::uuid,$6,$7,$8)",
            &[
                &id,
                &op,
                &self.site,
                &self.town,
                &lot,
                &serde_json::to_string(&permit)?,
                &serde_json::to_string(&trip)?,
                &serde_json::to_string(&manifest)?,
            ],
        )?;
        cost.lot = Some(lot);
        cost.board = -2;
        Ok(Status::Dispatched)
    }

    pub(super) fn recall(
        &self,
        tx: &mut Transaction<'_>,
        id: &str,
        v: Visit,
        order: Uuid,
    ) -> Result<Status> {
        let Some(mut job) = Job::read(tx, id)? else {
            return Ok(Status::Changed);
        };
        if v.request.private
            || job.trip.actor != v.actor
            || job.trip.bench != v.request.pos
            || job.trip.order != order
            || job.trip.leg == ArchLeg::Home
        {
            return Ok(Status::Closed);
        }
        job.refund(tx, id, "recall")?;
        job.save(tx, id, false)?;
        Ok(Status::Recalled)
    }
}

struct Job {
    trip: ArchRun,
    permit: ArchOffer,
}

impl Job {
    fn read(tx: &mut Transaction<'_>, id: &str) -> Result<Option<Self>> {
        tx.query_opt(
            "SELECT trip,permit FROM orun_arch_freight WHERE campaign=$1 AND NOT finished FOR \
             UPDATE",
            &[&id],
        )?
        .map(|r| {
            Ok(Self {
                trip: serde_json::from_str(r.get(0))?,
                permit: serde_json::from_str(r.get(1))?,
            })
        })
        .transpose()
    }

    fn save(&mut self, tx: &mut Transaction<'_>, id: &str, done: bool) -> Result<()> {
        self.trip.cursor = self
            .trip
            .cursor
            .checked_add(1)
            .ok_or("transport cursor exhausted")?;
        tx.query_one(
            "UPDATE orun_arch_freight SET trip=$3,finished=$4 WHERE campaign=$1
            AND operation=$2::text::uuid AND NOT finished RETURNING operation::text",
            &[
                &id,
                &self.trip.order.to_string(),
                &serde_json::to_string(&self.trip)?,
                &done,
            ],
        )?;
        Ok(())
    }

    fn owns(&self, tx: &mut Transaction<'_>, id: &str) -> Result<bool> {
        Ok(tx
            .query_opt(
                "SELECT 1 FROM wb_assignment a JOIN orun_rooms r ON a.world=r.campaign
            WHERE r.campaign=$1 AND a.asset=$2::text::uuid AND r.wedge_id=$2 AND \
                 a.principal=r.host::uuid
            AND a.generation=$3 AND a.receipt=$4 AND a.purpose='construction' AND a.reservation IS \
                 NULL
            FOR UPDATE OF a",
                &[
                    &id,
                    &self.trip.worker.to_string(),
                    &(self.permit.generation + 1),
                    &self.trip.order.to_string(),
                ],
            )?
            .is_some())
    }

    fn authorised(&self, tx: &mut Transaction<'_>, id: &str) -> Result<bool> {
        Ok(tx
            .query_opt(
                "SELECT 1 FROM orun_arch_freight f JOIN orun_mill_site s USING(campaign,site,town)
             JOIN wb_world_resident r USING(campaign) JOIN wb_workshop w USING(campaign)
             JOIN wb_world u USING(campaign)
             WHERE campaign=$1 AND NOT f.finished AND s.commissioning AND s.contribution AND \
                 u.listed
             AND w.grant_id=$2::text::uuid AND r.player=$3::text::uuid AND r.enrollment=$4
             FOR SHARE OF s,r,w,u",
                &[
                    &id,
                    &self.permit.grant.to_string(),
                    &self.trip.actor.to_string(),
                    &self.permit.enrollment,
                ],
            )?
            .is_some())
    }

    fn home(&mut self) {
        self.trip.leg = ArchLeg::Home;
        self.trip.taps = 0;
        self.trip.pause = None;
        self.trip.axis = crew::LoadAxis::Free;
    }

    fn refund(&mut self, tx: &mut Transaction<'_>, id: &str, reason: &str) -> Result<()> {
        refund(tx, id, &self.trip.order.to_string(), reason)?;
        self.home();
        Ok(())
    }

    /// A replacement assignment belongs to its new holder. Never write a
    /// release into it, even when the local machine loads an older yard.
    fn revoked(&mut self, tx: &mut Transaction<'_>, id: &str) -> Result<bool> {
        if self.owns(tx, id)? {
            return Ok(false);
        }
        if self.trip.leg != ArchLeg::Home {
            self.refund(tx, id, "assignment")?;
        }
        self.save(tx, id, true)?;
        tx.query_one(
            "UPDATE orun_rooms SET yard=NULL WHERE campaign=$1 AND wedge_id=$2 RETURNING campaign",
            &[&id, &self.trip.worker.to_string()],
        )?;
        Ok(true)
    }

    fn install(&mut self, tx: &mut Transaction<'_>, id: &str, s: Snapshot) -> Result<bool> {
        if s.planked || crossing(tx, id)? != self.permit.crossing {
            self.refund(tx, id, "permit")?;
            return Ok(false);
        }
        let op = self.trip.order.to_string();
        let rev = record_edit(
            tx,
            id,
            &self.trip.actor.to_string(),
            s.epoch,
            s.revision,
            PLANK_ID,
            &format!("arch:{op}"),
        )?;
        tx.execute(
            "INSERT INTO orun_plank(campaign,revision,timber,shipment) \
             VALUES($1,$2,0,$3::text::uuid)",
            &[&id, &rev, &op],
        )?;
        let p = world::orun::arch::key();
        tx.execute(
            "INSERT INTO orun_chunks(campaign,x,y,revision) VALUES($1,$2,$3,$4)
            ON CONFLICT(campaign,x,y) DO UPDATE SET revision=excluded.revision",
            &[&id, &p.x, &p.y, &rev],
        )?;
        tx.query_one("UPDATE orun_arch_freight SET installed=$3,fitted_at=clock_timestamp() WHERE campaign=$1 AND
            operation=$2::text::uuid AND installed IS NULL AND refunded IS NULL RETURNING installed",&[&id,&op,&rev])?;
        self.home();
        Ok(true)
    }
}

fn refund(tx: &mut Transaction<'_>, id: &str, op: &str, reason: &str) -> Result<()> {
    let row = tx.query_one(
        "UPDATE orun_arch_freight SET refunded=$3 WHERE campaign=$1
        AND operation=$2::text::uuid AND refunded IS NULL RETURNING town,lot::text",
        &[&id, &op, &reason],
    )?;
    let town: i32 = row.get(0);
    let lot: &str = row.get(1);
    let public = Uuid::nil().to_string();
    tx.query_one(
        "UPDATE orun_mill_bin SET revision=revision+1 WHERE campaign=$1 AND town=$2
        AND keeper=$3::text::uuid RETURNING revision",
        &[&id, &town, &public],
    )?;
    tx.query_one(
        "UPDATE orun_mill_lot SET spent_by=NULL WHERE campaign=$1 AND town=$2
        AND keeper=$3::text::uuid AND lot=$4::text::uuid AND spent_by=$5::text::uuid AND boards
        RETURNING lot::text",
        &[&id, &town, &public, &lot, &op],
    )?;
    Ok(())
}

pub(in crate::orun::ledger) fn salvage(
    tx: &mut Transaction<'_>,
    id: &str,
    installed: i64,
) -> Result<()> {
    let row = tx.query_one(
        "SELECT operation::text FROM orun_arch_freight WHERE campaign=$1
        AND installed=$2 AND refunded IS NULL FOR UPDATE",
        &[&id, &installed],
    )?;
    refund(tx, id, row.get(0), "salvage")
}

pub(in crate::orun::ledger) fn recover(tx: &mut Transaction<'_>, id: &str) -> Result<()> {
    if let Some(mut job) = Job::read(tx, id)?
        && !job.revoked(tx, id)?
        && job.trip.leg != ArchLeg::Home
        && !job.authorised(tx, id)?
    {
        job.refund(tx, id, "permit")?;
        job.save(tx, id, false)?;
    }
    Ok(())
}

impl Ledger {
    /// The walking cursor uses its own row. Only the final hammer stroke
    /// changes the shared terrain revision. Other plots keep writing.
    pub(in crate::orun::ledger) fn advance_arch(
        &mut self,
        expected: Snapshot,
        step: Step,
    ) -> Result<Option<Snapshot>> {
        let Some(h) = self.home.as_ref().filter(|h| h.always_on) else {
            return Ok(None);
        };
        let id = &self.id;
        let mut tx = self.db.transaction()?;
        tx.query_one(
            "SELECT 1 FROM wb_home WHERE campaign=$1 AND instance=$2::text::uuid
            AND generation=$3 AND phase='active' AND NOT settling AND lease_until>clock_timestamp()
            FOR SHARE",
            &[id, &h.instance.to_string(), &expected.epoch],
        )?;
        let Some(mut job) = Job::read(&mut tx, id)? else {
            return Ok(None);
        };
        if Some(job.trip) != expected.arch_run {
            return Ok(None);
        }
        let Some(flag) = expected
            .yard
            .filter(|y| y.worker == job.trip.worker && y.job.is_none())
        else {
            return Err("missing arch assignment".into());
        };
        let mut done = false;
        let mut fitted = false;
        if !job.revoked(&mut tx, id)? {
            let j = job.trip;
            if j.leg != ArchLeg::Home && !job.authorised(&mut tx, id)? {
                job.refund(&mut tx, id, "permit")?;
            } else {
                let current = tx.query_one(
                    "SELECT revision FROM orun_rooms WHERE campaign=$1
                    AND epoch=$2 AND publisher=$3 AND state='active'",
                    &[id, &expected.epoch, &self.publisher.to_string()],
                )?;
                if current.get::<_, i64>(0) != expected.revision {
                    return Ok(None);
                }
                job.trip.pause = None;
                match step {
                    Step::Walk(p)
                        if (j.feet.x.abs_diff(p.x) + j.feet.y.abs_diff(p.y) == 1)
                            && j.feet.z.abs_diff(p.z) <= 1 =>
                    {
                        if j.leg == ArchLeg::Loaded {
                            job.trip.axis = crew::LoadAxis::along(j.feet, p);
                        }
                        job.trip.feet = p;
                        job.trip.taps = 0;
                    },
                    Step::Pick if j.leg == ArchLeg::Fetch && crew::at_rack(j.feet, j.bench) => {
                        job.trip.axis = crew::LoadAxis::along(j.bench, j.feet);
                        job.trip.leg = ArchLeg::Loaded
                    },
                    Step::Tap if j.leg == ArchLeg::Loaded && crew::at_arch(j.feet) => {
                        job.trip.taps += 1;
                        if job.trip.taps >= TAPS {
                            fitted = job.install(&mut tx, id, expected)?;
                        }
                    },
                    Step::Home if j.leg == ArchLeg::Home && j.feet == flag.source => {
                        tx.query_one(
                            "UPDATE wb_assignment SET purpose='home',generation=generation+1,
                            revision=revision+1,receipt=$3 WHERE asset=$1::text::uuid AND world=$2 \
                             RETURNING revision",
                            &[&j.worker.to_string(), id, &format!("arch-home:{}", j.order)],
                        )?;
                        done = true;
                    },
                    Step::Wait(reason) if j.pause == Some(reason) => return Ok(None),
                    Step::Wait(reason) => job.trip.pause = Some(reason),
                    _ => return Err("invalid public carrier step".into()),
                }
            }
            job.save(&mut tx, id, done)?;
        }
        let after = snapshot(&mut tx, id)?;
        tx.query_one(
            "SELECT 1 FROM wb_home WHERE campaign=$1 AND lease_until>clock_timestamp()",
            &[id],
        )?;
        #[cfg(test)]
        if fitted && std::mem::take(&mut self.interrupt_settlement) {
            return Err("test interrupted arch before commit".into());
        }
        tx.commit()?;
        self.route_dirty |= fitted;
        Ok(Some(after))
    }
}
