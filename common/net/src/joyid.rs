//! Wildbound authentication is independent of any game server's advertised
//! auth URL. Only the operator-configured HTTPS issuer receives the session.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use common::uuid::Uuid;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scope {
    pub server: Uuid,
    pub campaign: String,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket(pub [u8; 32]);

impl std::fmt::Debug for Ticket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ticket([private])")
    }
}
pub struct Service {
    pub origin: String,
    http: reqwest::Client,
}
impl Service {
    pub fn configured() -> Option<Self> {
        let origin = std::env::var("WILDBOUND_SIGNIN_ORIGIN").ok()?;
        let url = Url::parse(&origin).ok()?;
        if url.scheme() != "https" || url.origin().ascii_serialization() != origin {
            return None;
        }
        let http = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .ok()?;
        Some(Self { origin, http })
    }

    pub async fn call(
        &self,
        path: &str,
        input: &impl Serialize,
        bearer: Option<&str>,
    ) -> Option<Value> {
        let mut req = self
            .http
            .post(format!("{}/v1/{path}", self.origin))
            .json(input);
        if let Some(key) = bearer {
            req = req.bearer_auth(key);
        }
        let result = req.send().await.ok()?.error_for_status().ok()?;
        if !matches!(result.content_length(), Some(1..=16384)) {
            return None;
        }
        result.json().await.ok()
    }

    pub async fn admit(&self, scope: &Scope, ticket: Ticket) -> Option<(String, Uuid)> {
        self.admit_in(scope, ticket, None).await
    }

    pub async fn admit_in(
        &self,
        scope: &Scope,
        ticket: Ticket,
        generation: Option<i64>,
    ) -> Option<(String, Uuid)> {
        let answer = self
            .call("admit", scope, Some(&URL_SAFE_NO_PAD.encode(ticket.0)))
            .await?;
        if let Some(expected) = generation {
            if answer["generation"].as_str()?.parse::<i64>().ok()? != expected {
                return None;
            }
        } else if !answer["generation"].is_null() {
            return None;
        }
        let id = answer["player"].as_str()?.parse::<Uuid>().ok()?;
        if id.is_nil() {
            return None;
        }
        Some((answer["name"].as_str()?.to_string(), id))
    }
}
