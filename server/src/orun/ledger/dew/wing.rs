use super::{Carrier, Result, Snapshot, Talk, Uuid};
use common_net::msg::orun::{
    nursery::Care,
    wing::{self, Task},
};

impl Carrier {
    pub(super) fn visit(
        &mut self,
        campaign: &str,
        actor: Uuid,
        request: Talk,
        s: &mut Snapshot,
        task: Task,
    ) -> Option<&'static str> {
        let gardener = self.gardener() == Some(actor);
        let n = self.nest.as_mut()?;
        if request.id.is_nil()
            || request.install.is_some()
            || request.epoch != s.epoch
            || request.sequence != self.sequence
            || request.individual != n.grove.individual(campaign)
        {
            return None;
        }
        n.grove.apply(
            task,
            request.individual,
            actor,
            gardener,
            &mut n.plot,
            &mut s.jug.watered,
        )?;
        self.sequence += 1;
        Some(task.event())
    }

    // An imported courier may occupy a wild bell, but its home alone records
    // the capture. A rollback on the issuing continent cannot mint it twice.
    pub(in crate::orun::ledger) fn verify_grove(
        &self,
        tx: &mut postgres::Transaction<'_>,
        id: &str,
    ) -> Result<()> {
        let grove = self.nest.ok_or("missing bell garden")?.grove;
        let asset = wing::identity(id);
        let receipt = tx.query_opt(
            "SELECT carrier_request FROM orun_edits WHERE campaign=$1 AND resource='orun.003.wing'",
            &[&id],
        )?;
        if grove.taken != receipt.is_some()
            || !grove.taken && grove.courier.is_some_and(|c| c.id == asset)
        {
            return Err("bell garden disagrees with capture".into());
        }
        if let Some(row) = receipt {
            let t: Talk = serde_json::from_str(
                row.get::<_, Option<&str>>(0)
                    .ok_or("missing wing capture")?,
            )?;
            if t.individual != asset || !matches!(t.care, Some(Care::Wing(Task::Bond(_)))) {
                return Err("invalid wing capture".into());
            }
        }
        if id.starts_with(crate::orun::home::PREFIX) {
            let origin = tx.query_opt(
                "SELECT asset::text FROM wb_origin WHERE issuer=$1 AND kind='wing'",
                &[&id],
            )?;
            if origin.map(|r| r.get::<_, String>(0)) != grove.taken.then(|| asset.to_string()) {
                return Err("bell garden disagrees with registry".into());
            }
        }
        Ok(())
    }
}
