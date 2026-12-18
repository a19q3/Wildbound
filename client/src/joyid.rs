//! Native desktop handoff. Session material only lives in this process.
//! A connection carries one ticket scoped to the selected world and instance.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use common::uuid::Uuid;
use common_net::joyid::{Scope, Service, Ticket};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::Mutex,
    time::timeout,
};
use url::Url;

pub mod freeport;

static SESSION: Mutex<Option<Session>> = Mutex::const_new(None);

struct Session {
    issuer: String,
    bearer: String,
    profile: Profile,
    selected: Option<Scope>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NameStatus {
    Unnamed,
    Saving,
    Retry,
    Saved,
    Named,
}

#[derive(Clone)]
pub struct Profile {
    pub player: Uuid,
    pub name: String,
    pub status: NameStatus,
}

/// The renderer only sees display data and never waits for an HTTPS request.
pub fn profile() -> Option<Profile> { Some(SESSION.try_lock().ok()?.as_ref()?.profile.clone()) }

/// Only the owner can name a keeper. Keep a failed or ambiguous reply
/// recoverable, including a disconnect immediately after committing a name.
pub async fn choose_name(player: Uuid, name: String) {
    let Some(service) = Service::configured() else {
        return;
    };
    let bearer = {
        let mut session = SESSION.lock().await;
        let Some(active) = session.as_mut() else {
            return;
        };
        if active.issuer != service.origin
            || active.profile.player != player
            || !matches!(
                active.profile.status,
                NameStatus::Unnamed | NameStatus::Retry
            )
        {
            return;
        }
        active.profile.status = NameStatus::Saving;
        active.bearer.clone()
    };
    let mut reply = service
        .call("name", &json!({"name":name}), Some(&bearer))
        .await;
    if reply.is_none() {
        reply = service.call("profile", &json!({}), Some(&bearer)).await;
    }
    let mut session = SESSION.lock().await;
    let Some(active) = session.as_mut().filter(|s| s.bearer == bearer) else {
        return;
    };
    if let Some(row) = reply
        && row["player"].as_str().and_then(|s| s.parse().ok()) == Some(player)
        && row["unnamed"] == false
        && let Some(display) = row["name"].as_str()
    {
        active.profile.name = display.to_owned();
        active.profile.status = NameStatus::Saved;
    } else {
        active.profile.status = NameStatus::Retry;
    }
}

fn random() -> Option<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).ok()?;
    Some(B64.encode(bytes))
}

fn callback_code(line: &str, callback: &str, state: &str) -> Option<String> {
    let path = line.strip_prefix("GET ")?.strip_suffix(" HTTP/1.1")?;
    let (resource, query) = path.split_once('?')?;
    if resource != "/joyid/callback" {
        return None;
    }
    let url = Url::parse(&format!("{callback}?{query}")).ok()?;
    let mut code = None;
    let mut matched = false;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "state" if !matched && value == state => matched = true,
            "code"
                if code.is_none()
                    && value.len() == 43
                    && B64.decode(value.as_bytes()).ok()?.len() == 32 =>
            {
                code = Some(value.into_owned())
            },
            _ => return None,
        }
    }
    if matched { code } else { None }
}

