//! Fixture signer and read-only recovery for a paid, evolving pair.
//! The recovery path takes an independent funding record and public keys.
use super::*;
use morph_script_common::{
    rna::{
        Checkpoint, Event as Step, Manifest, Policy, Verification, issuer_id, state_root,
        market::{
            self, AssetCell, Lot, Terms,
            live::{Head, Journal},
        },
    },
    spore_channel::owner,
    spore_rna::RnaPolicy,
};
use serde::{Deserialize, Serialize};

#[path = "policy.rs"] mod policy;
use policy::Rules;

const CKB: u64 = 100_000_000;

fn bytes(v: &Value) -> Result<Vec<u8>> {
    let s = v
        .as_str()
        .and_then(|v| v.strip_prefix("0x"))
        .ok_or("missing bytes")?;
    hex::decode(s).map_err(|_| "invalid hex")
}

fn fixed<const N: usize>(v: &Value) -> Result<[u8; N]> {
    bytes(v)?.try_into().map_err(|_| "wrong length")
}

fn sign(key: &SigningKey, digest: Digest) -> Result<Vec<u8>> {
    let sig: Signature = key.sign_prehash(&digest).map_err(|_| "sign")?;
    Ok(sig.to_bytes().to_vec())
}

fn issuer() -> Result<SigningKey> {
    // Public fixture scalar, scoped to this isolated test chain.
    SigningKey::from_slice(&[3; 32]).map_err(|_| "issuer")
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    journal: String,
    publish: String,
    close: Option<String>,
}

struct ChannelPlan {
    terms: Terms,
    args: RnaArgs,
    verification: Verification,
    opening: Checkpoint,
    snapshot: [u8; 8],
    market: Digest,
    state: [u8; 36],
    frozen: [u8; 36],
    cooperative: bool,
}

impl ChannelPlan {
    // An experienced seller demonstrates the skill and rests. A newly
    // issued asset first learns both lessons. Only the buyer works last.
    fn operations(&self) -> [u8; 4] {
        if self.opening.revision == 0 { [1, 2, 0, 3] } else { [3, 4, 0, 3] }
    }

    fn seal(&self, book: &Journal, retire: bool) -> Result<Record> {
        let head = checked(book.head(&self.terms))?;
        let approve = |point: Option<&[u8; 36]>| -> Result<String> {
            let digest = checked(head.digest(&self.terms, &self.market, point))?;
            let mut sigs = vec![];
            for public in self.terms.keys {
                let key = demo_keys()
                    .into_iter()
                    .find(|k| k.verifying_key().to_sec1_point(true).as_bytes() == public)
                    .ok_or("unknown test signer")?;
                sigs.extend(sign(&key, digest)?);
            }
            Ok(hx(sigs))
        };
        Ok(Record {
            journal: hx(checked(book.encode())?),
            publish: approve(None)?,
            close: if retire {
                Some(approve(Some(&self.state))?)
            } else {
                None
            },
        })
    }

    fn plan<const K: u8>(&self) -> Result<Value> {
        let key = issuer()?;
        let mut book = Journal::default();
        let mut checkpoint = self.opening;
        let mut before = self.snapshot;
        let mut records = vec![];
        for (turn, op) in self.operations().into_iter().enumerate() {
            if op == 0 {
                checked(book.move_to(1))?;
            } else {
                let action = [1, u8::from(turn == 3), op];
                let after = checked(Rules::<K>::advance(&before, &action))?;
                let event = Step {
                    before: &before,
                    after: &after,
                    action: &action,
                    evidence: &[],
                };
                checkpoint = checked(checkpoint.successor(&self.args, event))?;
                let mut evidence = key.verifying_key().to_sec1_point(true).as_bytes().to_vec();
                evidence.extend(sign(&key, checkpoint.receipt(&self.args, &self.frozen))?);
                checked(book.advance(0, Step {
                    evidence: &evidence,
                    ..event
                }))?;
                before = after;
            }
            records.push(self.seal(&book, turn == 3 && self.cooperative)?);
        }
        Ok(json!(records))
    }

