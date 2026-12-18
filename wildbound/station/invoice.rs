//! Development-only probe compiled as an example in the pinned SDK archive.
//! The Hub and this reader know no channel signing secrets.
use anyhow::{Context, Result, ensure};
use morph_sdk::{
    HubClient,
    api::{
        AssetRequest, AssetView, CreateInvoiceRequest, DecodeInvoiceRequest, HubView, InvoiceView,
        OpenChannelRequest, SettleInvoiceRequest,
    },
    packages::events::{EventCursor, EventPageRequest, EvidenceLevel, Kind},
};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Endpoint {
    url: String,
    token: String,
    pubkey: String,
}

impl Endpoint {
    fn connect(&self) -> Result<HubClient> {
        let port = self
            .url
            .strip_prefix("http://127.0.0.1:")
            .context("local Hub required")?;
        ensure!(port.parse::<u16>()? > 0);
        Ok(HubClient::new(&self.url)?.with_token(self.token.clone())?)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Order {
    receiver: Endpoint,
    wallet: Endpoint,
    channel: String,
    context: String,
    capacity: u64,
    opening: u64,
    after: Option<EventCursor>,
    amount: u64,
    description: String,
}

impl Order {
    fn check(&self, i: &InvoiceView) -> Result<()> {
        ensure!(i.network == "devnet" && matches!(i.asset, AssetView::Ckb));
        ensure!(i.channel_id.as_ref() == Some(&self.channel));
        ensure!(i.amount == self.amount.to_string() && i.description == self.description);
        ensure!(i.payee_pubkey.as_ref() == Some(&self.receiver.pubkey));
        ensure!(i.expires_at_unix.checked_sub(i.created_at_unix) == Some(180));
        Ok(())
    }

    fn invoice<'a>(&self, state: &'a HubView) -> Result<&'a InvoiceView> {
        let mut matches = state
            .invoices
            .iter()
            .filter(|i| i.description == self.description);
        let invoice = matches.next().context("missing invoice")?;
        ensure!(matches.next().is_none(), "ambiguous invoice");
        self.check(invoice)?;
        Ok(invoice)
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let order: Order = serde_json::from_reader(std::io::stdin().lock())?;
    let receiver = order.receiver.connect()?;
    let wallet = order.wallet.connect()?;
    for (client, identity) in [(&receiver, &order.receiver), (&wallet, &order.wallet)] {
        // The first observation starts a store probe. Wait for its verified result.
        let mut ready = client.readiness().await?;
        for _ in 0..35 {
            if ready.ready {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            ready = client.readiness().await?;
        }
        ensure!(ready.ready && ready.consistent(), "Hub is not ready");
        let view = client.state().await?;
        ensure!(view.network == "devnet" && view.pubkey == identity.pubkey);
        ensure!(view.security.auth_required && !view.model.chain_actions_enabled);
    }
    let mut before = receiver.state().await?;
    ensure!(order.amount > 0 && order.opening > 0 && order.amount <= order.capacity);
    if !before
        .channels
        .iter()
        .any(|c| c.channel_id == order.channel)
    {
        before = receiver
            .clone()
            .with_expected_revision(before.revision)?
            .open_channel(&OpenChannelRequest {
                channel_id: order.channel.clone(),
                funding_context_id: order.context.clone(),
                counterparty_pubkey: order.wallet.pubkey.clone(),
                counterparty_alias: None,
                local: order.opening.to_string(),
                remote: order.capacity.to_string(),
                pending: None,
                sponsor_budget: 0,
                asset: Some(AssetRequest::Ckb {}),
            })
            .await?;
    }
    let channel = before
        .channels
        .iter()
        .find(|c| c.channel_id == order.channel)
        .context("missing receiving channel")?;
    ensure!(
        channel.funding_context_id == order.context
            && channel.counterparty_pubkey == order.wallet.pubkey
            && channel.phase == "active"
    );
    ensure!(
        channel.balances.len() == 1
            && matches!(channel.balances[0].asset, AssetView::Ckb)
            && channel.balances[0].pending == "0"
            && channel.balances[0].remote == order.capacity.to_string()
            && channel.balances[0].local == order.opening.to_string()
    );
    ensure!(
        !before
            .invoices
            .iter()
            .any(|i| i.description == order.description)
    );

    let mut nonce = [0u8; 32];
    getrandom::fill(&mut nonce).map_err(|_| anyhow::anyhow!("fixture randomness unavailable"))?;
    let preimage = format!("0x{}", hex::encode(nonce));
    let request = CreateInvoiceRequest {
        description: order.description.clone(),
        amount: order.amount.to_string(),
        payment_hash: None,
        payment_preimage: Some(preimage.clone()),
        expiry_secs: 180,
        channel_id: Some(order.channel.clone()),
        asset: Some(AssetRequest::Ckb {}),
    };
    let create = receiver.clone().with_expected_revision(before.revision)?;
    let quote = create.create_invoice(&request).await?;
    let invoice = order.invoice(&quote)?;
    let id = &invoice.invoice_id;
    // A lost response repeats the original context, never a fresh mutation.
    let retry = create.create_invoice(&request).await?;
    ensure!(order.invoice(&retry)?.invoice_id == *id && retry.revision == quote.revision);
    let decoded = wallet
        .clone()
        .with_expected_revision(wallet.state().await?.revision)?
        .decode_invoice(&DecodeInvoiceRequest {
            encoded_invoice: invoice.encoded_invoice.clone(),
        })
        .await?;
    let reviewed = order.invoice(&decoded)?;
    ensure!(reviewed.invoice_id == *id && reviewed.payment_hash == invoice.payment_hash);
    let taken = receiver
        .clone()
        .with_expected_revision(quote.revision)?
        .receive_invoice(id)
        .await?;
    receiver
        .clone()
        .with_expected_revision(taken.revision)?
        .settle_invoice(id, &SettleInvoiceRequest {
            payment_preimage: preimage,
        })
        .await?;
    let after = receiver.state().await?;
    let local = order.invoice(&after)?;
    ensure!(
        local.status == "paid"
            && local.invoice_id == *id
            && local.provenance.chain_status == "not_chain_verified"
    );
    ensure!(serde_json::to_value(&after.channels)? == serde_json::to_value(&before.channels)?);
    ensure!(
        after.multi_asset_package_count == 0,
        "expected isolated Hub"
    );

    let mut cursor = order.after.clone();
    let mut record = None;
    loop {
        let page = receiver
            .event_log(&EventPageRequest {
                after: cursor,
                limit: 2,
            })
            .await?;
        for e in page.events {
            if e.kind == Kind::InvoiceSettled && e.subject_id.as_deref() == id.strip_prefix("0x") {
                ensure!(e.funding_context_id.is_none() && e.evidence_digest.is_none());
                ensure!(
                    e.payment_hash.as_deref() == invoice.payment_hash.strip_prefix("0x")
                        && e.evidence_level == EvidenceLevel::LocalRecord
                );
                ensure!(record.replace(e.event_id).is_none(), "duplicate event");
            }
        }
        cursor = Some(page.next);
        if !page.has_more {
            break;
        }
    }
    let resumed = order
        .receiver
        .connect()?
        .event_log(&EventPageRequest {
            after: cursor.clone(),
            limit: 2,
        })
        .await?;
    ensure!(resumed.events.is_empty());
    println!(
        "{}",
        json!({"invoice":id,"payment_hash":local.payment_hash,"event":record.context("missing local record")?,
       "cursor":cursor,"status":local.status,"channel_changed":false,"credit_verified":false})
    );
    Ok(())
}
