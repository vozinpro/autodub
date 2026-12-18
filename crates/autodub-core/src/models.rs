use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Unified error type across the Auto Dub core pipeline.
#[derive(Debug, Error)]
pub enum AutodubError {
    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("Caption parse error: {0}")]
    ParseError(String),

    #[error("Network request failed: {0}")]
    Network(String),

    #[error("Translation failed: {0}")]
    Translation(String),

    #[error("YouTube caption unavailable: {0}")]
    NoCaptions(String),

    #[error("IDC Premium Cloud is not enabled or configured: {0}")]
    CloudNotConfigured(String),
}

pub type Result<T> = std::result::Result<T, AutodubError>;

/// Active dubbing engine mode. Free local/OS execution is always the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EngineMode {
    #[default]
    FreeStandard,
    LocalNpu,
    IdcPremium,
}

/// Raw parsed subtitle cue before sentence merging.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// Merged, announcer-ready sentence segment synced to video time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergedSegment {
    pub id: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text_src: String,
    pub text_translated: Option<String>,
    pub speaker_id: Option<String>,
}

/// User-facing dubbing configuration shared across Desktop and Mobile shells.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DubSettings {
    pub target_lang: String,
    pub engine_mode: EngineMode,
    pub speech_rate: f32,
    pub duck_volume: f32,
    pub voice_profile: Option<String>,
    pub idc_endpoint: Option<String>,
    pub idc_token: Option<String>,
}

impl Default for DubSettings {
    fn default() -> Self {
        Self {
            target_lang: "en".to_string(),
            engine_mode: EngineMode::FreeStandard,
            speech_rate: 1.2,
            duck_volume: 0.18,
            voice_profile: None,
            idc_endpoint: None,
            idc_token: None,
        }
    }
}

/// Audio payload format handled uniformly by platform TTS/audio players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DubAudioFormat {
    LocalText,
    Opus,
    Mp3,
    Pcm16,
}

/// Standardized dubbing output packet supporting both free OS text-to-speech and cloud audio streams.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DubAudioPacket {
    pub cue_id: usize,
    pub speaker_id: Option<String>,
    pub start_ms: u64,
    pub duration_ms: u64,
    pub format: DubAudioFormat,
    pub text: String,
    pub audio_bytes: Option<Vec<u8>>,
}

/// Canonical cache key designed so client caches and future IDC CDN/MinIO object storage share the same scheme.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DubCacheKey {
    pub source_platform: String,
    pub video_id_or_hash: String,
    pub target_lang: String,
    pub voice_profile: String,
}

impl DubCacheKey {
    pub fn new(
        source_platform: impl Into<String>,
        video_id_or_hash: impl Into<String>,
        target_lang: impl Into<String>,
        voice_profile: Option<&str>,
    ) -> Self {
        Self {
            source_platform: source_platform.into(),
            video_id_or_hash: video_id_or_hash.into(),
            target_lang: target_lang.into(),
            voice_profile: voice_profile.unwrap_or("default").to_string(),
        }
    }

    pub fn to_storage_key(&self) -> String {
        format!(
            "{}/{}/{}/{}",
            self.source_platform, self.video_id_or_hash, self.target_lang, self.voice_profile
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionTrackInfo {
    pub base_url: String,
    pub language_code: String,
    pub kind: String,
    pub name: String,
    pub is_translatable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginalAudioDetection {
    pub lang: String,
    pub asr_langs: Vec<String>,
    pub title: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchedCaptions {
    pub video_id: String,
    pub title: String,
    pub raw_text: String,
    pub language_code: String,
    pub already_target_lang: bool,
    pub audio_detection: OriginalAudioDetection,
}
