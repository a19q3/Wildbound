//! A manifest belongs to a crew. Before sailing it is revocable.
//! After sailing both shores read the same immutable passage and kit IDs.
use crate::orun::fleet::{Fleet, Sailing};
use voyage::relay::Relay;
use super::{Ledger, Result, Snapshot, Uuid, dew::Carrier, home, record_edit, snapshot, works};
use common_net::msg::orun::voyage::{
    self, Action, Branch, Chart, Kit, Passage, Port, Request, Screen, Seat, Site, Sounding,
    Ink, Reading, SaltMark, SaltUse, Shore, TreadPlan, Yield,
};
use postgres::Transaction;
use voyage::furnace::{self, Choice, Finish, Strike, Tools};

fn destination(t: &Passage) -> &'static str {
    if t.destination() == Port::Mordane { "mordane" } else { "pelagos" }
}
use std::time::Instant;

fn persist(tx: &mut Transaction<'_>, id: &str, chart: &mut Chart, dew: &Carrier) -> Result<()> {
    chart.sequence = chart
        .sequence
        .checked_add(1)
        .ok_or("chart sequence exhausted")?;
    tx.query_one(
        "UPDATE orun_rooms SET chart=$2,dew=$3 WHERE campaign=$1 RETURNING revision",
        &[
            &id,
            &serde_json::to_string(chart)?,
            &serde_json::to_string(dew)?,
        ],
    )?;
    Ok(())
}

/// A returning group may leave between the last two heartbeats. The
/// scheduled delivery wins at its active-time boundary even in that case.
fn pour(chart: &mut Chart, now: i64) -> Option<Uuid> {
    let at = chart.pour_due().filter(|&at| at <= now)?;
    let seat = *chart.handler()?;
    chart.sample = seat.cargo;
    chart.relay.as_mut()?.delivered = Some(at);
    Some(seat.keeper)
}

