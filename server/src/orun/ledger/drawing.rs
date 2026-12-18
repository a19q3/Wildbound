//! Store a shared design and its optional pin independently from terrain.
//! The locked work journal is the sole source of copyable parts.
use super::{Outcome, Result, home, record_edit, snapshot, works};
use common::{
    orun::{
        Receipt,
        work::plan::{self, Request, Sheet, Site},
    },
    uuid::Uuid,
};
use postgres::Transaction;

pub(super) fn read(json: Option<&str>) -> Result<Option<Sheet>> {
    let sheet: Option<Sheet> = json.map(serde_json::from_str).transpose()?;
    if sheet.is_some_and(|s| !s.valid()) {
        return Err("invalid saved workshop drawing".into());
    }
    Ok(sheet)
}

pub(super) fn apply(
    tx: &mut Transaction<'_>,
    id: &str,
    actor: Uuid,
    owner: bool,
    home: Option<&home::Lease>,
    req: Request,
    ack: &mut Receipt,
) -> Result<Outcome> {
    let s = snapshot(tx, id)?;
    let old = s.joinery.drawing;
    // A resident can reuse the drawing while its author is away. The
    // active workshop grant must cover every part below, including lift.
    if !owner && home.and_then(|h| h.workshop(actor)).is_none() {
        return Ok(Outcome::HostOnly);
    }
    let (sheet, site, result) = match req {
        Request::Trace { first, last } => {
            if old.is_some_and(|d| d.pin.is_some()) {
                return Ok(Outcome::PlanActive);
            }
            if let Err(reason) = plan::bounds(first, last) {
                return Ok(reason);
            }
            let local = works::nearby(tx, id, first, plan::SIDE - 1)?;
            let sheet = match Sheet::trace(actor, first, last, |p| local.get(&p).copied()) {
                Ok(d) => d,
                Err(reason) => return Ok(reason),
            };
            (
                sheet,
                Site {
                    anchor: first,
                    turn: 0,
                },
                Outcome::PlanSaved,
            )
        },
        Request::Pin(site) | Request::Span { site, .. } => {
            let design = if let Request::Span { design, .. } = req {
                Some(design)
            } else {
                None
            };
            let sheet = match Sheet::project(old, actor, site, design) {
                Ok(sheet) => sheet,
                Err(reason) => return Ok(reason),
            };
            (sheet, site, Outcome::PlanPinned)
        },
        Request::Lift => {
            if s.yard.and_then(|y| y.job?.assembly).is_some() {
                return Ok(Outcome::Reserved);
            }
            let Some(mut sheet) = old else {
                return Ok(Outcome::PlanEmpty);
            };
            let Some(site) = sheet.pin.take() else {
                return Ok(Outcome::Stale);
            };
            (sheet, site, Outcome::PlanLifted)
        },
    };
    if !owner {
        let Some(lease) = home else {
            return Ok(Outcome::HostOnly);
        };
        for edit in sheet.edits(site) {
            if !lease.can_build(tx, id, actor, edit)? {
                return Ok(Outcome::HostOnly);
            }
        }
    }
    ack.revision = record_edit(
        tx,
        id,
        &actor.to_string(),
        s.epoch,
        s.revision,
        "orun.drawing.v1",
        &ack.id.to_string(),
    )?;
    tx.execute("UPDATE orun_rooms SET drawing=$2 WHERE campaign=$1", &[
        &id,
        &serde_json::to_string(&sheet)?,
    ])?;
    Ok(result)
}
