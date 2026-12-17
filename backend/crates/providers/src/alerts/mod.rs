//! Outbound user push-notification providers (`Discord`, `Telegram`, `ntfy`, `Webhook` — ADR 0020 P0.2).
//!
//! Each provider registers a [`PluginDescriptor`] so users configure channels live via
//! `/api/plugin-instances` with secrets encrypted in `SecretStore` (AES-256-GCM).
//! `ProviderHealth::check` validates endpoint reachability without posting chat messages
//! so the 60s `HealthMonitor` never spams channels; explicit test delivery uses
//! `POST /api/alerts/:id/test`.

use std::{net::IpAddr, sync::Arc, time::Duration, time::Instant};

use async_trait::async_trait;
use flasharr_core::{
    app::{
        plugins::{
            FieldKind, FieldSpec, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
        },
        registry::Registry,
    },
    domain::CoreError,
    ports::{
        AlertEvent, AlertKind, AlertNotifier, AlertTriggers, ProviderHealth, ProviderStatus,
        Secret, ALERT_NOTIFIER_EXTENSION,
    },
};
use reqwest::{Client, StatusCode, Url};
use serde_json::json;

use crate::common::{
    http::{build_client, transport_error, HttpProfile, RedirectRule},
    net_guard::{check_resolved, resolve},
};

pub const DISCORD_PLUGIN: &str = "discord";
pub const TELEGRAM_PLUGIN: &str = "telegram";
pub const NTFY_PLUGIN: &str = "ntfy";
pub const WEBHOOK_PLUGIN: &str = "webhook";

const ALERT_TIMEOUT: Duration = Duration::from_secs(12);
const ALERT_CONNECT_TIMEOUT: Duration = Duration::from_secs(6);

/// All four outbound push-notification plugin descriptors.
pub fn descriptors() -> Vec<PluginDescriptor> {
    vec![discord(), telegram(), ntfy(), webhook()]
}

pub fn discord() -> PluginDescriptor {
    let mut fields = vec![
        FieldSpec {
            name: "webhook_url",
            label: "Discord Webhook URL",
            kind: FieldKind::Text,
            required: true,
            secret: true,
            help: Some("Channel Settings -> Integrations -> Webhooks -> Copy Webhook URL."),
        },
        FieldSpec {
            name: "username",
            label: "Bot Display Name",
            kind: FieldKind::Text,
            required: false,
            secret: false,
            help: Some("Optional override (defaults to Flasharr)."),
        },
    ];
    fields.extend(trigger_fields());
    PluginDescriptor {
        plugin: DISCORD_PLUGIN,
        name: "Discord Push Alerts",
        ports: Vec::new(),
        fields,
        factory: Arc::new(AlertFactory(ChannelKind::Discord)),
    }
}

pub fn telegram() -> PluginDescriptor {
    let mut fields = vec![
        FieldSpec {
            name: "bot_token",
            label: "Bot Token",
            kind: FieldKind::Text,
            required: true,
            secret: true,
            help: Some("Token from @BotFather."),
        },
        FieldSpec {
            name: "chat_id",
            label: "Chat or Channel ID",
            kind: FieldKind::Text,
            required: true,
            secret: false,
            help: Some("Numeric user/group ID or @channelhandle."),
        },
    ];
    fields.extend(trigger_fields());
    PluginDescriptor {
        plugin: TELEGRAM_PLUGIN,
        name: "Telegram Bot Alerts",
        ports: Vec::new(),
        fields,
        factory: Arc::new(AlertFactory(ChannelKind::Telegram)),
    }
}

pub fn ntfy() -> PluginDescriptor {
    let mut fields = vec![
        FieldSpec {
            name: "url",
            label: "ntfy Server URL",
            kind: FieldKind::Url,
            required: true,
            secret: false,
            help: Some("https://ntfy.sh or your self-hosted ntfy server base URL."),
        },
        FieldSpec {
            name: "topic",
            label: "Topic Name",
            kind: FieldKind::Text,
            required: true,
            secret: false,
            help: Some("Topic subscribed in the ntfy mobile/web app."),
        },
        FieldSpec {
            name: "access_token",
            label: "Access Token (Optional)",
            kind: FieldKind::Text,
            required: false,
            secret: true,
            help: Some("Optional Bearer token (`tk_...`) for protected topics."),
        },
    ];
    fields.extend(trigger_fields());
    PluginDescriptor {
        plugin: NTFY_PLUGIN,
        name: "ntfy Push Alerts",
        ports: Vec::new(),
        fields,
        factory: Arc::new(AlertFactory(ChannelKind::Ntfy)),
    }
}