    fn progress<const K: u8>(&self, book: &Journal, head: Head) -> Result<(Checkpoint, Value)> {
        let batch = checked(book.batch(0))?;
        let latest = checked(batch.review::<Rules<K>>(
            &self.args,
            self.opening,
            &self.frozen,
            self.verification,
        ))?;
        let mut state = self.snapshot;
        let [first, second, _, last] = self.operations();
        let actions = [[1, 0, first], [1, 0, second], [1, 1, last]];
        for n in 0..batch.len() {
            let event = checked(batch.event(n))?;
            if actions.get(n).map(|a| a.as_slice()) != Some(event.action) {
                return Err("wrong beneficiary or lesson");
            }
            state.copy_from_slice(event.after);
        }
        let skill = match (K, state[2]) {
            (0, 2) => Some("uphill_irrigation"),
            (1, 2) => Some("bridgewright"),
            _ => None,
        };
        Ok((
            latest,
            json!({"revision":latest.revision,"history":hx(latest.history_root),
                    "snapshot":hx(state),"stamina":state[3],"skill":skill,
                    "jobs":u32::from_le_bytes([state[4],state[5],state[6],state[7]]),
                    "owner":head.allocation.beneficiaries,"balances":head.allocation.balances,
                    "sequence":head.allocation.sequence}),
        ))
    }

    // Reconstruct the delivered skill using only the original funding
    // anchor and the canonical settlement witnesses. No private offer log.
    fn settled<const K: u8>(&self, proof: &Value) -> Result<Value> {
        use morph_script_common::rna::growth::Batch;
        let witness =
            WitnessArgs::from_slice(&bytes(&proof["witness"])?).map_err(|_| "malformed witness")?;
        let field = witness.input_type().to_opt().ok_or("missing batch")?;
        let control = bytes(&proof["authorization"])?;
        let op = if self.cooperative {
            market::CLOSE
        } else {
            market::PUBLISH
        };
        if control.len() != 134 || control[0] != op || control[129..] != [4, 0, 0, 0x81, 0] {
            return Err("unexpected signed delivery");
        }
        let book = checked(Journal::from_parts(&control[130..], |_| {
            Batch::parse(&field.raw_data())
        }))?;
        let head = checked(book.head(&self.terms))?;
        let point = self.cooperative.then_some(&self.state);
        checked(head.verify(&self.terms, &self.market, point, &control[1..129]))?;
        if !self.cooperative
            && (proof["finalize"] != hx(checked(book.control(market::FINAL, &[]))?)
                || proof["publication"] != hx(checked(head.data(&self.terms, true))?))
        {
            return Err("wrong published head");
        }
        let (latest, progress) = self.progress::<K>(&book, head)?;
        if proof["checkpoint"] != hx(latest.encode()) {
            return Err("wrong delivered checkpoint");
        }
        Ok(progress)
    }

