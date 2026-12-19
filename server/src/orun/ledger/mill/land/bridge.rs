//! One paid drawing per parcel. A receipt moves a part between staging,
//! transit and the terrain. Neither a handoff nor a refund uses room stock.
use super::{
    Bill, Edit, Outcome, Result, S, Transaction, Uuid, Vec3, View, Visit,
    shop::{Permit, label, resident},
    works,
};
use common::orun::work::{
    Tile,
    plan::{self, Site, Span},
};
use common_net::msg::orun::parcel::{Bridge, Job};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) struct Project {
    ticket: Uuid,
    site: Site,
    span: Span,
    installed: u32,
    candidate: Option<Permit>,
    builder: Option<Permit>,
}

impl Project {
    pub(super) fn describe(
        &self,
        tx: &mut Transaction<'_>,
        id: &str,
        v: Visit,
        q: &mut View,
    ) -> Result<()> {
        let mut b = Bridge {
            site: self.site,
            span: self.span,
            installed: self.installed,
            candidate: self.candidate.map(|p| label(p.actor)),
            builder: self.builder.map(|p| label(p.actor)),
            carrier: None,
            load: None,
            authorised: q.owner
                || (self.builder.is_some_and(|p| p.actor == v.actor)
                    && resident(tx, id, v.actor)? == self.builder),
        };
        if let Some(row) = tx.query_opt(
            "SELECT carrier::text,pickup::text FROM orun_parcel_load
             WHERE campaign=$1 AND project=$2::text::uuid AND delivery IS NULL",
            &[&id, &self.ticket.to_string()],
        )? {
            let carrier = row.get::<_, &str>(0).parse()?;
            b.carrier = Some(label(carrier));
            if carrier == v.actor {
                b.load = Some(row.get::<_, &str>(1).parse()?);
            }
        }
        q.bridge = Some(b);
        Ok(())
    }

    pub(super) fn holds(&self, pos: Vec3<i32>) -> bool {
        self.span
            .compile(self.ticket)
            .is_ok_and(|s| s.edits(self.site).any(|e| e.pos == pos))
    }

    fn unload(&self, tx: &mut Transaction<'_>, id: &str, op: &str) -> Result<()> {
        if tx.execute(
            "UPDATE orun_parcel_load SET delivery=$3::text::uuid
             WHERE campaign=$1 AND project=$2::text::uuid AND delivery IS NULL",
            &[&id, &self.ticket.to_string(), &op],
        )? != 1
        {
            return Err("missing bridge pickup".into());
        }
        Ok(())
    }

    pub(super) fn fit(
        &mut self,
        tx: &mut Transaction<'_>,
        id: &str,
        op: &str,
        edit: Edit,
    ) -> Result<()> {
        let sheet = self.span.compile(self.ticket).map_err(|_| "invalid span")?;
        let index = sheet
            .edits(self.site)
            .position(|e| e == edit)
            .ok_or("unplanned socket")?;
        self.installed |= 1 << index;
        self.unload(tx, id, op)
    }
}

pub(super) fn fund(
    tx: &mut Transaction<'_>,
    id: &str,
    v: Visit,
    q: &View,
    span: Span,
    turn: u8,
    slot: &mut Option<Project>,
    op: &str,
    delta: &mut Bill,
) -> Result<S> {
    if !q.owner {
        return Ok(S::Closed);
    }
    if slot.is_some() {
        return Ok(S::Pinned);
    }
    let site = Site {
        anchor: v.request.pos,
        turn,
    };
    let ticket = op.parse()?;
    let sheet = match span.compile(ticket) {
        Ok(s) => s,
        Err(reason) => return Ok(S::Refused(reason)),
    };
    if let Err(reason) = sheet.allowed(site) {
        return Ok(S::Refused(reason));
    }
    if !sheet.edits(site).all(|e| q.area.covers(e.pos)) {
        return Ok(S::Outside);
    }
    // A neighbour's ground never participates in this holding's quote.
    if let Some(super::Code::Land(reason)) = v.denial {
        return Ok(reason);
    }
    // The parcel row serialises even hand edits here. Credit matching
    // pieces on a re-pin, never refund them on cancellation.
    let local = works::nearby(tx, id, site.anchor, i32::from(span.length))?;
    let mut installed = 0u32;
    let mut missing = Vec::new();
    for (i, edit) in sheet.edits(site).enumerate() {
        match local.get(&edit.pos) {
            None | Some(Tile::Cut) => missing.push(edit),
            Some(t) if *t == edit.tile => installed |= 1 << i,
            _ => return Ok(S::Refused(Outcome::Obstructed)),
        }
    }
    let bill = plan::bill(missing);
    if q.stock.boards < bill.boards {
        return Ok(S::Refused(Outcome::NeedBoards));
    }
    if q.stock.fill < bill.fill {
        return Ok(S::Refused(Outcome::NeedFill));
    }
    *delta = -bill;
    *slot = Some(Project {
        ticket,
        site,
        span,
        installed,
        candidate: None,
        builder: None,
    });
    Ok(S::Funded)
}

pub(super) fn order(
    tx: &mut Transaction<'_>,
    id: &str,
    v: Visit,
    q: &View,
    job: Job,
    slot: &mut Option<Project>,
    op: &str,
    delta: &mut Bill,
) -> Result<S> {
    let (Some(project), Some(b)) = (slot.as_mut(), q.bridge) else {
        return Ok(S::Changed);
    };
    let pos = v.request.pos;
    match job {
        Job::Offer
            if !q.owner
                && project.builder.is_none()
                && project.candidate.is_none()
                && !b.remaining().is_empty() =>
        {
            project.candidate = Some(resident(tx, id, v.actor)?.ok_or("missing resident")?);
            Ok(S::Volunteer)
        },
        Job::Assign
            if q.owner
                && b.carrier.is_none()
                && let Some(c) = project.candidate =>
        {
            if resident(tx, id, c.actor)? != Some(c) {
                return Ok(S::Changed);
            }
            project.builder = project.candidate.take();
            Ok(S::Granted)
        },
        Job::Dismiss if q.owner && (project.builder.is_some() || project.candidate.is_some()) => {
            project.candidate = None;
            project.builder = None;
            Ok(S::Revoked)
        },
        Job::Lift if b.authorised && !b.remaining().is_empty() => {
            if !b.at_depot(pos) {
                return Ok(S::Depot);
            }
            if tx.execute(
                "INSERT INTO orun_parcel_load(campaign,carrier,pickup,project)
                 VALUES($1,$2::text::uuid,$3::text::uuid,$4::text::uuid) ON CONFLICT DO NOTHING",
                &[&id, &v.actor.to_string(), &op, &project.ticket.to_string()],
            )? == 0
            {
                return Ok(S::Busy);
            }
            Ok(S::Lifted)
        },
        Job::Return(token) if b.load == Some(token) => {
            if !b.at_depot(pos) {
                return Ok(S::Depot);
            }
            project.unload(tx, id, op)?;
            Ok(S::Restowed)
        },
        Job::Recall if q.owner && b.carrier.is_some() => {
            project.unload(tx, id, op)?;
            Ok(S::Restowed)
        },
        Job::Clear if q.owner => {
            if b.carrier.is_some() {
                return Ok(S::Busy);
            }
            *delta = plan::bill(b.remaining());
            *slot = None;
            Ok(S::Cleared)
        },
        _ => Ok(S::Closed),
    }
}
