//! An absence belongs to the campaign, never the process claiming it.
//! The caller holds the room row and (for hosted saves) the home lease.
use super::{Carrier, Ledger, Result, Snapshot, Uuid, record_edit, snapshot};
use common::resources::{DAY, TimeOfDay};
use postgres::Transaction;
use rtsim::rule::orun::seam::Seam;
use serde::{Deserialize, Serialize};

const HZ: i64 = 30;

/// Position in real milliseconds of the server's day cycle. Keep the day
/// number too, so a resumed world does not jump to the default morning.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(in crate::orun) struct Sun {
    position: i64,
    period: i64,
}

impl Sun {
    pub(in crate::orun) fn sample(time: TimeOfDay, speed: f64) -> Self {
        let period = (1000. * DAY / speed).round().max(1.) as i64;
        Self {
            position: (time.0 / DAY * period as f64).round() as i64,
            period,
        }
    }

    pub(super) fn valid(self) -> bool { self.period > 0 }

    fn boundary(self, elapsed: i64) -> i64 {
        let phase = self
            .position
            .saturating_add(elapsed)
            .rem_euclid(self.period);
        let hour = |n: i64| ((i128::from(self.period) * i128::from(n) + 23) / 24) as i64;
        let next = [hour(6), hour(19), self.period]
            .into_iter()
            .find(|&v| v > phase)
            .unwrap();
        next - phase
    }

    pub(in crate::orun) fn morning(self) -> Option<common::orun::step::Morning> {
        let hour = ((self.position.rem_euclid(self.period) as f64 / self.period as f64) * 24.) as u8;
        (4..12).contains(&hour).then_some(common::orun::step::Morning {
            day: self.position.div_euclid(self.period),
            hour,
        })
    }

    fn time(self, elapsed_ms: i64) -> TimeOfDay {
        TimeOfDay(self.position.saturating_add(elapsed_ms) as f64 * DAY / self.period as f64)
    }
}

impl Ledger {
    pub(in crate::orun) fn observe(&mut self, sun: Option<Sun>) {
        if let Some(sun) = sun {
            self.dew.sun = Some(sun);
        }
    }

    pub(in crate::orun) fn resumed_time(&self) -> Option<TimeOfDay> {
        self.dew.sun.map(|sun| sun.time(0))
    }

    pub(in crate::orun) fn resumed_garden(&mut self) -> Result<(Snapshot, super::Dew)> {
        let s = snapshot(&mut self.db, &self.id)?;
        Ok((s, self.dew.view(s).ok_or("missing resumed carrier route")?))
    }
}

#[cfg(test)] mod tests;

// Keep the same lock order as a migration or a room write. PostgreSQL
// can lock the outer target of a writable CTE before its inner UPDATE.
#[cfg(test)]
pub(in crate::orun) fn age(
    tx: &mut Transaction<'_>,
    id: &str,
    seconds: i64,
) -> Result<(String, i64, i64)> {
    let start: i64 = tx
        .query_one(
            "UPDATE orun_rooms SET spring_away=now()-$2::bigint*interval '1 second',
         suspended_at=now()-$2::bigint*interval '1 second' WHERE campaign=$1 AND state='suspended'
         RETURNING floor(extract(epoch FROM suspended_at)*1000)::bigint",
            &[&id, &seconds],
        )?
        .get(0);
    let row = tx.query_one(
        "UPDATE orun_absences SET start_ms=$2,cursor_ms=$2,suspended_ms=$2
        WHERE campaign=$1 AND NOT returned RETURNING absence,cutoff_ms",
        &[&id, &start],
    )?;
    Ok((row.get(0), start, row.get(1)))
}

fn eligible(cursor: i64, end: i64, cutoff: i64) -> i64 {
    end.min(cutoff).saturating_sub(cursor).max(0)
}

struct Window {
    key: String,
    host: String,
    start: i64,
    cursor: i64,
    cutoff: i64,
    now: i64,
}

