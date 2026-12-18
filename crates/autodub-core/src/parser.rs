use std::sync::OnceLock;

use quick_xml::events::Event;
use quick_xml::Reader;
use regex::Regex;
use serde::Deserialize;

use crate::models::{AutodubError, Cue, Result};

fn hex_entity_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"&#x([0-9a-fA-F]+);").expect("valid hex entity regex"))
}

fn dec_entity_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"&#(\d+);").expect("valid dec entity regex"))
}

fn html_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<[^>]+>").expect("valid tag regex"))
}

fn srt_header_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?m)^\d+\s*\r?\n\d{1,2}:\d{2}:\d{2}[,.]\d{3}\s+-->")
            .expect("valid srt header regex")
    })
}

pub fn decode_entities(input: &str) -> String {
    if input.is_empty() || !input.contains('&') {
        return input.to_string();
    }

    let step1 = hex_entity_re().replace_all(input, |caps: &regex::Captures<'_>| {
        u32::from_str_radix(&caps[1], 16)
            .ok()
            .and_then(char::from_u32)
            .map(|c| c.to_string())
            .unwrap_or_default()
    });

    let step2 = dec_entity_re().replace_all(&step1, |caps: &regex::Captures<'_>| {
        caps[1]
            .parse::<u32>()
            .ok()
            .and_then(char::from_u32)
            .map(|c| c.to_string())
            .unwrap_or_default()
    });

    step2
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

#[derive(Deserialize)]
struct Json3Doc {
    #[serde(default)]
    events: Vec<Json3Event>,
}

#[derive(Deserialize)]
struct Json3Event {
    #[serde(rename = "tStartMs", default)]
    t_start_ms: Option<u64>,
    #[serde(rename = "dDurationMs", default)]
    d_duration_ms: Option<u64>,
    #[serde(default)]
    segs: Vec<Json3Seg>,
}

#[derive(Deserialize)]
struct Json3Seg {
    #[serde(default)]
    utf8: Option<String>,
}

pub fn parse_json3(raw_text: &str) -> Result<Vec<Cue>> {
    let doc: Json3Doc = serde_json::from_str(raw_text)
        .map_err(|e| AutodubError::ParseError(format!("JSON3 parse error: {e}")))?;

    let mut cues = Vec::with_capacity(doc.events.len());
    for ev in doc.events {
        if ev.segs.is_empty() {
            continue;
        }
        let joined: String = ev
            .segs
            .into_iter()
            .filter_map(|s| s.utf8)
            .collect::<Vec<_>>()
            .join("");
        let clean = decode_entities(&joined)
            .replace(['\r', '\n'], " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if clean.is_empty() {
            continue;
        }
        let start_ms = ev.t_start_ms.unwrap_or(0);
        let dur_ms = ev.d_duration_ms.unwrap_or(0);
        let end_ms = if dur_ms > 0 {
            start_ms + dur_ms
        } else {
            start_ms + 2500
        };
        cues.push(Cue {
            start_ms,
            end_ms,
            text: clean,
        });
    }
    Ok(cues)
}

pub fn parse_xml_captions(raw_text: &str) -> Result<Vec<Cue>> {
    let mut reader = Reader::from_str(raw_text);
    reader.config_mut().trim_text(false);

    let mut srv1_cues = Vec::new();
    let mut srv3_cues = Vec::new();

    let mut in_text = false;
    let mut in_p = false;
    let mut cur_start_ms: u64 = 0;
    let mut cur_dur_ms: u64 = 2500;
    let mut cur_buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.local_name();
                if name.as_ref() == b"text" {
                    in_text = true;
                    cur_buf.clear();
                    let mut start_sec = 0.0_f64;
                    let mut dur_sec = 2.5_f64;
                    for attr in e.attributes().flatten() {
                        let key = attr.key.local_name();
                        let val = attr.unescape_value().unwrap_or_default();
                        if key.as_ref() == b"start" {
                            start_sec = val.parse::<f64>().unwrap_or(0.0).max(0.0);
                        } else if key.as_ref() == b"dur" {
                            let parsed = val.parse::<f64>().unwrap_or(2.5);
                            dur_sec = if parsed > 0.0 { parsed } else { 2.5 };
                        }
                    }
                    cur_start_ms = (start_sec * 1000.0).round() as u64;
                    cur_dur_ms = (dur_sec * 1000.0).round() as u64;
                } else if name.as_ref() == b"p" {
                    in_p = true;
                    cur_buf.clear();
                    cur_start_ms = 0;
                    cur_dur_ms = 2500;
                    for attr in e.attributes().flatten() {
                        let key = attr.key.local_name();
                        let val = attr.unescape_value().unwrap_or_default();
                        if key.as_ref() == b"t" {
                            cur_start_ms = val.parse::<u64>().unwrap_or(0);
                        } else if key.as_ref() == b"d" {
                            let parsed = val.parse::<u64>().unwrap_or(2500);
                            cur_dur_ms = if parsed > 0 { parsed } else { 2500 };
                        }
                    }
                }
            }
            Ok(Event::Text(t)) if in_text || in_p => {
                if let Ok(unescaped) = t.unescape() {
                    cur_buf.push_str(&unescaped);
                }
            }
            Ok(Event::CData(t)) if in_text || in_p => {
                if let Ok(s) = std::str::from_utf8(t.as_ref()) {
                    cur_buf.push_str(s);
                }
            }
            Ok(Event::End(e)) => {
                let name = e.local_name();
                if name.as_ref() == b"text" && in_text {
                    in_text = false;
                    let text = decode_entities(&cur_buf)
                        .replace(['\r', '\n'], " ")
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    if !text.is_empty() {
                        srv1_cues.push(Cue {
                            start_ms: cur_start_ms,
                            end_ms: cur_start_ms + cur_dur_ms.max(1),
                            text,
                        });
                    }
                } else if name.as_ref() == b"p" && in_p {
                    in_p = false;
                    let text = decode_entities(&cur_buf)
                        .replace(['\r', '\n'], " ")
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    if !text.is_empty() {
                        srv3_cues.push(Cue {
                            start_ms: cur_start_ms,
                            end_ms: cur_start_ms + cur_dur_ms.max(1),
                            text,
                        });
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(AutodubError::ParseError(format!(
                    "XML caption parse error: {e}"
                )));
            }
            _ => {}
        }
    }

    if !srv1_cues.is_empty() {
        Ok(srv1_cues)
    } else {
        Ok(srv3_cues)
    }
}

