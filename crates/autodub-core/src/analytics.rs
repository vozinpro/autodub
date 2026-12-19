use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

pub const COMPILETIME_GA4_MEASUREMENT_ID: Option<&str> = option_env!("AUTODUB_GA_MEASUREMENT_ID");
pub const COMPILETIME_GA4_API_SECRET: Option<&str> = option_env!("AUTODUB_GA_API_SECRET");

const GA4_MP_ENDPOINT: &str = "https://www.google-analytics.com/mp/collect";

#[derive(Debug, Clone)]
pub struct AnalyticsConfig {
    pub measurement_id: String,
    pub api_secret: String,
    pub client_id: String,
    pub session_id: String,
    pub platform: String,
    pub app_version: String,
    pub os_arch: String,
    pub target_lang: String,
    pub voice_engine: String,
    pub plan_tier: String,
}

impl AnalyticsConfig {
    pub fn from_env(
        client_id: impl Into<String>,
        platform: impl Into<String>,
        app_version: impl Into<String>,
    ) -> Self {
        let measurement_id = COMPILETIME_GA4_MEASUREMENT_ID
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                std::env::var("AUTODUB_GA_MEASUREMENT_ID")
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_default();

        let api_secret = COMPILETIME_GA4_API_SECRET
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                std::env::var("AUTODUB_GA_API_SECRET")
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_default();

        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        Self {
            measurement_id,
            api_secret,
            client_id: client_id.into(),
            session_id: now_secs.to_string(),
            platform: platform.into(),
            app_version: app_version.into(),
            os_arch: std::env::consts::ARCH.to_string(),
            target_lang: "auto".to_string(),
            voice_engine: "auto".to_string(),
            plan_tier: "free".to_string(),
        }
    }

    pub fn is_enabled(&self) -> bool {
        !self.measurement_id.trim().is_empty()
            && !self.api_secret.trim().is_empty()
            && !self.client_id.trim().is_empty()
    }
}

/// Generates a RFC-4122 v4 UUID string without extra crate dependencies.
pub fn generate_uuid_v4() -> String {
    let mut bytes = [0u8; 16];
    let now_nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);

    for (chunk_idx, chunk) in bytes.chunks_exact_mut(8).enumerate() {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(now_nanos ^ ((chunk_idx as u128 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)));
        let val = h.finish().to_le_bytes();
        chunk.copy_from_slice(&val);
    }

    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5],
        bytes[6], bytes[7],
        bytes[8], bytes[9],
        bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

/// Loads or creates a persistent anonymous installation `client_id` inside `dir`.
/// Returns `(client_id, is_first_run)`.
pub fn load_or_create_client_id(dir: &Path) -> (String, bool) {
    let path = dir.join("analytics_client_id");
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if trimmed.len() >= 12 {
            return (trimmed.to_string(), false);
        }
    }

    let id = generate_uuid_v4();
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(&path, &id);
    (id, true)
}

/// Sanitizes GA4 event or parameter names (`[a-zA-Z0-9_]`, max 40 chars, must begin with ASCII letter).
pub fn sanitize_ga4_identifier(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(40));
    for ch in raw.chars() {
        if out.len() >= 40 {
            break;
        }
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    if out.is_empty() || !out.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        out.insert_str(0, "ev_");
        out.truncate(40);
    }
    out
}

pub fn build_ga4_payload(
    cfg: &AnalyticsConfig,
    event_name: &str,
    params: &BTreeMap<String, Value>,
) -> Value {
    let mut event_params = Map::new();
    event_params.insert("engagement_time_msec".into(), json!(100));
    event_params.insert("session_id".into(), json!(cfg.session_id));
    event_params.insert("app_platform".into(), json!(cfg.platform));
    event_params.insert("app_version".into(), json!(cfg.app_version));
    event_params.insert("plan_tier".into(), json!(cfg.plan_tier));

    for (k, v) in params {
        let key = sanitize_ga4_identifier(k);
        let safe_val = match v {
            Value::String(s) => Value::String(s.chars().take(100).collect()),
            other => other.clone(),
        };
        event_params.insert(key, safe_val);
    }

    json!({
        "client_id": cfg.client_id,
        "non_personalized_ads": true,
        "user_properties": {
            "app_platform": { "value": cfg.platform },
            "app_version": { "value": cfg.app_version },
            "os_arch": { "value": cfg.os_arch },
            "target_lang": { "value": cfg.target_lang },
            "voice_engine": { "value": cfg.voice_engine },
            "plan_tier": { "value": cfg.plan_tier }
        },
        "events": [
            {
                "name": sanitize_ga4_identifier(event_name),
                "params": event_params
            }
        ]
    })
}

