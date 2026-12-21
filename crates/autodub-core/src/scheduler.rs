use serde::{Deserialize, Serialize};

use crate::lang::get_language_info;
use crate::models::MergedSegment;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackDirective {
    pub segment_index: usize,
    pub speech_rate: f32,
    pub recommended_video_volume: f32,
}

/// Computes which segment should start at `current_ms` using one uniform calibrated speech rate.
pub fn next_playback_directive_fixed(
    segments: &[MergedSegment],
    current_ms: u64,
    last_spoken_index: Option<usize>,
    fixed_rate: f32,
    duck_volume: f32,
) -> Option<PlaybackDirective> {
    if segments.is_empty() {
        return None;
    }

    let idx = segments.iter().position(|seg| {
        if let Some(last_idx) = last_spoken_index {
            if seg.id <= last_idx {
                return false;
            }
        }
        current_ms + 350 >= seg.start_ms && current_ms <= seg.end_ms + 400
    })?;

    Some(PlaybackDirective {
        segment_index: idx,
        speech_rate: fixed_rate.clamp(0.8, 1.8),
        recommended_video_volume: duck_volume.clamp(0.0, 1.0),
    })
}

/// Estimates a single steady speech rate across translated segments in `[window_start_ms .. +30s]`
/// so the dubbing voice maintains one consistent pace instead of speeding up/slowing down erratically.
pub fn calibrate_video_speech_rate(
    segments: &[MergedSegment],
    window_start_ms: u64,
    target_lang: &str,
    user_base_rate: f32,
) -> f32 {
    let base = user_base_rate.clamp(0.75, 1.6);
    let window_end_ms = window_start_ms.saturating_add(30_000);
    let mut total_chars: f32 = 0.0;
    let mut total_raw_sec: f32 = 0.0;
    let mut total_speech_sec: f32 = 0.0;
    let mut seg_count: usize = 0;

    for seg in segments {
        if seg.end_ms < window_start_ms || seg.start_ms > window_end_ms {
            continue;
        }
        let Some(ref tr) = seg.text_translated else {
            continue;
        };
        let chars = tr.trim().chars().count() as f32;
        if chars <= 0.0 {
            continue;
        }
        let dur_ms = seg.end_ms.saturating_sub(seg.start_ms).max(600);
        let raw_sec = (dur_ms as f32) / 1000.0;
        // Account for per-segment TTS startup/tail gap so initial pace never lags behind the video.
        let effective_sec = (raw_sec - 0.28).max(0.45);
        total_chars += chars;
        total_raw_sec += raw_sec;
        total_speech_sec += effective_sec;
        seg_count += 1;
    }

    // Until at least 3 segments (~6s) are translated, start at a brisk natural pace (~1.20x at 1.0 base)
    // matching Android so opening sentences don't fall behind and queue-lag.
    if seg_count < 3 || total_raw_sec < 6.0 || total_chars <= 0.0 || total_speech_sec <= 0.5 {
        let warmup = (base * 1.18).clamp(base.max(1.0), (base * 1.30).min(1.50));
        return (warmup * 20.0).round() / 20.0;
    }

    let info = get_language_info(target_lang);
    let needed_cps = total_chars / total_speech_sec;
    let ratio = (needed_cps / info.chars_per_sec.max(4.0)).clamp(1.0, 1.42);
    let calibrated = (base * ratio).clamp(base.max(0.85), (base * 1.42).min(1.58));
    (calibrated * 20.0).round() / 20.0
}

/// Computes which segment should start at `current_ms` and what speech rate fits its time window.
pub fn next_playback_directive(
    segments: &[MergedSegment],
    current_ms: u64,
    last_spoken_index: Option<usize>,
    target_lang: &str,
    user_rate: f32,
    duck_volume: f32,
) -> Option<PlaybackDirective> {
    if segments.is_empty() {
        return None;
    }

    let idx = segments.iter().position(|seg| {
        if let Some(last_idx) = last_spoken_index {
            if seg.id <= last_idx {
                return false;
            }
        }
        current_ms + 350 >= seg.start_ms && current_ms <= seg.end_ms + 400
    })?;

    let seg = &segments[idx];
    let text = seg
        .text_translated
        .as_deref()
        .unwrap_or(&seg.text_src);
    let effective_window_ms = if current_ms > seg.start_ms + 150 {
        seg.end_ms.saturating_sub(current_ms).max(700)
    } else {
        seg.end_ms.saturating_sub(seg.start_ms)
    };
    let speech_rate = compute_adaptive_rate(text, effective_window_ms, target_lang, user_rate);

    Some(PlaybackDirective {
        segment_index: idx,
        speech_rate,
        recommended_video_volume: duck_volume.clamp(0.0, 1.0),
    })
}

pub fn compute_adaptive_rate(
    text: &str,
    available_ms: u64,
    target_lang: &str,
    base_rate: f32,
) -> f32 {
    let char_count = text.chars().count() as f32;
    if char_count <= 0.0 || available_ms < 400 {
        return base_rate.clamp(0.85, 2.2);
    }
    let info = get_language_info(target_lang);
    let est_sec = char_count / info.chars_per_sec.max(4.0);
    let avail_sec = (available_ms as f32) / 1000.0;
    let ratio = (est_sec / avail_sec).max(1.0);
    (base_rate * ratio).clamp(0.9, 2.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_matching_segment_and_clamps_rate() {
        let segs = vec![
            MergedSegment {
                id: 0,
                start_ms: 1000,
                end_ms: 4000,
                text_src: "Hello world".into(),
                text_translated: Some("Xin chào thế giới".into()),
                speaker_id: None,
            },
            MergedSegment {
                id: 1,
                start_ms: 5000,
                end_ms: 8000,
                text_src: "Next topic".into(),
                text_translated: Some("Chủ đề tiếp theo".into()),
                speaker_id: None,
            },
        ];

        let dir = next_playback_directive(&segs, 1200, None, "vi", 1.0, 0.2).unwrap();
        assert_eq!(dir.segment_index, 0);
        assert!(dir.speech_rate >= 0.9 && dir.speech_rate <= 2.1);

        let dir2 = next_playback_directive(&segs, 5100, Some(0), "vi", 1.0, 0.2).unwrap();
        assert_eq!(dir2.segment_index, 1);

        let fixed = next_playback_directive_fixed(&segs, 1200, None, 1.15, 0.2).unwrap();
        assert!((fixed.speech_rate - 1.15).abs() < 0.001);

        let cal = calibrate_video_speech_rate(&segs, 0, "vi", 1.0);
        assert!(cal >= 1.15 && cal <= 1.58);
    }
}
