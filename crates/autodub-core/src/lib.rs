pub mod analytics;
pub mod cloud_client;
pub mod lang;
pub mod merger;
pub mod models;
pub mod parser;
pub mod scheduler;
pub mod traits;
pub mod translator;
pub mod youtube;

pub use cloud_client::{IdcCloudClient, LocalTextVoiceEngine};
pub use lang::{
    get_base_lang, get_language_info, matches_language, normalize_lang_code,
    text_matches_language_script, LanguageInfo, SUPPORTED_LANGUAGES,
};
pub use merger::{clean_cue_text, merge_cues};
pub use models::{
    AutodubError, CaptionTrackInfo, Cue, DubAudioFormat, DubAudioPacket, DubCacheKey, DubSettings,
    EngineMode, FetchedCaptions, MergedSegment, OriginalAudioDetection, Result,
};
pub use parser::{parse_caption_body, parse_json3, parse_vtt_or_srt_captions, parse_xml_captions};
pub use scheduler::{
    calibrate_video_speech_rate, compute_adaptive_rate, next_playback_directive,
    next_playback_directive_fixed, PlaybackDirective,
};
pub use traits::{TranslatorEngine, VoiceSynthEngine};
pub use translator::FreeTranslator;
