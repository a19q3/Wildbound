use super::{Order, Phase, Role, Service, Status, Uuid, bearer_for};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    path::PathBuf,
    process::Stdio,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::{sleep, timeout},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Operation {
    List,
    Hold,
    Cancel,
    Channel(Phase),
}

fn now() -> Option<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis()
        .try_into()
        .ok()
}

impl Order {
    pub fn operation(&self, time: i64) -> Option<Operation> {
        if (self.price, self.market_fee, self.fund_fee, self.close_fee)
            != (100_000_000_000, 0, 1_000_000, 1_000_000)
        {
            return None;
        }
        match (self.status, self.role) {
            (Status::Settling, Role::Buyer | Role::Seller) => self
                .channel
                .as_ref()
                .filter(|c| !c.approved)
                .map(|c| Operation::Channel(c.phase)),
            (Status::Ready, Role::Seller) => Some(Operation::List),
            _ if self.held_until.unwrap_or(self.expires) <= time => None,
            (Status::Open, Role::Visitor) => Some(Operation::Hold),
            (Status::Open | Status::Held, Role::Seller) => Some(Operation::Cancel),
            _ => None,
        }
    }

    fn intent(&self, op: Operation, wallet: &str) -> Value {
        if let (Operation::Channel(phase), Some(c)) = (op, &self.channel) {
            return json!({"id":self.id,"phase":phase,"digest":c.digest,"wallet":wallet});
        }
        let mut input = json!({"op":op,"asset":self.asset,"version":self.version,"wallet":wallet});
        if op == Operation::List {
            input["generation"] = json!(self.generation);
        } else {
            input["id"] = json!(self.id);
            input["expires"] = json!(self.expires);
        }
        input
    }
}

#[derive(Deserialize)]
struct Ticket {
    request: String,
    id: Uuid,
    expires: i64,
    until: Option<i64>,
}

impl Ticket {
    fn valid(&self, order: &Order, op: Operation, time: i64) -> bool {
        !self.id.is_nil()
            && self.expires > time
            && B64.decode(&self.request).is_ok_and(|b| b.len() == 32)
            && match op {
                Operation::List => self.until.is_none() && self.expires <= time + 610_000,
                _ => {
                    Some(self.id) == order.id
                        && self.expires == order.expires
                        && if op == Operation::Hold {
                            self.until.is_some_and(|end| {
                                end > time && end <= self.expires.min(time + 100_000)
                            })
                        } else {
                            self.until.is_none()
                        }
                },
            }
    }
}

pub(super) fn hex(s: &str, n: usize) -> bool {
    s.len() == 2 + 2 * n && s.starts_with("0x") && s[2..].bytes().all(|c| c.is_ascii_hexdigit())
}