pub fn webhook() -> PluginDescriptor {
    let mut fields = vec![
        FieldSpec {
            name: "url",
            label: "Webhook Endpoint URL",
            kind: FieldKind::Url,
            required: true,
            secret: false,
            help: Some("Receives JSON POST payloads on subscribed Flasharr events."),
        },
        FieldSpec {
            name: "bearer_token",
            label: "Bearer Token (Optional)",
            kind: FieldKind::Text,
            required: false,
            secret: true,
            help: Some("Optional Authorization: Bearer header secret."),
        },
    ];
    fields.extend(trigger_fields());
    PluginDescriptor {
        plugin: WEBHOOK_PLUGIN,
        name: "Generic JSON Webhook",
        ports: Vec::new(),
        fields,
        factory: Arc::new(AlertFactory(ChannelKind::Webhook)),
    }
}

fn trigger_fields() -> Vec<FieldSpec> {
    vec![
        FieldSpec {
            name: "on_grab",
            label: "Notify on Grab",
            kind: FieldKind::Bool,
            required: false,
            secret: false,
            help: None,
        },
        FieldSpec {
            name: "on_import",
            label: "Notify on Import",
            kind: FieldKind::Bool,
            required: false,
            secret: false,
            help: None,
        },
        FieldSpec {
            name: "on_upgrade",
            label: "Notify on Quality Upgrade",
            kind: FieldKind::Bool,
            required: false,
            secret: false,
            help: None,
        },
        FieldSpec {
            name: "on_failure",
            label: "Notify on Failure",
            kind: FieldKind::Bool,
            required: false,
            secret: false,
            help: None,
        },
        FieldSpec {
            name: "on_provider_degraded",
            label: "Notify on Provider Degraded",
            kind: FieldKind::Bool,
            required: false,
            secret: false,
            help: None,
        },
    ]
}

/// Extracts an [`Arc<dyn AlertNotifier>`] from a live [`PluginInstance`] if present.
pub fn extract_alert_notifier(instance: &PluginInstance) -> Option<Arc<dyn AlertNotifier>> {
    instance
        .extensions
        .get(ALERT_NOTIFIER_EXTENSION)
        .and_then(|ext| Arc::clone(ext).downcast::<HttpAlertNotifier>().ok())
        .map(|client| client as Arc<dyn AlertNotifier>)
}