impl Window {
    fn lock(tx: &mut Transaction<'_>, id: &str) -> Result<Option<Self>> {
        let Some(row) = tx.query_opt(
            "SELECT host, floor(extract(epoch FROM spring_away)*1000)::bigint,
                floor(extract(epoch FROM COALESCE(suspended_at, grace_end))*1000)::bigint,
                floor(extract(epoch FROM now())*1000)::bigint
             FROM orun_rooms WHERE campaign=$1 AND spring_away IS NOT NULL FOR UPDATE",
            &[&id],
        )?
        else {
            return Ok(None);
        };
        let from: i64 = row.get(1);
        let stop: i64 = row.try_get(2)?;
        // Recovery of older profiles may only have a disconnect sample.
        let start = from.clamp(stop - 90_000, stop);
        let clock = tx.query_one(
            "INSERT INTO orun_absences(campaign,absence,start_ms,suspended_ms,cursor_ms)
             VALUES($1,$2,$3,$4,$3)
             ON CONFLICT(campaign) WHERE NOT returned DO UPDATE
             SET suspended_ms=greatest(orun_absences.start_ms,
                     least(orun_absences.suspended_ms,excluded.suspended_ms))
             RETURNING absence,start_ms,cursor_ms,cutoff_ms",
            &[&id, &Uuid::new_v4().to_string(), &start, &stop],
        )?;
        let cursor = clock.get(2);
        Ok(Some(Self {
            key: clock.get(0),
            host: row.get(0),
            start: clock.get(1),
            cursor,
            cutoff: clock.get(3),
            now: row.get::<_, i64>(3).max(cursor),
        }))
    }

    fn receipt(&self, tx: &mut Transaction<'_>, id: &str, revision: i64, due: i64) -> Result<()> {
        tx.execute(
            "INSERT INTO orun_absence_events(campaign,absence,revision,due_ms) VALUES($1,$2,$3,$4)",
            &[&id, &self.key, &revision, &due],
        )?;
        Ok(())
    }

    fn work(
        &self,
        tx: &mut Transaction<'_>,
        id: &str,
        dew: &mut Carrier,
        state: &mut Snapshot,
        from: i64,
        to: i64,
    ) -> Result<()> {
        let duration = eligible(from, to, self.cutoff);
        dew.labour(
            state,
            from - self.cursor,
            duration,
            |dew, s, at, event, before, cistern| {
                if event == "repair" { super::jobs::claim(tx, id, s)?; }
                let actor = dew.trip_owner(event).map(|v| v.to_string());
                let key = dew.event_id()?;
                s.revision = record_edit(
                    tx,
                    id,
                    actor.as_deref().unwrap_or(&self.host),
                    s.epoch,
                    s.revision,
                    &format!("orun.001.{event}"),
                    &key,
                )?;
                dew.project_water(tx, id, *s, before, cistern, event)?;
                dew.observe_shift(tx, id, s.revision, event, s.jug.watered - before.watered, s.planked)?;
                self.receipt(tx, id, s.revision, from + at)
            },
        )
    }
}