    // A standalone update uses the delivered RNA outpoint, not the frozen
    // one. The live Spore is read as a dependency and never spent here.
    fn rest<const K: u8>(&self, req: &Value, verify: bool) -> Result<Value> {
        let proof = &req["proof"];
        let progress = self.settled::<K>(proof)?;
        let old = checked(Checkpoint::parse(&bytes(&proof["checkpoint"])?))?;
        let before = fixed::<8>(&progress["snapshot"])?;
        let point = fixed::<36>(&req["point"])?;
        let action = [1, 1, 4];
        let mut after = checked(Rules::<K>::advance(&before, &action))?;
        if !verify && req["excess"] == true {
            // Negative fixture with a genuine issuer signature over the
            // wrong amount. Only the application program rejects it.
            after[3] += 1;
        }
        let step = Step {
            before: &before,
            after: &after,
            action: &action,
            evidence: &[],
        };
        let next = checked(old.successor(&self.args, step))?;
        if verify {
            let signed =
                WitnessArgs::from_slice(&bytes(&req["witness"])?).map_err(|_| "wallet witness")?;
            let field = signed
                .input_type()
                .to_opt()
                .ok_or("no RNA event")?
                .raw_data();
            let event = checked(Step::parse(&field))?;
            checked(Rules::<K>::validate(&self.args, old, event))?;
            if checked(old.successor(&self.args, event))? != next
                || req["checkpoint"] != hx(next.encode())
            {
                return Err("wrong rested checkpoint");
            }
            checked(next.authorize(&self.args, &point, self.verification, event.evidence))?;
            return Ok(
                json!({"revision":next.revision,"history":hx(next.history_root),"snapshot":hx(after),
                "skill":progress["skill"],"jobs":progress["jobs"],"stamina":after[3]}),
            );
        }
        let key = issuer()?;
        let mut evidence = key.verifying_key().to_sec1_point(true).as_bytes().to_vec();
        evidence.extend(sign(&key, next.receipt(&self.args, &point))?);
        checked(next.authorize(&self.args, &point, self.verification, &evidence))?;
        let event = checked(
            Step {
                evidence: &evidence,
                ..step
            }
            .encode(),
        )?;
        let witness = WitnessArgs::new_builder()
            .input_type(Some(Bytes::from(event)))
            .build();
        Ok(json!({"witness":hx(witness.as_slice()),"checkpoint":hx(next.encode())}))
    }

    fn review<const K: u8>(&self, data: &Value) -> Result<Value> {
        let records: [Record; 4] =
            serde_json::from_value(data.clone()).map_err(|_| "expected four records")?;
        let mut prior = checked(Head::opening(&self.terms))?;
        let mut result = vec![];
        for (i, record) in records.iter().enumerate() {
            let book = checked(Journal::parse(&bytes(&json!(record.journal))?))?;
            let head = checked(book.extend(&self.terms, prior))?;
            if book.turns() != &([0, 0, 0x81, 0][..=i]) {
                return Err("wrong handoff order");
            }
            let sigs = bytes(&json!(record.publish))?;
            checked(head.verify(&self.terms, &self.market, None, &sigs))?;
            let close = match (&record.close, i == 3 && self.cooperative) {
                (Some(s), true) => {
                    let both = bytes(&json!(s))?;
                    checked(head.verify(&self.terms, &self.market, Some(&self.state), &both))?;
                    Some(hx(checked(book.control(market::CLOSE, &both))?))
                },
                (None, false) => None,
                _ => return Err("wrong retirement authorization"),
            };
            let (latest, progress) = self.progress::<K>(&book, head)?;
            let batch = checked(book.batch(0))?;
            let witness = WitnessArgs::new_builder()
                .input_type(Some(Bytes::from(batch.encode())))
                .build();
            result.push(json!({
                "state":hx(checked(head.data(&self.terms,true))?),
                "publish":hx(checked(book.control(market::PUBLISH,&sigs))?),
                "close":close,"finalize":hx(checked(book.control(market::FINAL,&[]))?),
                "witness":hx(witness.as_slice()),"checkpoint":hx(latest.encode()),
                "progress":progress
            }));
            prior = head;
        }
        Ok(json!(result))
    }
}