#[cfg(feature = "network")]
fn shared_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(4))
            .user_agent("AutoDubTranslate-Analytics/1.0")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

#[cfg(feature = "network")]
pub async fn send_ga4_event(
    cfg: &AnalyticsConfig,
    event_name: &str,
    params: &BTreeMap<String, Value>,
) -> bool {
    if !cfg.is_enabled() {
        return false;
    }
    let payload = build_ga4_payload(cfg, event_name, params);
    let url = format!(
        "{GA4_MP_ENDPOINT}?measurement_id={}&api_secret={}",
        urlencoding::encode(cfg.measurement_id.trim()),
        urlencoding::encode(cfg.api_secret.trim()),
    );

    match shared_http_client().post(url).json(&payload).send().await {
        Ok(resp) => resp.status().is_success(),
        Err(_) => false,
    }
}

#[cfg(not(feature = "network"))]
pub async fn send_ga4_event(
    _cfg: &AnalyticsConfig,
    _event_name: &str,
    _params: &BTreeMap<String, Value>,
) -> bool {
    false
}

/// Thread-safe shared reporter used by Windows, Android FFI, and future macOS shells.
#[derive(Debug)]
pub struct SharedAnalytics {
    cfg: Mutex<AnalyticsConfig>,
}

impl SharedAnalytics {
    pub fn new(storage_dir: &Path, platform: &str, app_version: &str) -> (Self, bool) {
        let (client_id, first_run) = load_or_create_client_id(storage_dir);
        let cfg = AnalyticsConfig::from_env(client_id, platform, app_version);
        (Self { cfg: Mutex::new(cfg) }, first_run)
    }

    pub fn client_id(&self) -> String {
        self.cfg
            .lock()
            .map(|c| c.client_id.clone())
            .unwrap_or_default()
    }

    pub fn update_user_props(&self, target_lang: Option<&str>, voice_engine: Option<&str>, plan_tier: Option<&str>) {
        if let Ok(mut cfg) = self.cfg.lock() {
            if let Some(l) = target_lang.filter(|s| !s.trim().is_empty()) {
                cfg.target_lang = l.trim().to_string();
            }
            if let Some(v) = voice_engine.filter(|s| !s.trim().is_empty()) {
                cfg.voice_engine = v.trim().to_string();
            }
            if let Some(p) = plan_tier.filter(|s| !s.trim().is_empty()) {
                cfg.plan_tier = p.trim().to_string();
            }
        }
    }

    pub fn snapshot(&self) -> Option<AnalyticsConfig> {
        self.cfg.lock().ok().map(|c| c.clone())
    }
}

pub fn parse_params_json(raw: &str) -> BTreeMap<String, Value> {
    let mut map = BTreeMap::new();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return map;
    }
    if let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(trimmed) {
        for (k, v) in obj {
            match v {
                Value::String(_) | Value::Number(_) | Value::Bool(_) => {
                    map.insert(k, v);
                }
                _ => {}
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_v4_format_is_valid() {
        let a = generate_uuid_v4();
        let b = generate_uuid_v4();
        assert_eq!(a.len(), 36);
        assert_eq!(&a[14..15], "4");
        assert_ne!(a, b);
    }

    #[test]
    fn client_id_persists_across_calls() {
        let dir = std::env::temp_dir().join(format!("autodub_ga_test_{}", generate_uuid_v4()));
        let (first_id, first_run) = load_or_create_client_id(&dir);
        let (second_id, second_run) = load_or_create_client_id(&dir);
        assert!(first_run);
        assert!(!second_run);
        assert_eq!(first_id, second_id);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ga4_payload_has_required_fields() {
        let mut cfg = AnalyticsConfig::from_env("550e8400-e29b-41d4-a716-446655440000", "android", "0.1.5");
        cfg.target_lang = "vi".into();
        cfg.voice_engine = "google_tts".into();

        let mut params = BTreeMap::new();
        params.insert("source_lang".into(), json!("en"));
        params.insert("segment_count".into(), json!(42));

        let payload = build_ga4_payload(&cfg, "dub-session start", &params);
        assert_eq!(payload["client_id"], "550e8400-e29b-41d4-a716-446655440000");
        assert_eq!(payload["events"][0]["name"], "dub_session_start");
        assert_eq!(payload["events"][0]["params"]["engagement_time_msec"], 100);
        assert_eq!(payload["events"][0]["params"]["source_lang"], "en");
        assert_eq!(payload["user_properties"]["plan_tier"]["value"], "free");
        assert_eq!(payload["user_properties"]["target_lang"]["value"], "vi");
    }
}
