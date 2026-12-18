//! Devnet offers and receipts. Neither the diary nor the game server
//! receives the wallet request handle or signs a transaction.
use super::{SESSION, Service, Uuid};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;

mod approval;
pub use approval::{Operation, enabled, review};
mod channel;
pub use channel::{Channel, Event, Lesson, Phase};
mod wallet;
pub use wallet::{Coin, Selection, Wallet, choose, options};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum View {
    #[default]
    Market,
    Mine,
    Stable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ready,
    Open,
    Held,
    Settling,
    Sold,
    Quarantined,
    Cancelled,
    Expired,
    Invalidated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Visitor,
    Seller,
    Buyer,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "snake_case")]
pub enum Skill {
    UphillIrrigation,
}

#[derive(Debug, Deserialize, Clone)]
enum Currency {
    #[serde(rename = "CKB-shannons")]
    Shannons,
}

#[derive(Debug, Deserialize)]
enum Network {
    #[serde(rename = "dev")]
    Development,
}

fn amount<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    let text = String::deserialize(d)?;
    let value = text.parse::<u64>().map_err(serde::de::Error::custom)?;
    if text != value.to_string() {
        return Err(serde::de::Error::custom("invalid amount"));
    }
    Ok(value)
}

#[derive(Debug, Deserialize, Clone)]
pub struct Order {
    pub wallet: Option<Wallet>,
    pub history: Option<channel::History>,
    pub channel: Option<Channel>,
    pub id: Option<Uuid>,
    pub generation: Option<String>,
    pub asset: Uuid,
    pub look: u8,
    pub status: Status,
    pub role: Role,
    pub version: u32,
    pub revision: u64,
    pub jobs: u32,
    pub stamina: u8,
    pub skill: Option<Skill>,
    pub expires: i64,
    pub held_until: Option<i64>,
    pub disputed: bool,
    pub settlement: Option<String>,
    /// Commitments to private hosted work, in the order signed by both players.
    pub work: Option<Vec<String>>,
    #[serde(rename = "currency")]
    _currency: Currency,
    #[serde(deserialize_with = "amount")]
    pub price: u64,
    #[serde(deserialize_with = "amount")]
    pub market_fee: u64,
    #[serde(deserialize_with = "amount")]
    pub fund_fee: u64,
    #[serde(deserialize_with = "amount")]
    pub close_fee: u64,
}

#[derive(Debug, Deserialize)]
pub struct Page {
    #[serde(rename = "network")]
    _network: Network,
    pub view: View,
    pub orders: Vec<Order>,
    pub next: Option<Uuid>,
    #[serde(default)]
    pub actions: bool,
}

impl Page {
    pub fn checked(self, view: View, mut after: Option<Uuid>) -> Option<Self> {
        if self.view != view || self.orders.len() > 6 {
            return None;
        }
        for o in &self.orders {
            let stable = view == View::Stable;
            let cursor = if stable { o.asset } else { o.id? };
            if !(1..=4).contains(&o.look)
                || o.asset.is_nil()
                || cursor.is_nil()
                || after.is_some_and(|prev| prev >= cursor)
                || o.stamina > 80
                || o.work.as_ref().is_some_and(|receipts| {
                    receipts.len() > 7
                        || receipts.len() % 2 == 0
                        || (o.revision == 0 && receipts.len() < 3)
                        || receipts.iter().enumerate().any(|(i, h)| {
                            !approval::hex(h, 32)
                                || h.bytes().any(|b| b.is_ascii_uppercase())
                                || receipts[..i].contains(h)
                        })
                })
                || (o.status == Status::Ready) != stable
                || (o.version == 0) != stable
                || o.generation.is_some() != stable
                || (stable
                    && (o.id.is_some()
                        || o.role != Role::Seller
                        || o.expires != 0
                        || o.generation.as_deref()?.parse::<u64>().is_err()))
                || o.price == 0
                || o.history.as_ref().is_some_and(|h| !h.valid(o, view))
                || o.wallet
                    .as_ref()
                    .is_some_and(|w| !self.actions || !w.valid(o, view))
                || o.channel.as_ref().is_some_and(|c| !c.valid(o, view))
                || (!stable && o.expires <= 0)
                || (o.status == Status::Held) != o.held_until.is_some()
                || o.held_until.is_some_and(|t| t <= 0 || t > o.expires)
                || (view == View::Mine && o.role == Role::Visitor)
                || (view == View::Market && (o.status != Status::Open || o.role == Role::Buyer))
                || o.settlement.is_some() != (o.status == Status::Sold)
                || o.settlement.as_ref().is_some_and(|tx| {
                    tx.len() != 66
                        || !tx.starts_with("0x")
                        || !tx[2..].bytes().all(|c| c.is_ascii_hexdigit())
                })
            {
                return None;
            }
            after = Some(cursor);
        }
        if self.next.is_some() && (self.orders.len() != 6 || after != self.next) {
            return None;
        }
        Some(self)
    }
}

