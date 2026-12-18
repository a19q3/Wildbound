//! Isolated chain fixture. Only publicly known test keys are available here.
use super::*;
use ckb_types::{
    bytes::Bytes,
    packed::{Transaction, WitnessArgs},
};
use k256::ecdsa::{Signature, signature::hazmat::PrehashSigner};
use morph_script_common::{
    spore_channel::{COOPERATE, Channel, MAGIC, PUBLISH},
    spore_custody::SporeCustodyPair,
};

#[cfg(feature = "wildbound-growth")]
#[path = "growth.rs"]
mod growth;

fn raw(v: &Value) -> Vec<u8> {
    let s = v.as_str().unwrap();
    hex::decode(s.strip_prefix("0x").unwrap_or(s)).unwrap()
}
fn h(v: &Value) -> Digest { raw(v).try_into().unwrap() }
fn hx(b: impl AsRef<[u8]>) -> String { format!("0x{}", hex::encode(b)) }

fn wallet_sign(req: &Value) -> Value {
    let tx: Transaction =
        serde_json::from_value::<ckb_jsonrpc_types::Transaction>(req["tx"].clone())
            .unwrap()
            .into();
    let id = tx.calc_tx_hash();
    let keys = demo_keys();
    let witnesses = tx.witnesses();
    let mut out: Vec<_> = witnesses.into_iter().map(|w| w.raw_data()).collect();
    let inputs = tx.raw().inputs().len();
    assert!(out.len() >= inputs);
    for (key, group) in keys.iter().zip(req["groups"].as_array().unwrap()) {
        let indexes: Vec<usize> = serde_json::from_value(group.clone()).unwrap();
        if indexes.is_empty() {
            continue;
        }
        let first = indexes[0];
        // A wallet-owned RNA input already carries its update in input_type.
        // Preserve it while zeroing only the lock for the signing digest.
        let template = if out[first].is_empty() {
            WitnessArgs::default()
        } else {
            WitnessArgs::from_slice(&out[first]).expect("wallet witness")
        };
        let witness = |bytes: Vec<u8>| {
            template.clone().as_builder()
                .lock(Some(Bytes::from(bytes)))
                .build()
                .as_bytes()
        };
        out[first] = witness(vec![0; 65]);
        let mut data = id.as_slice().to_vec();
        for i in indexes.into_iter().chain(inputs..out.len()) {
            data.extend_from_slice(&(out[i].len() as u64).to_le_bytes());
            data.extend_from_slice(&out[i]);
        }
        let (sig, recovery) = key.sign_prehash_recoverable(&hash(&[&data]));
        let mut bytes = sig.to_bytes().to_vec();
        bytes.push(recovery.to_byte());
        out[first] = witness(bytes);
    }
    json!({"id":hx(id.as_slice()),"witnesses":out.iter().map(hx).collect::<Vec<_>>()})
}

// A registered birth comes from the operator's locked assignment. It is
// supplied independently of the signed journal, including during recovery.
fn birth(req: &Value, kind: Kind) -> Result<Birth> {
    if req["registered"].is_null() {
        return Ok(fixture(kind)?.identity);
    }
    let identity: Birth = serde_json::from_value(req["registered"].clone()).map_err(|_| "birth")?;
    if identity.kind != kind || kind != Kind::Dewgullet || !(1..=4).contains(&identity.look) {
        return Err("unsupported registered individual");
    }
    identity.commitment()?;
    Ok(identity)
}

fn prepare(req: &Value) -> Result<Value> {
    let kind = serde_json::from_value(req["kind"].clone()).map_err(|_| "kind")?;
    let identity = birth(req, kind)?;
    let tag = SporePairTag {
        identity: Some(identity.commitment()?),
        rule_id: h(&req["rule_id"]),
        policy: h(&req["policy"]),
    };
    Ok(
        json!({"birth":identity,"identity":hx(identity.commitment()?),"native":hx(checked(tag.encode())?),
        "genesis":hx(checked(SporeCheckpoint::INITIAL.encode())?)}),
    )
}

fn dual(channel: &Channel<'_>, body: &[u8], point: Option<&[u8; 36]>) -> Result<Vec<u8>> {
    let digest = channel.digest(body, point);
    let mut result = vec![];
    for key in demo_keys() {
        let sig: Signature = key.sign_prehash(&digest).map_err(|_| "signature")?;
        result.extend_from_slice(&sig.to_bytes());
    }
    checked(channel.authorise(body, point, &result))?;
    Ok(result)
}

