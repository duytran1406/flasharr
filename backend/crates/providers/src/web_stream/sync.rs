//! Remote manifests select only a mapper name. Never import URLs, headers, keys or code.
use super::{
    engine::fetch_json,
    schema::{Settings, public_url, validate_preset},
};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const MAX_TTL: u64 = 3600;
#[derive(Default)]
pub struct PresetCache {
    state: Mutex<Option<(Instant, String)>>,
}
impl PresetCache {
    pub async fn current(&self, config: &Settings) -> String {
        let Some(raw) = &config.remote_manifest_url else {
            return config.preset.clone();
        };
        let mut state = self.state.lock().await;
        if let Some((expires, preset)) = &*state {
            if Instant::now() < *expires {
                return preset.clone();
            }
        }
        let value = match public_url(raw) {
            Ok(url) => fetch_json(&url, None, config.timeout_ms).await.ok(),
            Err(_) => None,
        };
        let (preset, ttl) = selection(value.as_ref(), &config.preset);
        *state = Some((Instant::now() + Duration::from_secs(ttl), preset.clone()));
        preset
    }
}
fn selection(body: Option<&serde_json::Value>, fallback: &str) -> (String, u64) {
    let Some(body) = body else {
        return (fallback.into(), 60);
    };
    // Reject secret-bearing/endpoint-changing manifests instead of silently trusting fields.
    let valid = body.as_object().is_some_and(|object| {
        object
            .keys()
            .all(|k| matches!(k.as_str(), "preset" | "ttl_seconds"))
    });
    let preset = body.get("preset").and_then(serde_json::Value::as_str);
    match preset {
        Some(preset) if valid && validate_preset(preset).is_ok() => {
            let ttl = body
                .get("ttl_seconds")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(300)
                .clamp(30, MAX_TTL);
            (preset.into(), ttl)
        }
        _ => (fallback.into(), 60),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn safe_ttl_and_fallback() {
        assert_eq!(selection(None, "generic"), ("generic".into(), 60));
        assert_eq!(
            selection(
                Some(&serde_json::json!({"preset":"safe", "ttl_seconds":99999})),
                "generic"
            ),
            ("safe".into(), MAX_TTL)
        );
        assert_eq!(
            selection(
                Some(&serde_json::json!({"preset":"safe", "headers":{"Authorization":"secret"}})),
                "generic"
            ),
            ("generic".into(), 60)
        );
    }
}
