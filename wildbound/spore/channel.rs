//! Wildbound application rules over Morph's experimental host pair format.
//! Signatures below authenticate an offline rehearsal, never a CKB spend.
use k256::ecdsa::{
    Signature, SigningKey, VerifyingKey,
    signature::hazmat::{PrehashSigner, PrehashVerifier},
};
use morph_script_common::{
    blake2b256 as hash,
    spore_custody::{SporeCandidate, SporeCheckpoint, SporeCustodyPair},
    spore_rna::{RnaError, SporePairTag},
};
use serde::{Deserialize, Serialize};

pub type Digest = [u8; 32];
pub type Result<T> = std::result::Result<T, &'static str>;
pub fn checked<T>(r: std::result::Result<T, RnaError>) -> Result<T> {
    r.map_err(|_| "invalid Spore/RNA evidence")
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Dewgullet,
    Keeper,
}

/// A character is a transferable individual. Login keys, account names, home
/// permissions, inventories and the original player's save are deliberately
/// absent.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Birth {
    pub rules: u16,
    pub kind: Kind,
    pub individual: [u8; 16],
    pub origin: Digest,
    pub lineage: Digest,
    pub look: u16,
}
impl Birth {
    pub fn commitment(&self) -> Result<Digest> {
        if self.rules != 1
            || self.individual == [0; 16]
            || self.origin == [0; 32]
            || self.lineage == [0; 32]
        {
            return Err("invalid origin");
        }
        let kind = match self.kind {
            Kind::Dewgullet => 0,
            Kind::Keeper => 1,
        };
        Ok(hash(&[
            b"wildbound.birth.v1",
            &self.rules.to_le_bytes(),
            &[kind],
            &self.individual,
            &self.origin,
            &self.lineage,
            &self.look.to_le_bytes(),
        ]))
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Carry,
    Lift,
    Irrigate,
    Survey,
    Brace,
    Span,
    Transfer,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub actor: u8,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub beneficiary: u8,
    pub mastery: u8,
    pub skill: Option<&'static str>,
    pub completed: u8,
    pub revision: u64,
    pub remaining: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signed {
    pub event: Event,
    pub previous: Digest,
    pub sequence: u64,
    pub candidate: Vec<u8>,
    pub commitment: Digest,
    pub signatures: [String; 2],
}

pub struct Room {
    pub identity: Birth,
    pub native: Vec<u8>,
    pub pair: SporeCustodyPair,
    pub opening: SporeCheckpoint,
    pub funding: Digest,
    pub keys: [VerifyingKey; 2],
}

struct Run {
    progress: Progress,
    trace: Vec<(u8, u16)>,
    candidate: Vec<u8>,
    head: Digest,
    sequence: u64,
}

impl Run {
    fn apply(&mut self, kind: Kind, event: Event) -> Result<()> {
        use Action::*;
        let p = &mut self.progress;
        if event.actor != p.beneficiary {
            return Err("only the current beneficiary may act");
        }
        // Allocation changes preserve the frozen game counters and earned
        // abilities. Work consumes the wear budget of this individual.
        if event.action == Transfer {
            p.beneficiary = 1 - p.beneficiary;
            return Ok(());
        }
        let cost = match (kind, p.mastery, event.action) {
            (Kind::Dewgullet, 0, Carry) => 6,
            (Kind::Dewgullet, 1, Lift) => 8,
            (Kind::Dewgullet, 2, Irrigate) => 3,
            (Kind::Keeper, 0, Survey) => 4,
            (Kind::Keeper, 1, Brace) => 9,
            (Kind::Keeper, 2, Span) => 5,
            _ => return Err("action outside the learned route"),
        };
        if p.mastery < 2 {
            p.mastery += 1;
        } else {
            p.completed += 1;
        }
        if p.mastery == 2 {
            p.skill = Some(match kind {
                Kind::Dewgullet => "uphill_irrigation",
                Kind::Keeper => "bridgewright",
            });
        }
        self.trace.push((event.actor, cost));
        Ok(())
    }
}

impl Room {
    fn begin(&self) -> Result<Run> {
        let identity = self.identity.commitment()?;
        let tag = checked(SporePairTag::parse(&self.native))?;
        let raw = checked(self.pair.encode())?;
        if tag.identity != Some(identity)
            || tag.policy != self.pair.policy
            || hash(&[&self.native]) != self.pair.spore_data
            || hash(&[&checked(self.opening.encode())?]) != self.pair.opening_checkpoint
            || self.keys[0] == self.keys[1]
            || self.funding == [0; 32]
            || self.opening.game.revision != 0
            || self.opening.channel_state_type.is_none()
        {
            return Err("wrong opening or lineage");
        }
        let head = hash(&[
            b"wildbound.pair.open.v1",
            &self.funding,
            &raw,
            &identity,
            self.keys[0].to_sec1_point(true).as_bytes(),
            self.keys[1].to_sec1_point(true).as_bytes(),
        ]);
        Ok(Run {
            progress: Progress {
                beneficiary: 0,
                mastery: 0,
                skill: None,
                completed: 0,
                revision: 0,
                remaining: self.opening.game.durability,
            },
            head,
            sequence: 0,
            trace: vec![],
            candidate: checked(SporeCandidate::build(self.opening.game, 0, &[]))?,
        })
    }

    fn step(&self, r: &mut Run, event: Event) -> Result<()> {
        if r.sequence >= 32 {
            return Err("session full");
        }
        r.apply(self.identity.kind, event)?;
        let bytes = checked(SporeCandidate::build(
            self.opening.game,
            r.progress.beneficiary,
            &r.trace,
        ))?;
        let old = checked(SporeCandidate::parse(&r.candidate))?;
        let new = checked(SporeCandidate::parse(&bytes))?;
        checked(new.verify(&self.pair, self.funding, self.opening.game, Some(&old)))?;
        r.progress.revision = new.selected.revision;
        r.progress.remaining = new.selected.durability;
        r.sequence += 1;
        let action = match event.action {
            Action::Carry => 1,
            Action::Lift => 2,
            Action::Irrigate => 3,
            Action::Survey => 4,
            Action::Brace => 5,
            Action::Span => 6,
            Action::Transfer => 7,
        };
        r.head = hash(&[
            b"wildbound.pair.action.v1",
            &r.head,
            &r.sequence.to_le_bytes(),
            &[event.actor, action],
            &bytes,
        ]);
        r.candidate = bytes;
        Ok(())
    }

    /// Recompute the application commitment from the small action list. The
    /// caller must check the final signed state and settled RNA before use.
    pub fn rebuild(&self, events: &[Event]) -> Result<(Progress, Vec<u8>)> {
        if events.is_empty() || events.len() > 32 {
            return Err("invalid snapshot length");
        }
        let mut r = self.begin()?;
        for &event in events {
            self.step(&mut r, event)?;
        }
        let mut body = (r.sequence + 1).to_le_bytes().to_vec();
        body.extend_from_slice(&r.head);
        body.extend_from_slice(&r.candidate);
        Ok((r.progress, body))
    }

    pub fn rehearse(&self, events: &[Event], keys: &[SigningKey; 2]) -> Result<Vec<Signed>> {
        let mut r = self.begin()?;
        let mut records = vec![];
        for &event in events {
            let previous = r.head;
            self.step(&mut r, event)?;
            let sign = |key: &SigningKey| -> Result<String> {
                let sig: Signature = key
                    .sign_prehash(&r.head)
                    .map_err(|_| "fixture signing failed")?;
                Ok(hex::encode(sig.to_bytes()))
            };
            records.push(Signed {
                event,
                previous,
                sequence: r.sequence,
                candidate: r.candidate.clone(),
                commitment: r.head,
                signatures: [sign(&keys[0])?, sign(&keys[1])?],
            });
        }
        Ok(records)
    }

    /// Restore from an independently retained prefix and a proposed complete
    /// package. A higher counter can never replace different accepted history.
    pub fn restore(&self, retained: &[Signed], proposed: &[Signed]) -> Result<Progress> {
        if proposed.is_empty() || proposed.len() > 32 || retained.len() > proposed.len() {
            return Err("stale or empty package");
        }
        let mut r = self.begin()?;
        for (index, s) in proposed.iter().enumerate() {
            if s.previous != r.head
                || retained
                    .get(index)
                    .is_some_and(|old| old.commitment != s.commitment)
            {
                return Err("history diverged");
            }
            self.step(&mut r, s.event)?;
            if s.candidate != r.candidate || s.sequence != r.sequence || s.commitment != r.head {
                return Err("mismatched action");
            }
            for (encoded, key) in s.signatures.iter().zip(&self.keys) {
                let mut raw = [0; 64];
                hex::decode_to_slice(encoded, &mut raw).map_err(|_| "malformed signature")?;
                let signature = Signature::from_slice(&raw).map_err(|_| "malformed signature")?;
                key.verify_prehash(&r.head, &signature)
                    .map_err(|_| "unapproved state")?;
            }
        }
        Ok(r.progress)
    }
}