async fn browser(service: &Service) -> Option<Session> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.ok()?;
    let host = listener.local_addr().ok()?.to_string();
    let callback = format!("http://{host}/joyid/callback");
    let state = random()?;
    let verifier = random()?;
    let pkce = B64.encode(Sha256::digest(verifier.as_bytes()));
    let start_request = common_base::startup::phase("joyid_start");
    let answer = service
        .call(
            "start",
            &json!({"callback":callback,"state":state,"pkce":pkce}),
            None,
        )
        .await?;
    drop(start_request);
    let mut url = Url::parse(&format!("{}/signin", service.origin)).ok()?;
    url.query_pairs_mut()
        .append_pair("request", answer["request"].as_str()?);
    open::that_detached(url.as_str()).ok()?;
    let browser_wait = common_base::startup::phase("browser_wait");
    let code = loop {
        let (mut socket, peer) = listener.accept().await.ok()?;
        if !peer.ip().is_loopback() {
            continue;
        }
        let request = timeout(Duration::from_secs(2), async {
            let mut buf = [0; 4096];
            for n in 0..buf.len() {
                buf[n] = socket.read_u8().await.ok()?;
                if buf[..=n].ends_with(b"\r\n\r\n") {
                    let mut lines = std::str::from_utf8(&buf[..=n]).ok()?.lines();
                    let first = lines.next()?;
                    if !lines.any(|l| l.eq_ignore_ascii_case(&format!("Host: {host}"))) {
                        return None;
                    }
                    return callback_code(first, &callback, &state);
                }
            }
            None
        })
        .await;
        if let Ok(Some(code)) = request {
            let _=socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\nReturn to Wildbound.").await;
            break code;
        }
    };
    drop(browser_wait);
    drop(listener);
    let exchange = common_base::startup::phase("joyid_exchange");
    let result = service
        .call(
            "exchange",
            &json!({"callback":callback,"code":code,"verifier":verifier}),
            None,
        )
        .await?;
    drop(exchange);
    Some(Session {
        issuer: service.origin.clone(),
        selected: None,
        bearer: result["session"].as_str()?.to_owned(),
        profile: Profile {
            player: result["player"].as_str()?.parse().ok()?,
            name: result["name"].as_str()?.to_owned(),
            status: if result["unnamed"].as_bool()? {
                NameStatus::Unnamed
            } else {
                NameStatus::Named
            },
        },
    })
}

/// Resolve a bound public name. Do not hand search credentials to the game
/// server.
pub(crate) async fn search(actor: Uuid, name: String) -> Option<(Uuid, String)> {
    let service = Service::configured()?;
    let bearer = {
        let session = SESSION.lock().await;
        let active = session.as_ref()?;
        if active.issuer != service.origin || active.profile.player != actor {
            return None;
        }
        active.bearer.clone()
    };
    let row = service
        .call("search", &json!({"name": name}), Some(&bearer))
        .await?;
    let session = SESSION.lock().await;
    if session.as_ref()?.bearer != bearer || row["unnamed"] != false {
        return None;
    }
    let id = row["player"].as_str()?.parse::<Uuid>().ok()?;
    let display = row["name"].as_str()?;
    if id == actor
        || id.is_nil()
        || display.is_empty()
        || common::comp::Player::alias_validate(display).is_err()
    {
        return None;
    }
    Some((id, display.to_owned()))
}

pub async fn home_command(args: &[String]) -> Option<serde_json::Value> {
    let (operation, input) = match args {
        [] => ("home", json!({})),
        [cmd, rest @ ..] if cmd == "stable" && rest.len() <= 1 => {
            ("stable", json!({"after":rest.first()}))
        },
        [cmd, order] if cmd == "archive" => {
            ("channelarchive", json!({"id":order.parse::<Uuid>().ok()?}))
        },
        [cmd, ticket] if cmd == "cancel" => {
            ("cancel", json!({"ticket":ticket.parse::<Uuid>().ok()?}))
        },
        [cmd, asset, expected, to, rest @ ..] if cmd == "move" && rest.len() <= 1 => {
            let ticket = match rest.first() {
                Some(id) => id.parse::<Uuid>().ok()?,
                None => Uuid::new_v4(),
            };
            let destination = (to != "stable").then_some(to);
            ("move", json!({"asset":asset.parse::<Uuid>().ok()?, "ticket":ticket,
                "expected":expected, "destination":destination}))
        },
        [wake, id] if wake == "wake" => ("wake", json!({"campaign":id})),
        [role, id, actor] if matches!(role.as_str(), "resident" | "visitor" | "remove") => {
            let player = actor.parse::<Uuid>().ok()?;
            (
                "member",
                json!({"campaign":id, "player":player, "role":role}),
            )
        },
        _ => return None,
    };
    let service = Service::configured()?;
    let session = timeout(Duration::from_secs(220), browser(&service))
        .await
        .ok()??;
    let result = service.call(operation, &input, Some(&session.bearer)).await;
    service
        .call("revoke", &json!({}), Some(&session.bearer))
        .await?;
    result
}

