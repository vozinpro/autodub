use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use regex::Regex;

use crate::lang::normalize_lang_code;
use crate::models::{AutodubError, Result};
use crate::traits::TranslatorEngine;

#[cfg(feature = "network")]
#[derive(Debug, Clone)]
struct BingSession {
    ig: String,
    key: String,
    token: String,
    fetched_at: Instant,
}

#[derive(Debug, Default)]
struct ProviderCooldowns {
    bing_until: Option<Instant>,
    google_until: Option<Instant>,
    google_c5_until: Option<Instant>,
    mymemory_until: Option<Instant>,
}

/// Free multi-provider client-side translator with Local AI fallback:
/// 1. Google Chrome-Ex (`clients5.google.com`, separate pool from `gtx`)
/// 2. Google GTX (`translate.googleapis.com`)
/// 3. Microsoft Bing Translator (`www.bing.com` / `cn.bing.com`)
/// 4. MyMemory backup
/// 5. Local AI LLM (`llama-server` / Ollama / LM Studio running HY-MT1.5-1.8B or Qwen2.5)
#[derive(Debug, Clone)]
pub struct FreeTranslator {
    #[cfg(feature = "network")]
    client: reqwest::Client,
    #[cfg(feature = "network")]
    bing_session: Arc<Mutex<Option<BingSession>>>,
    cooldowns: Arc<Mutex<ProviderCooldowns>>,
    local_llm: Arc<Mutex<Option<(String, String)>>>,
    prefer_local: Arc<Mutex<bool>>,
}

impl Default for FreeTranslator {
    fn default() -> Self {
        Self::new()
    }
}

impl FreeTranslator {
    pub fn new() -> Self {
        #[cfg(feature = "network")]
        {
            Self {
                client: reqwest::Client::builder()
                    .timeout(Duration::from_secs(14))
                    .cookie_store(true)
                    .pool_max_idle_per_host(4)
                    .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36")
                    .build()
                    .unwrap_or_else(|_| reqwest::Client::new()),
                bing_session: Arc::new(Mutex::new(None)),
                cooldowns: Arc::new(Mutex::new(ProviderCooldowns::default())),
                local_llm: Arc::new(Mutex::new(None)),
                prefer_local: Arc::new(Mutex::new(false)),
            }
        }
        #[cfg(not(feature = "network"))]
        {
            Self {
                cooldowns: Arc::new(Mutex::new(ProviderCooldowns::default())),
                local_llm: Arc::new(Mutex::new(None)),
                prefer_local: Arc::new(Mutex::new(false)),
            }
        }
    }

    pub fn set_local_llm(&self, endpoint: Option<(String, String)>) {
        if let Ok(mut guard) = self.local_llm.lock() {
            *guard = endpoint;
        }
    }

    pub fn set_prefer_local(&self, prefer: bool) {
        if let Ok(mut guard) = self.prefer_local.lock() {
            *guard = prefer;
        }
    }

    fn current_local_llm(&self) -> Option<(String, String)> {
        self.local_llm.lock().ok().and_then(|g| g.clone())
    }

    fn is_local_preferred(&self) -> bool {
        self.prefer_local.lock().map(|g| *g).unwrap_or(false)
    }

    /// Pre-warms DNS/TLS & Bing session so first cloud translation avoids cold latency.
    #[cfg(feature = "network")]
    pub async fn prewarm(&self) {
        let _ = self
            .client
            .head("https://clients5.google.com/translate_a/t")
            .send()
            .await;
        let _ = self.get_bing_session(false).await;
    }

    #[cfg(not(feature = "network"))]
    pub async fn prewarm(&self) {}

    fn is_cooled_down(&self, provider: &str) -> bool {
        let Ok(guard) = self.cooldowns.lock() else {
            return true;
        };
        let until = match provider {
            "bing" => guard.bing_until,
            "google" => guard.google_until,
            "google_c5" => guard.google_c5_until,
            "mymemory" => guard.mymemory_until,
            _ => None,
        };
        until.is_none_or(|t| Instant::now() >= t)
    }

    fn mark_cooldown(&self, provider: &str, secs: u64) {
        if let Ok(mut guard) = self.cooldowns.lock() {
            let until = Some(Instant::now() + Duration::from_secs(secs));
            match provider {
                "bing" => guard.bing_until = until,
                "google" => guard.google_until = until,
                "google_c5" => guard.google_c5_until = until,
                "mymemory" => guard.mymemory_until = until,
                _ => {}
            }
        }
    }

