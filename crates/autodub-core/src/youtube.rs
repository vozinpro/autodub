use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

use crate::lang::matches_language;
use crate::models::{AutodubError, CaptionTrackInfo, FetchedCaptions, OriginalAudioDetection, Result};

fn youtube_id_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?:v=|youtu\.be/|youtube\.com/(?:shorts|live|embed)/)([A-Za-z0-9_-]{11})")
            .expect("valid youtube url regex")
    })
}

fn bare_id_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9_-]{11}$").expect("valid bare youtube id regex"))
}

fn api_key_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#""INNERTUBE_API_KEY":"([^"]+)""#).expect("valid api key regex"))
}

pub fn extract_video_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if bare_id_re().is_match(trimmed) {
        return Some(trimmed.to_string());
    }
    youtube_id_re()
        .captures(trimmed)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

fn extract_audio_id_lang(audio_track: &Value) -> String {
    if let Some(raw_id) = audio_track.get("id").and_then(|v| v.as_str()) {
        if let Some(first) = raw_id.split('.').next() {
            let trimmed = first.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    let disp = audio_track
        .get("displayName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();
    if disp.contains("vietnamese") {
        return "vi".into();
    }
    if disp.contains("korean") {
        return "ko".into();
    }
    if disp.contains("japanese") {
        return "ja".into();
    }
    if disp.contains("english") {
        return "en".into();
    }
    if disp.contains("chinese") {
        return "zh".into();
    }
    String::new()
}

pub fn detect_original_audio_language(player_data: &Value) -> OriginalAudioDetection {
    let title = player_data
        .pointer("/videoDetails/title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let tracks = player_data
        .pointer("/captions/playerCaptionsTracklistRenderer/captionTracks")
        .and_then(|v| v.as_array());

    let asr_langs: Vec<String> = tracks
        .map(|arr| {
            arr.iter()
                .filter(|t| t.get("kind").and_then(|k| k.as_str()) == Some("asr"))
                .filter_map(|t| t.get("languageCode").and_then(|l| l.as_str()))
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();

    if let Some(formats) = player_data
        .pointer("/streamingData/adaptiveFormats")
        .and_then(|v| v.as_array())
    {
        let audio_tracks: Vec<&Value> = formats
            .iter()
            .filter_map(|f| f.get("audioTrack"))
            .collect();

        if !audio_tracks.is_empty() {
            let picked = audio_tracks
                .iter()
                .copied()
                .find(|a| {
                    let disp = a
                        .get("displayName")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let auto_dub = a.get("isAutoDubbed").and_then(|v| v.as_bool()) == Some(true);
                    disp.contains("original") && !auto_dub
                })
                .or_else(|| {
                    audio_tracks
                        .iter()
                        .copied()
                        .find(|a| a.get("isAutoDubbed").and_then(|v| v.as_bool()) == Some(false))
                })
                .or_else(|| {
                    audio_tracks.iter().copied().find(|a| {
                        let auto_dub =
                            a.get("isAutoDubbed").and_then(|v| v.as_bool()) == Some(true);
                        let id = a.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        !auto_dub && !id.ends_with(".10")
                    })
                });

            if let Some(track) = picked {
                let detected = extract_audio_id_lang(track);
                if !detected.is_empty() {
                    return OriginalAudioDetection {
                        lang: detected,
                        asr_langs,
                        title,
                        source: "audioTrack".into(),
                    };
                }
            }
        }
    }

    if asr_langs.len() == 1 {
        return OriginalAudioDetection {
            lang: asr_langs[0].clone(),
            asr_langs,
            title,
            source: "single_asr".into(),
        };
    }
    if asr_langs.len() > 1 {
        return OriginalAudioDetection {
            lang: "multi_asr".into(),
            asr_langs,
            title,
            source: "multi_asr".into(),
        };
    }

    OriginalAudioDetection {
        lang: "unknown".into(),
        asr_langs,
        title,
        source: "none".into(),
    }
}

pub fn extract_caption_tracks(player_data: &Value) -> Vec<CaptionTrackInfo> {
    let Some(arr) = player_data
        .pointer("/captions/playerCaptionsTracklistRenderer/captionTracks")
        .and_then(|v| v.as_array())
    else {
        return Vec::new();
    };

    arr.iter()
        .filter_map(|t| {
            let base_url = t.get("baseUrl")?.as_str()?.to_string();
            let language_code = t
                .get("languageCode")
                .and_then(|v| v.as_str())
                .unwrap_or("en")
                .to_string();
            let kind = t
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let is_translatable = t
                .get("isTranslatable")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let name = t
                .pointer("/name/simpleText")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| language_code.clone());
            Some(CaptionTrackInfo {
                base_url,
                language_code,
                kind,
                name,
                is_translatable,
            })
        })
        .collect()
}

pub fn pick_best_track<'a>(
    tracks: &'a [CaptionTrackInfo],
    target_lang: &str,
) -> Option<(&'a CaptionTrackInfo, bool)> {
    if tracks.is_empty() {
        return None;
    }
    if let Some(target_manual) = tracks
        .iter()
        .find(|t| matches_language(&t.language_code, target_lang) && t.kind != "asr")
    {
        return Some((target_manual, true));
    }
    let primary = tracks
        .iter()
        .find(|t| matches_language(&t.language_code, "en") && t.kind != "asr")
        .or_else(|| {
            tracks
                .iter()
                .find(|t| matches_language(&t.language_code, "en") && t.kind == "asr")
        })
        .or_else(|| tracks.iter().find(|t| t.kind != "asr"))
        .unwrap_or(&tracks[0]);

    let already = matches_language(&primary.language_code, target_lang);
    Some((primary, already))
}

#[cfg(feature = "network")]
fn yt_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

#[cfg(feature = "network")]
fn api_key_cache() -> &'static std::sync::Mutex<Option<String>> {
    static CACHE: OnceLock<std::sync::Mutex<Option<String>>> = OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

#[cfg(feature = "network")]
async fn resolve_innertube_api_key(client: &reqwest::Client, video_id: &str, force_refresh: bool) -> Result<String> {
    if !force_refresh {
        if let Ok(guard) = api_key_cache().lock() {
            if let Some(ref cached) = *guard {
                return Ok(cached.clone());
            }
        }
    }

    let watch_url = format!(
        "https://www.youtube.com/watch?v={}",
        urlencoding::encode(video_id)
    );
    let html = client
        .get(&watch_url)
        .send()
        .await
        .map_err(|e| AutodubError::Network(e.to_string()))?
        .text()
        .await
        .map_err(|e| AutodubError::Network(e.to_string()))?;

    let api_key = api_key_re()
        .captures(&html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .ok_or_else(|| {
            AutodubError::ParseError("Could not find INNERTUBE_API_KEY in YouTube watch page".into())
        })?;

    if let Ok(mut guard) = api_key_cache().lock() {
        *guard = Some(api_key.clone());
    }
    Ok(api_key)
}

/// Pre-warms DNS/TLS and caches YouTube's `INNERTUBE_API_KEY` at app startup (~1.2s faster first video).
#[cfg(feature = "network")]
pub async fn prewarm_api_key() {
    let client = yt_http_client();
    let _ = resolve_innertube_api_key(client, "EvHRQhMX7_w", false).await;
}

#[cfg(feature = "network")]
pub async fn fetch_youtube_captions(
    video_url_or_id: &str,
    target_lang: &str,
) -> Result<FetchedCaptions> {
    let video_id = extract_video_id(video_url_or_id).ok_or_else(|| {
        AutodubError::InvalidInput(format!("Not a valid YouTube URL or ID: {video_url_or_id}"))
    })?;

    let client = yt_http_client();
    let body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "ANDROID",
                "clientVersion": "20.10.38",
                "androidSdkVersion": 34,
                "hl": "en",
                "gl": "US"
            }
        },
        "videoId": video_id
    });

    // 1. Use cached INNERTUBE_API_KEY when available; refresh once if stale
    let mut api_key = resolve_innertube_api_key(client, &video_id, false).await?;
    let mut player_resp = client
        .post(format!(
            "https://www.youtube.com/youtubei/v1/player?key={}",
            urlencoding::encode(&api_key)
        ))
        .header("Origin", "https://www.youtube.com")
        .json(&body)
        .send()
        .await
        .map_err(|e| AutodubError::Network(e.to_string()))?;

    if player_resp.status().as_u16() == 400 || player_resp.status().as_u16() == 403 {
        api_key = resolve_innertube_api_key(client, &video_id, true).await?;
        player_resp = client
            .post(format!(
                "https://www.youtube.com/youtubei/v1/player?key={}",
                urlencoding::encode(&api_key)
            ))
            .header("Origin", "https://www.youtube.com")
            .json(&body)
            .send()
            .await
            .map_err(|e| AutodubError::Network(e.to_string()))?;
    }

    if !player_resp.status().is_success() {
        return Err(AutodubError::Network(format!(
            "Innertube player HTTP {}",
            player_resp.status()
        )));
    }

    let data: Value = player_resp
        .json()
        .await
        .map_err(|e| AutodubError::ParseError(e.to_string()))?;

    let audio_detection = detect_original_audio_language(&data);
    let tracks = extract_caption_tracks(&data);
    let (picked, already_target_lang) = pick_best_track(&tracks, target_lang)
        .ok_or_else(|| AutodubError::NoCaptions(format!("Video {video_id} has no captions")))?;

    let cap_resp = client
        .get(&picked.base_url)
        .send()
        .await
        .map_err(|e| AutodubError::Network(e.to_string()))?;

    if !cap_resp.status().is_success() {
        return Err(AutodubError::Network(format!(
            "Timedtext HTTP {}",
            cap_resp.status()
        )));
    }

    let raw_text = cap_resp
        .text()
        .await
        .map_err(|e| AutodubError::Network(e.to_string()))?;

    let title = if audio_detection.title.is_empty() {
        video_id.clone()
    } else {
        audio_detection.title.clone()
    };

    Ok(FetchedCaptions {
        video_id,
        title,
        raw_text,
        language_code: picked.language_code.clone(),
        already_target_lang,
        audio_detection,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_video_ids_across_url_forms() {
        assert_eq!(
            extract_video_id("https://www.youtube.com/watch?v=EvHRQhMX7_w&list=PLeliZRTFejQU"),
            Some("EvHRQhMX7_w".into())
        );
        assert_eq!(
            extract_video_id("https://youtu.be/6NR5MGBd4r4?t=12"),
            Some("6NR5MGBd4r4".into())
        );
        assert_eq!(extract_video_id("EvHRQhMX7_w"), Some("EvHRQhMX7_w".into()));
        assert_eq!(extract_video_id("not-a-youtube-url"), None);
    }
}