pub async fn account() -> Option<(Uuid, String)> {
    let service = Service::configured()?;
    let session = timeout(Duration::from_secs(220), browser(&service))
        .await
        .ok()??;
    service
        .call("revoke", &json!({}), Some(&session.bearer))
        .await?;
    Some((session.profile.player, session.profile.name))
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct World {
    pub campaign: String,
    pub title: String,
}

pub async fn directory() -> Option<Vec<World>> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let service = Service::configured()?;
    let mut session = SESSION.lock().await;
    if session.as_ref().is_none_or(|s| s.issuer != service.origin) {
        *session = Some(timeout(Duration::from_secs(220), browser(&service)).await.ok()??);
    }
    let active = session.as_mut()?;
    active.selected = None;
    let Some(reply) = service.call("worlds", &json!({}), Some(&active.bearer)).await else {
        *session = None;
        return None;
    };
    serde_json::from_value(reply["worlds"].clone()).ok()
}

/// A cold world may still be starting. The issuer serialises calls against
/// the same lease. Never connect to an endpoint from a pending generation.
pub async fn enter_world(campaign: String) -> Option<String> {
    let service = Service::configured()?;
    let mut session = SESSION.lock().await;
    let active = session.as_mut().filter(|s| s.issuer == service.origin)?;
    for _ in 0..90 {
        let v = service.call("enter", &json!({"campaign":campaign}), Some(&active.bearer)).await?;
        if v["campaign"] != campaign { return None; }
        match v["phase"].as_str()? {
            "ready" | "active" | "grace" => {
                let endpoint = v["endpoint"].as_str()?.to_owned();
                active.selected = Some(serde_json::from_value(v).ok()?);
                return Some(endpoint);
            },
            "pending" | "starting" | "draining" => tokio::time::sleep(Duration::from_secs(1)).await,
            _ => return None,
        }
    }
    None
}

/// Sign in before selecting a save. Only the game server consumes this
/// startup ticket. A second ticket is minted for its actual MPSC endpoint.
pub async fn prepare_solo(server: Uuid) -> Option<(String, Ticket)> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    issue(Destination::OpenSave(server)).await
}

pub(crate) async fn ticket(scope: &Scope) -> Option<Ticket> {
    issue(Destination::Join(scope))
        .await
        .map(|(_, ticket)| ticket)
}

enum Destination<'a> {
    OpenSave(Uuid),
    Join(&'a Scope),
}

async fn issue(destination: Destination<'_>) -> Option<(String, Ticket)> {
    use common_net::msg::orun::{is_solo, solo_campaign};

    let _sign_in = common_base::startup::phase("joyid");

    let service = Service::configured()?;
    let mut session = SESSION.lock().await;
    if session.as_ref().is_none_or(|s| s.issuer != service.origin) {
        // A running solo server has already chosen its owner. Never switch
        // identities or trigger another browser prompt halfway through boot.
        if matches!(destination, Destination::Join(s) if is_solo(&s.campaign)) {
            return None;
        }
        *session = Some(
            timeout(Duration::from_secs(220), browser(&service))
                .await
                .ok()??,
        );
    }
    let active = session.as_ref()?;
    let owner = active.profile.player;
    let scope = match destination {
        Destination::OpenSave(server) => Scope {
            server,
            campaign: solo_campaign(owner),
        },
        Destination::Join(s) if active.selected.as_ref().is_some_and(|selected|
            s.server != selected.server || s.campaign != selected.campaign) => return None,
        Destination::Join(s) if is_solo(&s.campaign) && s.campaign != solo_campaign(owner) => {
            return None;
        },
        Destination::Join(s) => s.clone(),
    };
    let ticket = common_base::startup::phase("joyid_ticket");
    let answer = service.call("ticket", &scope, Some(&active.bearer)).await;
    drop(ticket);
    if answer.is_none() {
        *session = None;
    }
    let bytes = B64
        .decode(answer?["ticket"].as_str()?)
        .ok()?
        .try_into()
        .ok()?;
    Some((scope.campaign, Ticket(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requires_exact_loopback_path_state_and_code() {
        let callback = "http://127.0.0.1:48192/joyid/callback";
        let code = random().unwrap();
        let state = random().unwrap();
        let path = format!("/joyid/callback?code={code}&state={state}");
        let read = |p: &str| callback_code(&format!("GET {p} HTTP/1.1"), callback, &state);
        assert_eq!(read(&path), Some(code));
        assert!(read(&path.replace("/joyid/", "/other/")).is_none());
        assert!(read(&path.replace(&state, "invalid")).is_none());
        assert!(read(&format!("{path}&state={state}")).is_none());
    }
}
