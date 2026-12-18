//! A manifest lives in the campaign row. Before sailing it is revocable.
//! After sailing both shores read the same immutable passage and kit IDs.
use super::{Ledger, Result, Snapshot, Uuid, dew::Carrier, home, record_edit, snapshot};
use common_net::msg::orun::voyage::{self, Action, Chart, Kit, Passage, Port, Request, Seat};
use postgres::Transaction;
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

pub(super) fn restore(
    tx: &mut Transaction<'_>,
    id: &str,
    package: [u8; 32],
    dew: &mut Carrier,
    state: &mut Snapshot,
) -> Result<Chart> {
    let row = tx.query_one("SELECT chart,host FROM orun_rooms WHERE campaign=$1", &[
        &id,
    ])?;
    let mut chart: Chart = row
        .get::<_, Option<&str>>(0)
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    if chart.port == Port::Pelagos && chart.passage.is_none()
        || (chart.port == Port::Orun && (chart.sample.is_some() || chart.latch_until.is_some()))
        || chart.sequence < 0
        || chart.filter != dew.reed_filter
    {
        return Err("inconsistent district checkpoint".into());
    }
    let Some(trip) = chart.passage.as_ref() else {
        if dew.passage.is_some() {
            return Err("missing passenger manifest".into());
        }
        return Ok(chart);
    };
    if trip.pet().map(|_| trip.id) != dew.passage || trip.crew.is_empty() || trip.crew.len() > 4 {
        return Err("inconsistent expedition".into());
    }
    match chart.port {
        Port::Orun => {
            // A replacement publisher cannot inherit old passenger consent.
            state.revision = record_edit(
                tx,
                id,
                row.get(1),
                state.epoch,
                state.revision,
                "orun.voyage.cancel",
                &format!("cancel:{}", trip.id),
            )?;
            release(tx, id, &mut chart, dew)?;
            persist(tx, id, &mut chart, dew)?;
        },
        Port::Pelagos => {
            if trip.packages != [package, voyage::package()]
                || !trip.ready()
                || chart
                    .sample
                    .is_some_and(|id| !trip.crew.iter().any(|s| s.cargo == Some(id)))
            {
                return Err("unavailable landing package".into());
            }
            let record = tx.query_one(
                "SELECT manifest FROM orun_passages WHERE campaign=$1 AND voyage=$2 AND \
                 origin='orun'",
                &[&id, &trip.id.to_string()],
            )?;
            if serde_json::from_str::<Passage>(record.get(0))? != *trip {
                return Err("crossing record mismatch".into());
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
                        AND serial=$3 AND held IS NULL AND place='pelagos'",
                        &[
                            &id,
                            &seat.keeper.to_string(),
                            &seat.cargo.ok_or("missing case")?.to_string(),
                        ],
                    )?;
                }
            }
        },
    }
    Ok(chart)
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
) -> Result<()> {
    let (from, to, fare) = if out {
        ("orun", "pelagos", 1_i32)
    } else {
        ("pelagos", "orun", 0)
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
         active_ms,sample_case)
        VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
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
        ],
    )?;
    Ok(())
}

