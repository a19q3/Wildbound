//! Each side commits a local edit, the exclusive assignment and the ticket
//! together. Neither side needs a connection to the other world.
use super::*;

impl Carrier {
    fn detach(&mut self, claim: &Claim, s: Snapshot) -> Result<u8> {
        let n = self.nest.as_mut().ok_or("missing nursery")?;
        let water = match claim.body {
            Portable::Temper { .. } => {
                if n.kiln.smith.take().is_none_or(|s| s.id != claim.asset || s.aboard.is_some()) {
                    return Err("missing resident Tempertoe".into());
                }
                0
            },
            Portable::Wing { .. } => {
                if n.grove.courier.take().is_none_or(|c| c.id != claim.asset) {
                    return Err("missing Pleatwing".into());
                }
                n.grove.phase = Phase::Perched;
                0
            },
            Portable::Ledge { .. } => {
                if let Some(run) = n.shoal.wheel.run && run.owned()
                    && n.shoal.roost[usize::from(run.call.slot)].is_some_and(|r| r.id == claim.asset)
                {
                    n.shoal.wheel.run = None;
                }
                let seat = n.shoal.roost.iter_mut()
                    .find(|seat| seat.is_some_and(|r| r.id == claim.asset))
                    .ok_or("missing ledge runner")?;
                *seat = None;
                0
            },
            Portable::Day { .. } => {
                self.routes.arrive(0);
                self.individual = Uuid::new_v4();
                self.owner = None;
                self.working = false;
                self.learned_irrigation = false;
                self.symbiosis = 0;
                self.deliveries = 0;
                self.spills = 0;
                self.action = Action::Drink;
                self.cursor = 0.;
                self.elapsed = 0.;
                self.cleared = s.felled;
                std::mem::take(&mut self.pouch)
            },
            Portable::Mist => {
                n.lane.stop();
                n.keeper = None;
                n.veilmist = Uuid::new_v4();
                n.mist_revision = 0;
                0
            },
            Portable::Young { .. } => {
                self.routes.arrive(1);
                n.young.take().ok_or("missing nursery shift")?.pouch
            },
            _ => return Err("reserved companion".into()),
        };
        // Pouches draw from the renewable spring, never from the hand jug.
        // Unused water goes back there, without issuing a crop or tank credit.
        Ok(water)
    }

    fn receive(&mut self, claim: Claim, s: Snapshot) -> Result<bool> {
        let n = self.nest.as_mut().ok_or("missing nursery")?;
        if n.egg.is_some() && !matches!(claim.body,Portable::Ledge { .. } | Portable::Wing { .. } | Portable::Temper { .. }) {
            return Ok(false);
        }
        match claim.body {
            Portable::Temper { forged } if n.kiln.smith.is_none() => {
                n.kiln.smith = Some(common_net::msg::orun::temper::Smith {
                    id: claim.asset, keeper: claim.keeper, forged, aboard: None,
                });
            },
            Portable::Wing {first,trips,pollen} if n.grove.courier.is_none() && !n.grove.active() => {
                n.grove.courier = Some(Courier {id:claim.asset,keeper:claim.keeper,first,trips,pollen});
                if !n.grove.valid() { return Err("invalid Pleatwing cargo".into()); }
            },
            Portable::Ledge {origin,south,drops,full} => {
                use common_net::msg::orun::wild::{COUNT,Runner};
                let Some(seat) = n.shoal.roost.iter_mut().find(|r| r.is_none()) else {
                    return Ok(false);
                };
                if origin as usize >= COUNT { return Err("invalid runner marks".into()); }
                *seat = Some(Runner {id:claim.asset,keeper:claim.keeper,origin,south,drops,full,settling:0,trip:0});
            },
            Portable::Day {
                trained,
                deliveries,
                spills,
            } if self.owner.is_none() => {
                self.routes.arrive(0);
                self.cursor = (self
                    .routes
                    .get(0, s.felled)
                    .ok_or("missing intake")?
                    .0
                    .len()
                    - 1) as f32;
                self.individual = claim.asset;
                self.owner = Some(claim.keeper);
                self.working = false;
                self.learned_irrigation = trained;
                self.symbiosis = 2;
                self.deliveries = deliveries;
                self.spills = spills;
                self.action = Action::Home;
                self.pouch = 0;
                self.elapsed = 0.;
                self.cleared = s.felled;
            },
            Portable::Mist if n.shaded && n.keeper.is_none() => {
                n.lane.stop();
                n.keeper = Some(claim.keeper);
                n.veilmist = claim.asset;
                n.mist_revision += 1;
            },
            Portable::Young {
                birth,
                fatigue,
                morning_rows,
                taught,
                deliveries,
                spills,
            } if n.young.is_none() && birth.id == claim.asset => {
                self.routes.arrive(1);
                let cursor = (self
                    .routes
                    .get(1, s.felled)
                    .ok_or("missing intake")?
                    .0
                    .len()
                    - 1) as f32;
                n.young = Some(Shift {
                    birth,
                    relay: Relay { leg: 0, fatigue, rows: morning_rows },
                    caretaker: (claim.keeper != birth.owner).then_some(claim.keeper),
                    taught,
                    deliveries,
                    spills,
                    cursor,
                    assigned: false,
                    action: Action::Home,
                    elapsed: 0.,
                    cleared: s.felled,
                    pouch: 0,
                });
            },
            _ => return Ok(false),
        }
        Ok(true)
    }
}

