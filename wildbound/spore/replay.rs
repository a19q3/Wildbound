//! Offline replay by default. The isolated development runner also uses this
//! process for deterministic test-wallet signatures and evidence review.
mod channel;
mod devnet;
mod recovery;
use channel::*;
use ckb_types::{packed::Script, prelude::*};
use k256::ecdsa::{SigningKey, VerifyingKey};
use morph_script_common::{
    blake2b256 as hash,
    multi_asset::encode_multi_asset_vault_args,
    relative_block_since,
    spore_custody::{
        ResolvedPairCell, SporeCandidate, SporeCheckpoint, SporeCustodyPair, SporeSettlementContext,
    },
    spore_rna::{RnaArgs, SECP256K1_BLAKE160, SporePairTag},
};
use serde_json::{Value, json};

fn script(code: Digest, mode: u8, args: &[u8]) -> Script {
    Script::new_builder()
        .code_hash(code.pack())
        .hash_type(mode)
        .args(args.pack())
        .build()
}
fn wallet(key: &VerifyingKey) -> Script {
    let id = hash(&[key.to_sec1_point(true).as_bytes()]);
    script(SECP256K1_BLAKE160, 1, &id[..20])
}
fn cells<'a>(room: &'a Room, owner: Digest, rna: &'a [u8]) -> [ResolvedPairCell<'a>; 2] {
    let p = room.pair;
    [
        ResolvedPairCell {
            type_hash: p.spore_type,
            lock_hash: owner,
            capacity: p.spore_capacity,
            data: &room.native,
        },
        ResolvedPairCell {
            type_hash: p.rna_type,
            lock_hash: owner,
            capacity: p.rna_capacity,
            data: rna,
        },
    ]
}

fn fixture(kind: Kind) -> Result<Room> {
    // Public review pins its own participants independently of the file.
    let keys = [
        "031b84c5567b126440995d3ed5aaba0565d71e1834604819ff9c17f5e9d5dd078f",
        "024d4b6cd1361032ca9bd2aeb9d900aa4d45d9ead80ac9423374c451a7254d0766",
    ]
    .map(|s| VerifyingKey::from_sec1_bytes(&hex::decode(s).unwrap()).unwrap());
    let (individual, look) = match kind {
        Kind::Dewgullet => ([1; 16], 2),
        Kind::Keeper => ([2; 16], 7),
    };
    let identity = Birth {
        rules: 1,
        kind,
        individual,
        look,
        origin: hash(&[b"orun.fixture.origin", &individual]),
        lineage: hash(&[b"orun.fixture.lineage", &individual]),
    };
    let birth = identity.commitment()?;
    let tag = SporePairTag {
        rule_id: [7; 32],
        policy: hash(&[b"wildbound.fixture.policy.v1"]),
        identity: Some(birth),
    };
    let native = checked(tag.encode())?;
    let native_type = script([8; 32], 1, &hash(&[b"fixture.spore.id", &birth]));
    let spore_type = hash(&[native_type.as_slice()]);
    let args = RnaArgs {
        spore_identity: spore_type,
        policy: tag.policy,
    };
    let rna_type = script([9; 32], 2, &args.encode());
    let state_type = hash(&[b"fixture.state", &spore_type]);
    let delay = relative_block_since(24).map_err(|_| "bad challenge")?;
    let vault_args = encode_multi_asset_vault_args(&[10; 32], delay, &state_type, &[11; 32])
        .map_err(|_| "bad vault")?;
    let vault = script([12; 32], 2, &vault_args);
    let opening = checked(SporeCheckpoint::INITIAL.enter_channel(state_type))?;
    let frozen = checked(opening.encode())?;
    let pair = SporeCustodyPair {
        spore_type,
        spore_data: hash(&[&native]),
        rna_type: hash(&[rna_type.as_slice()]),
        opening_checkpoint: hash(&[&frozen]),
        policy: tag.policy,
        vault_lock: hash(&[vault.as_slice()]),
        spore_capacity: 407 * 100_000_000,
        rna_capacity: 350 * 100_000_000,
    };
    let wallets = keys.each_ref().map(wallet);
    checked(pair.verify_geometry(
        vault.as_slice(),
        native_type.as_slice(),
        &native,
        rna_type.as_slice(),
        wallets.each_ref().map(|s| s.as_slice()),
    ))?;
    let funding = hash(&[
        b"wildbound.fixture.funding",
        &checked(pair.encode())?,
        &state_type,
    ]);
    let room = Room {
        identity,
        pair,
        native,
        opening,
        funding,
        keys,
    };
    let owner = hash(&[wallets[0].as_slice()]);
    checked(pair.verify_admission(
        &cells(&room, owner, &checked(SporeCheckpoint::INITIAL.encode())?),
        &cells(&room, pair.vault_lock, &frozen),
        &owner,
        state_type,
    ))?;
    Ok(room)
}