/// Keep the bearer in the desktop client. Check the active session again
/// before publishing an asynchronous result to the diary.
pub async fn fetch(player: Uuid, view: View, after: Option<Uuid>) -> Option<Page> {
    load(player, view, after, None, false).await
}

pub async fn receipt(player: Uuid, id: Uuid) -> Option<Page> {
    let page = load(player, View::Mine, None, Some(id), false).await?;
    (page.orders.len() == 1 && page.orders[0].id == Some(id)).then_some(page)
}

async fn load(
    player: Uuid,
    view: View,
    after: Option<Uuid>,
    id: Option<Uuid>,
    pick: bool,
) -> Option<Page> {
    let service = Service::configured()?;
    let bearer = bearer_for(player, &service).await?;
    let response = service
        .call(
            "freeport",
            &json!({"view":view,"after":after,"id":id,"pick":pick}),
            Some(&bearer),
        )
        .await?;
    if SESSION.lock().await.as_ref()?.bearer != bearer {
        return None;
    }
    serde_json::from_value::<Page>(response)
        .ok()?
        .checked(view, after)
}

async fn bearer_for(player: Uuid, service: &Service) -> Option<String> {
    let session = SESSION.lock().await;
    let active = session.as_ref()?;
    (active.profile.player == player && active.issuer == service.origin)
        .then(|| active.bearer.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_receipt_is_private_and_requires_a_settlement() {
        let order = json!({
            "id":Uuid::new_v4(),"asset":Uuid::new_v4(),"look":2,"role":"buyer","status":"sold",
            "price":"100000000000","market_fee":"0","fund_fee":"1000000","close_fee":"1000000",
            "currency":"CKB-shannons","version":8,"disputed":true,"expires":1234,
            "settlement":format!("0x{}", "ab".repeat(32)),"skill":"uphill_irrigation",
            "stamina":77,"revision":7,"jobs":3
        });
        let page = json!({"network":"dev","view":"mine","orders":[order],"next":null});
        let parse = |value| {
            serde_json::from_value::<Page>(value)
                .ok()?
                .checked(View::Mine, None)
        };
        let valid = parse(page.clone()).unwrap();
        assert_eq!(valid.orders[0].price, 100_000_000_000);
        for (key, bad) in [
            ("look", json!(5)),
            ("held_until", json!(30)),
            ("role", json!("visitor")),
            ("stamina", json!(81)),
            ("price", json!("1.0")),
            ("settlement", json!("0x1234")),
            ("status", json!("held")),
            ("currency", json!("CKB")),
        ] {
            let mut changed = page.clone();
            changed["orders"][0][key] = bad;
            assert!(parse(changed).is_none());
        }
        let mut duplicate = page.clone();
        duplicate["orders"] = json!([order, order]);
        assert!(parse(duplicate).is_none());
    }
}