fn parse_timestamp_ms(ts: &str) -> u64 {
    let normalized = ts.trim().replace(',', ".");
    let parts: Vec<&str> = normalized.split(':').collect();
    let sec = match parts.as_slice() {
        [h, m, s] => {
            let hh = h.parse::<f64>().unwrap_or(0.0);
            let mm = m.parse::<f64>().unwrap_or(0.0);
            let ss = s.parse::<f64>().unwrap_or(0.0);
            hh * 3600.0 + mm * 60.0 + ss
        }
        [m, s] => {
            let mm = m.parse::<f64>().unwrap_or(0.0);
            let ss = s.parse::<f64>().unwrap_or(0.0);
            mm * 60.0 + ss
        }
        _ => 0.0,
    };
    if sec.is_finite() && sec >= 0.0 {
        (sec * 1000.0).round() as u64
    } else {
        0
    }
}

pub fn parse_vtt_or_srt_captions(raw_text: &str) -> Vec<Cue> {
    let normalized = raw_text.trim_start_matches('\u{FEFF}').replace('\r', "");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut cues = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i].trim();
        if !line.contains("-->") {
            i += 1;
            continue;
        }
        if let Some((start_str, end_raw)) = line.split_once("-->") {
            let end_str = end_raw.split_whitespace().next().unwrap_or("");
            let start_ms = parse_timestamp_ms(start_str);
            let parsed_end = parse_timestamp_ms(end_str);
            let end_ms = parsed_end.max(start_ms + 500);

            let mut text_lines = Vec::new();
            while i + 1 < lines.len() && !lines[i + 1].trim().is_empty() {
                i += 1;
                let cleaned = html_tag_re().replace_all(lines[i], "").trim().to_string();
                if !cleaned.is_empty() {
                    text_lines.push(cleaned);
                }
            }
            let text = decode_entities(&text_lines.join(" ").trim());
            if !text.is_empty() {
                cues.push(Cue {
                    start_ms,
                    end_ms,
                    text,
                });
            }
        }
        i += 1;
    }

    cues
}

pub fn parse_caption_body(raw_text: &str) -> Result<Vec<Cue>> {
    let trimmed = raw_text.trim_start_matches('\u{FEFF}').trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if trimmed.starts_with('{') {
        return parse_json3(trimmed);
    }
    if trimmed.starts_with('<') {
        return parse_xml_captions(trimmed);
    }
    if trimmed.starts_with("WEBVTT") || srt_header_re().is_match(trimmed) || trimmed.contains("-->") {
        return Ok(parse_vtt_or_srt_captions(trimmed));
    }
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_json3_captions() {
        let json3 = r#"{"events":[{"tStartMs":1000,"dDurationMs":2200,"segs":[{"utf8":"Hello "},{"utf8":"world &amp; Rust"}]}]}"#;
        let cues = parse_caption_body(json3).unwrap();
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].start_ms, 1000);
        assert_eq!(cues[0].end_ms, 3200);
        assert_eq!(cues[0].text, "Hello world & Rust");
    }

    #[test]
    fn parses_srv1_and_srv3_xml() {
        let srv1 = r#"<transcript><text start="1.5" dur="2.0">First line &#39;ok&#39;</text></transcript>"#;
        let cues1 = parse_caption_body(srv1).unwrap();
        assert_eq!(cues1.len(), 1);
        assert_eq!(cues1[0].start_ms, 1500);
        assert_eq!(cues1[0].end_ms, 3500);
        assert_eq!(cues1[0].text, "First line 'ok'");

        let srv3 = r#"<timedtext><body><p t="2000" d="1800"><s>Hello </s><s>YouTube</s></p></body></timedtext>"#;
        let cues3 = parse_caption_body(srv3).unwrap();
        assert_eq!(cues3.len(), 1);
        assert_eq!(cues3[0].start_ms, 2000);
        assert_eq!(cues3[0].end_ms, 3800);
        assert_eq!(cues3[0].text, "Hello YouTube");
    }

    #[test]
    fn parses_vtt_and_srt() {
        let vtt = "WEBVTT\n\n00:00:01.000 --> 00:00:03.250 align:start\n<i>Line one</i>\n";
        let cues_vtt = parse_caption_body(vtt).unwrap();
        assert_eq!(cues_vtt.len(), 1);
        assert_eq!(cues_vtt[0].text, "Line one");

        let srt = "1\n00:00:04,000 --> 00:00:06,500\nLine two\n";
        let cues_srt = parse_caption_body(srt).unwrap();
        assert_eq!(cues_srt.len(), 1);
        assert_eq!(cues_srt[0].start_ms, 4000);
        assert_eq!(cues_srt[0].end_ms, 6500);
    }
}