impl Ledger {
    pub(in crate::orun) fn move_pulse(&mut self) -> Result<Option<(Snapshot, Dew)>> {
        let Some(home) = &self.home else {
            return Ok(None);
        };
        let id = &self.id;
        let mut tx = crate::orun::home::write(&mut self.db, id, Some(home))?;
        let Some(row) = tx.query_opt(
            "SELECT ticket::text,asset::text,principal::text,expected,status,destination
            FROM wb_transfer WHERE (source=$1 AND status='queued') OR (destination=$1 AND \
             status='transit')
            ORDER BY requested_at,ticket LIMIT 1 FOR UPDATE SKIP LOCKED",
            &[id],
        )?
        else {
            return Ok(None);
        };
        let ticket: &str = row.get(0);
        let key: &str = row.get(1);
        let actor: &str = row.get(2);
        let expected: i64 = row.get(3);
        let outgoing = row.get::<_, &str>(4) == "queued";
        let dest: Option<&str> = row.get(5);
        let asset = Uuid::parse_str(key)?;
        let keeper = Uuid::parse_str(actor)?;
        tx.query_one(
            "SELECT 1 FROM orun_rooms WHERE campaign=$1 AND epoch=$2 AND publisher=$3 FOR UPDATE",
            &[id, &self.epoch, &self.publisher.to_string()],
        )?;
        let s = snapshot(&mut tx, id)?;
        let mut next = self.dew.clone();
        next.settle()?;
        next.clock.input = None;
        if outgoing {
            let claim = next.claims().into_iter().find(|c| {
                c.asset == asset && c.keeper == keeper && matches!(c.purpose, "home" | "work")
            });
            let Some(claim) = claim.filter(|c| match c.body {
                Portable::Temper { .. } => c.purpose == "home",
                Portable::Ledge { .. } | Portable::Wing { .. } => true,
                _ => !next.reserved() && !(next.passage.is_some() && next.individual == asset),
            }) else {
                reject(tx, ticket, "unavailable")?;
                return Ok(None);
            };
            let purpose = if dest.is_some() { "travel" } else { "stable" };
            if tx.execute(
                "UPDATE wb_assignment SET world=NULL,epoch=NULL,purpose=$7,
                generation=generation+1,revision=revision+1,receipt=$6,state=$8::text::jsonb
                WHERE asset=$1::text::uuid AND principal=$2::text::uuid AND world=$3 AND epoch=$4
                AND generation=$5 AND purpose IN ('home','work')",
                &[
                    &key,
                    &actor,
                    id,
                    &self.epoch,
                    &expected,
                    &ticket,
                    &purpose,
                    &serde_json::to_string(&claim.body)?,
                ],
            )? != 1
            {
                reject(tx, ticket, "stale")?;
                return Ok(None);
            }
            let water = i16::from(next.detach(&claim, s)?);
            let revision = record_edit(
                &mut tx,
                id,
                actor,
                s.epoch,
                s.revision,
                "orun.stable.out",
                &format!("out:{ticket}"),
            )?;
            tx.execute(
                "UPDATE wb_transfer SET departure=$2,water_returned=$3,
                status=CASE WHEN destination IS NULL THEN 'stable' ELSE 'transit' END
                WHERE ticket=$1::text::uuid",
                &[&ticket, &revision, &water],
            )?;
        } else {
            let locked = tx.query_one(
                "SELECT state::text,spore IS NOT NULL FROM wb_assignment JOIN wb_origin USING(asset)
                WHERE asset=$1::text::uuid
                AND principal=$2::text::uuid AND purpose='travel' AND generation=$3 AND receipt=$4 \
                 FOR UPDATE",
                &[&key, &actor, &(expected + 1), &ticket],
            )?;
            let body = serde_json::from_str(locked.get(0))?;
            if let Portable::Young { birth, .. } = body
                && birth.owner != keeper && !locked.get::<_, bool>(1)
            {
                return Err("unbound child cannot change keeper".into());
            }
            let allowed = home.members.contains(&keeper)
                || tx
                    .query_opt(
                        "SELECT 1 FROM wb_home WHERE campaign=$1
                AND administrator=$2::text::uuid",
                        &[id, &actor],
                    )?
                    .is_some();
            if !allowed
                || matches!(body, Portable::Temper { .. }) && self.fleet.position(&self.chart, keeper).0 != common_net::msg::orun::voyage::Port::Orun
                || !next.receive(
                    Claim {
                        asset,
                        keeper,
                        purpose: "home",
                        body,
                    },
                    s,
                )?
            {
                let reason = if allowed { "no_slot" } else { "membership" };
                tx.execute(
                    "UPDATE wb_assignment SET \
                     purpose='stable',generation=generation+1,revision=revision+1
                    WHERE asset=$1::text::uuid",
                    &[&key],
                )?;
                tx.execute(
                    "UPDATE wb_transfer SET status='stable',reason=$2 WHERE ticket=$1::text::uuid",
                    &[&ticket, &reason],
                )?;
                tx.commit()?;
                return Ok(None);
            }
            let revision = record_edit(
                &mut tx,
                id,
                actor,
                s.epoch,
                s.revision,
                "orun.stable.in",
                &format!("in:{ticket}"),
            )?;
            tx.execute(
                "UPDATE wb_assignment SET world=$2,epoch=$3,purpose='home',
                generation=generation+1,revision=revision+1 WHERE asset=$1::text::uuid",
                &[&key, id, &self.epoch],
            )?;
            tx.execute(
                "UPDATE wb_transfer SET status='delivered',arrival=$2 WHERE ticket=$1::text::uuid",
                &[&ticket, &revision],
            )?;
        }
        next.sequence = next
            .sequence
            .checked_add(1)
            .ok_or("carrier sequence exhausted")?;
        let s = snapshot(&mut tx, id)?;
        next.reconcile(&mut tx, id, s)?;
        tx.execute("UPDATE orun_rooms SET dew=$2 WHERE campaign=$1", &[
            id,
            &serde_json::to_string(&next)?,
        ])?;
        next.checkpoint(&mut tx, id)?;
        let view = next.view(s).ok_or("invalid carrier destination")?;
        tx.commit()?;
        self.dew = next;
        self.route_dirty = true;
        Ok(Some((s, view)))
    }
}

fn reject(mut tx: Transaction<'_>, ticket: &str, reason: &str) -> Result<()> {
    tx.execute(
        "UPDATE wb_transfer SET status='rejected',reason=$2 WHERE ticket=$1::text::uuid",
        &[&ticket, &reason],
    )?;
    tx.commit()?;
    Ok(())
}