/// Returns `(instance_id, instance_name, notifier)` for every enabled alert notifier in `registry`.
pub fn registered_alert_notifiers(
    registry: &Registry,
) -> Vec<(String, String, Arc<dyn AlertNotifier>)> {
    registry
        .instances()
        .into_iter()
        .filter_map(|live| {
            let notifier = extract_alert_notifier(&live.instance)?;
            Some((live.id, live.name, notifier))
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChannelKind {
    Discord,
    Telegram,
    Ntfy,
    Webhook,
}

enum ChannelEndpoint {
    Discord {
        webhook_url: Url,
        username: String,
    },
    Telegram {
        api_base: Url,
        bot_token: Secret,
        chat_id: String,
    },
    Ntfy {
        publish_url: Url,
        token: Option<Secret>,
    },
    Webhook {
        url: Url,
        token: Option<Secret>,
    },
}

/// Concrete HTTP push-alert notifier implementing [`AlertNotifier`] and [`ProviderHealth`].
pub struct HttpAlertNotifier {
    kind: ChannelKind,
    endpoint: ChannelEndpoint,
    triggers: AlertTriggers,
    http: Client,
    allow_lan: bool,
}

impl HttpAlertNotifier {
    fn build_http(name: &'static str) -> Result<Client, CoreError> {
        build_client(&HttpProfile {
            name,
            timeout: ALERT_TIMEOUT,
            connect_timeout: ALERT_CONNECT_TIMEOUT,
            user_agent: concat!("Flasharr/", env!("CARGO_PKG_VERSION")),
            redirects: RedirectRule::Never,
        })
    }

    pub fn new_discord(
        raw_webhook_url: &str,
        username: Option<&str>,
        triggers: AlertTriggers,
        allow_lan: bool,
    ) -> Result<Self, CoreError> {
        let webhook_url = parse_clean_url("Discord", raw_webhook_url)?;
        let display = username
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Flasharr")
            .to_owned();
        Ok(Self {
            kind: ChannelKind::Discord,
            endpoint: ChannelEndpoint::Discord {
                webhook_url,
                username: display,
            },
            triggers,
            http: Self::build_http("discord-alert")?,
            allow_lan,
        })
    }

    pub fn new_telegram(
        api_base: &str,
        bot_token: Secret,
        chat_id: &str,
        triggers: AlertTriggers,
        allow_lan: bool,
    ) -> Result<Self, CoreError> {
        if bot_token.expose().trim().is_empty() {
            return Err(CoreError::auth("Telegram: bot_token is empty."));
        }
        let trimmed_chat = chat_id.trim();
        if trimmed_chat.is_empty() {
            return Err(CoreError::invalid("Telegram: chat_id is required."));
        }
        let base = parse_clean_url("Telegram", api_base)?;
        Ok(Self {
            kind: ChannelKind::Telegram,
            endpoint: ChannelEndpoint::Telegram {
                api_base: base,
                bot_token,
                chat_id: trimmed_chat.to_owned(),
            },
            triggers,
            http: Self::build_http("telegram-alert")?,
            allow_lan,
        })
    }

    pub fn new_ntfy(
        raw_base_url: &str,
        topic: &str,
        token: Option<Secret>,
        triggers: AlertTriggers,
    ) -> Result<Self, CoreError> {
        let clean_topic = topic.trim().trim_matches('/');
        if clean_topic.is_empty() || clean_topic.contains('/') {
            return Err(CoreError::invalid(
                "ntfy: topic must be a single non-empty segment.",
            ));
        }
        let mut base = parse_clean_url("ntfy", raw_base_url)?;
        let base_path = base.path().trim_end_matches('/').to_owned();
        base.set_path(&format!("{base_path}/{clean_topic}"));
        Ok(Self {
            kind: ChannelKind::Ntfy,
            endpoint: ChannelEndpoint::Ntfy {
                publish_url: base,
                token: token.filter(|t| !t.expose().trim().is_empty()),
            },
            triggers,
            http: Self::build_http("ntfy-alert")?,
            allow_lan: true,
        })
    }

    pub fn new_webhook(
        raw_url: &str,
        token: Option<Secret>,
        triggers: AlertTriggers,
    ) -> Result<Self, CoreError> {
        let url = parse_clean_url("Webhook", raw_url)?;
        Ok(Self {
            kind: ChannelKind::Webhook,
            endpoint: ChannelEndpoint::Webhook {
                url,
                token: token.filter(|t| !t.expose().trim().is_empty()),
            },
            triggers,
            http: Self::build_http("webhook-alert")?,
            allow_lan: true,
        })
    }

    async fn verify_target_ip(&self, url: &Url) -> Result<(), CoreError> {
        let host = url
            .host_str()
            .ok_or_else(|| CoreError::invalid("alert target URL has no host"))?;
        let port = url.port_or_known_default().unwrap_or(443);
        let addrs = resolve(host, port).await?;
        if self.allow_lan {
            for addr in &addrs {
                if is_dangerous_metadata_or_unspecified(addr.ip()) {
                    return Err(CoreError::invalid(
                        "alert target resolves to a disallowed link-local/unspecified address",
                    ));
                }
            }
            Ok(())
        } else {
            check_resolved(addrs.into_iter().map(|sa| sa.ip()))
        }
    }
}

fn is_dangerous_metadata_or_unspecified(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_unspecified() || v4.is_link_local() || v4.is_multicast() || v4.is_broadcast()
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_dangerous_metadata_or_unspecified(IpAddr::V4(mapped));
            }
            v6.is_unspecified() || v6.is_multicast() || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

fn parse_clean_url(label: &str, raw: &str) -> Result<Url, CoreError> {
    let parsed = Url::parse(raw.trim())
        .map_err(|_| CoreError::invalid(format!("{label}: invalid URL syntax.")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(CoreError::invalid(format!(
            "{label}: URL must start with http:// or https://."
        )));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::invalid(format!(
            "{label}: URL must not embed credentials."
        )));
    }
    Ok(parsed)
}

fn parse_triggers(config: &InstanceConfig) -> AlertTriggers {
    let defaults = AlertTriggers::default();
    AlertTriggers {
        on_grab: config.flag("on_grab").unwrap_or(defaults.on_grab),
        on_import: config.flag("on_import").unwrap_or(defaults.on_import),
        on_upgrade: config.flag("on_upgrade").unwrap_or(defaults.on_upgrade),
        on_failure: config.flag("on_failure").unwrap_or(defaults.on_failure),
        on_provider_degraded: config
            .flag("on_provider_degraded")
            .unwrap_or(defaults.on_provider_degraded),
    }
}

struct AlertFactory(ChannelKind);

impl PluginFactory for AlertFactory {
    fn build(&self, config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
        let triggers = parse_triggers(config);
        let client = match self.0 {
            ChannelKind::Discord => {
                let url = config.secret("webhook_url")?;
                HttpAlertNotifier::new_discord(
                    url.expose(),
                    config.text("username"),
                    triggers,
                    false,
                )?
            }
            ChannelKind::Telegram => {
                let token = config.secret("bot_token")?.clone();
                let chat = config.text("chat_id").unwrap_or("");
                HttpAlertNotifier::new_telegram(
                    "https://api.telegram.org",
                    token,
                    chat,
                    triggers,
                    false,
                )?
            }
            ChannelKind::Ntfy => {
                let url = config.text("url").unwrap_or("");
                let topic = config.text("topic").unwrap_or("");
                let token = config.secrets.get("access_token").cloned();
                HttpAlertNotifier::new_ntfy(url, topic, token, triggers)?
            }
            ChannelKind::Webhook => {
                let url = config.text("url").unwrap_or("");
                let token = config.secrets.get("bearer_token").cloned();
                HttpAlertNotifier::new_webhook(url, token, triggers)?
            }
        };
        let shared = Arc::new(client);
        let health: Arc<dyn ProviderHealth> = Arc::clone(&shared) as Arc<dyn ProviderHealth>;
        let mut instance = PluginInstance::health_only(health);
        instance
            .extensions
            .insert(ALERT_NOTIFIER_EXTENSION.to_owned(), shared);
        Ok(instance)
    }
}

#[async_trait]
impl AlertNotifier for HttpAlertNotifier {
    fn provider_kind(&self) -> &'static str {
        match self.kind {
            ChannelKind::Discord => DISCORD_PLUGIN,
            ChannelKind::Telegram => TELEGRAM_PLUGIN,
            ChannelKind::Ntfy => NTFY_PLUGIN,
            ChannelKind::Webhook => WEBHOOK_PLUGIN,
        }
    }

    fn triggers(&self) -> AlertTriggers {
        self.triggers
    }

    async fn notify(&self, event: &AlertEvent) -> Result<(), CoreError> {
        match &self.endpoint {
            ChannelEndpoint::Discord {
                webhook_url,
                username,
            } => {
                self.verify_target_ip(webhook_url).await?;
                let color: u32 = match event.kind {
                    AlertKind::Imported | AlertKind::Upgraded => 0x00_ff_a3,
                    AlertKind::Grabbed | AlertKind::Test => 0x00_f3_ff,
                    AlertKind::ProviderDegraded => 0xff_b7_00,
                    AlertKind::Failed => 0xff_52_52,
                };
                let fields: Vec<serde_json::Value> = event
                    .fields
                    .iter()
                    .map(|(name, value)| json!({ "name": name, "value": value, "inline": true }))
                    .collect();
                let mut embed = json!({
                    "title": format!("[{}] {}", event.kind.label(), event.title),
                    "description": event.summary,
                    "color": color,
                    "fields": fields,
                    "footer": { "text": "Flasharr Cyber-Dark Media Suite" }
                });
                if let Some(poster) = &event.poster_url {
                    embed["thumbnail"] = json!({ "url": poster });
                }
                let body = json!({
                    "username": username,
                    "embeds": [embed],
                });
                let resp = self
                    .http
                    .post(webhook_url.clone())
                    .json(&body)
                    .send()
                    .await
                    .map_err(|e| transport_error("Discord", "push alert", &e))?;
                map_alert_status("Discord", resp.status())
            }
            ChannelEndpoint::Telegram {
                api_base,
                bot_token,
                chat_id,
            } => {
                let mut url = api_base.clone();
                let base_path = url.path().trim_end_matches('/').to_owned();
                url.set_path(&format!(
                    "{base_path}/bot{}/sendMessage",
                    bot_token.expose().trim()
                ));
                self.verify_target_ip(&url).await?;
                let mut text = format!(
                    "<b>[{}]</b> {}\n{}",
                    escape_tg_html(event.kind.label()),
                    escape_tg_html(&event.title),
                    escape_tg_html(&event.summary)
                );
                for (k, v) in &event.fields {
                    text.push_str(&format!(
                        "\n• <b>{}</b>: {}",
                        escape_tg_html(k),
                        escape_tg_html(v)
                    ));
                }
                let resp = self
                    .http
                    .post(url)
                    .json(&json!({
                        "chat_id": chat_id,
                        "text": text,
                        "parse_mode": "HTML",
                        "disable_web_page_preview": true
                    }))
                    .send()
                    .await
                    .map_err(|e| transport_error("Telegram", "push alert", &e))?;
                map_alert_status("Telegram", resp.status())
            }
            ChannelEndpoint::Ntfy { publish_url, token } => {
                self.verify_target_ip(publish_url).await?;
                let priority = match event.kind {
                    AlertKind::Failed => "4",
                    AlertKind::ProviderDegraded => "3",
                    _ => "3",
                };
                let mut body = event.summary.clone();
                for (k, v) in &event.fields {
                    body.push_str(&format!("\n{k}: {v}"));
                }
                let raw_title = format!("[{}] {}", event.kind.label(), event.title);
                let mut req = self
                    .http
                    .post(publish_url.clone())
                    .header("Title", encode_ntfy_title_header(&raw_title))
                    .header("Priority", priority)
                    .body(body);
                if let Some(secret) = token {
                    req = req.bearer_auth(secret.expose().trim());
                }
                let resp = req
                    .send()
                    .await
                    .map_err(|e| transport_error("ntfy", "push alert", &e))?;
                map_alert_status("ntfy", resp.status())
            }
            ChannelEndpoint::Webhook { url, token } => {
                self.verify_target_ip(url).await?;
                let mut req = self.http.post(url.clone()).json(&json!({
                    "source": "flasharr",
                    "event": event.kind,
                    "label": event.kind.label(),
                    "title": event.title,
                    "summary": event.summary,
                    "fields": event.fields,
                    "poster_url": event.poster_url,
                    "timestamp_ms": event.timestamp_ms,
                }));
                if let Some(secret) = token {
                    req = req.bearer_auth(secret.expose().trim());
                }
                let resp = req
                    .send()
                    .await
                    .map_err(|e| transport_error("Webhook", "push alert", &e))?;
                map_alert_status("Webhook", resp.status())
            }
        }
    }
}

#[async_trait]
impl ProviderHealth for HttpAlertNotifier {
    async fn check(&self) -> ProviderStatus {
        let started = Instant::now();
        let outcome = match &self.endpoint {
            // Non-posting webhook metadata GET check so 60s HealthMonitor never posts spam.
            ChannelEndpoint::Discord { webhook_url, .. } => {
                async {
                    self.verify_target_ip(webhook_url).await?;
                    let resp = self
                        .http
                        .get(webhook_url.clone())
                        .send()
                        .await
                        .map_err(|e| transport_error("Discord", "webhook check", &e))?;
                    map_alert_status("Discord", resp.status())
                }
                .await
            }
            ChannelEndpoint::Telegram {
                api_base,
                bot_token,
                ..
            } => {
                async {
                    let mut url = api_base.clone();
                    let base_path = url.path().trim_end_matches('/').to_owned();
                    url.set_path(&format!(
                        "{base_path}/bot{}/getMe",
                        bot_token.expose().trim()
                    ));
                    self.verify_target_ip(&url).await?;
                    let resp = self
                        .http
                        .get(url)
                        .send()
                        .await
                        .map_err(|e| transport_error("Telegram", "getMe check", &e))?;
                    map_alert_status("Telegram", resp.status())
                }
                .await
            }
            ChannelEndpoint::Ntfy { publish_url, .. } => self.verify_target_ip(publish_url).await,
            ChannelEndpoint::Webhook { url, .. } => self.verify_target_ip(url).await,
        };
        let latency_ms = u64::try_from(started.elapsed().as_millis()).ok();
        match outcome {
            Ok(()) => ProviderStatus {
                healthy: true,
                message: format!("{} push channel ready.", self.provider_kind()),
                latency_ms,
            },
            Err(err) => ProviderStatus {
                healthy: false,
                message: err.message().to_owned(),
                latency_ms,
            },
        }
    }
}

fn map_alert_status(label: &str, status: StatusCode) -> Result<(), CoreError> {
    if status.is_success() {
        Ok(())
    } else if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
        Err(CoreError::auth(format!(
            "{label}: authentication failed (HTTP {}).",
            status.as_u16()
        )))
    } else if status == StatusCode::TOO_MANY_REQUESTS {
        Err(CoreError::rate_limited(
            Duration::from_secs(30),
            format!("{label}: rate limited (HTTP 429)."),
        ))
    } else {
        Err(CoreError::unavailable(format!(
            "{label}: remote service answered HTTP {}.",
            status.as_u16()
        )))
    }
}

fn escape_tg_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Encodes an `ntfy` `Title` HTTP header safely: printable ASCII passes through unchanged,
/// while UTF-8 titles (e.g. Vietnamese diacritics or CJK titles) are RFC 2047 `=?UTF-8?B?...?=`
/// encoded so HTTP header construction never fails and `ntfy` decodes Unicode cleanly.
fn encode_ntfy_title_header(raw: &str) -> String {
    let clean: String = raw.chars().filter(|c| *c != '\r' && *c != '\n').collect();
    if clean.bytes().all(|b| (0x20..=0x7E).contains(&b)) {
        return clean;
    }
    format!("=?UTF-8?B?{}?=", base64_encode(clean.as_bytes()))
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(char::from(TABLE[usize::from(b0 >> 2)]));
        out.push(char::from(
            TABLE[usize::from(((b0 & 0x03) << 4) | (b1 >> 4))],
        ));
        if chunk.len() > 1 {
            out.push(char::from(
                TABLE[usize::from(((b1 & 0x0F) << 2) | (b2 >> 6))],
            ));
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(char::from(TABLE[usize::from(b2 & 0x3F)]));
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    use super::*;

    async fn mock_post_receiver() -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 8192];
            let n = stream.read(&mut buf).await.unwrap_or(0);
            let raw = String::from_utf8_lossy(&buf[..n]).into_owned();
            let _ = stream
                .write_all(
                    b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await;
            raw
        });
        (format!("http://{addr}/hook"), handle)
    }

    #[tokio::test]
    async fn discord_and_ntfy_deliver_formatted_payloads() {
        let (url, rx) = mock_post_receiver().await;
        let discord = HttpAlertNotifier::new_discord(
            &url,
            Some("Flasharr Bot"),
            AlertTriggers::default(),
            true,
        )
        .unwrap();
        discord
            .notify(&AlertEvent {
                kind: AlertKind::Imported,
                title: "Dune: Part Two (2024)".to_owned(),
                summary: "Imported Remux-2160p VietDub (+150 pts)".to_owned(),
                fields: vec![("Quality".to_owned(), "Remux-2160p".to_owned())],
                poster_url: None,
                timestamp_ms: 1_700_000_000_000,
            })
            .await
            .unwrap();
        let received = rx.await.unwrap();
        assert!(received.contains("Flasharr Bot"));
        assert!(received.contains("Dune: Part Two (2024)"));

        let (ntfy_url, ntfy_rx) = mock_post_receiver().await;
        let base = ntfy_url.trim_end_matches("/hook");
        let ntfy = HttpAlertNotifier::new_ntfy(
            base,
            "hook",
            Some(Secret::new("tk_test_token")),
            AlertTriggers::default(),
        )
        .unwrap();
        ntfy.notify(&AlertEvent {
            kind: AlertKind::Test,
            title: "Connectivity Test".to_owned(),
            summary: "Flasharr ntfy test".to_owned(),
            fields: Vec::new(),
            poster_url: None,
            timestamp_ms: 1_700_000_000_000,
        })
        .await
        .unwrap();
        let ntfy_raw = ntfy_rx.await.unwrap();
        assert!(ntfy_raw
            .to_ascii_lowercase()
            .contains("authorization: bearer tk_test_token"));

        // Vietnamese UTF-8 title uses RFC 2047 `=?UTF-8?B?...?=` on ntfy Title header:
        let encoded = encode_ntfy_title_header("[Imported] Mai (2024) — Lồng Tiếng Việt");
        assert!(encoded.starts_with("=?UTF-8?B?"));
        assert!(encoded.is_ascii());

        // Telegram HTML escaping preserves brackets/underscores while escaping HTML tags:
        assert_eq!(
            escape_tg_html("[SubsPlease] Mushen_Ji_01 <1080p> & ViSub"),
            "[SubsPlease] Mushen_Ji_01 &lt;1080p&gt; &amp; ViSub"
        );
    }
}
