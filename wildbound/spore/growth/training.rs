//! A growth-only use of MORPHMX2. The trusted operator supplies a pinned
//! opening and ordered, independently checked work digests. Verification
//! of this archive alone confers no right to play.
use super::*;
use morph_script_common::rna::growth::MAX_EVENTS;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Lesson {
    journal: String,
    publish: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    binding: String,
    lessons: Vec<Lesson>,
    close: Option<String>,
}

struct State {
    head: Head,
    checkpoint: Checkpoint,
    snapshot: [u8; 8],
}

fn bind(p: &ChannelPlan, operator: [u8; 33]) -> Result<String> {
    let t = &p.terms;
    checked(t.validate())?;
    if t.lots.len() != 1
        || t.lots[0].seller != 0
        || t.keys[1] != operator
        || t.funds.contains(&0)
        || p.market == [0; 32]
        || p.state[..32] != p.frozen[..32]
        || p.state[32..] != [0; 4]
        || p.frozen[32..] != [2, 0, 0, 0]
        || p.state[..32] == [0; 32]
        || p.snapshot[1] != 0
        || state_root(&p.snapshot) != p.opening.state_root
    {
        return Err("not the enrolled opening");
    }
    let Verification::Attested(issuer) = p.verification else {
        return Err("missing issuer");
    };
    if t.keys.iter().any(|key| issuer_id(key) == issuer) {
        return Err("separate the issuer and channel keys");
    }
    Ok(hx(hash(&[
        b"Wildbound/training/1",
        &p.market,
        &p.state,
        &p.frozen,
        &p.args.encode(),
        &p.opening.encode(),
        &issuer,
        &checked(t.encode())?,
    ])))
}

fn review(p: &ChannelPlan, prior: Head, wire: &str, work: &[Digest]) -> Result<State> {
    let raw = bytes(&json!(wire))?;
    let book = checked(Journal::parse(&raw))?;
    if checked(book.encode())? != raw
        || book.turns().is_empty()
        || book.turns().iter().any(|t| *t != 0)
        || book.turns().len() != prior.allocation.sequence as usize + 1
        || book.turns().len() != work.len()
        || work.len() > MAX_EVENTS
    {
        return Err("one new growth turn on lot zero required");
    }
    let head = checked(book.extend(&p.terms, prior))?;
    if head.allocation.beneficiaries != 0 || head.allocation.balances != p.terms.funds {
        return Err("changed training allocation");
    }
    let batch = checked(book.batch(0))?;
    if batch.len() != work.len() {
        return Err("unexpected event count");
    }
    let checkpoint =
        checked(batch.review::<Rules<0>>(&p.args, p.opening, &p.frozen, p.verification))?;
    let mut snapshot = p.snapshot;
    for (i, proof) in work.iter().enumerate() {
        let e = checked(batch.event(i))?;
        if *proof == [0; 32]
            || work[..i].contains(proof)
            || e.before != snapshot
            || !matches!(e.action, [2,0,1..=4,rest @ ..] if rest == proof)
            || e.after.len() != snapshot.len()
        {
            return Err("unrecognised lesson or repeated evidence");
        }
        snapshot.copy_from_slice(e.after);
    }
    Ok(State {
        head,
        checkpoint,
        snapshot,
    })
}

impl Archive {
    fn recover(&self, p: &ChannelPlan, operator: [u8; 33], work: &[Digest]) -> Result<State> {
        if self.binding != bind(p, operator)?
            || self.lessons.len() != work.len()
            || work.len() > MAX_EVENTS
        {
            return Err("different training assignment");
        }
        let mut state = State {
            head: checked(Head::opening(&p.terms))?,
            checkpoint: p.opening,
            snapshot: p.snapshot,
        };
        for (i, lesson) in self.lessons.iter().enumerate() {
            state = review(p, state.head, &lesson.journal, &work[..=i])?;
            checked(
                state
                    .head
                    .verify(&p.terms, &p.market, None, &bytes(&json!(lesson.publish))?),
            )?;
        }
        if let Some(close) = &self.close {
            if self.lessons.is_empty() {
                return Err("empty retirement");
            }
            checked(state.head.verify(
                &p.terms,
                &p.market,
                Some(&p.state),
                &bytes(&json!(close))?,
            ))?;
        }
        Ok(state)
    }
}

/// Compute the next digest from the saved prefix, never a caller-supplied
/// digest. A close binds the current State outpoint and has no new event.
fn proposal_digest(
    p: &ChannelPlan,
    key: [u8; 33],
    archive: &Archive,
    work: &[Digest],
    journal: Option<&str>,
) -> Result<Digest> {
    if archive.close.is_some() || work.is_empty() {
        return Err("closed or empty");
    }
    if let Some(wire) = journal {
        let prior = archive.recover(p, key, &work[..work.len() - 1])?;
        let next = review(p, prior.head, wire, work)?;
        checked(next.head.digest(&p.terms, &p.market, None))
    } else {
        let terminal = archive.recover(p, key, work)?;
        checked(terminal.head.digest(&p.terms, &p.market, Some(&p.state)))
    }
}

