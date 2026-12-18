use async_trait::async_trait;

use crate::models::{AutodubError, DubAudioFormat, DubAudioPacket, DubSettings, MergedSegment, Result};
use crate::traits::{TranslatorEngine, VoiceSynthEngine};

/// Free default voice engine: outputs standardized `LocalText` packets handled by the platform OS/Edge TTS player.
pub struct LocalTextVoiceEngine;

#[async_trait]
impl VoiceSynthEngine for LocalTextVoiceEngine {
    fn name(&self) -> &'static str {
        "free_local_text"
    }

    async fn synthesize(
        &self,
        segment: &MergedSegment,
        _settings: &DubSettings,
    ) -> Result<DubAudioPacket> {
        let text = segment
            .text_translated
            .clone()
            .unwrap_or_else(|| segment.text_src.clone());

        Ok(DubAudioPacket {
            cue_id: segment.id,
            speaker_id: segment.speaker_id.clone(),
            start_ms: segment.start_ms,
            duration_ms: segment.end_ms.saturating_sub(segment.start_ms),
            format: DubAudioFormat::LocalText,
            text,
            audio_bytes: None,
        })
    }
}

/// Pluggable IDC GPU Cluster client (RTX 5060 Ti Neural TTS / Voice Cloning / vLLM Translation).
/// Prepared from day one with standardized packet & cache contracts; disabled until Phase 4 server deployment.
#[derive(Debug, Clone, Default)]
pub struct IdcCloudClient {
    pub endpoint: String,
    pub bearer_token: Option<String>,
}

impl IdcCloudClient {
    pub fn from_settings(settings: &DubSettings) -> Option<Self> {
        let endpoint = settings.idc_endpoint.as_ref()?.trim();
        if endpoint.is_empty() {
            return None;
        }
        Some(Self {
            endpoint: endpoint.to_string(),
            bearer_token: settings.idc_token.clone(),
        })
    }
}

#[async_trait]
impl TranslatorEngine for IdcCloudClient {
    fn name(&self) -> &'static str {
        "idc_cloud_llm"
    }

    async fn translate_batch(
        &self,
        _texts: &[String],
        _source_lang: &str,
        _target_lang: &str,
    ) -> Result<Vec<String>> {
        Err(AutodubError::CloudNotConfigured(
            "IDC GPU cluster is scheduled for Phase 4; keep using FreeStandard mode.".into(),
        ))
    }
}

#[async_trait]
impl VoiceSynthEngine for IdcCloudClient {
    fn name(&self) -> &'static str {
        "idc_cloud_neural_tts"
    }

    async fn synthesize(
        &self,
        _segment: &MergedSegment,
        _settings: &DubSettings,
    ) -> Result<DubAudioPacket> {
        Err(AutodubError::CloudNotConfigured(
            "IDC GPU Neural TTS / Opus stream will be enabled in Phase 4.".into(),
        ))
    }
}