// Recheck the selected row before forwarding any bytes to the separate
// channel wallet. In particular, never sign a funding or settlement message.
fn checked_message(
    message: &str,
    ticket: &Ticket,
    order: &Order,
    op: Operation,
    wallet: &str,
    player: Uuid,
) -> Option<String> {
    let text = message.strip_prefix("wildbound.dev.spore.v1\n")?;
    let a: Value = serde_json::from_str(text).ok()?;
    let t = &a["offer"];
    let checkpoint = t["checkpoint"].as_str()?;
    let revision = u64::from_str_radix(checkpoint.get(2..18)?, 16)
        .ok()?
        .swap_bytes();
    let seller = t["seller"].as_str()?.parse::<Uuid>().ok()?;
    if a.to_string() != text
        || a["op"] != json!(op)
        || a["version"] != order.version
        || t["profile"] != "MORPHMX2"
        || t["asset"] != json!(order.asset)
        || t["work"] != json!(order.work)
        || t["id"] != json!(ticket.id)
        || t["expires"] != ticket.expires
        || t["disputed"] != order.disputed
        || t["currency"] != "CKB-shannons"
        || t["price"] != order.price.to_string()
        || t["market_fee"] != order.market_fee.to_string()
        || t["fund_fee"] != order.fund_fee.to_string()
        || t["close_fee"] != order.close_fee.to_string()
        || revision != order.revision
        || !hex(checkpoint, 72)
        || !["genesis", "spore", "rna", "policy", "payout"]
            .iter()
            .all(|k| t[k].as_str().is_some_and(|s| hex(s, 32)))
        || (op == Operation::List && t["generation"] != json!(order.generation))
    {
        return None;
    }
    if order.skill.is_some() {
        let snapshot = t["resume"]["snapshot"].as_str()?;
        if t["resume"]["checkpoint"] != checkpoint
            || u8::from_str_radix(snapshot.get(8..10)?, 16).ok()? != order.stamina
            || u32::from_str_radix(snapshot.get(10..18)?, 16)
                .ok()?
                .swap_bytes()
                != order.jobs
        {
            return None;
        }
    } else if !hex(t["mint"].as_str()?, 32)
        || order.jobs != 0
        || order.stamina != 80
        || revision != 0
    {
        return None;
    }
    if op == Operation::Hold {
        if seller == player
            || a["buyer"] != json!(player)
            || a["wallet"] != wallet
            || a["until"] != json!(ticket.until)
            || !hex(a["destination"].as_str()?, 32)
            || a.as_object()?.len() != 7
        {
            return None;
        }
    } else if seller != player || a.as_object()?.len() != 3 {
        return None;
    }
    digest(message)
}

pub(super) fn digest(message: &str) -> Option<String> {
    use std::fmt::Write;
    let mut digest = String::from("0x");
    for byte in Sha256::digest(message.as_bytes()) {
        write!(digest, "{byte:02x}").ok()?;
    }
    Some(digest)
}

fn signer() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("WILDBOUND_FREEPORT_SIGNER")?);
    (path.is_absolute() && path.is_file()).then_some(path)
}

pub fn enabled() -> bool { signer().is_some() }

// No shell, session, browser request, or transaction enters the helper.
async fn channel(input: Value, matched: bool) -> Option<Value> {
    invoke(
        signer()?,
        std::env::var_os("WILDBOUND_FREEPORT_PARTICIPANT"),
        input,
        matched,
    )
    .await
}

async fn invoke(
    path: PathBuf,
    participant: Option<std::ffi::OsString>,
    input: Value,
    matched: bool,
) -> Option<Value> {
    let mut cmd = Command::new(path);
    cmd.env_clear();
    if let Some(key) = participant {
        cmd.env("WILDBOUND_FREEPORT_PARTICIPANT", key);
    }
    let mut child = cmd
        .arg(if matched {
            "--channel-wallet"
        } else {
            "--order-wallet"
        })
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    timeout(Duration::from_secs(10), async {
        let mut stdin = child.stdin.take()?;
        stdin.write_all(input.to_string().as_bytes()).await.ok()?;
        drop(stdin);
        let mut reply = Vec::new();
        child
            .stdout
            .take()?
            .take(2049)
            .read_to_end(&mut reply)
            .await
            .ok()?;
        if reply.len() > 2048 || !child.wait().await.ok()?.success() {
            return None;
        }
        serde_json::from_slice(&reply).ok()
    })
    .await
    .ok()?
}