fn check_player(p: &ChannelPlan, digest: Digest, approval: &[u8]) -> Result<()> {
    use k256::ecdsa::signature::hazmat::PrehashVerifier;
    let key = VerifyingKey::from_sec1_bytes(&p.terms.keys[0]).map_err(|_| "player key")?;
    let sig = Signature::from_slice(approval).map_err(|_| "player signature")?;
    key.verify_prehash(&digest, &sig)
        .map_err(|_| "missing approval")
}

/// An isolated signing process must supply its own confirmed funding
/// record, retained archive and assignment evidence. A request from a
/// wallet alone cannot establish eligibility for an operator signature.
fn prepare(
    p: &ChannelPlan,
    key: [u8; 33],
    archive: &Archive,
    work: &[Digest],
    req: &Value,
) -> Result<Value> {
    let journal = match req["purpose"].as_str() {
        Some("lesson") => Some(req["journal"].as_str().ok_or("missing journal")?),
        Some("close") if req.get("journal").is_none() => None,
        _ => return Err("unknown training request"),
    };
    let digest = proposal_digest(p, key, archive, work, journal)?;
    if let Some(approval) = req.get("approval") {
        check_player(p, digest, &bytes(approval)?)?;
    }
    Ok(
        json!({"digest":hx(digest),"player_approved":req.get("approval").is_some(),
        "purpose":req["purpose"],"sequence":work.len(),"binding":archive.binding}),
    )
}