impl Carrier {
    // Use the same strides, food, lifted head, harvest reservations and bed
    // drying rule as active play. Never advance the combat/room tick. Carry
    // the fraction across arbitrary observer wakes and clean shutdowns.
    fn labour(
        &mut self,
        state: &mut Snapshot,
        offset: i64,
        duration: i64,
        mut emit: impl FnMut(
            &mut Self,
            &mut Snapshot,
            i64,
            &str,
            common::orun::jug::Jug,
            Option<u8>,
        ) -> Result<()>,
    ) -> Result<()> {
        if duration == 0
            || (!self.branch_wet && !self.pump.stalled() && self.owner.is_none()
                && !self.has_runners()
                && self.second_action().is_none()
                && self.cistern.is_none()
                && state.tank.is_none())
        {
            return Ok(());
        }
        self.settle()?;
        self.clock.input = None;
        let carry = i64::from(self.away_fraction);
        let total = duration * HZ + carry;
        self.away_fraction = (total % 1000) as u16;
        let mut checked = None;
        let mut step = 0;
        while step < total / 1000 {
            step += 1;
            let at = (step * 1000 - carry + HZ - 1) / HZ;
            let night = self.sun.map_or(self.night, |sun| {
                sun.time(offset + at).day_period().is_dark()
            });
            let shift = usize::from(night && self.second_action().is_some());
            let route = self.route(*state, night);
            if checked != Some((shift, route)) {
                self.clock.blocked = self.routes.blocked(shift)
                    || !self
                        .routes
                        .get(shift, route)
                        .is_some_and(|r| r.clear(*state));
                checked = Some((shift, route));
            }
            let before = state.jug;
            let cistern = self.cistern;
            if let Some(event) = self.garden(state, 1. / HZ as f32, night, false) {
                emit(self, state, at, event, before, cistern)?;
                if before != state.jug {
                    checked = None;
                }
                continue;
            }
            // No travel, pending spend or change of shift is possible
            // before the next bed or solar boundary. Resolve that tick
            // normally. Moving carriers still check every native stride.
            let at_rest = if night {
                !self.night_assigned()
                    || (self.second_action() == Some(super::Action::Home)
                        && (!self.demand(state) || !self.has_feed()))
            } else {
                !self.working
                    || self.reserved()
                    || (self.action == super::Action::Home && !self.demand(state))
            };
            // Resolve each tick of an active cycle through its exact release.
            if self.pump.ticks_running() { continue; }
            let stalled = self.pump.stalled() && if night {
                matches!(self.second_action(), Some(super::Action::Home | super::Action::Drink))
            } else {
                matches!(self.action, super::Action::Home | super::Action::Drink)
            };
            if self.clock.blocked || at_rest || stalled {
                let mut through = duration;
                if let Some(sun) = self.sun {
                    through = through.min(at.saturating_add(sun.boundary(offset + at) - 1));
                }
                let skip = ((through * HZ + carry) / 1000 - step).max(0);
                if state.jug.watered == 0 {
                    step += skip;
                } else {
                    let remaining = ((self.wet * 60.).round() / (2. * self.dry_rate(night))).ceil() as i64;
                    let skip = skip.min((remaining - 1).max(0));
                    self.dry_ticks(skip, night);
                    step += skip;
                }
            }
        }
        Ok(())
    }
}

pub(in crate::orun::ledger) fn begin(tx: &mut Transaction<'_>, id: &str) -> Result<()> {
    Window::lock(tx, id)?.ok_or("missing departure clock")?;
    Ok(())
}

/// Apply available work and absolute events under the same transaction
/// that saves the carrier, the wash, and the consumed interval.
pub(in crate::orun::ledger) fn settle(
    tx: &mut Transaction<'_>,
    id: &str,
    dew: &mut Carrier,
    sill: &mut Seam,
    returning: bool,
) -> Result<Option<Snapshot>> {
    let Some(span) = Window::lock(tx, id)? else {
        return Ok(None);
    };
    let mut s = snapshot(tx, id)?;
    let credit = eligible(span.cursor, span.now, span.cutoff);
    if credit > 0 && (dew.working || dew.night_assigned()) {
        dew.prepare_ground(s, None, super::super::works::latest(tx, id)?)?;
    }
    let deadline = dew.hatch_deadline();
    let split = deadline.unwrap_or(span.now).clamp(span.cursor, span.now);
    span.work(tx, id, dew, &mut s, span.cursor, split)?;
    // Finish work through the boundary before releasing either parent.
    if dew.reconcile_at(tx, id, s, span.now)? {
        s = snapshot(tx, id)?;
        span.receipt(
            tx,
            id,
            s.revision,
            deadline.ok_or("birth without deadline")?,
        )?;
    }
    span.work(tx, id, dew, &mut s, split, span.now)?;
    if let Some(sun) = &mut dew.sun {
        sun.position = sun.position.saturating_add(span.now - span.cursor);
        // Past the cutoff the sun still moves. Do not simulate missed
        // dusk transitions on the first active tick.
        if span.now > span.cutoff {
            dew.night = sun.time(0).day_period().is_dark();
        }
    }
    if credit > 0 {
        let previous = if span.cursor == span.start {
            0
        } else {
            sill.away_cycles
        };
        sill.rinse_away(credit.try_into()?);
        sill.away_cycles += previous;
    }
    tx.query_one(
        "UPDATE orun_absences SET cursor_ms=$3, returned=$4
         WHERE campaign=$1 AND absence=$2 AND NOT returned RETURNING cursor_ms",
        &[&id, &span.key, &span.now, &returning],
    )?;
    tx.execute(
        "UPDATE orun_rooms SET dew=$2, spring_sill=$3 WHERE campaign=$1",
        &[
            &id,
            &serde_json::to_string(dew)?,
            &serde_json::to_string(sill)?,
        ],
    )?;
    Ok(Some(s))
}