fn open(req: &Value) -> Result<Value> {
    let kind = serde_json::from_value(req["kind"].clone()).map_err(|_| "kind")?;
    let native = raw(&req["native"]);
    let tag = checked(SporePairTag::parse(&native))?;
    let state = h(&req["state"]);
    let opening = checked(SporeCheckpoint::INITIAL.enter_channel(state))?;
    let frozen = checked(opening.encode())?;
    let pair = SporeCustodyPair {
        spore_type: h(&req["spore"]),
        rna_type: h(&req["rna"]),
        vault_lock: h(&req["vault"]),
        policy: tag.policy,
        opening_checkpoint: hash(&[&frozen]),
        spore_data: hash(&[&native]),
        spore_capacity: 407 * 100_000_000,
        rna_capacity: 350 * 100_000_000,
    };
    let keys = demo_keys();
    let mut data = MAGIC.to_vec();
    data.extend_from_slice(&h(&req["network"]));
    data.extend_from_slice(&state);
    for k in &keys {
        data.extend_from_slice(k.verifying_key().to_sec1_point(true).as_bytes());
    }
    data.extend_from_slice(&checked(pair.encode())?);
    data.extend_from_slice(&frozen);
    let channel = checked(Channel::parse(&data))?;
    let room = Room {
        identity: birth(req, kind)?,
        native,
        pair,
        opening,
        funding: channel.funding(),
        keys: keys.each_ref().map(|k| *k.verifying_key()),
    };
    let initial = checked(SporeCandidate::build(opening.game, 0, &[]))?;
    let mut body = 1u64.to_le_bytes().to_vec();
    body.extend_from_slice(&hash(&[b"wildbound.spore.initial", &channel.funding()]));
    body.extend_from_slice(&initial);
    let mut witness = vec![PUBLISH];
    witness.extend_from_slice(&dual(&channel, &body, None)?);
    Ok(
        json!({"config":hx(&data),"frozen":hx(frozen),"funding":hx(channel.funding()),
        "initial":{"body":hx(body),"witness":hx(witness)},"birth":room.identity}),
    )
}

// In the registered sale the breeder keeps title through settlement.
// The standalone channel exercise also covers a signed in-vault transfer.
fn actions(req: &Value, kind: Kind) -> Vec<Event> {
    let mut work = events(kind).to_vec();
    if !req["registered"].is_null() {
        work.remove(2);
        work[2].actor = 0;
    }
    work
}

fn updates(req: &Value) -> Result<Value> {
    let data = raw(&req["config"]);
    let c = checked(Channel::parse(&data))?;
    let kind = serde_json::from_value(req["kind"].clone()).map_err(|_| "kind")?;
    let keys = demo_keys();
    let room = Room {
        identity: birth(req, kind)?,
        native: raw(&req["native"]),
        pair: c.pair,
        opening: c.opening,
        funding: c.funding(),
        keys: keys.each_ref().map(|k| *k.verifying_key()),
    };
    let signed = room.rehearse(&actions(req, kind), &keys)?;
    let mut states = vec![];
    let mut previous = vec![];
    for (i, s) in signed.iter().enumerate() {
        let progress = room.restore(&signed[..i], &signed[..=i])?;
        let mut body = (s.sequence + 1).to_le_bytes().to_vec();
        body.extend_from_slice(&s.commitment);
        body.extend_from_slice(&s.candidate);
        checked(c.candidate(&body, &previous))?;
        let mut witness = vec![PUBLISH];
        witness.extend_from_slice(&dual(&c, &body, None)?);
        states.push(json!({"body":hx(&body),"witness":hx(witness),"progress":progress,"action":s}));
        previous = body;
    }
    Ok(json!(states))
}

