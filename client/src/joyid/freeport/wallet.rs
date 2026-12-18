//! Only the player's own plain, unspent development cells are candidates.
//! Choosing outpoints never calls a wallet or the channel signer.
use super::{
    Order, Page, Role, Service, Status, Uuid, View, amount, approval::hex, bearer_for, load,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Point {
    tx_hash: String,
    index: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Coin {
    point: Point,
    #[serde(deserialize_with = "amount")]
    pub capacity: u64,
}

impl Coin {
    pub fn hash(&self) -> &str { &self.point.tx_hash }

    pub fn index(&self) -> Option<u32> {
        let index = u32::from_str_radix(self.point.index.strip_prefix("0x")?, 16).ok()?;
        (self.point.index == format!("{index:#x}")).then_some(index)
    }

    fn value(&self) -> Value { json!({"point":self.point, "capacity":self.capacity.to_string()}) }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Phase {
    Pledge,
    Close,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wallet {
    phase: Phase,
    #[serde(rename = "match")]
    digest: String,
    pub selected: bool,
    pub other: bool,
    coins: Option<Vec<Coin>>,
}

impl Wallet {
    pub fn closing(&self) -> bool { self.phase == Phase::Close }

    pub(super) fn valid(&self, o: &Order, view: View) -> bool {
        view == View::Mine
            && o.channel.is_none()
            && hex(&self.digest, 32)
            && (o.price, o.market_fee, o.fund_fee, o.close_fee)
                == (100_000_000_000, 0, 1_000_000, 1_000_000)
            && if self.closing() {
                o.status == Status::Settling && o.role == Role::Buyer && !o.disputed && !self.other
            } else {
                o.status == Status::Held && o.role != Role::Visitor
            }
            && self.coins.as_ref().is_none_or(|coins| {
                !self.selected
                    && coins.len() <= 12
                    && coins.iter().enumerate().all(|(i, c)| {
                        hex(c.hash(), 32)
                            && c.index().is_some()
                            && c.capacity >= 6_301_000_000
                            && !coins[..i].iter().any(|other| other.point == c.point)
                    })
            })
    }
}

#[derive(Clone, Copy, Default)]
pub struct Selection {
    pub deposit: usize,
    pub fee: usize,
}

impl Order {
    pub fn candidates(&self, selection: Selection) -> Option<(Option<&Coin>, Option<&Coin>)> {
        let wallet = self.wallet.as_ref()?;
        let coins = wallet.coins.as_ref()?;
        let amount = if self.role == Role::Seller {
            60_000_000_000
        } else {
            160_000_000_000
        };
        fn nth(v: Vec<&Coin>, i: usize) -> Option<&Coin> { v.get(i % v.len().max(1)).copied() }
        let stake = if wallet.closing() {
            None
        } else {
            nth(
                coins.iter().filter(|c| c.capacity == amount).collect(),
                selection.deposit,
            )
        };
        let fee = if wallet.closing() || self.role == Role::Seller {
            nth(
                coins
                    .iter()
                    .filter(|c| stake.is_none_or(|s| s.point != c.point))
                    .collect(),
                selection.fee,
            )
        } else {
            None
        };
        Some((stake, fee))
    }

    fn choice(&self, selection: Selection) -> Option<Value> {
        let w = self.wallet.as_ref()?;
        let (deposit, fee) = self.candidates(selection)?;
        if !w.valid(self, View::Mine)
            || !w.closing() && deposit.is_none()
            || (w.closing() || self.role == Role::Seller) && fee.is_none()
        {
            return None;
        }
        Some(
            json!({"id":self.id?,"version":self.version,"phase":w.phase,"match":w.digest,
            "deposit":deposit.map(Coin::value),"fee":fee.map(Coin::value)}),
        )
    }
}

pub async fn options(player: Uuid, id: Uuid) -> Option<Page> {
    let page = load(player, View::Mine, None, Some(id), true).await?;
    (page.orders.len() == 1 && page.orders[0].id == Some(id)).then_some(page)
}

pub async fn choose(player: Uuid, order: Order, selection: Selection) -> Option<Uuid> {
    let input = order.choice(selection)?;
    let service = Service::configured()?;
    let bearer = bearer_for(player, &service).await?;
    let result = service.call("portchoose", &input, Some(&bearer)).await?;
    (result == json!({"selected":true,"match":input["match"]})
        && bearer_for(player, &service).await? == bearer)
        .then_some(order.id?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::joyid::freeport::{Operation, Phase as Review};
    #[test]
    #[ignore = "uses both private JoyID registry cycles"]
    fn selected_inputs_and_work_logs_match_the_operator() {
        let source =
            std::path::PathBuf::from(std::env::var_os("WILDBOUND_JOURNAL_SAMPLE").unwrap());
        let load = |name: String| -> Value {
            serde_json::from_slice(&std::fs::read(source.with_file_name(name)).unwrap()).unwrap()
        };
        let parse = |v: Value| {
            serde_json::from_value::<Page>(v)
                .ok()?
                .checked(View::Mine, None)
        };
        for cycle in 0..=1 {
            let page = load(format!("journal-{cycle}.json"));
            let journal = parse(page.clone()).unwrap();
            let sold = journal
                .orders
                .iter()
                .find(|o| o.role == Role::Buyer && o.status == Status::Sold)
                .unwrap();
            assert!(sold.history.is_some());
            let mut corrupt = page;
            let index = journal.orders.iter().position(|o| o.id == sold.id).unwrap();
            corrupt["orders"][index]["history"]["training"][0]["revision"] = json!(u64::MAX);
            assert!(parse(corrupt).is_none());
            for (name, party) in [("choose", 0), ("choose", 1), ("closing", 1)] {
                if name == "closing" && sold.disputed {
                    continue;
                }
                let sample = load(format!("{name}-{cycle}-{party}.json"));
                let page = sample["page"].clone();
                let o = parse(page.clone()).unwrap().orders.remove(0);
                assert_eq!(o.id, sold.id);
                let coins = o.wallet.as_ref().unwrap().coins.as_ref().unwrap();
                let n = coins.len();
                assert!((0..n).any(|deposit| {
                    (0..n).any(|fee| {
                        o.choice(Selection { deposit, fee }).as_ref() == Some(&sample["input"])
                    })
                }));
                let mut invalid = page;
                let list = invalid["orders"][0]["wallet"]["coins"]
                    .as_array_mut()
                    .unwrap();
                list.push(list[0].clone());
                assert!(parse(invalid).is_none());
            }
            if !sold.disputed {
                let sample = load(format!("fee-{cycle}-1.json"));
                let mut page = sample["page"].clone();
                let o = parse(page.clone()).unwrap().orders.remove(0);
                assert_eq!(o.operation(0), Some(Operation::Channel(Review::Fee)));
                assert_eq!(o.id, sold.id);
                page["orders"][0]["role"] = json!("seller");
                assert!(parse(page).is_none());
            }
            let mut page = load(format!("sale-{cycle}-0.json"))["page"].clone();
            page["orders"][0]["channel"]["delivery"]["training"][0]["stamina"] = json!(1);
            assert!(parse(page).is_none());
        }
    }
}