impl Ledger {
    pub(in crate::orun) fn reconcile_crew(
        &mut self,
        host: Uuid,
        present: &[Uuid],
        sent: Instant,
    ) -> Result<bool> {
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
        let mut chart = self.chart.clone();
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
        let id = &self.id;
        let mut tx = home::write(&mut self.db, id, self.home.as_ref())?;
        let row = tx.query_one(
            "SELECT host,package,state='active' AND heartbeat>now()-interval '8 seconds',chart
            FROM orun_rooms WHERE campaign=$1 AND epoch=$2 AND publisher=$3 FOR UPDATE",
            &[id, &self.epoch, &self.publisher.to_string()],
        )?;
        let host: Uuid = row.get::<_, &str>(0).parse()?;
        if command.is_some()
            && (!row.get::<_, bool>(2)
                || self.home.as_ref().is_some_and(|h| {
                    (actor != host && !h.members.contains(&actor))
                        || (chart.port == Port::Orun
                            && action != Action::Cancel
                            && people.iter().any(|p| *p != host && !h.members.contains(p)))
                }))
        {
            return Ok(None);
        }
        let saved: Chart = row
            .get::<_, Option<&str>>(3)
            .map(serde_json::from_str)
            .transpose()?
            .unwrap_or_default();
        if saved != chart {
            return Err("chart changed outside its writer".into());
        }
        let s = snapshot(&mut tx, id)?;
        let mut dew = self.dew.clone();
        let name = match action {
            Action::Open
                if actor == host
                    && chart.port == Port::Orun
                    && chart.passage.is_none()
                    && (1..=4).contains(&people.len()) =>
            {
                let mut crew = people.to_vec();
                crew.sort_unstable();
                crew.dedup();
                // The captain is always seat zero, followed by stable UUID order.
                crew.sort_by_key(|p| *p != host);
                if crew.len() != people.len() {
                    return Ok(None);
                }
                chart.first.get_or_insert(now + voyage::NOTICE);
                let (encounter, opens) = chart.window(now);
                let base: [u8; 32] = row.get::<_, &[u8]>(1).try_into()?;
                chart.passage = Some(Passage {
                    id: Uuid::new_v4(),
                    encounter,
                    opens,
                    packages: [base, voyage::package()],
                    crew: crew
                        .into_iter()
                        .map(|keeper| Seat {
                            keeper,
                            kit: None,
                            cargo: None,
                        })
                        .collect(),
                });
                "open"
            },
            Action::Cancel
                if actor == host && chart.port == Port::Orun && chart.passage.is_some() =>
            {
                release(&mut tx, id, &mut chart, &mut dew)?;
                "cancel"
            },
            Action::Pack(kit) if chart.port == Port::Orun => {
                let Some(t) = chart.passage.as_mut() else {
                    return Ok(None);
                };
                if now >= t.closes() || !roster(t, people) || (actor == host && kit == Kit::Bank) {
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
            Action::Depart if actor == host && chart.port == Port::Orun => {
                let Some(t) = chart.passage.as_ref() else {
                    return Ok(None);
                };
                if !t.ready()
                    || !roster(t, people)
                    || !(t.opens..t.closes()).contains(&now)
                    || s.fill < 1
                    || t.packages[1] != voyage::package()
                    || !world::pelagos::ready(Port::Pelagos)
                {
                    return Ok(None);
                }
                tx.query_one(
                    "UPDATE orun_stock SET quantity=quantity-1 WHERE campaign=$1
                    AND item='fill' AND quantity>=1 RETURNING quantity",
                    &[id],
                )?;
                chart.returning.clear();
                chart.port = Port::Pelagos;
                chart.latch_until = None;
                chart.sample = None;
                "depart"
            },
            Action::Latch if chart.port == Port::Pelagos && !chart.flowing(now) => {
                chart.latch_until = Some(now + voyage::FLOW);
                "latch"
            },
            Action::Sample
                if chart.port == Port::Pelagos && chart.flowing(now) && chart.sample.is_none() =>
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
                if chart.port == Port::Pelagos && (actor == host || !people.contains(&host)) =>
            {
                let t = chart.passage.as_ref().ok_or("missing return ticket")?;
                if (t.closes()..t.closes() + voyage::PACKET).contains(&now)
                    || !world::pelagos::ready(Port::Orun)
                {
                    return Ok(None);
                }
                chart.filter |= chart.sample.is_some();
                dew.reed_filter = chart.filter;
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
            &format!("chart:{}", chart.sequence),
        )?;
        if matches!(action, Action::Depart | Action::Return) {
            log_leg(
                &mut tx,
                id,
                chart.passage.as_ref().unwrap(),
                revision,
                now,
                action == Action::Depart,
                chart.sample.take(),
            )?;
            if action == Action::Return {
                chart.passage = None;
            }
        }
        persist(&mut tx, id, &mut chart, &dew)?;
        tx.execute(
            "UPDATE orun_rooms SET pulse_ms=greatest(pulse_ms,$2) WHERE campaign=$1",
            &[id, &now],
        )?;
        dew.checkpoint(&mut tx, id)?;
        let state = snapshot(&mut tx, id)?;
        #[cfg(test)]
        if matches!(action, Action::Depart | Action::Return)
            && std::mem::take(&mut self.interrupt_settlement)
        {
            return Err("test interrupted voyage before commit".into());
        }
        tx.commit()?;
        self.chart = chart.clone();
        self.dew = dew;
        Ok(Some((state, chart)))
    }
}
