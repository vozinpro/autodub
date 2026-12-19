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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchCandidate {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub duration_secs: Option<u64>,
}

pub fn parse_duration_text_secs(text: &str) -> Option<u64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut total = 0u64;
    for p in parts {
        let val = p.trim().parse::<u64>().ok()?;
        total = total.saturating_mul(60).saturating_add(val);
    }
    Some(total)
}

fn collect_video_renderers(val: &Value, out: &mut Vec<SearchCandidate>) {
    match val {
        Value::Object(map) => {
            if let Some(vr) = map.get("videoRenderer") {
                if let Some(vid) = vr.get("videoId").and_then(|v| v.as_str()) {
                    let title = vr
                        .pointer("/title/runs/0/text")
                        .and_then(|v| v.as_str())
                        .or_else(|| vr.pointer("/title/simpleText").and_then(|v| v.as_str()))
                        .unwrap_or("")
                        .to_string();
                    let channel = vr
                        .pointer("/ownerText/runs/0/text")
                        .and_then(|v| v.as_str())
                        .or_else(|| vr.pointer("/longBylineText/runs/0/text").and_then(|v| v.as_str()))
                        .unwrap_or("")
                        .to_string();
                    let dur_text = vr
                        .pointer("/lengthText/simpleText")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    out.push(SearchCandidate {
                        video_id: vid.to_string(),
                        title,
                        channel,
                        duration_secs: parse_duration_text_secs(dur_text),
                    });
                }
            }
            for child in map.values() {
                if out.len() >= 15 {
                    break;
                }
                collect_video_renderers(child, out);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                if out.len() >= 15 {
                    break;
                }
                collect_video_renderers(child, out);
            }
        }
        _ => {}
    }
}

fn norm_meta(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn pick_best_search_candidate(
    candidates: &[SearchCandidate],
    title: &str,
    channel: &str,
    duration_ms: u64,
) -> Option<String> {
    let tgt_title = norm_meta(title);
    if tgt_title.is_empty() {
        return None;
    }
    let tgt_channel = norm_meta(channel);
    let tgt_secs = duration_ms / 1000;

    let mut best: Option<(i32, &str)> = None;
    for (idx, c) in candidates.iter().enumerate() {
        let ct = norm_meta(&c.title);
        let cc = norm_meta(&c.channel);
        let mut score = 0i32;

        if ct == tgt_title {
            score += 100;
        } else if ct.contains(&tgt_title) || tgt_title.contains(&ct) {
            score += 65;
        } else {
            let tgt_words: Vec<&str> = tgt_title.split_whitespace().collect();
            let hits = tgt_words.iter().filter(|w| w.len() >= 2 && ct.contains(**w)).count();
            score += ((hits * 50) / tgt_words.len().max(1)) as i32;
        }

        if !tgt_channel.is_empty() && (cc == tgt_channel || cc.contains(&tgt_channel) || tgt_channel.contains(&cc)) {
            score += 35;
        }

        if tgt_secs > 5 {
            if let Some(cs) = c.duration_secs {
                let diff = cs.abs_diff(tgt_secs);
                if diff <= 3 {
                    score += 55;
                } else if diff <= 10 {
                    score += 25;
                } else if diff > 30 {
                    score -= 40;
                }
            }
        }

        score -= (idx as i32) * 2;
        if score >= 50 && best.is_none_or(|(bs, _)| score > bs) {
            best = Some((score, c.video_id.as_str()));
        }
    }
    best.map(|(_, id)| id.to_string())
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
pub async fn resolve_video_id_by_metadata(
    title: &str,
    channel: &str,
    duration_ms: u64,
) -> Result<Option<String>> {
    let q_title = title.trim();
    if q_title.is_empty() {
        return Ok(None);
    }
    let query = if channel.trim().is_empty() {
        q_title.to_string()
    } else {
        format!("{q_title} {}", channel.trim())
    };
    let client = yt_http_client();
    let mut api_key = resolve_innertube_api_key(client, "EvHRQhMX7_w", false).await?;
    let body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20250312.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "query": query
    });

    let mut resp = client
        .post(format!(
            "https://www.youtube.com/youtubei/v1/search?key={}",
            urlencoding::encode(&api_key)
        ))
        .header("Origin", "https://www.youtube.com")
        .json(&body)
        .send()
        .await
        .map_err(|e| AutodubError::Network(e.to_string()))?;

    if resp.status().as_u16() == 400 || resp.status().as_u16() == 403 {
        api_key = resolve_innertube_api_key(client, "EvHRQhMX7_w", true).await?;
        resp = client
            .post(format!(
                "https://www.youtube.com/youtubei/v1/search?key={}",
                urlencoding::encode(&api_key)
            ))
            .header("Origin", "https://www.youtube.com")
            .json(&body)
            .send()
            .await
            .map_err(|e| AutodubError::Network(e.to_string()))?;
    }

    if !resp.status().is_success() {
        return Err(AutodubError::Network(format!(
            "Innertube search HTTP {}",
            resp.status()
        )));
    }

    let data: Value = resp
        .json()
        .await
        .map_err(|e| AutodubError::ParseError(e.to_string()))?;
    let mut candidates = Vec::new();
    collect_video_renderers(&data, &mut candidates);
    Ok(pick_best_search_candidate(&candidates, title, channel, duration_ms))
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

    #[test]
    fn resolves_best_search_candidate_by_title_channel_and_duration() {
        assert_eq!(parse_duration_text_secs("1:07:05"), Some(4025));
        assert_eq!(parse_duration_text_secs("12:34"), Some(754));
        let candidates = vec![
            SearchCandidate {
                video_id: "shortClip99".into(),
                title: "Imitation Learning Summary".into(),
                channel: "Random".into(),
                duration_secs: Some(120),
            },
            SearchCandidate {
                video_id: "WxRDyObrm_M".into(),
                title: "Stanford CS224R Deep Reinforcement Learning | Spring 2025 | Lecture 2: Imitation Learning".into(),
                channel: "Stanford Online".into(),
                duration_secs: Some(4025),
            },
        ];
        assert_eq!(
            pick_best_search_candidate(
                &candidates,
                "Stanford CS224R Deep Reinforcement Learning | Spring 2025 | Lecture 2: Imitation Learning",
                "Stanford Online",
                4_025_001
            ),
            Some("WxRDyObrm_M".into())
        );
    }
}
