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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Delivery {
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

impl Channel {
    pub(super) fn valid(&self, order: &Order, view: View) -> bool {
        view == View::Mine
            && order.status == Status::Settling
            && matches!(order.role, Role::Seller | Role::Buyer)
            && !(self.approved && self.other)
            && hex(&self.reference, 32)
            && hex(&self.digest, 32)
            && match (&self.phase, &self.delivery) {
                (Phase::Sale, Some(d)) => {
                    d.stamina <= 80
                        && order.revision.checked_add(3) == Some(d.revision)
                        && d.jobs > order.jobs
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
        if self.phase == Phase::Deposit || self.approved || digest(message)? != self.digest {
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
            if a["price"] != a["order"]["price"]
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
