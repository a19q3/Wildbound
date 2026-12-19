//! The campaign row owns a single paid kit. Changing stock, the named
//! worker's load and the edit receipt is one database transaction.
use super::*;
use common::orun::{
    crew::Assembly,
    work::plan::{self, Sheet, Span},
};

fn pending(tx: &mut Transaction<'_>, id: &str, sheet: &Sheet, a: Assembly) -> Result<u32> {
    let pin = sheet.pin.ok_or("assembly without a pin")?;
    let local = works::nearby(tx, id, pin.anchor, plan::SIDE.max(i32::from(Span::MAX)) - 1)?;
    Ok(a.parts(sheet)
        .filter(|(_, e)| local.get(&e.pos) != Some(&e.tile))
        .fold(0, |bits, (bit, _)| bits | bit))
}

pub(super) fn assign(
    tx: &mut Transaction<'_>,
    id: &str,
    s: Snapshot,
    y: &mut Yard,
    actor: Uuid,
    workshop: Option<work::Workshop>,
    from_racks: bool,
) -> Result<Option<Outcome>> {
    let Some(sheet) = s.joinery.drawing.filter(|d| d.pin.is_some()) else {
        return Ok(Some(Outcome::PlanEmpty));
    };
    let mut a = Assembly {
        remaining: u32::MAX,
        load: None,
        supply: from_racks.then(Uuid::new_v4),
    };
    a.remaining = pending(tx, id, &sheet, a)?;
    if a.remaining == 0 {
        return Ok(Some(Outcome::PlanNoFrame));
    }
    for (_, e) in a.parts(&sheet) {
        if !y.contains(e.pos) {
            return Ok(Some(Outcome::OutsideYard));
        }
        if e.pos.xy() == y.source.xy() || s.tank.is_some_and(|t| t.plan.holds(e.pos)) {
            return Ok(Some(Outcome::Reserved));
        }
    }
    y.job = Some(Haul {
        id: Uuid::new_v4(),
        actor,
        workshop,
        target: y.source,
        epoch: s.epoch,
        route_revision: s.revision,
        cursor: 0,
        carrying: false,
        taps: 0,
        pause: None,
        freight: None,
        assembly: Some(a),
    });
    Ok(None)
}

pub(super) enum Funding {
    Stock { held: bool },
    DeliveredCord,
}

pub(super) fn load(
    tx: &mut Transaction<'_>,
    id: &str,
    s: Snapshot,
    j: &mut Haul,
    e: Edit,
    funding: Funding,
    now: i64,
) -> Result<bool> {
    let Some(sheet) = s.joinery.drawing else {
        return Ok(false);
    };
    let a = j.assembly.as_mut().unwrap();
    a.remaining = pending(tx, id, &sheet, *a)?;
    let Some((bit, _)) = a.parts(&sheet).find(|(_, p)| *p == e) else {
        return Ok(false);
    };
    if !s.yard.is_some_and(|y| y.contains(e.pos) && !y.held(e.pos))
        || s.tank.is_some_and(|t| t.plan.holds(e.pos))
        || works::installed(tx, id, e.pos)?.is_some_and(|t| t != Tile::Cut)
    {
        return Ok(false);
    }
    let held = matches!(funding, Funding::Stock { held: true });
    let mut stock = s.joinery.reserves.spendable(work::Bill::available(s, held));
    if matches!(funding, Funding::DeliveredCord) {
        if e.tile != Tile::Panel || stock.cord != 0 {
            return Ok(false);
        }
        stock.cord = 1;
    }
    let (_, bill) = works::quote(tx, id, e, stock, now)?;
    if bill != -e.tile.cost() {
        return Ok(false);
    }
    record_edit(
        tx,
        id,
        &j.actor.to_string(),
        s.epoch,
        s.revision,
        "orun.002.kit",
        &format!("kit:{}:{bit}", j.id),
    )?;
    let mut debit = bill;
    if matches!(funding, Funding::DeliveredCord) {
        debit.cord += 1;
    }
    works::apply(tx, id, debit)?;
    a.load = Some(e.tile);
    j.carrying = true;
    j.target = e.pos;
    Ok(true)
}

pub(super) fn slot(s: Snapshot, j: Haul) -> Option<(u32, Edit)> {
    let a = j.assembly?;
    let edit = Edit {
        pos: j.target,
        tile: a.load?,
    };
    a.parts(&s.joinery.drawing?).find(|(_, e)| *e == edit)
}

// A full soil bin keeps the kit attached to the carrier. The player can
// make room and take the same load beside the flag.
pub(super) fn repay(tx: &mut Transaction<'_>, id: &str, tile: Tile) -> Result<bool> {
    let cost = tile.cost();
    if cost.fill > 0 && !works::accepts_soil(tx, id, cost.fill)? {
        return Ok(false);
    }
    works::apply(tx, id, cost)?;
    Ok(true)
}

pub(super) fn home(tx: &mut Transaction<'_>, id: &str, s: Snapshot, j: &mut Haul) -> Result<bool> {
    let a = j.assembly.unwrap();
    if a.remaining != 0 {
        let Some(sheet) = s.joinery.drawing else {
            return Ok(false);
        };
        if j.carrying || pending(tx, id, &sheet, a)? != 0 {
            return Ok(false);
        }
    }
    if let Some(tile) = a.load
        && !repay(tx, id, tile)?
    {
        j.pause = Some(Pause::StoreFull);
        return Ok(false);
    }
    record_edit(
        tx,
        id,
        &j.actor.to_string(),
        s.epoch,
        s.revision,
        "orun.002.assembly_home",
        &format!("home:{}", j.id),
    )?;
    Ok(true)
}