/// Read-only review. No private key is loaded in this path.
pub(super) fn command(p: &ChannelPlan, req: &Value) -> Result<Value> {
    let operator = std::env::var("WILDBOUND_TRAINING_PUBLIC_KEY").map_err(|_| "no training key")?;
    let key = fixed(&json!(operator))?;
    let policy = std::env::var("WILDBOUND_TRAINING_POLICY").map_err(|_| "no training policy")?;
    let payout =
        std::env::var("WILDBOUND_TRAINING_RETURN").map_err(|_| "no operator return lock")?;
    if fixed::<32>(&json!(policy))? != p.args.policy
        || fixed::<32>(&json!(payout))? != p.terms.owners[1]
    {
        return Err("wrong training policy or operator return");
    }
    if req["phase"] == "bind_training" {
        return Ok(json!(Archive {
            binding: bind(p, key)?,
            lessons: vec![],
            close: None
        }));
    }
    let archive: Archive = serde_json::from_value(req["archive"].clone()).map_err(|_| "archive")?;
    let work = req["observations"]
        .as_array()
        .ok_or("observations")?
        .iter()
        .map(fixed::<32>)
        .collect::<Result<Vec<_>>>()?;
    if req["phase"] == "prepare_training" {
        return prepare(p, key, &archive, &work, req);
    }
    let state = archive.recover(p, key, &work)?;
    Ok(
        json!({"checkpoint":hx(state.checkpoint.encode()),"snapshot":hx(state.snapshot),
        "sequence":state.head.allocation.sequence,"beneficiary":state.head.allocation.beneficiaries,
        "balances":state.head.allocation.balances,"retired":archive.close.is_some()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn public(k: &SigningKey) -> [u8; 33] {
        k.verifying_key()
            .to_sec1_point(true)
            .as_bytes()
            .try_into()
            .unwrap()
    }

    fn enrolled(player: &SigningKey, operator: &SigningKey) -> ChannelPlan {
        let args = RnaArgs {
            spore_identity: [11; 32],
            policy: [12; 32],
        };
        let mut state = [4; 36];
        state[32..].fill(0);
        let mut frozen = state;
        frozen[32] = 2;
        ChannelPlan {
            terms: Terms {
                delay: 24,
                keys: [public(player), public(operator)],
                owners: [[6; 32], [7; 32]],
                funds: [600 * CKB, 1600 * CKB],
                lots: vec![Lot {
                    seller: 0,
                    price: 1000 * CKB,
                    pair: [9; 32],
                }],
            },
            args,
            verification: Verification::Attested(issuer_id(&public(&issuer().unwrap()))),
            opening: Checkpoint::genesis(&args, Rules::<0>::initial(&args)),
            snapshot: Rules::<0>::INITIAL,
            market: [8; 32],
            state,
            frozen,
            cooperative: false,
            work: None,
        }
    }

    // The fixture operates one serial archive. Only the second signature
    // belongs to the operator. A wallet approval must arrive first.
    fn countersign(
        p: &ChannelPlan,
        operator: &SigningKey,
        digest: Digest,
        approval: &[u8],
    ) -> Result<String> {
        check_player(p, digest, approval)?;
        Ok(hx([approval, &sign(operator, digest)?].concat()))
    }

    fn advance(
        p: &ChannelPlan,
        operator: &SigningKey,
        a: &mut Archive,
        work: &[Digest],
        wire: String,
        approval: &[u8],
    ) -> Result<()> {
        let request = json!({"purpose":"lesson","journal":wire,"approval":hx(approval)});
        let result = prepare(p, public(operator), a, work, &request)?;
        assert_eq!(result["player_approved"], true);
        let digest = fixed(&result["digest"])?;
        let publish = countersign(p, operator, digest, approval)?;
        a.lessons.push(Lesson {
            journal: wire,
            publish,
        });
        Ok(())
    }

    fn proposal(
        p: &ChannelPlan,
        state: &State,
        mut book: Journal,
        op: u8,
        proof: Digest,
    ) -> Result<Journal> {
        let mut action = vec![2, 0, op];
        action.extend(proof);
        let after = checked(Rules::<0>::advance(&state.snapshot, &action))?;
        let step = Step {
            before: &state.snapshot,
            after: &after,
            action: &action,
            evidence: &[],
        };
        let next = checked(state.checkpoint.successor(&p.args, step))?;
        let mut receipt = public(&issuer()?).to_vec();
        receipt.extend(sign(&issuer()?, next.receipt(&p.args, &p.frozen))?);
        checked(book.advance(0, Step {
            evidence: &receipt,
            ..step
        }))?;
        Ok(book)
    }

    #[test]
    fn fixed_player_two_signers_eight_lessons_and_a_terminal_exit() -> Result<()> {
        let player = SigningKey::from_slice(&[1; 32]).unwrap();
        let operator = SigningKey::from_slice(&[4; 32]).unwrap();
        let key = public(&operator);
        let mut p = enrolled(&player, &operator);
        let mut archive = Archive {
            binding: bind(&p, key)?,
            lessons: vec![],
            close: None,
        };
        let mut work = Vec::new();
        let mut book = Journal::default();
        for (i, op) in [1, 2, 3, 4, 3, 3, 4, 3].into_iter().enumerate() {
            let prior = archive.recover(&p, key, &work)?;
            let proof = [i as u8 + 1; 32];
            book = proposal(&p, &prior, book, op, proof)?;
            let wire = hx(checked(book.encode())?);
            let head = checked(book.head(&p.terms))?;
            let approval = sign(&player, checked(head.digest(&p.terms, &p.market, None))?)?;
            work.push(proof);
            assert!(advance(&p, &operator, &mut archive, &work, wire.clone(), &[0; 64]).is_err());
            advance(&p, &operator, &mut archive, &work, wire.clone(), &approval)?;
            assert!(advance(&p, &operator, &mut archive, &work, wire, &approval).is_err());
            archive = serde_json::from_slice(&serde_json::to_vec(&archive).unwrap()).unwrap();
            let current = archive.recover(&p, key, &work)?;
            assert_eq!(current.head.allocation.beneficiaries, 0);
            assert_eq!(current.head.allocation.balances, p.terms.funds);
            assert_eq!(current.checkpoint.revision, i as u64 + 1);
        }
        let state = archive.recover(&p, key, &work)?;
        assert!(proposal(&p, &state, book, 3, [22; 32]).is_err());
        let close = proposal_digest(&p, key, &archive, &work, None)?;
        assert_eq!(
            close,
            checked(state.head.digest(&p.terms, &p.market, Some(&p.state)))?
        );
        archive.close = Some(countersign(&p, &operator, close, &sign(&player, close)?)?);
        archive.recover(&p, key, &work)?;
        assert!(advance(&p, &operator, &mut archive, &work, String::new(), &[]).is_err());
        p.state[0] ^= 1;
        p.frozen[0] ^= 1;
        assert!(archive.recover(&p, key, &work).is_err());
        Ok(())
    }

    #[test]
    fn no_move_even_if_final_owner_and_balances_match() -> Result<()> {
        let player = SigningKey::from_slice(&[1; 32]).unwrap();
        let operator = SigningKey::from_slice(&[4; 32]).unwrap();
        let key = public(&operator);
        let p = enrolled(&player, &operator);
        let start = checked(Head::opening(&p.terms))?;
        let mut roundtrip = Journal::default();
        checked(roundtrip.move_to(1))?;
        checked(roundtrip.move_to(0))?;
        let ending = checked(roundtrip.head(&p.terms))?;
        assert_eq!(ending.allocation.balances, start.allocation.balances);
        assert_eq!(ending.allocation.beneficiaries, 0);
        assert!(
            review(&p, start, &hx(checked(roundtrip.encode())?), &[
                [1; 32], [2; 32]
            ])
            .is_err()
        );
        let a = Archive {
            binding: bind(&p, key)?,
            lessons: vec![],
            close: None,
        };
        assert!(a.recover(&p, public(&player), &[]).is_err());
        let old = a.recover(&p, key, &[])?;
        let first = proposal(&p, &old, Journal::default(), 1, [15; 32])?;
        let accepted = review(&p, start, &hx(checked(first.encode())?), &[[15; 32]])?;
        let fork = proposal(&p, &old, Journal::default(), 1, [16; 32])?;
        let alternate = review(&p, start, &hx(checked(fork.encode())?), &[[16; 32]])?;
        let fork = proposal(&p, &alternate, fork, 2, [17; 32])?;
        let proposed = hx(checked(fork.encode())?);
        assert!(review(&p, alternate.head, &proposed, &[[16; 32], [17; 32]]).is_ok());
        assert!(
            review(&p, accepted.head, &hx(checked(fork.encode())?), &[
                [16; 32], [17; 32]
            ])
            .is_err()
        );
        Ok(())
    }
}