pub async fn review(player: Uuid, order: Order) -> Option<Uuid> {
    let service = Service::configured()?;
    let bearer = bearer_for(player, &service).await?;
    let matched = order.channel.is_some();
    let key = channel(json!({}), matched).await?;
    let wallet = key["wallet"].as_str()?;
    if !hex(wallet, 33) || !matches!(&wallet[2..4], "02" | "03") {
        return None;
    }
    let op = order.operation(now()?)?;
    let (ask, poll, submit) = if matched {
        ("channelrequest", "channelstatus", "channelaccept")
    } else {
        ("portrequest", "portstatus", "portaccept")
    };
    let response = service
        .call(ask, &order.intent(op, wallet), Some(&bearer))
        .await?;
    let (id, request, ticket) = if let Some(c) = &order.channel {
        let handle = response["request"].as_str()?;
        if !c.matches(&response) || B64.decode(handle).ok()?.len() != 32 {
            return None;
        }
        (order.id?, handle.to_string(), None)
    } else {
        let ticket: Ticket = serde_json::from_value(response).ok()?;
        (ticket.id, ticket.request.clone(), Some(ticket))
    };
    let current = || {
        now().is_some_and(|time| {
            order.operation(time) == Some(op)
                && ticket.as_ref().is_none_or(|t| t.valid(&order, op, time))
        })
    };
    if !current() || bearer_for(player, &service).await? != bearer {
        return None;
    }
    // The endpoint cannot override the browser destination.
    open::that_detached(format!("{}/approve#{}", service.origin, request)).ok()?;
    let query = json!({"request":request});
    let status = || service.call(poll, &query, Some(&bearer));
    for _ in 0..90 {
        sleep(Duration::from_secs(2)).await;
        if !current() || bearer_for(player, &service).await? != bearer {
            return None;
        }
        let reply = status().await?;
        match reply["status"].as_str()? {
            "waiting" => continue,
            "accepted" if matches!(op, Operation::Channel(Phase::Deposit | Phase::Fee)) => {
                return (reply["receipt"] == order.channel.as_ref()?.digest
                    && bearer_for(player, &service).await? == bearer)
                    .then_some(id);
            },
            "approved" => {},
            _ => return None,
        }
        let message = reply["message"].as_str()?;
        let digest = match &order.channel {
            Some(c) => c.checked_message(message, &order, wallet, player)?,
            None => checked_message(message, ticket.as_ref()?, &order, op, wallet, player)?,
        };
        let result = channel(json!({"message":message}), matched).await?;
        let sig = result["signature"].as_str()?;
        if result["wallet"] != wallet
            || !hex(sig, 64)
            || bearer_for(player, &service).await? != bearer
            || !current()
        {
            return None;
        }
        let mut input = json!({"request":request,"signature":sig});
        if op == Operation::Channel(Phase::Sale) {
            let sigs = result["endorsements"].as_array()?;
            if sigs.len() != order.work.as_ref()?.len() + 1 + usize::from(!order.disputed)
                || !sigs.iter().all(|s| s.as_str().is_some_and(|s| hex(s, 64)))
            {
                return None;
            }
            input["endorsements"] = result["endorsements"].clone();
        } else if result.get("endorsements").is_some() {
            return None;
        }
        let accepted = match service.call(submit, &input, Some(&bearer)).await {
            Some(value) => value,
            None => status().await?,
        };
        return (accepted["status"] == "accepted"
            && accepted["receipt"] == digest
            && bearer_for(player, &service).await? == bearer)
            .then_some(id);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_live_rows_and_named_roles_can_request_approval() {
        let mut value = json!({
            "asset":Uuid::new_v4(),"look":1,"role":"seller","status":"ready","generation":"9",
            "price":"100000000000","market_fee":"0","fund_fee":"1000000","close_fee":"1000000",
            "currency":"CKB-shannons","version":0,"disputed":false,"expires":0,
            "stamina":80,"revision":0,"jobs":0
        });
        let parse = |row: &Value| serde_json::from_value::<Order>(row.clone()).unwrap();
        assert_eq!(parse(&value).operation(1), Some(Operation::List));
        value["status"] = json!("open");
        value["expires"] = json!(500);
        value["version"] = json!(1);
        value["id"] = json!(Uuid::new_v4());
        assert_eq!(parse(&value).operation(10), Some(Operation::Cancel));
        value["role"] = json!("visitor");
        assert_eq!(parse(&value).operation(100), Some(Operation::Hold));
        assert_eq!(parse(&value).operation(500), None);
        value["status"] = json!("held");
        value["held_until"] = json!(300);
        assert_eq!(parse(&value).operation(50), None);
        value["role"] = json!("seller");
        assert_eq!(parse(&value).operation(300), None);
        assert_eq!(parse(&value).operation(299), Some(Operation::Cancel));
        value["price"] = json!("99999999999");
        assert_eq!(parse(&value).operation(1), None);
    }

    #[test]
    #[ignore = "needs both players' channel review captures and the public fixture adapter"]
    fn channel_scopes_match_both_parties() {
        use super::super::{Page, View};
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let adapter = PathBuf::from(std::env::var_os("WILDBOUND_TEST_ORDER_WALLET").unwrap());
        let source = PathBuf::from(std::env::var_os("WILDBOUND_JOURNAL_SAMPLE").unwrap());
        for cycle in 0..=1 {
            for party in 0..=1 {
                let index = if cycle == 0 { party } else { 1 - party };
                let sign = |input, matched| {
                    runtime.block_on(invoke(
                        adapter.clone(),
                        Some(index.to_string().into()),
                        input,
                        matched,
                    ))
                };
                let key = sign(json!({}), true).unwrap();
                let wallet = key["wallet"].as_str().unwrap();
                let mut prior = None;
                for phase in ["deposit", "fund", "sale"] {
                    let path = source.with_file_name(format!("{phase}-{cycle}-{party}.json"));
                    let sample: Value =
                        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
                    let page = serde_json::from_value::<Page>(sample["page"].clone())
                        .unwrap()
                        .checked(View::Mine, None)
                        .unwrap();
                    let mut o = page.orders.into_iter().next().unwrap();
                    let c = o.channel.as_ref().unwrap();
                    let player = sample["player"].as_str().unwrap().parse().unwrap();
                    let op = o.operation(o.expires + 1).unwrap();
                    assert_eq!(o.intent(op, wallet), sample["input"]);
                    assert_eq!(c.other, party != cycle);
                    if phase == "deposit" {
                        assert!(c.checked_message("", &o, wallet, player).is_none());
                        prior = Some(c.reference.clone());
                    } else {
                        assert_eq!(prior.as_ref() == Some(&c.reference), phase == "fund");
                        let msg = sample["message"].as_str().unwrap();
                        assert_eq!(
                            c.checked_message(msg, &o, wallet, player).as_ref(),
                            Some(&c.digest)
                        );
                        assert!(c.checked_message(msg, &o, wallet, Uuid::new_v4()).is_none());
                        let mut altered = o.clone();
                        if let Some(work) = &mut altered.work {
                            work[0].push('0');
                            assert!(c.checked_message(msg, &altered, wallet, player).is_none());
                        }
                        let mut wrong_route = o.clone();
                        wrong_route.disputed = !o.disputed;
                        assert!(
                            c.checked_message(msg, &wrong_route, wallet, player)
                                .is_none()
                        );
                        let mut changed = c.clone();
                        if let Some(d) = &mut changed.delivery {
                            d.stamina -= 1;
                            assert!(changed.checked_message(msg, &o, wallet, player).is_none());
                        }
                        assert!(
                            c.checked_message(
                                &msg.replace("100000000000", "100"),
                                &o,
                                wallet,
                                player
                            )
                            .is_none()
                        );
                        assert!(sign(json!({"message":msg}), false).is_none());
                        let approved = sign(json!({"message":msg}), true).unwrap();
                        assert_eq!(approved["signature"], sample["signature"]);
                        assert_eq!(approved["endorsements"], sample["endorsements"]);
                        if phase == "sale" {
                            let mut body: Value =
                                serde_json::from_str(msg.split_once('\n').unwrap().1).unwrap();
                            for path in [
                                "/history/anchor/frozen",
                                "/history/journal",
                                "/delivery/training/0/stamina",
                                "/order/work/0",
                            ] {
                                let mut bad = body.clone();
                                *bad.pointer_mut(path).unwrap() = json!("0x00");
                                let forged = format!("wildbound.dev.spore.v1\n{bad}");
                                assert!(sign(json!({"message":forged}), true).is_none());
                            }
                            body["history"]["anchor"]["work"][0] =
                                json!(format!("0x{}", "ff".repeat(32)));
                            body["order"]["work"] = body["history"]["anchor"]["work"].clone();
                            assert!(
                                sign(
                                    json!({"message":format!("wildbound.dev.spore.v1\n{body}")}),
                                    true
                                )
                                .is_none()
                            );
                        }
                    }
                    o.channel.as_mut().unwrap().approved = true;
                    assert!(o.operation(0).is_none());
                }
            }
        }
    }

    #[test]
    #[ignore = "needs the private registry's two cycles of signed desktop messages"]
    fn both_sales_match_the_reviewed_rows() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let adapter =
            std::path::PathBuf::from(std::env::var_os("WILDBOUND_TEST_ORDER_WALLET").unwrap());
        let source =
            std::path::PathBuf::from(std::env::var_os("WILDBOUND_JOURNAL_SAMPLE").unwrap());
        for cycle in 0..=1 {
            for op in ["list", "cancel", "hold"] {
                let file = source.with_file_name(format!("{op}-{cycle}.json"));
                let sample: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
                let o: Order = serde_json::from_value(sample["row"].clone()).unwrap();
                let msg = sample["message"].as_str().unwrap();
                let a: Value = serde_json::from_str(msg.split_once('\n').unwrap().1).unwrap();
                let t = &a["offer"];
                let ticket = Ticket {
                    request: B64.encode([0; 32]),
                    id: t["id"].as_str().unwrap().parse().unwrap(),
                    expires: t["expires"].as_i64().unwrap(),
                    until: a["until"].as_i64(),
                };
                let time = ticket.until.or(o.held_until).unwrap_or(ticket.expires) - 1000;
                let operation = o.operation(time).unwrap();
                assert!(ticket.valid(&o, operation, time));
                let wallet = sample["input"]["wallet"].as_str().unwrap();
                assert_eq!(o.intent(operation, wallet), sample["input"]);
                let player = if op == "hold" {
                    &a["buyer"]
                } else {
                    &t["seller"]
                };
                let player = player.as_str().unwrap().parse().unwrap();
                let check = |s: &str| checked_message(s, &ticket, &o, operation, wallet, player);
                assert_eq!(check(msg).as_deref(), sample["digest"].as_str());
                let mut altered = o.clone();
                if let Some(work) = &mut altered.work {
                    work[0].push('0');
                    assert!(
                        checked_message(msg, &ticket, &altered, operation, wallet, player)
                            .is_none()
                    );
                }
                let index = if op == "hold" { 1 - cycle } else { cycle };
                let sign = |input| {
                    runtime.block_on(invoke(
                        adapter.clone(),
                        Some(index.to_string().into()),
                        input,
                        false,
                    ))
                };
                assert_eq!(sign(json!({})).unwrap()["wallet"], wallet);
                assert_eq!(
                    sign(json!({"message":msg})).unwrap()["signature"],
                    sample["signature"]
                );
                assert!(
                    sign(json!({"message":"wildbound.dev.spore.v1\n{\"op\":\"fund\"}"})).is_none()
                );
                for (key, v) in [
                    ("asset", json!(Uuid::new_v4())),
                    ("price", json!("1")),
                    ("expires", json!(999)),
                ] {
                    let mut other = a.clone();
                    other["offer"][key] = v;
                    assert!(check(&format!("wildbound.dev.spore.v1\n{other}")).is_none());
                }
                assert!(check(&msg.replace(&format!("\"{op}\""), "\"fund\"")).is_none());
            }
        }
    }
}
