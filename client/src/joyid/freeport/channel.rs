//! Per-party reviews of an operator-pinned Morph proposal. Wallet spend
//! requests never enter the channel key adapter's signing path.
use super::{
    Order, Role, Skill, Status, Uuid, View,
    approval::{digest, hex},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Deposit,
    Fund,
    Sale,
    Fee,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lesson {
    Carry,
    Lift,
    Handover,
    Irrigate,
    Rest,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub action: Lesson,
    pub revision: u64,
    pub jobs: u32,
    pub stamina: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Delivery {
    pub training: Vec<Event>,
    pub revision: u64,
    pub skill: Skill,
    pub stamina: u8,
    pub jobs: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Channel {
    pub phase: Phase,
    pub reference: String,
    pub digest: String,
    pub approved: bool,
    pub other: bool,
    pub delivery: Option<Delivery>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct History {
    pub training: Vec<Event>,
    revision: u64,
    stamina: u8,
    jobs: u32,
}
impl History {
    pub(super) fn valid(&self, o: &Order, view: View) -> bool {
        view == View::Mine
            && o.status == Status::Sold
            && o.skill.is_some()
            && replay(
                &self.training,
                self.revision,
                self.jobs,
                self.stamina,
                o.work.as_ref().map(Vec::len),
            ) == Some((o.revision, o.jobs, o.stamina))
    }
}

fn replay(
    training: &[Event],
    mut revision: u64,
    mut jobs: u32,
    mut stamina: u8,
    receipts: Option<usize>,
) -> Option<(u64, u32, u8)> {
    use Lesson::*;
    if stamina > 80 || (revision == 0 && (stamina, jobs) != (80, 0)) {
        return None;
    }
    let actions = if let Some(n) = receipts {
        if n % 2 == 0 || n > 7 || (revision == 0 && n < 3) {
            return None;
        }
        let mut actions = if revision == 0 {
            vec![Carry, Lift]
        } else {
            vec![]
        };
        while actions.len() < n {
            actions.push(if actions.len() % 2 == 0 {
                Irrigate
            } else {
                Rest
            });
        }
        actions.push(Handover);
        actions
    } else if revision == 0 {
        vec![Carry, Lift, Handover, Irrigate]
    } else {
        vec![Irrigate, Rest, Handover, Irrigate]
    };
    if training.len() != actions.len() {
        return None;
    }
    for (step, action) in training.iter().zip(actions) {
        if action != Handover {
            revision = revision.checked_add(1)?;
        }
        stamina = match action {
            Carry => stamina.checked_sub(6)?,
            Lift => stamina.checked_sub(8)?,
            Handover => stamina,
            Rest => (stamina + 10).min(80),
            Irrigate => {
                jobs = jobs.checked_add(1)?;
                stamina.checked_sub(3)?
            },
        };
        if (step.action, step.revision, step.jobs, step.stamina)
            != (action, revision, jobs, stamina)
        {
            return None;
        }
    }
    Some((revision, jobs, stamina))
}

impl Delivery {
    fn valid(&self, o: &Order) -> bool {
        replay(
            &self.training,
            o.revision,
            o.jobs,
            o.stamina,
            o.work.as_ref().map(Vec::len),
        ) == Some((self.revision, self.jobs, self.stamina))
    }
}

impl Channel {
    pub(super) fn valid(&self, order: &Order, view: View) -> bool {
        view == View::Mine
            && order.status == Status::Settling
            && matches!(order.role, Role::Seller | Role::Buyer)
            && !(self.approved && self.other)
            && hex(&self.reference, 32)
            && hex(&self.digest, 32)
            && match (&self.phase, &self.delivery) {
                (Phase::Sale, Some(d)) => d.valid(order),
                (Phase::Fee, Some(d)) => {
                    !order.disputed
                        && order.role == Role::Buyer
                        && !self.approved
                        && !self.other
                        && d.valid(order)
                },
                (Phase::Fund | Phase::Deposit, None) => true,
                _ => false,
            }
    }

    pub(super) fn matches(&self, response: &Value) -> bool {
        response["phase"] == json!(self.phase)
            && response["reference"] == self.reference
            && response["digest"] == self.digest
    }

    pub(super) fn checked_message(
        &self,
        message: &str,
        order: &Order,
        wallet: &str,
        player: Uuid,
    ) -> Option<String> {
        if matches!(self.phase, Phase::Deposit | Phase::Fee)
            || self.approved
            || digest(message)? != self.digest
        {
            return None;
        }
        let text = message.strip_prefix("wildbound.dev.spore.v1\n")?;
        let a: Value = serde_json::from_str(text).ok()?;
        let index = match order.role {
            Role::Seller => 0,
            Role::Buyer => 1,
            _ => return None,
        };
        let sale = self.phase == Phase::Sale;
        let locks = &a["settlement_locks"];
        let checkpoint = a["checkpoint"].as_str()?;
        let revision = u64::from_str_radix(checkpoint.get(2..18)?, 16)
            .ok()?
            .swap_bytes();
        if a.to_string() != text
            || a["profile"] != "MORPHMX2"
            || a["op"] != json!(self.phase)
            || a["asset"] != json!(order.asset)
            || a["txid"] != self.reference
            || a["disputed"] != order.disputed
            || a["order"]["id"] != json!(order.id?)
            || a["order"]["work"] != json!(order.work)
            || a["order"]["price"] != order.price.to_string()
            || a["order"]["payout"] != locks[0]
            || a["beneficiary"] != locks[1]
            || locks.as_array()?.len() != 2
            || locks[0] == locks[1]
            || !locks
                .as_array()?
                .iter()
                .all(|v| v.as_str().is_some_and(|s| hex(s, 32)))
            || a["wallets"].as_array()?.len() != 2
            || a["wallets"][index] != wallet
            || a["players"].as_array()?.len() != 2
            || a["players"][index] != json!(player)
            || a["currency"] != "CKB-shannons"
            || a["capacity"] != "75700000000"
            || a["carrier"] != "220000000000"
            || a["fee"]
                != if sale {
                    order.close_fee
                } else {
                    order.fund_fee
                }
                .to_string()
            || !hex(checkpoint, 72)
            || !hex(a["order"]["match"].as_str()?, 32)
            || ![
                "spore",
                "rna",
                "policy",
                "genesis",
                "holder",
                "identity",
                "predecessor",
            ]
            .iter()
            .all(|k| a[k].as_str().is_some_and(|v| hex(v, 32)))
        {
            return None;
        }
        if sale {
            let anchor = &a["history"]["anchor"];
            let funding = a["predecessor"].as_str()?;
            let journal = a["history"]["journal"].as_str()?;
            if anchor["keys"] != a["wallets"]
                || anchor["owners"] != a["settlement_locks"]
                || anchor["state_point"] != format!("{funding}00000000")
                || anchor["frozen"] != format!("{funding}02000000")
                || anchor["work"] != json!(order.work.as_ref()?)
                || ["market", "spore", "rna", "identity", "disputed"]
                    .iter()
                    .any(|k| anchor[*k] != a[*k])
                || !(4..=16386).contains(&journal.len())
                || !journal.len().is_multiple_of(2)
                || !hex(journal, (journal.len() - 2) / 2)
                || a["price"] != a["order"]["price"]
                || a["payout"] != locks[0]
                || a["holder"] != locks[1]
                || a["delivery"] != json!(self.delivery.as_ref()?)
                || !hex(a["market"].as_str()?, 32)
                || revision != self.delivery.as_ref()?.revision
            {
                return None;
            }
        } else if a["price"] != "0" || !a["payout"].is_null() || revision != order.revision {
            return None;
        }
        Some(self.digest.clone())
    }
}