fn events(kind: Kind) -> [Event; 4] {
    use Action::*;
    let [first, second, job] = match kind {
        Kind::Dewgullet => [Carry, Lift, Irrigate],
        Kind::Keeper => [Survey, Brace, Span],
    };
    [
        Event {
            actor: 0,
            action: first,
        },
        Event {
            actor: 0,
            action: second,
        },
        Event {
            actor: 0,
            action: Transfer,
        },
        Event {
            actor: 1,
            action: job,
        },
    ]
}

fn demo_keys() -> [SigningKey; 2] {
    // Publicly known fixture scalars. No input path accepts personal keys.
    [1u8, 2].map(|i| SigningKey::from_slice(&[i; 32]).unwrap())
}

fn run(kind: Kind) -> Result<Value> {
    let keys = demo_keys();
    let room = fixture(kind)?;
    let signed = room.rehearse(&events(kind), &keys)?;
    review(kind, signed)
}

fn review(kind: Kind, signed: Vec<Signed>) -> Result<Value> {
    let room = fixture(kind)?;
    if signed.len() != 4 || !signed.iter().map(|s| s.event).eq(events(kind)) {
        return Err("unexpected route");
    }
    let retained = &signed[..2];
    let before = room.restore(&[], retained)?;
    let transfer = room.restore(retained, &signed[..3])?;
    assert_eq!(
        (before.revision, before.remaining),
        (transfer.revision, transfer.remaining)
    );
    assert_eq!(transfer.beneficiary, 1);
    let backup = serde_json::to_vec(&signed).map_err(|_| "write failed")?;
    let restored: Vec<Signed> = serde_json::from_slice(&backup).map_err(|_| "restore failed")?;
    let progress = room.restore(retained, &restored)?;
    assert_eq!(progress.completed, 1);
    assert!(room.restore(&restored, retained).is_err());
    let latest = restored.last().ok_or("empty history")?;
    let context = SporeSettlementContext {
        funding_context: room.funding,
        state_type: room.opening.channel_state_type.ok_or("no custody")?,
        state_outpoint: [13; 36],
        descriptor_commitment: latest.commitment,
    };
    let candidate = checked(SporeCandidate::parse(&latest.candidate))?;
    let settled = checked(candidate.settle(&room.pair, room.opening, &context))?;
    let output = checked(settled.encode())?;
    let frozen = checked(room.opening.encode())?;
    let owners = room.keys.each_ref().map(|k| hash(&[wallet(k).as_slice()]));
    let held = cells(&room, room.pair.vault_lock, &frozen);
    let mut paid = cells(&room, owners[1], &output);
    checked(candidate.verify_exit(&room.pair, &held, &paid, &owners, &context))?;
    paid[1].lock_hash = owners[0];
    assert!(
        candidate
            .verify_exit(&room.pair, &held, &paid, &owners, &context)
            .is_err()
    );
    assert_eq!(settled.game.revision, progress.revision);
    assert_eq!(settled.game.durability, progress.remaining);
    assert_eq!(checked(SporeCheckpoint::parse(&output))?, settled);
    Ok(json!({
        "birth":room.identity,"identity_commitment":hex::encode(room.identity.commitment()?),
        "native_data":hex::encode(&room.native),"pair":hex::encode(checked(room.pair.encode())?),
        "frozen":hex::encode(frozen),"funding":hex::encode(room.funding),
        "participant_keys":room.keys.each_ref().map(|k|hex::encode(k.to_sec1_point(true).as_bytes())),
        "owners":owners.map(hex::encode),"updates":restored,"before":before,"transfer":transfer,"after":progress,
        "exit":{"spore_type":hex::encode(room.pair.spore_type),"rna_type":hex::encode(room.pair.rna_type),
            "beneficiary":hex::encode(owners[1]),"sequence":settled.sequence,"checkpoint":hex::encode(output),
            "last_settlement":hex::encode(settled.last_settlement)}
    }))
}