fn exit(req: &Value) -> Result<Value> {
    let data = raw(&req["config"]);
    let c = checked(Channel::parse(&data))?;
    let body = raw(&req["body"]);
    let witness = raw(&req["witness"]);
    if witness.first() != Some(&PUBLISH) {
        return Err("invalid update");
    }
    checked(c.authorise(&body, None, &witness[1..]))?;
    let point = raw(&req["outpoint"]).try_into().map_err(|_| "outpoint")?;
    let candidate = checked(c.candidate(&body, &[]))?;
    let context = SporeSettlementContext {
        funding_context: c.funding(),
        state_type: c.state,
        state_outpoint: point,
        descriptor_commitment: c.digest(&body, None),
    };
    let outcome = checked(candidate.settle(&c.pair, c.opening, &context))?;
    let mut close = vec![morph_script_common::spore_channel::FINALISE];
    if req["cooperate"] == true {
        close = vec![COOPERATE];
        close.extend_from_slice(&dual(&c, &body, Some(&point))?);
        close.extend_from_slice(&body);
    }
    Ok(
        json!({"witness":hx(close),"checkpoint":hx(checked(outcome.encode())?),
        "beneficiary":candidate.beneficiary,"commitment":hx(outcome.last_settlement)}),
    )
}

// Rebuild the application history and payout from public evidence alone.
// The caller separately resolves the actual committed cells on the node.
fn audit(req: &Value) -> Result<Value> {
    let asset = &req["asset"];
    let package = &asset["package"];
    let data = raw(&package["config"]);
    let c = checked(Channel::parse(&data))?;
    let kind = serde_json::from_value(asset["kind"].clone()).map_err(|_| "kind")?;
    let trusted = fixture(kind)?;
    let room = Room {
        identity: birth(req, kind)?,
        native: raw(&req["native"]),
        pair: c.pair,
        opening: c.opening,
        funding: c.funding(),
        keys: trusted.keys,
    };
    if data[8..40] != h(&req["genesis"])
        || c.state != h(&asset["proof"]["id"])
        || c.pair.spore_type != h(&req["spore"])
        || c.pair.rna_type != h(&req["rna"])
        || c.funding() != h(&package["funding"])
        || asset["birth"] != json!(room.identity)
        || package["birth"] != asset["birth"]
        || room.identity.commitment()? != h(&asset["identity"])
        || room
            .keys
            .each_ref()
            .map(|k| k.to_sec1_point(true).as_bytes().to_vec())
            != c.keys
    {
        return Err("pair evidence mismatch");
    }
    let mut prior = raw(&package["initial"]["body"]);
    let approval = raw(&package["initial"]["witness"]);
    if approval.first() != Some(&PUBLISH) || !checked(c.candidate(&prior, &[]))?.is_initial() {
        return Err("missing initial exit");
    }
    checked(c.authorise(&prior, None, &approval[1..]))?;
    let mut journal = vec![];
    let records = asset["updates"].as_array().ok_or("missing updates")?;
    let expected_work = actions(req, kind);
    if records.len() != expected_work.len() {
        return Err("incomplete updates");
    }
    for (i, (e, expected)) in records.iter().zip(expected_work).enumerate() {
        let action: Signed =
            serde_json::from_value(e["action"].clone()).map_err(|_| "bad action")?;
        let body = raw(&e["body"]);
        let proof = raw(&e["witness"]);
        checked(c.candidate(&body, &prior))?;
        if proof.first() != Some(&PUBLISH)
            || body[..8] != ((i + 2) as u64).to_le_bytes()
            || body[8..40] != action.commitment
            || body[40..] != action.candidate
            || action.event != expected
        {
            return Err("signed work mismatch");
        }
        checked(c.authorise(&body, None, &proof[1..]))?;
        journal.push(action);
        if json!(room.restore(&[], &journal)?) != e["progress"] {
            return Err("changed progression");
        }
        prior = body;
    }
    let outpoint = raw(&req["outpoint"]).try_into().map_err(|_| "outpoint")?;
    let exit = &asset["exit"];
    let proof = raw(&exit["witness"]);
    match asset["proof"]["mode"].as_str() {
        Some("cooperative")
            if proof.first() == Some(&COOPERATE) && proof.get(129..) == Some(prior.as_slice()) =>
        {
            checked(c.authorise(&prior, Some(&outpoint), &proof[1..129]))?
        },
        Some("challenge") if proof == [morph_script_common::spore_channel::FINALISE] => {},
        _ => return Err("exit type"),
    }
    let final_state = checked(c.candidate(&prior, &[]))?;
    let after = checked(
        final_state.settle(&c.pair, c.opening, &SporeSettlementContext {
            funding_context: c.funding(),
            state_type: c.state,
            state_outpoint: outpoint,
            descriptor_commitment: c.digest(&prior, None),
        }),
    )?;
    let recipient = u8::from(req["registered"].is_null());
    if final_state.beneficiary != recipient
        || exit["beneficiary"] != recipient
        || after.last_settlement != h(&exit["commitment"])
        || checked(after.encode())?.as_slice() != raw(&exit["checkpoint"])
    {
        return Err("wrong settlement");
    }
    Ok(
        json!({"recipient_lock":hx(c.owners[recipient as usize]),"revision":after.game.revision,"durability":after.game.durability}),
    )
}