    #[cfg(feature = "network")]
    async fn get_bing_session(&self, force_refresh: bool) -> Result<BingSession> {
        if !force_refresh {
            if let Ok(guard) = self.bing_session.lock() {
                if let Some(ref sess) = *guard {
                    if sess.fetched_at.elapsed() < Duration::from_secs(900) {
                        return Ok(sess.clone());
                    }
                }
            }
        }

        let html = self
            .client
            .get("https://www.bing.com/translator")
            .send()
            .await
            .map_err(|e| AutodubError::Network(e.to_string()))?
            .text()
            .await
            .map_err(|e| AutodubError::Network(e.to_string()))?;

        let sess = parse_bing_tokens(&html)?;
        if let Ok(mut guard) = self.bing_session.lock() {
            *guard = Some(sess.clone());
        }
        Ok(sess)
    }

    #[cfg(feature = "network")]
    async fn translate_bing_text(
        &self,
        text: &str,
        from_lang: &str,
        to_lang: &str,
        force_refresh: bool,
    ) -> Result<String> {
        let sess = self.get_bing_session(force_refresh).await?;
        let url = format!(
            "https://www.bing.com/ttranslatev3?isVertical=1&IG={}&IID=translator.5023",
            urlencoding::encode(&sess.ig)
        );
        let resp = self
            .client
            .post(&url)
            .header("Origin", "https://www.bing.com")
            .header("Referer", "https://www.bing.com/translator")
            .form(&[
                ("fromLang", from_lang),
                ("to", to_lang),
                ("text", text),
                ("token", sess.token.as_str()),
                ("key", sess.key.as_str()),
            ])
            .send()
            .await
            .map_err(|e| AutodubError::Network(e.to_string()))?;

        if resp.status().as_u16() == 429 {
            self.mark_cooldown("bing", 45);
            return Err(AutodubError::Translation("Bing HTTP 429".into()));
        }
        if !resp.status().is_success() {
            return Err(AutodubError::Translation(format!(
                "Bing HTTP {}",
                resp.status()
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AutodubError::ParseError(e.to_string()))?;

        // Check expired token payload or statusCode
        if json.get("statusCode").is_some_and(|v| v.as_i64().unwrap_or(200) >= 400) {
            if !force_refresh {
                return Box::pin(self.translate_bing_text(text, from_lang, to_lang, true)).await;
            }
            return Err(AutodubError::Translation(format!("Bing error payload: {json}")));
        }

        let out = json
            .pointer("/0/translations/0/text")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        if out.is_empty() {
            if !force_refresh {
                return Box::pin(self.translate_bing_text(text, from_lang, to_lang, true)).await;
            }
            return Err(AutodubError::Translation("Empty Bing translation".into()));
        }

        Ok(out)
    }

    #[cfg(feature = "network")]
    async fn translate_batch_bing(
        &self,
        non_empty: &[(usize, &str)],
        source_lang: &str,
        target_lang: &str,
    ) -> Result<Vec<String>> {
        let from_lang = map_bing_lang(source_lang, true);
        let to_lang = map_bing_lang(target_lang, false);

        if non_empty.len() == 1 {
            let translated = self
                .translate_bing_text(non_empty[0].1, &from_lang, &to_lang, false)
                .await?;
            return Ok(vec![translated]);
        }

        let joined = join_indexed_batch(non_empty);
        if joined.chars().count() <= 950 {
            if let Ok(block) = self
                .translate_bing_text(&joined, &from_lang, &to_lang, false)
                .await
            {
                if let Some(parts) = split_indexed_batch(&block, non_empty.len()) {
                    return Ok(parts);
                }
            }
        }

        // Sub-batch in groups of 4 or per-sentence fallback
        let mut out = Vec::with_capacity(non_empty.len());
        for group in non_empty.chunks(4) {
            if group.len() > 1 {
                let g_joined = join_indexed_batch(group);
                if g_joined.chars().count() <= 950 {
                    if let Ok(block) = self
                        .translate_bing_text(&g_joined, &from_lang, &to_lang, false)
                        .await
                    {
                        if let Some(parts) = split_indexed_batch(&block, group.len()) {
                            out.extend(parts);
                            continue;
                        }
                    }
                }
            }
            for &(_, line) in group {
                let single = self
                    .translate_bing_text(line, &from_lang, &to_lang, false)
                    .await?;
                out.push(single);
            }
        }
        Ok(out)
    }

    #[cfg(feature = "network")]
    async fn translate_single_google_c5(
        &self,
        text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<String> {
        let clean = text.trim();
        if clean.is_empty() {
            return Ok(String::new());
        }
        let sl = if source_lang.is_empty() || source_lang == "auto" {
            "auto".to_string()
        } else {
            normalize_lang_code(source_lang)
        };
        let tl = normalize_lang_code(target_lang);

        let url = format!(
            "https://clients5.google.com/translate_a/t?client=dict-chrome-ex&sl={}&tl={}",
            urlencoding::encode(&sl),
            urlencoding::encode(&tl)
        );

        let resp = self
            .client
            .post(&url)
            .form(&[("q", clean)])
            .send()
            .await
            .map_err(|e| AutodubError::Network(e.to_string()))?;

        if resp.status().as_u16() == 429 {
            self.mark_cooldown("google_c5", 60);
            return Err(AutodubError::Translation("Google C5 HTTP 429".into()));
        }
        if !resp.status().is_success() {
            return Err(AutodubError::Translation(format!(
                "Google C5 HTTP {}",
                resp.status()
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AutodubError::ParseError(e.to_string()))?;
        let out = extract_clients5_text(&json);
        if out.is_empty() {
            return Err(AutodubError::Translation("Empty Google C5 response".into()));
        }
        Ok(out)
    }

    #[cfg(feature = "network")]
    async fn translate_single_local_llm(
        &self,
        endpoint: &str,
        model: &str,
        text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<String> {
        let tgt_name = language_english_name(target_lang);
        let is_zh = source_lang.to_lowercase().starts_with("zh")
            || target_lang.to_lowercase().starts_with("zh");
        let prompt = if is_zh {
            format!(
                "将以下文本翻译为{tgt_name}，注意只需要输出翻译后的结果，不要额外解释：\n\n{text}"
            )
        } else {
            format!(
                "Translate the following segment into {tgt_name}, without additional explanation.\n\n{text}"
            )
        };

        let url = format!("{}/v1/chat/completions", endpoint.trim_end_matches('/'));
        let body = serde_json::json!({
            "model": model,
            "messages": [{"role": "user", "content": prompt}],
            "temperature": 0.1,
            "max_tokens": 512,
            "stream": false
        });

        let resp = self
            .client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| AutodubError::Network(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(AutodubError::Translation(format!(
                "Local LLM HTTP {}",
                resp.status()
            )));
        }
        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AutodubError::ParseError(e.to_string()))?;
        let content = json
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if content.is_empty() {
            return Err(AutodubError::Translation("Empty Local LLM response".into()));
        }
        Ok(content)
    }

    #[cfg(feature = "network")]
    async fn translate_batch_local_llm(
        &self,
        endpoint: &str,
        model: &str,
        non_empty: &[(usize, &str)],
        source_lang: &str,
        target_lang: &str,
    ) -> Result<Vec<String>> {
        if non_empty.len() == 1 {
            let one = self
                .translate_single_local_llm(endpoint, model, non_empty[0].1, source_lang, target_lang)
                .await?;
            return Ok(vec![one]);
        }

        let joined = join_indexed_batch(non_empty);
        if joined.chars().count() <= 800 {
            if let Ok(block) = self
                .translate_single_local_llm(endpoint, model, &joined, source_lang, target_lang)
                .await
            {
                if let Some(parts) = split_indexed_batch(&block, non_empty.len()) {
                    return Ok(parts);
                }
            }
        }

        let mut out = Vec::with_capacity(non_empty.len());
        for &(_, line) in non_empty {
            let tr = self
                .translate_single_local_llm(endpoint, model, line, source_lang, target_lang)
                .await?;
            out.push(tr);
        }
        Ok(out)
    }

    #[cfg(feature = "network")]
    async fn translate_single_google(
        &self,
        text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<String> {
        let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if clean.is_empty() {
            return Ok(String::new());
        }
        let sl = if source_lang.is_empty() || source_lang == "auto" {
            "auto".to_string()
        } else {
            normalize_lang_code(source_lang)
        };
        let tl = normalize_lang_code(target_lang);

        let url = format!(
            "https://translate.googleapis.com/translate_a/single?client=gtx&sl={}&tl={}&dt=t",
            urlencoding::encode(&sl),
            urlencoding::encode(&tl)
        );

        let resp = self
            .client
            .post(&url)
            .form(&[("q", clean.as_str())])
            .send()
            .await
            .map_err(|e| AutodubError::Network(e.to_string()))?;

        if resp.status().as_u16() == 429 {
            self.mark_cooldown("google", 90);
            return Err(AutodubError::Translation("Google Translate HTTP 429".into()));
        }
        if !resp.status().is_success() {
            return Err(AutodubError::Translation(format!(
                "Google Translate HTTP {}",
                resp.status()
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AutodubError::ParseError(e.to_string()))?;

        Ok(extract_google_segments(&json))
    }

    #[cfg(feature = "network")]
    async fn translate_single_mymemory(
        &self,
        text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<String> {
        let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if clean.is_empty() {
            return Ok(String::new());
        }

        let sl = if source_lang.is_empty() || source_lang == "auto" {
            "en"
        } else {
            source_lang.split('-').next().unwrap_or("en")
        };
        let tl = if target_lang == "zh-CN" || target_lang == "zh-TW" {
            target_lang
        } else {
            target_lang.split('-').next().unwrap_or("en")
        };
        let pair = format!("{sl}|{tl}");

        let url = format!(
            "https://api.mymemory.translated.net/get?langpair={}&q={}",
            urlencoding::encode(&pair),
            urlencoding::encode(&clean)
        );

        let resp = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| AutodubError::Network(e.to_string()))?;

        if resp.status().as_u16() == 429 {
            self.mark_cooldown("mymemory", 90);
            return Err(AutodubError::Translation("MyMemory HTTP 429".into()));
        }
        if !resp.status().is_success() {
            return Err(AutodubError::Translation(format!(
                "MyMemory HTTP {}",
                resp.status()
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AutodubError::ParseError(e.to_string()))?;

        if let Some(status) = json.get("responseStatus").and_then(|v| v.as_u64()) {
            if status != 200 {
                return Err(AutodubError::Translation(format!(
                    "MyMemory status {status}"
                )));
            }
        }

        let translated = json
            .pointer("/responseData/translatedText")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        if translated.is_empty() || translated.to_uppercase().contains("MYMEMORY WARNING") {
            self.mark_cooldown("mymemory", 120);
            return Err(AutodubError::Translation(
                "MyMemory returned empty or quota warning".into(),
            ));
        }

        Ok(translated)
    }
}

#[cfg(feature = "network")]
fn bing_ig_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"IG:"([^"]+)""#).expect("valid bing ig regex"))
}

#[cfg(feature = "network")]
fn bing_params_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"params_AbusePreventionHelper\s*=\s*\[(\d+),"([^"]+)",(\d+)\]"#)
            .expect("valid bing params regex")
    })
}

#[cfg(feature = "network")]
fn parse_bing_tokens(html: &str) -> Result<BingSession> {
    let ig = bing_ig_re()
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .ok_or_else(|| AutodubError::Translation("Missing Bing IG token".into()))?;
    let params = bing_params_re()
        .captures(html)
        .ok_or_else(|| AutodubError::Translation("Missing Bing abuse prevention token".into()))?;
    let key = params[1].to_string();
    let token = params[2].to_string();

    Ok(BingSession {
        ig,
        key,
        token,
        fetched_at: Instant::now(),
    })
}

pub fn map_bing_lang(code: &str, is_source: bool) -> String {
    let trimmed = code.trim();
    if is_source && (trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto")) {
        return "auto-detect".to_string();
    }
    let norm = normalize_lang_code(trimmed);
    match norm.as_str() {
        "zh-CN" => "zh-Hans".to_string(),
        "zh-TW" => "zh-Hant".to_string(),
        other => other.to_string(),
    }
}

pub fn join_indexed_batch(non_empty: &[(usize, &str)]) -> String {
    let mut out = String::new();
    for (idx, (_, line)) in non_empty.iter().enumerate() {
        if idx > 0 {
            out.push_str(&format!("\n---{}---\n", idx - 1));
        }
        out.push_str(line);
    }
    out
}

pub fn split_indexed_batch(block: &str, expected_len: usize) -> Option<Vec<String>> {
    if expected_len == 0 {
        return Some(Vec::new());
    }
    if expected_len == 1 {
        return Some(vec![block.trim().to_string()]);
    }

    let mut remaining = block;
    let mut parts = Vec::with_capacity(expected_len);
    for i in 0..expected_len - 1 {
        let marker = format!("---{i}---");
        let pos = remaining.find(&marker)?;
        let seg = remaining[..pos].trim().to_string();
        parts.push(seg);
        remaining = &remaining[pos + marker.len()..];
    }
    parts.push(remaining.trim().to_string());
    Some(parts)
}

pub fn extract_clients5_text(json: &serde_json::Value) -> String {
    if let Some(s) = json.as_str() {
        return s.trim().to_string();
    }
    if let Some(arr) = json.as_array() {
        let mut parts = Vec::with_capacity(arr.len());
        for item in arr {
            if let Some(s) = item.as_str() {
                parts.push(s.trim().to_string());
            } else if let Some(s) = item.get(0).and_then(|v| v.as_str()) {
                parts.push(s.trim().to_string());
            }
        }
        return parts.join("\n").trim().to_string();
    }
    String::new()
}

pub fn language_english_name(code: &str) -> &'static str {
    match normalize_lang_code(code).as_str() {
        "vi" => "Vietnamese",
        "en" => "English",
        "ko" => "Korean",
        "ja" => "Japanese",
        "zh-CN" => "Simplified Chinese",
        "zh-TW" => "Traditional Chinese",
        "fr" => "French",
        "de" => "German",
        "es" => "Spanish",
        "pt" => "Portuguese",
        "th" => "Thai",
        "id" => "Indonesian",
        "ru" => "Russian",
        "hi" => "Hindi",
        "ar" => "Arabic",
        _ => "Vietnamese",
    }
}

pub fn extract_google_segments(json: &serde_json::Value) -> String {
    let Some(parts) = json.get(0).and_then(|v| v.as_array()) else {
        return String::new();
    };
    let mut out = String::new();
    for part in parts {
        if let Some(seg) = part.get(0).and_then(|s| s.as_str()) {
            out.push_str(seg);
        }
    }
    out.trim().to_string()
}

#[async_trait]
impl TranslatorEngine for FreeTranslator {
    fn name(&self) -> &'static str {
        "free_bing_google_mymemory"
    }

    async fn translate_batch(
        &self,
        texts: &[String],
        source_lang: &str,
        target_lang: &str,
    ) -> Result<Vec<String>> {
        let normalized: Vec<String> = texts
            .iter()
            .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect();

        let non_empty: Vec<(usize, &str)> = normalized
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.is_empty())
            .map(|(i, t)| (i, t.as_str()))
            .collect();

        if non_empty.is_empty() {
            return Ok(normalized);
        }

        #[cfg(not(feature = "network"))]
        {
            let _ = (source_lang, target_lang);
            return Err(AutodubError::Translation(
                "Network feature is disabled in autodub-core".into(),
            ));
        }

        #[cfg(feature = "network")]
        {
            let mut results = vec![String::new(); normalized.len()];

            if self.is_local_preferred() {
                if let Some((endpoint, model)) = self.current_local_llm() {
                    if let Ok(local_lines) = self
                        .translate_batch_local_llm(&endpoint, &model, &non_empty, source_lang, target_lang)
                        .await
                    {
                        if local_lines.len() == non_empty.len() {
                            for ((orig_idx, _), tr) in non_empty.iter().zip(local_lines.into_iter()) {
                                results[*orig_idx] = tr;
                            }
                            return Ok(results);
                        }
                    }
                }
            }

            // 1. Try fast Google dict-chrome-ex (`clients5.google.com` - independent quota pool)
            if self.is_cooled_down("google_c5") {
                if non_empty.len() == 1 {
                    if let Ok(tr) = self
                        .translate_single_google_c5(non_empty[0].1, source_lang, target_lang)
                        .await
                    {
                        results[non_empty[0].0] = tr;
                        return Ok(results);
                    }
                } else {
                    let joined = non_empty
                        .iter()
                        .map(|(_, t)| *t)
                        .collect::<Vec<_>>()
                        .join("\n");
                    if let Ok(block) = self
                        .translate_single_google_c5(&joined, source_lang, target_lang)
                        .await
                    {
                        let lines: Vec<&str> = block.lines().map(str::trim).collect();
                        if lines.len() == non_empty.len() {
                            for ((orig_idx, orig_text), line) in non_empty.iter().zip(lines.iter()) {
                                results[*orig_idx] = if line.is_empty() {
                                    (*orig_text).to_string()
                                } else {
                                    (*line).to_string()
                                };
                            }
                            return Ok(results);
                        }
                    }
                }
            }

            // 2. Google GTX (`translate.googleapis.com`)
            if self.is_cooled_down("google") {
                if non_empty.len() == 1 {
                    if let Ok(tr) = self
                        .translate_single_google(non_empty[0].1, source_lang, target_lang)
                        .await
                    {
                        results[non_empty[0].0] = tr;
                        return Ok(results);
                    }
                } else {
                    let joined = non_empty
                        .iter()
                        .map(|(_, t)| *t)
                        .collect::<Vec<_>>()
                        .join("\n");
                    if let Ok(block) = self
                        .translate_single_google(&joined, source_lang, target_lang)
                        .await
                    {
                        let lines: Vec<&str> = block.lines().map(str::trim).collect();
                        if lines.len() == non_empty.len() {
                            for ((orig_idx, orig_text), line) in non_empty.iter().zip(lines.iter()) {
                                results[*orig_idx] = if line.is_empty() {
                                    (*orig_text).to_string()
                                } else {
                                    (*line).to_string()
                                };
                            }
                            return Ok(results);
                        }
                    }
                }
            }

            // 3. Microsoft Bing Translator fallback
            if self.is_cooled_down("bing") {
                if let Ok(bing_lines) = self
                    .translate_batch_bing(&non_empty, source_lang, target_lang)
                    .await
                {
                    if bing_lines.len() == non_empty.len() {
                        for ((orig_idx, _), tr) in non_empty.iter().zip(bing_lines.into_iter()) {
                            results[*orig_idx] = tr;
                        }
                        return Ok(results);
                    }
                }
            }

            // 4. Local AI fallback when Cloud providers are rate-limited / down
            if !self.is_local_preferred() {
                if let Some((endpoint, model)) = self.current_local_llm() {
                    if let Ok(local_lines) = self
                        .translate_batch_local_llm(&endpoint, &model, &non_empty, source_lang, target_lang)
                        .await
                    {
                        if local_lines.len() == non_empty.len() {
                            for ((orig_idx, _), tr) in non_empty.iter().zip(local_lines.into_iter()) {
                                results[*orig_idx] = tr;
                            }
                            return Ok(results);
                        }
                    }
                }
            }

            // 5. Per-line last-resort fallback across C5 / GTX / MyMemory
            let mut any_ok = false;
            for (orig_idx, text) in non_empty {
                let mut translated = None;
                if self.is_cooled_down("google_c5") {
                    if let Ok(t) = self.translate_single_google_c5(text, source_lang, target_lang).await {
                        translated = Some(t);
                    }
                }
                if translated.is_none() && self.is_cooled_down("google") {
                    if let Ok(t) = self.translate_single_google(text, source_lang, target_lang).await {
                        translated = Some(t);
                    }
                }
                if translated.is_none() && self.is_cooled_down("mymemory") {
                    if let Ok(t) = self
                        .translate_single_mymemory(text, source_lang, target_lang)
                        .await
                    {
                        translated = Some(t);
                    }
                }
                if let Some(t) = translated {
                    any_ok = true;
                    results[orig_idx] = t;
                } else {
                    results[orig_idx] = String::new();
                }
            }

            if !any_ok {
                return Err(AutodubError::Translation(
                    "All translation providers are temporarily rate-limited or unreachable".into(),
                ));
            }
            Ok(results)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_google_gtx_response_shape() {
        let val = serde_json::json!([
            [["Xin chào ", "Hello ", null, null, 1], ["thế giới", "world", null, null, 1]],
            null,
            "en"
        ]);
        assert_eq!(extract_google_segments(&val), "Xin chào thế giới");
    }

    #[test]
    fn parses_clients5_single_and_array_shapes() {
        let s = serde_json::json!("Xin chào thế giới");
        assert_eq!(extract_clients5_text(&s), "Xin chào thế giới");
        let a = serde_json::json!(["Câu một", "Câu hai"]);
        assert_eq!(extract_clients5_text(&a), "Câu một\nCâu hai");
    }

    #[test]
    fn maps_bing_langs_and_roundtrips_batch_markers() {
        assert_eq!(map_bing_lang("auto", true), "auto-detect");
        assert_eq!(map_bing_lang("en-US", true), "en");
        assert_eq!(map_bing_lang("zh-CN", false), "zh-Hans");
        assert_eq!(map_bing_lang("vi-VN", false), "vi");

        let items = [(0, "First"), (1, "Second"), (2, "Third")];
        let joined = join_indexed_batch(&items);
        let parsed = split_indexed_batch(&joined, 3).unwrap();
        assert_eq!(parsed, vec!["First", "Second", "Third"]);
    }
}