/// The room lock, case allocation and published chart advance together.
/// No per-frame writes are needed for a walk in progress.
pub(super) fn settle_relay(
    tx: &mut Transaction<'_>, id: &str, home: &Chart, fleet: &Fleet, dew: &Carrier, now: i64,
) -> Result<Option<(Chart, Fleet)>> {
    let coast = fleet.coast(home, Port::Pelagos);
    if !coast.pour_due().is_some_and(|at| at <= now) { return Ok(None); }
    let mut chart = coast.into_owned();
    let keeper = pour(&mut chart, now).ok_or("missing relay handler")?;
    let trip = chart.passage.as_ref().ok_or("missing relay manifest")?;
    if dew.passage != Some(trip.id) || !trip.pet().is_some_and(|pet| dew.can_board(pet, keeper)) {
        return Err("nursery passenger changed".into());
    }
    let row = tx.query_one("SELECT chart,epoch,revision FROM orun_rooms WHERE campaign=$1", &[&id])?;
    if serde_json::from_str::<Chart>(row.get(0))? != *home {
        return Err("nursery chart changed outside its writer".into());
    }
    let mut next = fleet.clone();
    if fleet.listed {
        let row = tx.query_one("SELECT sailing FROM orun_sailings WHERE campaign=$1
            AND destination='pelagos' FOR UPDATE", &[&id])?;
        if Some(&serde_json::from_str::<Sailing>(row.get(0))?) != fleet.boat(Port::Pelagos) {
            return Err("nursery sailing changed outside its writer".into());
        }
        let seq = home.sequence.checked_add(1).ok_or("chart sequence exhausted")?;
        next.split(&mut chart, Port::Pelagos, seq);
        write_boat(tx, id, next.boat(Port::Pelagos).ok_or("missing nursery sailing")?)?;
        chart.sequence = home.sequence;
    }
    record_edit(tx, id, &keeper.to_string(), row.get(1), row.get(2),
        "orun.voyage.pour", &format!("chart:{}", home.sequence))?;
    persist(tx, id, &mut chart, dew)?;
    Ok(Some((chart, next)))
}

fn release(tx: &mut Transaction<'_>, id: &str, chart: &mut Chart, dew: &mut Carrier) -> Result<()> {
    let draft = chart.passage.take().ok_or("missing reservation")?;
    tx.execute(
        "UPDATE orun_kits SET held=NULL WHERE campaign=$1 AND held=$2",
        &[&id, &draft.id.to_string()],
    )?;
    if draft.pet().is_some() {
        dew.embark(None)?;
    }
    Ok(())
}

fn plan(tx: &mut Transaction<'_>, id: &str) -> Result<Option<TreadPlan>> {
    // Salvaging the original log does not erase the approved design.
    tx.query_opt(
        "SELECT actor,revision FROM orun_receipts WHERE campaign=$1
         AND result='fitted' ORDER BY revision LIMIT 1",
        &[&id],
    )?
    .map(|row| {
        Ok(TreadPlan {
            author: row.get::<_, &str>(0).parse()?,
            revision: row.get(1),
            version: 1,
        })
    })
    .transpose()
}

fn first_screen(tx: &mut Transaction<'_>, id: &str) -> Result<Option<Screen>> {
    tx.query_opt(
        "SELECT voyage,encounter,sample_case,active_ms FROM orun_passages
         WHERE campaign=$1 AND origin='pelagos' AND sample_case IS NOT NULL
         ORDER BY revision LIMIT 1",
        &[&id],
    )?
    .map(|r| {
        Ok(Screen {
            voyage: r.get::<_, &str>(0).parse()?,
            encounter: r.get(1),
            case: r.get::<_, &str>(2).parse()?,
            landed_ms: r.get(3),
        })
    })
    .transpose()
}

// Reconstruct both authors and the contact from the committed departure
// and edit receipts. An unfinished line is local to one manifest.
fn shore(tx: &mut Transaction<'_>, id: &str, chart: &Chart) -> Result<Option<Ink>> {
    let live = chart.passage.as_ref().filter(|_| chart.port == Port::Pelagos)
        .map(|t| t.id.to_string());
    let Some(row) = tx.query_opt(
        "SELECT p.manifest,w.actor,w.resource,i.started,e.actor,e.resource,i.finished,i.east,p.active_ms,i.span,i.drop_m
         FROM orun_shore i JOIN orun_passages p ON p.campaign=i.campaign AND p.voyage=i.voyage AND p.origin='orun'
         JOIN orun_edits w ON w.campaign=i.campaign AND w.revision=i.west
         LEFT JOIN orun_edits e ON e.campaign=i.campaign AND e.revision=i.east
         WHERE i.campaign=$1 AND (i.east IS NOT NULL OR i.voyage=$2)",
        &[&id, &live],
    )? else { return Ok(None) };
    let trip: Passage = serde_json::from_str(row.get(0))?;
    let west = row.get::<_, &str>(1).parse()?;
    let start_ms: i64 = row.get(3);
    let aboard = |keeper| trip.seat(keeper).is_some_and(|s| s.cargo.is_some());
    if !trip.flooded || !aboard(west) || row.get::<_, &str>(2) != "orun.voyage.trace"
        || !(row.get::<_, i64>(8)..trip.closes()).contains(&start_ms) {
        return Err("inconsistent western tide mark".into());
    }
    let reading = if let Some(revision) = row.get::<_, Option<i64>>(7) {
        let east = row.get::<_, &str>(4).parse()?;
        let active_ms: i64 = row.get(6);
        if !aboard(east) || row.get::<_, &str>(5) != "orun.voyage.read"
            || !(start_ms + voyage::TRAIL_MS..trip.closes()).contains(&active_ms) {
            return Err("inconsistent eastern tide mark".into());
        }
        Some(Reading {
            east, active_ms, revision,
            span: row.get::<_, i16>(9).try_into()?,
            drop: row.get::<_, i16>(10).try_into()?,
        })
    } else { None };
    Ok(Some(Ink { voyage: trip.id, encounter: trip.encounter, west, start_ms, reading }))
}

// An older lesson survives later rinses. Rebuild both marks from the log,
// including the observer's seat and the voyage that landed the cutting.
fn salt_marks(tx: &mut Transaction<'_>, id: &str) -> Result<(Option<SaltMark>, Option<SaltMark>)> {
    let mut latest = None;
    let mut lesson = None;
    for row in tx.query(
        "SELECT i.encounter,i.voyage,i.revision,i.active_ms,e.actor,e.resource,
                p.manifest,p.active_ms,r.sample_case IS NOT NULL
         FROM orun_salt i JOIN orun_edits e USING(campaign,revision)
         JOIN orun_passages p ON p.campaign=i.campaign AND p.voyage=i.voyage AND p.origin='orun'
         LEFT JOIN orun_passages r ON r.campaign=i.campaign AND r.voyage=i.voyage AND r.origin='pelagos'
         WHERE i.campaign=$1 AND (i.encounter=(SELECT max(encounter) FROM orun_salt WHERE campaign=$1)
            OR (e.resource='orun.voyage.study' AND r.sample_case IS NOT NULL))
         ORDER BY i.encounter DESC",
        &[&id],
    )? {
        let mark = SaltMark {
            encounter: row.get(0),
            voyage: row.get::<_, &str>(1).parse()?,
            revision: row.get(2),
            active_ms: row.get(3),
            keeper: row.get::<_, &str>(4).parse()?,
            choice: match row.get::<_, &str>(5) {
                "orun.voyage.study" => SaltUse::Study,
                "orun.voyage.rinse" => SaltUse::Rinse,
                _ => return Err("invalid salt observation".into()),
            },
        };
        let t: Passage = serde_json::from_str(row.get(6))?;
        if t.id != mark.voyage || t.encounter != mark.encounter
            || t.seat(mark.keeper).is_none_or(|s| s.cargo.is_none())
            || !(row.get::<_, i64>(7)..t.closes()).contains(&mark.active_ms) {
            return Err("salt observation outside the manifest".into());
        }
        latest.get_or_insert(mark);
        if mark.choice == SaltUse::Study && row.get::<_, bool>(8) {
            lesson = Some(mark);
        }
    }
    Ok((latest, lesson))
}

// A finish belongs to the keeper who made the choice. Only their case
// on the matching return leg carries a tool home, including by packet.
fn furnace_log(tx: &mut Transaction<'_>, id: &str, chart: &Chart) -> Result<(Option<Strike>, Tools)> {
    let mut tools = Tools::default();
    let mut last = None;
    for row in tx.query(
        "SELECT f.voyage,f.encounter,f.chip,f.started,c.actor,c.resource,
            f.finish,f.finished,e.actor,e.resource,p.manifest,p.active_ms,r.sample_case,r.revision
         FROM orun_furnace f JOIN orun_edits c ON c.campaign=f.campaign AND c.revision=f.chip
         LEFT JOIN orun_edits e ON e.campaign=f.campaign AND e.revision=f.finish
         JOIN orun_passages p ON p.campaign=f.campaign AND p.voyage=f.voyage AND p.destination='mordane'
         LEFT JOIN orun_passages r ON r.campaign=f.campaign AND r.voyage=f.voyage AND r.origin='mordane'
         WHERE f.campaign=$1 ORDER BY f.chip", &[&id],
    )? {
        let t: Passage = serde_json::from_str(row.get(10))?;
        let keeper = row.get::<_, &str>(4).parse()?;
        let active_ms = row.get(3);
        let mut s = Strike {
            voyage: t.id, encounter: t.encounter, keeper, active_ms, revision: row.get(2), finish: None,
        };
        let home = row.get::<_, Option<i64>>(13).is_some();
        if t.id.to_string() != row.get::<_, &str>(0) || t.encounter != row.get::<_, i64>(1)
            || t.destination() != Port::Mordane || row.get::<_, &str>(5) != "orun.voyage.chip"
            || t.seat(keeper).is_none_or(|seat| seat.cargo.is_none())
            || !(row.get::<_, i64>(11)..t.closes()).contains(&active_ms)
            || !home && (chart.port != Port::Mordane || chart.passage.as_ref() != Some(&t))
        {
            return Err("mine face outside the manifest".into());
        }
        let mut landed_case = None;
        if let Some(revision) = row.get(6) {
            let keeper = row.get::<_, &str>(8).parse()?;
            let active_ms: i64 = row.get(7);
            let choice = match row.get::<_, &str>(9) {
                "orun.voyage.mine" => Choice::Mine,
                "orun.voyage.vent" if furnace::beat(active_ms) == 3 => Choice::Vent,
                _ => return Err("invalid seam decision".into()),
            };
            let case = t.seat(keeper).and_then(|seat| seat.cargo).ok_or("missing mine case")?;
            if !(s.active_ms..t.closes()).contains(&active_ms) {
                return Err("decision after contact".into());
            }
            s.finish = Some(Finish { keeper, active_ms, revision, choice });
            if home {
                landed_case = Some(case.to_string());
                tools.land(choice);
            }
        }
        if landed_case.as_deref() != row.get::<_, Option<&str>>(12) {
            return Err("mismatched mine cargo".into());
        }
        last = Some(s);
    }
    Ok((last, tools))
}

fn write_boat(tx: &mut Transaction<'_>, id: &str, boat: &Sailing) -> Result<()> {
    tx.query_one(
        "INSERT INTO orun_sailings(campaign,destination,voyage,sailing) VALUES($1,$2,$3,$4)
         ON CONFLICT(campaign,destination) DO UPDATE SET sailing=excluded.sailing
         WHERE orun_sailings.voyage=excluded.voyage RETURNING voyage",
        &[&id,&destination(&boat.trip),&boat.trip.id.to_string(),&serde_json::to_string(boat)?],
    )?;
    Ok(())
}

fn read_fleet(tx: &mut Transaction<'_>, id: &str, listed: bool, seq: i64) -> Result<Fleet> {
    let mut fleet = Fleet {listed, ..Default::default()};
    for row in tx.query(
        "SELECT destination,voyage,sailing FROM orun_sailings WHERE campaign=$1", &[&id],
    )? {
        let b: Sailing = serde_json::from_str(row.get(2))?;
        if !listed || b.sequence <= 0 || b.sequence > seq
            || destination(&b.trip) != row.get::<_, &str>(0)
            || b.trip.id.to_string() != row.get::<_, &str>(1)
            || b.trip.crew.is_empty() || b.trip.crew.len() > 4
            || b.trip.crew[0].kit == Some(Kit::Bank)
            || b.trip.crew.iter().enumerate().any(|(i,s)| {
                b.trip.crew[..i].iter().any(|p| p.keeper == s.keeper)
                    || s.kit != Some(Kit::Bank) && fleet.ticket(s.keeper).is_some()
            })
        {
            return Err("inconsistent sailing roster".into());
        }
        fleet.boats.push(b);
    }
    Ok(fleet)
}

fn remove_boat(tx: &mut Transaction<'_>, id: &str, voyage: Uuid) -> Result<()> {
    tx.query_one("DELETE FROM orun_sailings WHERE campaign=$1 AND voyage=$2 RETURNING voyage",
        &[&id, &voyage.to_string()])?;
    Ok(())
}

pub(super) fn restore(
    tx: &mut Transaction<'_>,
    id: &str,
    package: [u8; 32],
    dew: &mut Carrier,
    state: &mut Snapshot,
    listed: bool,
) -> Result<(Chart, Fleet)> {
    let row = tx.query_one("SELECT chart,host FROM orun_rooms WHERE campaign=$1", &[
        &id,
    ])?;
    let mut chart: Chart = row
        .get::<_, Option<&str>>(0)
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    if (chart.relay.is_some() && (listed || chart.port != Port::Pelagos))
        || chart.port != Port::Orun && chart.passage.is_none()
        || chart.port == Port::Mordane && (chart.sample.is_some() || chart.latch_until.is_some())
        || (chart.port == Port::Orun && (chart.sample.is_some() || chart.latch_until.is_some()))
        || chart.sequence < 0
        || chart.filter != dew.reed_filter
    {
        return Err("inconsistent district checkpoint".into());
    }
    let mut fleet = read_fleet(tx, id, listed, chart.sequence)?;
    if listed {
        if chart.passage.is_some() {
            return Err("listed expedition missing fleet ownership".into());
        }
        let pets: Vec<_> = fleet.boats.iter().filter(|b| b.trip.pet().is_some()).map(|b| b.trip.id).collect();
        if pets.len() > 1 || pets.first().copied() != dew.passage {
            return Err("inconsistent expedition passenger".into());
        }
        // An unsigned departure never inherits consent across publishers.
        for boat in fleet.boats.iter().filter(|b| !b.away) {
            let mut draft = fleet.coast(&chart, boat.trip.destination()).into_owned();
            state.revision = record_edit(tx, id, &boat.trip.crew[0].keeper.to_string(),
                state.epoch, state.revision, "orun.voyage.cancel", &format!("cancel:{}", boat.trip.id))?;
            release(tx, id, &mut draft, dew)?;
            remove_boat(tx, id, boat.trip.id)?;
            persist(tx, id, &mut chart, dew)?;
        }
        fleet.boats.retain(|b| b.away);
        let open = tx.query("SELECT p.voyage FROM orun_passages p WHERE p.campaign=$1 AND p.origin='orun'
            AND NOT EXISTS (SELECT FROM orun_passages r WHERE r.campaign=p.campaign
                AND r.voyage=p.voyage AND r.destination='orun')", &[&id])?;
        if open.len() != fleet.boats.len() || open.iter().any(|r|
            !fleet.boats.iter().any(|b| b.trip.id.to_string() == r.get::<_, &str>(0)))
        {
            return Err("missing return manifest".into());
        }
    }
    let pelagos = fleet.coast(&chart, Port::Pelagos);
    let mordane = fleet.coast(&chart, Port::Mordane);
    // Only an actual departure can establish the first visit.
    let first = tx
        .query_one(
            "SELECT min(encounter) FROM orun_passages WHERE campaign=$1 AND origin='orun' AND destination='pelagos'",
            &[&id],
        )?
        .get::<_, Option<i64>>(0);
    let screen = first_screen(tx, id)?;
    let latest = tx.query_opt(
        "SELECT i.sounding, i.encounter, e.actor, e.resource FROM orun_intakes i
         JOIN orun_edits e USING(campaign,revision)
         WHERE i.campaign=$1 ORDER BY i.encounter DESC LIMIT 1",
        &[&id],
    )?;
    let sounding = latest
        .map(|r| -> Result<Sounding> {
            let s: Sounding = serde_json::from_str(r.get(0))?;
            let event = match s.branch {
                Branch::Fish => "orun.voyage.fish",
                Branch::Draw => "orun.voyage.draw",
            };
            if s.encounter != r.get::<_, i64>(1)
                || s.keeper.to_string() != r.get::<_, &str>(2)
                || event != r.get::<_, &str>(3)
                || (s.result == Yield::Aboard
                    && (pelagos.port != Port::Pelagos
                        || pelagos
                            .passage
                            .as_ref()
                            .is_none_or(|p| p.id != s.voyage || p.encounter != s.encounter)))
            {
                return Err("intake observation mismatch".into());
            }
            Ok(s)
        })
        .transpose()?;
    if chart.first_landing != first
        || chart.screen != screen
        || chart.filter != screen.is_some()
        || chart.sounding != sounding
        || chart.ink != shore(tx, id, &pelagos)?
        || (chart.salt, chart.lesson) != salt_marks(tx, id)?
        || (chart.strike, chart.tools) != furnace_log(tx, id, &mordane)?
        || chart.plan.is_some() && chart.plan != plan(tx, id)?
    {
        return Err("voyage journal mismatch".into());
    }
    let loaded = pelagos.port == Port::Pelagos && pelagos.passage.as_ref().is_some_and(Passage::packed);
    let reserved = if loaded {
        pelagos.passage.as_ref().and_then(Passage::cargo_bill).ok_or("invalid deck cargo")?.fill
    } else { 0 };
    let hold: i64 = tx
        .query_opt(
            "SELECT passage_hold FROM orun_stock WHERE campaign=$1 AND item='fill'",
            &[&id],
        )?
        .map_or(0, |r| r.get(0));
    if hold != reserved
        || (!loaded && pelagos.site != Site::Empty)
    {
        return Err("inconsistent deck cargo".into());
    }
    if listed {
        for b in &fleet.boats {
            let mut view = fleet.coast(&chart, b.trip.destination()).into_owned();
            if view.port == Port::Mordane && (view.sample.is_some() || view.latch_until.is_some() || view.site != Site::Empty) {
                return Err("unexpected deck at Mordane".into());
            }
            verify_trip(tx, id, package, dew, state, &mut view, row.get(1), true)?;
        }
    } else {
        verify_trip(tx, id, package, dew, state, &mut chart, row.get(1), false)?;
    }
    Ok((chart, fleet))
}

fn verify_trip(tx: &mut Transaction<'_>, id: &str, package: [u8; 32], dew: &mut Carrier,
    state: &mut Snapshot, chart: &mut Chart, owner: &str, listed: bool) -> Result<()> {
    if let Some(run) = &chart.relay {
        let ms = tx.query_one("SELECT pulse_ms FROM orun_rooms WHERE campaign=$1", &[&id])?.get(0);
        if !world::pelagos::relay::valid(chart, run, ms) {
            return Err("invalid nursery relay".into());
        }
    }
    let Some(trip) = chart.passage.as_ref() else {
        if dew.passage.is_some() {
            return Err("missing passenger manifest".into());
        }
        return Ok(());
    };
    if (!listed && trip.pet().map(|_| trip.id) != dew.passage) || trip.crew.is_empty() || trip.crew.len() > 4 {
        return Err("inconsistent expedition".into());
    }
    match chart.port {
        Port::Orun => {
            // A replacement publisher cannot inherit old passenger consent.
            state.revision = record_edit(
                tx,
                id,
                owner,
                state.epoch,
                state.revision,
                "orun.voyage.cancel",
                &format!("cancel:{}", trip.id),
            )?;
            release(tx, id, chart, dew)?;
            persist(tx, id, chart, dew)?;
        },
        Port::Pelagos | Port::Mordane => {
            let loaded = chart.port == Port::Pelagos && trip.packed();
            if trip.packages[0] != package || !voyage::supported(trip.packages[1])
                || chart.port != trip.destination()
                || chart.port == Port::Mordane && trip.packed()
                || trip.flooded != (chart.port == Port::Pelagos && chart.high_tide(trip.encounter))
                || (loaded && (!trip.flooded || trip.deck.is_some() && trip.deck != chart.plan))
                || !trip.ready()
                || chart
                    .sample
                    .is_some_and(|id| !trip.crew.iter().any(|s| s.cargo == Some(id)))
            {
                return Err("unavailable landing package".into());
            }
            let record = tx.query_one(
                "SELECT manifest,revision,deck,destination FROM orun_passages WHERE campaign=$1 AND voyage=$2 \
                 AND origin='orun'",
                &[&id, &trip.id.to_string()],
            )?;
            if serde_json::from_str::<Passage>(record.get(0))? != *trip
                || record.get::<_, &str>(3) != destination(trip)
                || (record.get::<_, &str>(2) == "packed") != loaded
            {
                return Err("crossing record mismatch".into());
            }
            if loaded {
                let orders = tx.query(
                    "SELECT resource FROM orun_edits WHERE campaign=$1 AND revision>$2
                     AND resource IN ('orun.voyage.fit','orun.voyage.salvage') ORDER BY revision",
                    &[&id, &record.get::<_, i64>(1)],
                )?;
                let expected = match chart.site {
                    Site::Empty => &[][..],
                    Site::Installed => &["orun.voyage.fit"][..],
                    Site::Salvaged => &["orun.voyage.fit", "orun.voyage.salvage"][..],
                };
                if !orders
                    .iter()
                    .map(|r| r.get::<_, &str>(0))
                    .eq(expected.iter().copied())
                {
                    return Err("worksite does not match the voyage".into());
                }
            }
            for seat in &trip.crew {
                if let Some(Kit::Sling(animal)) = seat.kit
                    && !dew.can_board(animal, seat.keeper)
                {
                    return Err("passenger mismatch".into());
                }
                if seat.kit != Some(Kit::Bank) {
                    tx.query_one(
                        "SELECT 1 FROM orun_kits WHERE campaign=$1 AND keeper=$2
                        AND serial=$3 AND held IS NULL AND place=$4",
                        &[
                            &id,
                            &seat.keeper.to_string(),
                            &seat.cargo.ok_or("missing case")?.to_string(),
                            &destination(trip),
                        ],
                    )?;
                }
            }
        },
    }
    Ok(())
}

fn roster(trip: &Passage, people: &[Uuid]) -> bool {
    // Banked guests may log off before departure. A new arrival needs
    // their own choice, so the host must open a new manifest.
    people.iter().all(|p| trip.seat(*p).is_some())
        && trip
            .crew
            .iter()
            .all(|s| s.kit == Some(Kit::Bank) || people.contains(&s.keeper))
}

fn log_leg(
    tx: &mut Transaction<'_>,
    id: &str,
    trip: &Passage,
    revision: i64,
    now: i64,
    out: bool,
    sample: Option<Uuid>,
    site: Site,
) -> Result<()> {
    let (from, to, fare) = if out {
        ("orun", destination(trip), 1_i32)
    } else {
        (destination(trip), "orun", 0)
    };
    // The reserved kit can fund exactly one span. Only settled cargo
    // re-enters the home store. Leaving the installed span spends the bill.
    let deck = if !trip.packed() {
        "none"
    } else {
        let bill = trip.cargo_bill().ok_or("invalid deck cargo")?;
        let soil = bill.fill;
        if out {
            works::apply(tx, id, -bill)?;
            tx.query_one(
                "UPDATE orun_stock SET passage_hold=$2 WHERE campaign=$1
                AND item='fill' AND passage_hold=0 RETURNING quantity",
                &[&id, &soil],
            )?;
            "packed"
        } else {
            tx.query_one(
                "UPDATE orun_stock SET passage_hold=0 WHERE campaign=$1
                AND item='fill' AND passage_hold=$2 RETURNING quantity",
                &[&id, &soil],
            )?;
            if site != Site::Installed {
                works::apply(tx, id, bill)?;
            }
            match site {
                Site::Empty => "unused",
                Site::Installed => "left",
                Site::Salvaged => "salvaged",
            }
        }
    };
    for seat in trip.crew.iter().filter(|s| s.kit != Some(Kit::Bank)) {
        let hold = out.then(|| trip.id.to_string());
        tx.query_one(
            "UPDATE orun_kits SET held=NULL,place=$5 WHERE campaign=$1 AND keeper=$2
            AND serial=$3 AND place=$4 AND held IS NOT DISTINCT FROM $6 RETURNING serial",
            &[
                &id,
                &seat.keeper.to_string(),
                &seat.cargo.ok_or("no reserved case")?.to_string(),
                &from,
                &to,
                &hold,
            ],
        )?;
    }
    tx.execute(
        "INSERT INTO \
         orun_passages(campaign,voyage,encounter,origin,destination,manifest,revision,fare,\
         active_ms,sample_case,deck)
        VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        &[
            &id,
            &trip.id.to_string(),
            &trip.encounter,
            &from,
            &to,
            &serde_json::to_string(trip)?,
            &revision,
            &fare,
            &now,
            &sample.map(|serial| serial.to_string()),
            &deck,
        ],
    )?;
    Ok(())
}

impl Ledger {
    pub(in crate::orun) fn loft_open(&self, sent: Instant) -> bool {
        let mut pulse = self.pump;
        pulse.joint = super::wash::view(self.sill_at(self.pump_time(sent)));
        pulse.refuge() == Some(voyage::refuge::Signal::High)
    }

    pub(in crate::orun) fn reconcile_crew(
        &mut self,
        host: Uuid,
        present: &[Uuid],
        sent: Instant,
    ) -> Result<bool> {
        if self.fleet.listed {
            let expired: Vec<_> = self.fleet.boats.iter().filter(|b| !b.away && (
                self.active_at.is_none() || self.pump_time(sent) >= b.trip.closes()
                || b.trip.crew.iter().any(|s| !present.contains(&s.keeper))
            )).map(|b| b.trip.crew[0].keeper).collect();
            for captain in &expired {
                self.sail(*captain, present, sent, None)?;
            }
            return Ok(!expired.is_empty());
        }
        if self.chart.port == Port::Orun
            && let Some(t) = &self.chart.passage
            && (!roster(t, present)
                || !present.contains(&host)
                || self.active_at.is_none()
                || self.pump_time(sent) >= t.closes())
        {
            return Ok(self.sail(host, present, sent, None)?.is_some());
        }
        Ok(false)
    }

    // None is an automatic release on the room heartbeat. A command names
    // one observed chart version, so a retry cannot touch a later voyage.
    pub(in crate::orun) fn sail(
        &mut self,
        actor: Uuid,
        people: &[Uuid],
        sent: Instant,
        command: Option<Request>,
    ) -> Result<Option<(Snapshot, Chart)>> {
        let now = self.pump_time(sent);
        let listed = self.fleet.listed;
        let mut chart = self.fleet.view(&self.chart, actor).into_owned();
        let action = if let Some(req) = command {
            if self.active_at.is_none()
                || req.epoch != self.epoch
                || req.sequence != chart.sequence
                || req.package != voyage::package()
                || !people.contains(&actor)
                || !chart.allowed(actor)
            {
                return Ok(None);
            }
            req.action
        } else {
            Action::Cancel
        };
        // A board press means opening or opting into the displayed departure.
        // An existing seat can never open or join another crossing.
        let opening = matches!(action, Action::Open | Action::OpenMordane);
        let coast = if opening {
            if chart.passage.is_some() { return Ok(None); }
            if action == Action::OpenMordane { Port::Mordane } else { Port::Pelagos }
        } else if let Some(t) = &chart.passage {
            t.destination()
        } else { return Ok(None) };
        if listed && opening {
            chart = self.fleet.coast(&self.chart, coast).into_owned();
            if chart.port != Port::Orun { return Ok(None); }
        }
        let participants;
        let people = if listed {
            participants = self.fleet.present(actor, action, people);
            &participants[..]
        } else { people };
        // A voyage can commit on a new beat before the next heartbeat.
        // Recovery validates both simulations against this exact clock.
        let colony = self.colony_at(now)?;
        let sill = self.sill_at(now);
        let id = &self.id;
        let mut tx = home::write(&mut self.db, id, self.home.as_ref())?;
        let row = tx.query_one(
            "SELECT host,package,state='active' AND heartbeat>now()-interval '8 seconds',chart
            FROM orun_rooms WHERE campaign=$1 AND epoch=$2 AND publisher=$3 FOR UPDATE",
            &[id, &self.epoch, &self.publisher.to_string()],
        )?;
        let owner: Uuid = row.get::<_, &str>(0).parse()?;
        let captain = if listed {
            chart.passage.as_ref().map_or(actor, |t| t.crew[0].keeper)
        } else { owner };
        if command.is_some()
            && (!row.get::<_, bool>(2)
                || self.home.as_ref().is_some_and(|h| {
                    if listed {
                        return !h.residents.contains(&actor)
                            || (action == Action::Depart && people.iter().any(|p| !h.residents.contains(p)));
                    }
                    (actor != owner && !h.members.contains(&actor))
                        || (chart.port == Port::Orun
                            && action != Action::Cancel
                            && people.iter().any(|p| *p != owner && !h.members.contains(p)))
                }))
        {
            return Ok(None);
        }
        let saved: Chart = row
            .get::<_, Option<&str>>(3)
            .map(serde_json::from_str)
            .transpose()?
            .unwrap_or_default();
        if saved != self.chart {
            return Err("chart changed outside its writer".into());
        }
        if listed {
            let row = tx.query_opt(
                "SELECT sailing FROM orun_sailings WHERE campaign=$1 AND destination=$2 FOR UPDATE",
                &[id, &if coast == Port::Pelagos { "pelagos" } else { "mordane" }],
            )?;
            let saved: Option<Sailing> = row.map(|r| serde_json::from_str(r.get(0))).transpose()?;
            if saved.as_ref() != self.fleet.boat(coast) {
                return Err("sailing changed outside its writer".into());
            }
        }
        let s = snapshot(&mut tx, id)?;
        let mut dew = self.dew.clone();
        let mut mine_case = None;
        let name = match action {
            Action::Open | Action::OpenMordane if listed && chart.passage.is_some() => {
                let t = chart.passage.as_mut().unwrap();
                if t.crew.len() >= 4 || t.seat(actor).is_some() || now >= t.closes()
                    || !people.contains(&captain)
                {
                    return Ok(None);
                }
                t.crew.push(Seat { keeper: actor, kit: None, cargo: None });
                "join"
            },
            Action::Pack(Kit::Bank) if listed && actor != captain && chart.port == Port::Orun => {
                let Some(t) = chart.passage.as_mut() else { return Ok(None) };
                let Some(seat) = t.seat(actor) else { return Ok(None) };
                if let Some(case) = seat.cargo {
                    tx.query_one(
                        "UPDATE orun_kits SET held=NULL WHERE campaign=$1 AND keeper=$2
                         AND serial=$3 AND held=$4 AND place='orun' RETURNING serial",
                        &[id,&actor.to_string(),&case.to_string(),&t.id.to_string()],
                    )?;
                }
                if matches!(seat.kit, Some(Kit::Sling(_))) { dew.embark(None)?; }
                t.crew.retain(|s| s.keeper != actor);
                "leave"
            },
            Action::Open | Action::OpenMordane
                if actor == captain
                    && chart.port == Port::Orun
                    && chart.passage.is_none()
                    && (1..=4).contains(&people.len()) =>
            {
                let mut crew = people.to_vec();
                crew.sort_unstable();
                crew.dedup();
                // The captain is always seat zero, followed by stable UUID order.
                crew.sort_by_key(|p| *p != captain);
                if crew.len() != people.len() {
                    return Ok(None);
                }
                chart.first.get_or_insert(now + voyage::NOTICE);
                let (encounter, opens) = chart.window(now);
                let base: [u8; 32] = row.get::<_, &[u8]>(1).try_into()?;
                chart.plan = plan(&mut tx, id)?;
                chart.passage = Some(Passage {
                    flooded: action == Action::Open && chart.high_tide(encounter),
                    span: None,
                    deck: None,
                    id: Uuid::new_v4(),
                    encounter,
                    opens,
                    packages: [base, if action == Action::OpenMordane { furnace::package() } else { voyage::package() }],
                    crew: crew
                        .into_iter()
                        .map(|keeper| Seat {
                            keeper,
                            kit: None,
                            cargo: None,
                        })
                        .collect(),
                });
                if action == Action::OpenMordane { "mordane" } else { "open" }
            },
            Action::Cancel
                if actor == captain && chart.port == Port::Orun && chart.passage.is_some() =>
            {
                release(&mut tx, id, &mut chart, &mut dew)?;
                "cancel"
            },
            Action::Pack(kit) if chart.port == Port::Orun => {
                let Some(t) = chart.passage.as_mut() else {
                    return Ok(None);
                };
                if now >= t.closes() || !roster(t, people) || (actor == captain && kit == Kit::Bank) {
                    return Ok(None);
                }
                let Some(seat) = t
                    .crew
                    .iter_mut()
                    .find(|s| s.keeper == actor && s.kit.is_none())
                else {
                    return Ok(None);
                };
                if let Kit::Sling(pet) = kit {
                    if !dew.can_board(pet, actor) || dew.passage.is_some() {
                        return Ok(None);
                    }
                    dew.embark(Some(t.id))?;
                }
                if kit != Kit::Bank {
                    let keeper = actor.to_string();
                    tx.execute(
                        "INSERT INTO orun_kits(campaign,keeper,serial,place)
                        VALUES($1,$2,$3,'orun') ON CONFLICT(campaign,keeper) DO NOTHING",
                        &[id, &keeper, &Uuid::new_v4().to_string()],
                    )?;
                    let row = tx.query_one(
                        "UPDATE orun_kits SET held=$3 WHERE campaign=$1 AND keeper=$2
                        AND held IS NULL AND place='orun' RETURNING serial",
                        &[id, &keeper, &t.id.to_string()],
                    )?;
                    seat.cargo = Some(row.get::<_, &str>(0).parse()?);
                }
                seat.kit = Some(kit);
                "pack"
            },
            Action::LoadSpan(span) if actor == captain && chart.port == Port::Orun => {
                let Some(t) = chart.passage.as_mut() else { return Ok(None) };
                if t.packed() || !t.flooded || now >= t.closes() || !span.current(s.joinery.drawing) {
                    return Ok(None);
                }
                t.span = Some(span);
                if !t.cargo_bill().is_some_and(|b| s.fill > b.fill && s.joinery.boards.unwrap_or(0) >= b.boards) {
                    return Ok(None);
                }
                "load"
            },
            Action::LoadDeck(load) if actor == captain && chart.port == Port::Orun => {
                let Some(t) = chart.passage.as_mut() else {
                    return Ok(None);
                };
                if !t.flooded
                    || now >= t.closes()
                    || t.packed() == load
                    || (load
                        && (chart.plan.is_none()
                            || !TreadPlan::affordable(
                                s.fill,
                                s.logs - i64::from(self.builder.is_some()),
                            )))
                {
                    return Ok(None);
                }
                t.deck = if load { chart.plan } else { None };
                t.span = None;
                if load { "load" } else { "unload" }
            },
            Action::Depart if actor == captain && chart.port == Port::Orun => {
                let Some(t) = chart.passage.as_ref() else {
                    return Ok(None);
                };
                if !t.ready()
                    || !roster(t, people)
                    || !(t.opens..t.closes()).contains(&now)
                    || s.fill < 1
                    || t.flooded != (t.destination() == Port::Pelagos && chart.high_tide(t.encounter))
                    || t.span.is_some_and(|span| {
                        !t.flooded || !span.current(s.joinery.drawing)
                            || !t.cargo_bill().is_some_and(|b| s.fill > b.fill && s.joinery.boards.unwrap_or(0) >= b.boards)
                    })
                    || t.deck.is_some()
                        && (!t.flooded
                            || t.deck != chart.plan
                            || t.deck != plan(&mut tx, id)?
                            || !TreadPlan::affordable(
                                s.fill,
                                s.logs - i64::from(self.builder.is_some()),
                            ))
                    || (t.packages[1] != voyage::package() && t.packages[1] != furnace::package())
                    || !world::pelagos::ready(t.destination())
                {
                    return Ok(None);
                }
                tx.query_one(
                    "UPDATE orun_stock SET quantity=quantity-1 WHERE campaign=$1
                    AND item='fill' AND quantity>=1 RETURNING quantity",
                    &[id],
                )?;
                if t.destination() == Port::Pelagos {
                    chart.first_landing.get_or_insert(t.encounter);
                }
                chart.returning.clear();
                chart.port = t.destination();
                chart.latch_until = None;
                chart.sample = None;
                "depart"
            },
            Action::Chip if chart.can_strike(now, None) => {
                let t = chart.passage.as_ref().unwrap();
                chart.strike = Some(Strike {
                    voyage: t.id, encounter: t.encounter, keeper: actor, active_ms: now,
                    revision: s.revision.checked_add(1).ok_or("room revision overflow")?, finish: None,
                });
                "chip"
            },
            Action::Finish(choice) if chart.can_strike(now, Some(choice)) => {
                chart.strike.as_mut().unwrap().finish = Some(Finish {
                    keeper: actor, choice, active_ms: now,
                    revision: s.revision.checked_add(1).ok_or("room revision overflow")?,
                });
                if choice == Choice::Mine { "mine" } else { "vent" }
            },
            Action::FitDeck(install) if chart.can_work(now, install) => {
                // Loading is the captain's grant to the manifest crew.
                // No placement or salvage can spend further home resources.
                chart.site = if install {
                    Site::Installed
                } else {
                    Site::Salvaged
                };
                if chart.relay.is_some() {
                    let Some(feet) = world::pelagos::relay::route(&chart, now) else {
                        return Ok(None);
                    };
                    chart.relay.as_mut().unwrap().feet = feet;
                }
                if install { "fit" } else { "salvage" }
            },
            Action::FollowInk if chart.shore(now) == Some(Shore::West) => {
                let t = chart.passage.as_ref().unwrap();
                if now + voyage::TRAIL_MS >= t.closes() { return Ok(None); }
                chart.ink = Some(Ink {
                    voyage: t.id, encounter: t.encounter, west: actor, start_ms: now, reading: None,
                });
                "trace"
            },
            Action::ReadInk if chart.shore(now) == Some(Shore::East) => {
                chart.ink.as_mut().unwrap().reading = Some(Reading {
                    east: actor, active_ms: now, revision: s.revision.checked_add(1).ok_or("room revision overflow")?,
                    span: voyage::SHORE_SPAN, drop: voyage::SHORE_DROP,
                });
                "read"
            },
            Action::Latch | Action::EastLatch | Action::SendCarrier
                if (action != Action::EastLatch || chart.shore(now) == Some(Shore::Learned))
                    && chart.port == Port::Pelagos
                    && (if action == Action::SendCarrier { chart.can_send(actor, now) } else { !chart.flowing(now) })
                    && chart.passage.as_ref().is_some_and(|t| now < t.closes()) =>
            {
                let t = chart.passage.as_ref().unwrap();
                let long = chart.fish_run(t.encounter)
                    || chart
                        .sounding
                        .is_some_and(|s| s.voyage == t.id && s.branch == Branch::Fish);
                if !chart.flowing(now) {
                    if chart.pour_due().is_none() && let Some(r) = &mut chart.relay {
                        r.opened = now;
                    }
                    chart.latch_until = Some(now + if long { 2 * voyage::FLOW } else { voyage::FLOW });
                }
                if action == Action::SendCarrier {
                    if dew.passage != Some(t.id) || !t.pet().is_some_and(|pet| dew.can_board(pet, actor))
                    {
                        return Ok(None);
                    }
                    let Some(feet) = world::pelagos::relay::route(&chart, now) else {
                        return Ok(None);
                    };
                    chart.relay = Some(Relay { started: now, opened: now, feet, delivered: None });
                    "send"
                } else if action == Action::EastLatch { "east" } else { "latch" }
            },
            Action::Scrape(choice) if chart.can_scrape(now, choice) => {
                let t = chart.passage.as_ref().unwrap();
                chart.salt = Some(SaltMark {
                    voyage: t.id,
                    encounter: t.encounter,
                    keeper: actor,
                    active_ms: now,
                    revision: s.revision.checked_add(1).ok_or("room revision overflow")?,
                    choice,
                });
                match choice {
                    SaltUse::Study => "study",
                    SaltUse::Rinse => {
                        chart.latch_until = chart.latch_until.map(|end| (end + voyage::RINSE_MS).min(t.closes()));
                        "rinse"
                    },
                }
            },
            Action::SetIntake(branch) if chart.can_set(now) => {
                let t = chart.passage.as_ref().unwrap();
                if branch == Branch::Draw
                    && dew
                        .cistern
                        .is_none_or(|n| n >= common::orun::tank::CAPACITY)
                {
                    return Ok(None);
                }
                chart.sounding = Some(Sounding {
                    voyage: t.id,
                    encounter: t.encounter,
                    keeper: actor,
                    active_ms: now,
                    branch,
                    result: Yield::Aboard,
                });
                match branch {
                    Branch::Fish => {
                        chart.latch_until = chart.latch_until.map(|end| end + voyage::FLOW);
                        "fish"
                    },
                    Branch::Draw => "draw",
                }
            },
            Action::Sample
                if chart.port == Port::Pelagos
                    && chart.flowing(now)
                    && chart.sample.is_none()
                    && chart.pour_due().is_none_or(|at| at > now)
                    && chart.passage.as_ref().is_some_and(|t| now < t.closes()) =>
            {
                let Some(case) = chart
                    .passage
                    .as_ref()
                    .and_then(|t| t.seat(actor))
                    .and_then(|s| s.cargo)
                else {
                    return Ok(None);
                };
                chart.sample = Some(case);
                "sample"
            },
            Action::Return
                if chart.port != Port::Orun && (actor == captain || !people.contains(&captain)) =>
            {
                pour(&mut chart, now);
                let t = chart.passage.as_ref().ok_or("missing return ticket")?;
                if (t.closes()..t.closes() + voyage::PACKET).contains(&now)
                    || !world::pelagos::ready(Port::Orun)
                {
                    return Ok(None);
                }
                if let Some(reading) = chart.sounding.as_mut().filter(|s| s.voyage == t.id) {
                    reading.result = match (chart.sample, reading.branch) {
                        (Some(_), Branch::Fish) => Yield::Shoal,
                        (Some(_), Branch::Draw) if dew.receive_draw()? => Yield::Stored,
                        _ => Yield::Lost,
                    };
                    tx.query_one(
                        "UPDATE orun_intakes SET sounding=$3 WHERE campaign=$1 AND encounter=$2 \
                         RETURNING revision",
                        &[id, &reading.encounter, &serde_json::to_string(reading)?],
                    )?;
                }
                if chart.sample.is_some() && let Some(mark) = chart.salt
                    && mark.voyage == t.id && mark.choice == SaltUse::Study {
                    chart.lesson = Some(mark);
                }
                dew.land_smith(t.id);
                chart.filter |= chart.sample.is_some();
                dew.reed_filter = chart.filter;
                if let Some(end) = chart.strike.filter(|s| s.voyage == t.id).and_then(|s| s.finish) {
                    chart.tools.land(end.choice);
                    mine_case = Some(t.seat(end.keeper).and_then(|s| s.cargo).ok_or("missing mine return case")?);
                }
                if t.pet().is_some() {
                    dew.embark(None)?;
                }
                chart.returning = t
                    .crew
                    .iter()
                    .filter(|s| s.kit != Some(Kit::Bank))
                    .map(|s| s.keeper)
                    .collect();
                chart.port = Port::Orun;
                if coast == Port::Pelagos { chart.ink = chart.ink.filter(|i| i.reading.is_some()); }
                chart.latch_until = None;
                "return"
            },
            _ => return Ok(None),
        };
        let revision = record_edit(
            &mut tx,
            id,
            &actor.to_string(),
            s.epoch,
            s.revision,
            &format!("orun.voyage.{name}"),
            &format!("chart:{}", self.chart.sequence),
        )?;
        if action == Action::Chip {
            let s = chart.strike.unwrap();
            tx.execute("INSERT INTO orun_furnace(campaign,voyage,encounter,chip,started) VALUES($1,$2,$3,$4,$5)",
                &[id, &s.voyage.to_string(), &s.encounter, &revision, &now])?;
        } else if let Action::Finish(_) = action {
            tx.query_one("UPDATE orun_furnace SET finish=$3,finished=$4 WHERE campaign=$1 AND voyage=$2
                AND finish IS NULL RETURNING chip", &[id, &chart.strike.unwrap().voyage.to_string(), &revision, &now])?;
        }
        if matches!(action, Action::FollowInk | Action::ReadInk) {
            let ink = chart.ink.unwrap();
            let voyage = ink.voyage.to_string();
            if let Some(line) = ink.reading {
                tx.query_one(
                    "UPDATE orun_shore SET east=$3,finished=$4,span=$5,drop_m=$6
                     WHERE campaign=$1 AND voyage=$2 AND east IS NULL RETURNING east",
                    &[id, &voyage, &revision, &now, &i16::from(line.span), &i16::from(line.drop)],
                )?;
            } else {
                tx.execute(
                    "INSERT INTO orun_shore(campaign,voyage,west,started) VALUES($1,$2,$3,$4)",
                    &[id, &voyage, &revision, &now],
                )?;
            }
        }
        if let Action::Scrape(_) = action {
            let mark = chart.salt.unwrap();
            tx.execute(
                "INSERT INTO orun_salt(campaign,encounter,voyage,revision,active_ms) VALUES($1,$2,$3,$4,$5)",
                &[id, &mark.encounter, &mark.voyage.to_string(), &revision, &now],
            )?;
        }
        if let Action::SetIntake(_) = action {
            let reading = chart.sounding.unwrap();
            tx.execute(
                "INSERT INTO orun_intakes(campaign,encounter,revision,sounding) VALUES \
                 ($1,$2,$3,$4)",
                &[
                    id,
                    &reading.encounter,
                    &revision,
                    &serde_json::to_string(&reading)?,
                ],
            )?;
        }
        if dew.cistern != self.dew.cistern {
            dew.project_water(
                &mut tx,
                id,
                Snapshot { revision, ..s },
                s.jug,
                self.dew.cistern,
                "draw",
            )?;
        }
        let mut wake = self.pump.survey.wake;
        if matches!(action, Action::Depart | Action::Return) {
            log_leg(
                &mut tx,
                id,
                chart.passage.as_ref().unwrap(),
                revision,
                now,
                action == Action::Depart,
                mine_case.or(chart.sample.take()),
                chart.site,
            )?;
            if action == Action::Return {
                wake = super::pump::wake(&mut tx, id)?;
                chart.screen = first_screen(&mut tx, id)?;
                chart.site = Site::Empty;
                chart.passage = None;
                chart.relay = None;
            }
        }
        let mut fleet = self.fleet.clone();
        if listed {
            let next = self.chart.sequence.checked_add(1).ok_or("chart sequence exhausted")?;
            fleet.split(&mut chart, coast, next);
            if let Some(boat) = fleet.boat(coast) {
                write_boat(&mut tx, id, boat)?;
            } else {
                remove_boat(&mut tx, id, self.fleet.boat(coast).ok_or("missing sailing")?.trip.id)?;
            }
            chart.sequence = self.chart.sequence;
        }
        persist(&mut tx, id, &mut chart, &dew)?;
        tx.execute(
            "UPDATE orun_rooms SET pulse_ms=$2,habitat=$3,spring_sill=$4 WHERE campaign=$1",
            &[id, &now, &serde_json::to_string(&colony)?, &serde_json::to_string(&sill)?],
        )?;
        dew.checkpoint(&mut tx, id)?;
        let state = snapshot(&mut tx, id)?;
        #[cfg(test)]
        if matches!(
            action,
            Action::Depart | Action::Return | Action::FitDeck(_) | Action::SetIntake(_)
                | Action::FollowInk | Action::ReadInk | Action::EastLatch | Action::Scrape(_) | Action::Chip | Action::Finish(_)
        ) && std::mem::take(&mut self.interrupt_settlement)
        {
            return Err("test interrupted voyage before commit".into());
        }
        super::wash::record(&mut tx, id, self.sill, sill)?;
        tx.commit()?;
        self.colony = colony;
        self.sill = sill;
        self.pump.colony = super::ecology::view(colony);
        self.pump.joint = super::wash::view(sill);
        self.pump.ms = now;
        self.pump.survey.wake = wake;
        self.active_at = self.active_at.map(|at| at.max(sent));
        self.fleet = fleet;
        self.chart = chart.clone();
        self.dew = dew;
        Ok(Some((state, chart)))
    }
}