fn envelope(assets: [Value; 2]) -> Value {
    json!({"schema":"wildbound.spore.rehearsal.v1","morph":env!("PAIR_REV"),
        "network":"offline","broadcast":false,"assets":assets})
}

// Restore in a separate process without running either fixture signer.
fn verify(saved: &Value) -> Result<()> {
    let read = |index: usize, kind| {
        let updates = serde_json::from_value(saved["assets"][index]["updates"].clone())
            .map_err(|_| "bad updates")?;
        review(kind, updates)
    };
    let expected = envelope([read(0, Kind::Dewgullet)?, read(1, Kind::Keeper)?]);
    if *saved != expected {
        return Err("saved evidence does not match replay");
    }
    Ok(())
}

fn main() -> Result<()> {
    if let Some(path) = std::env::args_os().nth(1) {
        if path == "--recover" {
            return recovery::command();
        }
        if path == "--chain" {
            return devnet::command();
        }
        if path == "--order-wallet" || path == "--channel-wallet" {
            return devnet::order_wallet(path == "--channel-wallet");
        }
        use std::io::Read;
        let input = std::fs::File::open(path).map_err(|_| "missing file")?;
        let mut bytes = vec![];
        input
            .take(256 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "read failed")?;
        if bytes.len() > 256 * 1024 {
            return Err("oversize report");
        }
        let saved = serde_json::from_slice(&bytes).map_err(|_| "invalid JSON")?;
        return verify(&saved);
    }
    let report = envelope([run(Kind::Dewgullet)?, run(Kind::Keeper)?]);
    println!(
        "{}",
        serde_json::to_string_pretty(&report).map_err(|_| "report failed")?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_replay_checks_the_claimed_exit_and_keys() {
        let mut report = envelope([run(Kind::Dewgullet).unwrap(), run(Kind::Keeper).unwrap()]);
        verify(&report).unwrap();
        report["assets"][0]["exit"]["beneficiary"] = report["assets"][0]["owners"][0].clone();
        assert!(verify(&report).is_err());
        report["assets"][0] = run(Kind::Dewgullet).unwrap();
        report["assets"][1]["participant_keys"][0] = Value::Null;
        assert!(verify(&report).is_err());
    }
    #[test]
    fn distinct_pairs_keep_progress_and_reject_split_exit() {
        let a = run(Kind::Dewgullet).unwrap();
        let b = run(Kind::Keeper).unwrap();
        for field in ["spore_type", "rna_type", "last_settlement"] {
            assert_ne!(a["exit"][field], b["exit"][field]);
        }
    }
    #[test]
    fn only_the_new_holder_can_use_the_inherited_skill() {
        let keys = demo_keys();
        for kind in [Kind::Keeper, Kind::Dewgullet] {
            let room = fixture(kind).unwrap();
            let mut path = events(kind);
            path[3].actor = 0;
            assert!(room.rehearse(&path, &keys).is_err());
            path[0] = path[3];
            assert!(room.rehearse(&path[..1], &keys).is_err());
        }
    }
    #[test]
    fn rejects_replay_mixed_lineage_divergence_and_one_signature() {
        let keys = demo_keys();
        let mut room = fixture(Kind::Dewgullet).unwrap();
        let good = room.rehearse(&events(Kind::Dewgullet), &keys).unwrap();
        let other = fixture(Kind::Keeper).unwrap();
        assert!(other.restore(&[], &good).is_err());
        let different = room
            .rehearse(
                &[Event {
                    actor: 0,
                    action: Action::Transfer,
                }],
                &keys,
            )
            .unwrap();
        assert!(room.restore(&different, &good).is_err());
        let mut bad = good.clone();
        bad[3].signatures[1] = bad[3].signatures[0].clone();
        assert!(room.restore(&good[..2], &bad).is_err());
        bad = good.clone();
        bad[2].candidate[1] = 0;
        assert!(room.restore(&[], &bad).is_err());
        bad = good.clone();
        bad.swap(1, 2);
        assert!(room.restore(&[], &bad).is_err());
        room.identity.lineage[0] ^= 1;
        assert!(room.restore(&[], &good).is_err());
    }
}