// Desktop demo adapter. The local operator picks a public fixture key.
// A remote request cannot select a participant or sign a CKB transaction.
pub fn order_wallet(channel: bool) -> Result<()> {
    use k256::ecdsa::signature::Signer;
    let index = match std::env::var("WILDBOUND_FREEPORT_PARTICIPANT").as_deref() {
        Ok("0") => 0,
        Ok("1") => 1,
        _ => return Err("fixture participant"),
    };
    let key = &demo_keys()[index];
    let input: Value = serde_json::from_reader(std::io::stdin()).map_err(|_| "input")?;
    let wallet = hx(key.verifying_key().to_sec1_point(true).as_bytes());
    let mut result = json!({"wallet": wallet});
    if let Some(value) = input.get("message") {
        let message = value.as_str().ok_or("order")?;
        let body = message
            .strip_prefix("wildbound.dev.spore.v1\n")
            .ok_or("domain")?;
        let a: Value = serde_json::from_str(body).map_err(|_| "terms")?;
        if channel {
            if !matches!(a["op"].as_str(), Some("fund" | "sale"))
                || a["profile"] != "MORPHMX2"
                || a["order"]["price"] != "100000000000"
                || a["currency"] != "CKB-shannons"
                || a["carrier"] != "220000000000"
                || a["capacity"] != "75700000000"
                || a["fee"] != "1000000"
                || !a["wallets"]
                    .as_array()
                    .is_some_and(|v| v.len() == 2 && v.iter().any(|k| k == &wallet))
                || a["beneficiary"] != a["settlement_locks"][1]
                || a["order"]["payout"] != a["settlement_locks"][0]
                || (a["op"] == "sale"
                    && (a["price"] != a["order"]["price"] || a["payout"] != a["order"]["payout"]))
            {
                return Err("unsupported channel agreement");
            }
            if a["op"] == "sale" {
                #[cfg(feature = "wildbound-growth")]
                { result["endorsements"] = growth::wallet_history(key, &a)?; }
                #[cfg(not(feature = "wildbound-growth"))]
                return Err("missing growth support");
            }
        } else if !matches!(a["op"].as_str(), Some("list" | "hold" | "cancel"))
            || a["offer"]["profile"] != "MORPHMX2"
            || a["offer"]["price"] != "100000000000"
            || a["offer"]["currency"] != "CKB-shannons"
            || (a["op"] == "hold" && a["wallet"] != wallet)
        {
            return Err("unsupported order");
        }
        let signature: Signature = key.sign(message.as_bytes());
        result["signature"] = json!(hx(signature.to_bytes()));
    }
    println!("{result}");
    Ok(())
}

pub fn command() -> Result<()> {
    let req: Value = serde_json::from_reader(std::io::stdin()).map_err(|_| "input")?;
    let response = match req["op"].as_str() {
        #[cfg(feature = "wildbound-growth")]
        Some("growth") => growth::command(&req)?,
        Some("sign") => wallet_sign(&req),
        Some("approve") => {
            use k256::ecdsa::signature::Signer;
            let i = req["participant"]
                .as_u64()
                .filter(|i| *i < 2)
                .ok_or("participant")?;
            let terms = req["message"].as_str().ok_or("missing approval terms")?;
            if !terms.starts_with("wildbound.dev.spore.v1\n") {
                return Err("wrong approval domain");
            }
            let sig: Signature = demo_keys()[i as usize].sign(terms.as_bytes());
            json!(hx(sig.to_bytes()))
        },
        Some("prepare") => prepare(&req)?,
        Some("open") => open(&req)?,
        Some("updates") => updates(&req)?,
        Some("exit") => exit(&req)?,
        Some("audit") => audit(&req)?,
        _ => return Err("unknown request"),
    };
    println!("{response}");
    Ok(())
}
