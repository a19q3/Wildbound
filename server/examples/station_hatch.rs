//! Finish one due development job with the free nursery's inheritance rules.
//! Only the disposable station schema is accepted. No wallet or signer access.
#[path = "../src/orun/ledger/dew/nursery/inheritance.rs"]
mod inheritance;

use common::uuid::Uuid;
use common_net::msg::orun::{
    nursery::{DURATION, Egg},
    species::DEWGULLET,
};
use postgres::{Config, NoTls};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{env, error::Error};

fn main() -> Result<(), Box<dyn Error>> {
    let db = env::var("WILDBOUND_TEST_DB")?;
    let schema = env::var("WILDBOUND_STATION_SCHEMA")?;
    let id = env::args().nth(1).ok_or("missing order")?.parse::<Uuid>()?;
    if !db.starts_with("wildbound_test_")
        || !schema.starts_with("station_")
        || !schema
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err("expected disposable station database".into());
    }
    let mut config = Config::new();
    config
        .host(&env::var("PGHOST")?)
        .port(env::var("PGPORT")?.parse()?)
        .user(&env::var("PGUSER").or_else(|_| env::var("USER"))?)
        .dbname(&db)
        .options(&format!("-c search_path={schema}"));
    if let Ok(pw) = env::var("PGPASSWORD") {
        config.password(pw);
    }
    let mut conn = config.connect(NoTls)?;
    let mut tx = conn.transaction()?;
    tx.query_one(
        "SELECT 1 WHERE current_database()=$1::text AND current_schema()=$2::text",
        &[&db, &schema],
    )?;
    let key = id.to_string();
    let order = tx.query_one(
        "SELECT payer::text,campaign FROM wb_station_order
        WHERE id=$1::text::uuid AND phase='delivered' FOR UPDATE",
        &[&key],
    )?;
    let hold = tx.query_one(
        "SELECT day_parent::text,mist_parent::text,day_revision,mist_revision FROM wb_station_hold
        WHERE id=$1::text::uuid AND status='consumed' FOR UPDATE",
        &[&key],
    )?;
    let job = tx.query_one(
        "SELECT seed::text,child::text,floor(extract(epoch FROM finish)*1000)::bigint,
        finish<=clock_timestamp(),finish-started=$2::bigint*interval '1 second' FROM wb_station_job
        WHERE id=$1::text::uuid AND failure IS NULL FOR UPDATE",
        &[&key, &DURATION],
    )?;
    if let Some(child) = job.get::<_, Option<String>>(1) {
        println!("{child}");
        return Ok(());
    }
    if !job.get::<_, bool>(3) || !job.get::<_, bool>(4) {
        return Err("job not due or invalid duration".into());
    }
    let owner: String = order.get(0);
    let campaign: String = order.get(1);
    let day: String = hold.get(0);
    let mist: String = hold.get(1);
    let egg = Egg {
        job: id,
        parents: [day.parse()?, mist.parse()?],
        revisions: [hold.get(2), hold.get(3)],
        rhythms: [[0, 0], [1, 1]],
        rules: 1,
        finish_ms: job.get(2),
    };
    let birth = inheritance::inherit(egg, owner.parse()?, job.get::<_, String>(0).parse()?)?;
    let child = birth.id.to_string();
    let lineage = json!(birth).to_string();
    let digest = Sha256::digest(lineage.as_bytes());
    let state =
        json!({"Young":{"birth":birth,"taught":false,"deliveries":0,"spills":0}}).to_string();
    let count = tx.execute(
        "UPDATE wb_assignment SET reservation=NULL,revision=revision+1,generation=generation+1
        WHERE reservation=$1::text::uuid AND principal=$2::text::uuid AND purpose='stable' AND
        ((asset=$3::text::uuid AND revision=$4) OR (asset=$5::text::uuid AND revision=$6))",
        &[
            &key,
            &owner,
            &day,
            &egg.revisions[0],
            &mist,
            &egg.revisions[1],
        ],
    )?;
    if count != 2 {
        return Err("parent reservation changed".into());
    }
    tx.execute(
        "INSERT INTO wb_origin(asset,kind,species,issuer,event,rules,lineage,commitment)
        VALUES($1::text::uuid,'young',$2,$3,'station:'||$4::text,1,$5::text::jsonb,$6)",
        &[&child, &DEWGULLET, &campaign, &key, &lineage, &&digest[..]],
    )?;
    tx.execute(
        "INSERT INTO wb_assignment(asset,principal,purpose,generation,revision,receipt,state)
        VALUES($1::text::uuid,$2::text::uuid,'stable',1,1,$3,$4::text::jsonb)",
        &[&child, &owner, &key, &state],
    )?;
    tx.execute(
        "UPDATE wb_station_job SET child=$2::text::uuid WHERE id=$1::text::uuid",
        &[&key, &child],
    )?;
    tx.execute(
        "INSERT INTO wb_station_outbox(id,action) VALUES($1::text::uuid,'birth')",
        &[&key],
    )?;
    tx.commit()?;
    println!("{child}");
    Ok(())
}
