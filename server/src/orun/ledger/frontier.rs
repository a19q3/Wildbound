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
) -> Result<Coverage> {
    let east = Coverage::EastRibs;
    let manifest = definition();
    if let Some(row) = tx.query_opt(
        "SELECT revision,package,definition::text FROM orun_publication
          WHERE campaign=$1 AND body='Orun' ORDER BY revision DESC LIMIT 1",
        &[&campaign],
    )? {
        let saved: Value = serde_json::from_str(row.get(2))?;
        if row.get::<_, i32>(0) != east.revision()
            || row.get::<_, &[u8]>(1) != package
            || saved != manifest
        {
            return Err("unknown Orun publication".into());
        }
        return Ok(east);
    }
    if !new {
        return Err("missing current world publication".into());
    }
    if *package != orun::Profile::new(campaign.into()).package {
        return Err("East Ribs requires a verified v6 terrain reader".into());
    }
    let expansion = Uuid::new_v4();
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
