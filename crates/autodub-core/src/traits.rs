use async_trait::async_trait;

use crate::models::{DubAudioPacket, DubSettings, MergedSegment, Result};

/// Pluggable translation engine trait (Free Google/MyMemory, Local LLM, or future IDC vLLM).
#[async_trait]
pub trait TranslatorEngine: Send + Sync {
    fn name(&self) -> &'static str;

    async fn translate_batch(
        &self,
        texts: &[String],
        source_lang: &str,
        target_lang: &str,
    ) -> Result<Vec<String>>;
}

/// Pluggable voice synthesis trait (Free client OS/Edge TTS or future IDC Neural/Cloning Opus stream).
#[async_trait]
pub trait VoiceSynthEngine: Send + Sync {
    fn name(&self) -> &'static str;

    async fn synthesize(
        &self,
        segment: &MergedSegment,
        settings: &DubSettings,
    ) -> Result<DubAudioPacket>;
}
