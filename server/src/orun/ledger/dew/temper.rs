use super::{Carrier, Result, Snapshot, Talk, Uuid};
use common_net::msg::orun::{
    nursery::Care,
    pump::Joint,
    temper::{self, Smith, Task},
    voyage::{Chart, Kit, Passage, Port},
};

impl Carrier {
    pub(super) fn temper(
        &mut self,
        campaign: &str,
        actor: Uuid,
        request: Talk,
        s: &Snapshot,
        task: Task,
        chart: &Chart,
        ms: i64,
        joint: Joint,
    ) -> Option<&'static str> {
        if request.id.is_nil()
            || request.install.is_some()
            || request.epoch != s.epoch
            || request.sequence != self.sequence
            || !chart.allowed(actor)
        {
            return None;
        }
        let kiln = &mut self.nest.as_mut()?.kiln;
        match task {
            Task::Bond { voyage, .. }
                if kiln.bond(chart, ms, actor)? == task
                    && request.individual == temper::identity(campaign) =>
            {
                kiln.taken = true;
                kiln.smith = Some(Smith {
                    id: request.individual,
                    keeper: actor,
                    forged: 0,
                    aboard: Some(voyage),
                });
            },
            Task::Fire { .. } if chart.port == Port::Orun && kiln.fire(actor, joint)? == task => {
                let smith = kiln.smith.as_mut()?;
                if smith.id != request.individual {
                    return None;
                }
                smith.forged = smith.forged.checked_add(1)?;
                kiln.spare = true;
            },
            _ => return None,
        }
        self.sequence += 1;
        Some(task.event())
    }

    pub(in crate::orun::ledger) fn land_smith(&mut self, voyage: Uuid) {
        if let Some(smith) = self.nest.as_mut().and_then(|n| n.kiln.smith.as_mut())
            && smith.aboard == Some(voyage)
        {
            smith.aboard = None;
            self.sequence += 1;
        }
    }

    pub(in crate::orun::ledger) fn verify_kiln(
        &self,
        tx: &mut postgres::Transaction<'_>,
        id: &str,
    ) -> Result<()> {
        let kiln = self.nest.ok_or("missing kiln")?.kiln;
        let asset = temper::identity(id);
        let native = kiln.smith.filter(|s| s.id == asset);
        let receipt = tx.query_opt(
            "SELECT actor,carrier_request,revision FROM orun_edits WHERE campaign=$1 AND \
             resource='orun.083.tempertoe'",
            &[&id],
        )?;
        if kiln.taken != receipt.is_some()
            || !kiln.taken && native.is_some()
            || kiln
                .smith
                .is_some_and(|s| s.id != asset && s.aboard.is_some())
        {
            return Err("kiln disagrees with capture".into());
        }
        if let Some(row) = receipt {
            let actor: Uuid = row.get::<_, &str>(0).parse()?;
            let t: Talk = serde_json::from_str(row.get(1))?;
            let Some(Care::Temper(Task::Bond { voyage, revision })) = t.care else {
                return Err("invalid Tempertoe capture".into());
            };
            let trip = tx.query_one(
                "SELECT p.manifest,r.revision FROM orun_passages p
                 JOIN orun_furnace f ON f.campaign=p.campaign AND f.voyage=p.voyage
                 JOIN orun_edits e ON e.campaign=f.campaign AND e.revision=f.finish
                 LEFT JOIN orun_passages r ON r.campaign=p.campaign AND r.voyage=p.voyage AND \
                 r.origin='mordane'
                 WHERE p.campaign=$1 AND p.voyage=$2 AND p.destination='mordane' AND f.finish=$3
                 AND e.resource='orun.voyage.vent'",
                &[&id, &voyage.to_string(), &revision],
            )?;
            let passage: Passage = serde_json::from_str(trip.get(0))?;
            let returned: Option<i64> = trip.get(1);
            let capture: i64 = row.get(2);
            if t.individual != asset
                || revision >= capture
                || returned.is_some_and(|r| r <= capture)
                || passage
                    .seat(actor)
                    .is_none_or(|seat| seat.kit != Some(Kit::Pot))
                || native.and_then(|s| s.aboard) != returned.is_none().then_some(voyage)
                || returned.is_none() && native.is_none_or(|s| s.keeper != actor)
            {
                return Err("Tempertoe has no matching vent passage".into());
            }
        }
        if id.starts_with(crate::orun::home::PREFIX) {
            let origin = tx.query_opt(
                "SELECT asset::text FROM wb_origin WHERE issuer=$1 AND kind='temper'",
                &[&id],
            )?;
            if origin.map(|r| r.get::<_, String>(0)) != kiln.taken.then(|| asset.to_string()) {
                return Err("kiln disagrees with registry".into());
            }
        }
        Ok(())
    }
}
