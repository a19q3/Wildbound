//! Read-only recovery for the first devnet opening. The holder supplies a
//! separate observation of the pair. Offline evidence cannot grant ownership.
use super::*;
use morph_script_common::spore_channel::{Channel, PUBLISH};
use serde::Deserialize;
use std::{ffi::OsStr, fs::File, io::Read};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    genesis: String,
    spore_type: String,
    rna_type: String,
    native: String,
    checkpoint: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    version: u16,
    birth: Birth,
    config: String,
    state_outpoint: String,
    events: Vec<Event>,
    witness: String,
}

fn decode(value: &str) -> Result<Vec<u8>> {
    hex::decode(value.strip_prefix("0x").ok_or("missing hex prefix")?).map_err(|_| "bad hex")
}

fn read(path: &OsStr) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    File::open(path)
        .map_err(|_| "missing recovery file")?
        .take(256 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read recovery file")?;
    if bytes.len() > 256 * 1024 {
        return Err("oversize recovery file");
    }
    Ok(bytes)
}

fn recover(anchor: Observation, snapshot: Snapshot, journal: Option<&[u8]>) -> Result<Value> {
    if snapshot.version != 1 || snapshot.birth.rules != 1 {
        return Err("unsupported skill encoding");
    }
    let config = decode(&snapshot.config)?;
    let channel = checked(Channel::parse(&config))?;
    let checkpoint = checked(SporeCheckpoint::parse(&decode(&anchor.checkpoint)?))?;
    let outpoint = decode(&snapshot.state_outpoint)?
        .try_into()
        .map_err(|_| "outpoint")?;
    let keys = fixture(snapshot.birth.kind)?.keys;
    if config[8..40] != decode(&anchor.genesis)?
        || channel.pair.spore_type.as_slice() != decode(&anchor.spore_type)?
        || channel.pair.rna_type.as_slice() != decode(&anchor.rna_type)?
        || channel.opening != checked(SporeCheckpoint::INITIAL.enter_channel(channel.state))?
        || !keys
            .iter()
            .zip(channel.keys)
            .all(|(key, pin)| key.to_sec1_point(true).as_bytes() == pin)
    {
        return Err("unexpected network, pair or opening");
    }
    let room = Room {
        identity: snapshot.birth,
        native: decode(&anchor.native)?,
        pair: channel.pair,
        opening: channel.opening,
        funding: channel.funding(),
        keys,
    };
    let (progress, body) = room.rebuild(&snapshot.events)?;
    let signature = decode(&snapshot.witness)?;
    if signature.first() != Some(&PUBLISH) {
        return Err("missing final publication");
    }
    checked(channel.authorise(&body, None, &signature[1..]))?;
    let state = checked(channel.candidate(&body, &[]))?;
    let mut settled = checked(
        state.settle(&room.pair, room.opening, &SporeSettlementContext {
            funding_context: room.funding,
            state_type: channel.state,
            state_outpoint: outpoint,
            descriptor_commitment: channel.digest(&body, None),
        }),
    )?;
    // One wallet sale advances only the sequence after retirement.
    if checkpoint.sequence == settled.sequence + 1 {
        settled.sequence += 1;
    }
    if settled != checkpoint {
        return Err("snapshot does not match settled RNA");
    }
    let journal_id = match journal {
        Some(bytes) => {
            let history: Vec<Signed> =
                serde_json::from_slice(bytes).map_err(|_| "invalid journal")?;
            if !history
                .iter()
                .map(|s| s.event)
                .eq(snapshot.events.iter().copied())
                || room.restore(&[], &history)? != progress
            {
                return Err("journal disagrees with snapshot");
            }
            Some(hex::encode(hash(&[bytes])))
        },
        None => None,
    };
    Ok(json!({
        "schema":"wildbound.spore.skills.v1", "individual":hex::encode(room.identity.individual),
        "kind":room.identity.kind, "identity":format!("0x{}",hex::encode(room.identity.commitment()?)),
        "skill":progress.skill, "mastery":progress.mastery, "remaining":progress.remaining,
        "completed":progress.completed, "revision":progress.revision, "sequence":checkpoint.sequence,
        "events":snapshot.events, "verified_journal":journal_id
    }))
}

pub fn command() -> Result<()> {
    let files: Vec<_> = std::env::args_os().skip(2).collect();
    if !(2..=3).contains(&files.len()) {
        return Err("usage: spore-recover observation.json snapshot.json [journal.json]");
    }
    let anchor = serde_json::from_slice(&read(&files[0])?).map_err(|_| "invalid observation")?;
    let snapshot = serde_json::from_slice(&read(&files[1])?).map_err(|_| "invalid snapshot")?;
    let journal = files.get(2).map(|p| read(p)).transpose()?;
    println!("{}", recover(anchor, snapshot, journal.as_deref())?);
    Ok(())
}
