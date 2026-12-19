//! Publish access to adjacent native chunks on a writer handover. The v6
//! generators and the overlay ledger do not run a conversion here.
use super::Result;
use common::{
    orun,
    terrain::exploration::{Coverage, MIN, NATIVE_SIDE},
    uuid::Uuid,
};
use postgres::Transaction;
use serde_json::{Value, json};

pub(super) fn requested(campaign: &str) -> Result<Option<Uuid>> {
    let Some(value) = std::env::var_os("ORUN_EXPANSION") else {
        return Ok(None);
    };
    let (target, id) = value
        .to_str()
        .and_then(|s| s.rsplit_once('@'))
        .ok_or("expected ORUN_EXPANSION=campaign@uuid")?;
    if target != campaign {
        return Ok(None);
    }
    let id = Uuid::parse_str(id)?;
    if id.is_nil() {
        return Err("empty expansion id".into());
    }
    Ok(Some(id))
}

fn definition() -> Value {
    json!({
        "version":orun::VERSION, "body":"Orun", "grid":NATIVE_SIDE,
        "origin":[MIN.x,MIN.y], "side":Coverage::EastRibs.side(),
        "protected":Coverage::Inlet.side(), "sea":orun::SEA,
        "seeds":[orun::SEED,orun::TERRAIN_SEED,orun::CLIMATE_SEED,orun::SETTLEMENT_SEED],
        "decorators":"relief-chacha8-xy-v1",
        "relief":orun::RELIEF, "district":orun::DISTRICT,
    })
}

/// Called inside the same transaction as the lease claim and writer
/// change, after package validation, with the campaign row locked.
pub(in crate::orun) fn resolve(
    tx: &mut Transaction<'_>,
    campaign: &str,
    package: &[u8; 32],
    new: bool,
    request: Option<Uuid>,
) -> Result<Coverage> {
    let east = Coverage::EastRibs;
    let manifest = definition();
    if let Some(row) = tx.query_opt(
        "SELECT revision,expansion::text,package,definition::text FROM orun_publication
          WHERE campaign=$1 AND body='Orun' ORDER BY revision DESC LIMIT 1",
        &[&campaign],
    )? {
        let issued: Uuid = row.get::<_, &str>(1).parse()?;
        let saved: Value = serde_json::from_str(row.get(3))?;
        if row.get::<_, i32>(0) != east.revision()
            || row.get::<_, &[u8]>(2) != package
            || saved != manifest
            || request.is_some_and(|id| id != issued)
        {
            return Err("unknown Orun publication or conflicting expansion id".into());
        }
        return Ok(east);
    }
    if !new && request.is_none() {
        return Ok(Coverage::Inlet);
    }
    if !orun::accepts_save(orun::V6_PACKAGE, *package) {
        return Err("East Ribs requires a verified v6 terrain reader".into());
    }
    let expansion = request.unwrap_or_else(Uuid::new_v4);
    tx.query_one(
        "INSERT INTO orun_publication
        (campaign,body,revision,expansion,package,definition,prior_epoch,prior_edit,prior_tick)
        SELECT campaign,'Orun',$2,$3::text::uuid,package,$4::text::jsonb,epoch,revision,last_tick
        FROM orun_rooms WHERE campaign=$1 AND package=$5 RETURNING expansion::text",
        &[
            &campaign,
            &east.revision(),
            &expansion.to_string(),
            &manifest.to_string(),
            &&package[..],
        ],
    )?;
    Ok(east)
}

#[cfg(test)]
mod tests {
    use super::*;
    use postgres::{GenericClient, NoTls};

    // Only for a stopped disposable copy. Read entire campaign rows, including
    // rows unknown to this reader, without exposing their contents in logs.
    fn inventory(
        db: &mut impl GenericClient,
        campaign: &str,
    ) -> Result<Vec<(String, i64, Vec<u8>)>> {
        let mut out = Vec::new();
        for row in db.query(
            "SELECT quote_ident(table_name) FROM information_schema.columns
            WHERE table_schema=current_schema() AND column_name='campaign'
              AND table_name <> 'orun_publication' ORDER BY table_name",
            &[],
        )? {
            let table: String = row.get(0);
            let row = db.query_one(
                &format!(
                    "SELECT count(*),sha256(convert_to(
                coalesce(jsonb_agg(to_jsonb(t) ORDER BY to_jsonb(t))::text,'[]'),'UTF8'))
                FROM {table} t WHERE campaign=$1"
                ),
                &[&campaign],
            )?;
            out.push((table, row.get(0), row.get(1)));
        }
        Ok(out)
    }

    #[test]
    #[ignore = "requires ORUN_EXPANSION_COPY pointing at an isolated pre-70 test database"]
    fn rehearse_saved_campaigns_on_a_copy() -> Result<()> {
        let cfg = std::env::var("ORUN_EXPANSION_COPY")?.parse::<postgres::Config>()?;
        assert!(
            cfg.get_dbname()
                .is_some_and(|n| n.starts_with("wildbound_test_"))
        );
        let mut db = cfg.connect(NoTls)?;
        let rows = db.query(
            "SELECT campaign, package FROM orun_rooms
            WHERE state='suspended' ORDER BY campaign",
            &[],
        )?;
        assert!(!rows.is_empty());
        let mut frozen = Vec::new();
        for row in rows {
            let id: String = row.get(0);
            let package: [u8; 32] = row.get::<_, &[u8]>(1).try_into()?;
            let old = inventory(&mut db, &id)?;
            frozen.push((id, package, old));
        }
        super::super::ensure_room_schema(&mut db)?;
        let mut kept = 0;
        for (id, package, before) in &frozen {
            let expansion = Uuid::new_v4();
            let mut tx = db.transaction()?;
            tx.query_one(
                "SELECT 1 FROM orun_rooms WHERE campaign=$1 AND state='suspended' FOR UPDATE",
                &[id],
            )?;
            assert_eq!(resolve(&mut tx, id, package, false, None)?, Coverage::Inlet);
            assert!(resolve(&mut tx, id, &[0; 32], false, Some(expansion)).is_err());
            assert_eq!(
                resolve(&mut tx, id, package, false, Some(expansion))?,
                Coverage::EastRibs
            );
            tx.rollback()?;
            let mut tx = db.transaction()?;
            tx.query_one(
                "SELECT 1 FROM orun_rooms WHERE campaign=$1 AND state='suspended' FOR UPDATE",
                &[id],
            )?;
            assert_eq!(resolve(&mut tx, id, package, false, None)?, Coverage::Inlet);
            assert_eq!(
                resolve(&mut tx, id, package, false, Some(expansion))?,
                Coverage::EastRibs
            );
            tx.commit()?;
            let mut reopened = cfg.connect(NoTls)?;
            let mut tx = reopened.transaction()?;
            assert_eq!(
                resolve(&mut tx, id, package, false, None)?,
                Coverage::EastRibs
            );
            assert_eq!(
                resolve(&mut tx, id, package, false, Some(expansion))?,
                Coverage::EastRibs
            );
            assert!(resolve(&mut tx, id, package, false, Some(Uuid::new_v4())).is_err());
            let after = inventory(&mut tx, id)?;
            assert_eq!(before.len(), after.len());
            for (old, new) in before.iter().zip(after) {
                assert_eq!(old, &new, "changed table {}", old.0);
                kept += old.1;
            }
            tx.rollback()?;
        }
        println!(
            "Expansion copy: {} campaigns, {} tables, {kept} original rows matched",
            frozen.len(),
            frozen[0].2.len()
        );
        Ok(())
    }
}