fn asset<const K: u8>(req: &Value, kind: Kind) -> Result<Value> {
    let manifest = checked(Manifest::parse(&bytes(&req["manifest"])?))?;
    let args = RnaArgs {
        spore_identity: fixed(&req["spore"])?,
        policy: checked(manifest.id())?,
    };
    let native = bytes(&req["native"])?;
    let tag = checked(SporePairTag::parse(&native))?;
    let birth: Birth = serde_json::from_value(req["birth"].clone()).map_err(|_| "invalid birth")?;
    if birth.kind != kind {
        return Err("wrong asset class");
    }
    let identity = birth.commitment()?;
    if tag.identity != Some(identity)
        || tag.policy != args.policy
        || tag.rule_id != manifest.native.rule_id
        || manifest.program != fixed(&req["program"])?
        || !matches!(manifest.verification, Verification::Attested(_))
    {
        return Err("birth or policy differs from funded pair");
    }
    let genesis = Checkpoint::genesis(&args, Rules::<K>::initial(&args));
    // Issuance precedes discovery of the counterparty on Freeport.
    if req["phase"] == "genesis" {
        return Ok(json!({"genesis":hx(genesis.encode()),"identity":hx(identity)}));
    }
    // The observer checks both live outpoints. The market commits to
    // the complete checkpoint, including the history before this sale.
    let (opening, snapshot) = match req.get("resume") {
        None => (genesis, Rules::<K>::INITIAL),
        Some(resume) => {
            let previous = checked(Checkpoint::parse(&bytes(&resume["checkpoint"])?))?;
            let state = fixed::<8>(&resume["snapshot"])?;
            if previous.revision == 0 || state_root(&state) != previous.state_root
                || state[..3] != [1, K, 2]
            {
                return Err("wrong reopening snapshot");
            }
            (previous, state)
        },
    };
    let pair = market::commitment(
        AssetCell {
            ty: args.spore_identity,
            data: hash(&[&native]),
            capacity: 407 * CKB,
        },
        AssetCell {
            ty: fixed(&req["rna"])?,
            data: hash(&[&opening.encode()]),
            capacity: 350 * CKB,
        },
    );
    let keys = [fixed(&req["keys"][0])?, fixed(&req["keys"][1])?];
    // The channel signers and the L1 settlement locks are independent.
    let owners = match req.get("owners") {
        None => keys.map(|k| owner(&k)),
        Some(locks) if locks.as_array().is_some_and(|s| s.len() == 2) => {
            [fixed(&locks[0])?, fixed(&locks[1])?]
        },
        Some(_) => return Err("invalid settlement locks"),
    };
    let terms = Terms {
        delay: 24,
        keys,
        owners,
        funds: [600 * CKB, 1600 * CKB],
        lots: vec![Lot {
            seller: 0,
            price: 1000 * CKB,
            pair,
        }],
    };
    let initial = checked(Head::opening(&terms))?;
    let data = hx(checked(initial.data(&terms, false))?);
    if req["phase"] == "open" {
        return Ok(json!({"genesis":hx(genesis.encode()),"checkpoint":hx(opening.encode()),
            "state":data,"identity":hx(identity)}));
    }
    if req["opening"] != data || req["identity"] != hx(identity) {
        return Err("wrong funding record");
    }
    let plan = ChannelPlan {
        terms,
        args,
        opening,
        snapshot,
        verification: manifest.verification,
        market: fixed(&req["market"])?,
        state: fixed(&req["state_point"])?,
        frozen: fixed(&req["frozen"])?,
        cooperative: kind == Kind::Dewgullet && req["disputed"] != true,
    };
    match req["phase"].as_str() {
        Some("rest") => plan.rest::<K>(req, false),
        Some("verify_rest") => plan.rest::<K>(req, true),
        Some("settled") => plan.settled::<K>(&req["proof"]),
        Some("plan") => plan.plan::<K>(),
        Some("review") => plan.review::<K>(&req["records"]),
        _ => Err("unknown growth phase"),
    }
}

pub(super) fn command(req: &Value) -> Result<Value> {
    if req["phase"] == "manifest" {
        let key = issuer()?.verifying_key().to_sec1_point(true);
        let manifest = Manifest {
            native: checked(RnaPolicy::parse(&bytes(&req["descriptor"])?))?,
            program: fixed(&req["program"])?,
            verification: Verification::Attested(issuer_id(
                key.as_bytes().try_into().map_err(|_| "issuer")?,
            )),
        };
        return Ok(json!(hx(checked(manifest.encode())?)));
    }
    match serde_json::from_value(req["kind"].clone()).map_err(|_| "kind")? {
        Kind::Dewgullet => asset::<0>(req, Kind::Dewgullet),
        Kind::Keeper => asset::<1>(req, Kind::Keeper),
    }
}
