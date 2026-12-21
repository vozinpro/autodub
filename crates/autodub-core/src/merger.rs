use std::sync::OnceLock;

use regex::Regex;

use crate::models::{Cue, MergedSegment};

const ABBREVIATIONS: &[&str] = &[
    "mr.", "mrs.", "ms.", "dr.", "prof.", "sr.", "jr.", "st.",
    "vs.", "etc.", "e.g.", "i.e.", "u.s.", "u.k.", "no.", "fig.",
    "inc.", "ltd.", "co.", "dept.", "est.", "approx.",
];

fn music_block_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[♪♫♬♩]+").expect("valid music regex"))
}

fn bracket_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[[^\]]{1,45}\]").expect("valid bracket regex"))
}

fn paren_sfx_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\((music|applause|laughter|laughing|cheering|cheers|sigh|sighs|groan|groans|inaudible|sound|audio|singing|instrumental|bgm|sfx|crowd|âm nhạc|nhạc|nhạc nền|tiếng nhạc|vỗ tay|tiếng vỗ tay|cười|tiếng cười|reo hò|thở dài|âm thanh|hát|giai điệu|im lặng)[^)]*\)")
            .expect("valid paren sfx regex")
    })
}

fn leading_bare_sfx_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:(?:âm nhạc|nhạc nền|tiếng nhạc|tiếng vỗ tay|tiếng cười|tiếng reo hò|vỗ tay|hiệu ứng âm thanh|music|background music|instrumental|applause|laughter|cheering|sound effects?|bgm|sfx)(?:\s*(?:…|\.{2,}|[:\-—.!]+)\s*|\s*$))+")
            .expect("valid leading bare sfx regex")
    })
}

fn trailing_bare_sfx_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|\s)(?:âm nhạc|nhạc nền|tiếng nhạc|music|applause|bgm)\s*(?:…|\.{2,})?\s*$")
            .expect("valid trailing bare sfx regex")
    })
}

fn punct_only_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[♪♫♬♩\s.,!?;:\-—…]+$").expect("valid punct only regex"))
}

fn sentence_stop_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"[.!?…]["'”’)\]]*$"#).expect("valid sentence stop regex"))
}

fn decimal_end_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\d\.$").expect("valid decimal regex"))
}

fn clause_stop_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"[,;:\-—]["'”’)\]]*$"#).expect("valid clause stop regex"))
}

pub fn clean_cue_text(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let stripped = raw.replace(['\u{200B}', '\u{200C}', '\u{200D}', '\u{FEFF}'], "");
    let s1 = music_block_re().replace_all(&stripped, " ");
    let s2 = bracket_tag_re().replace_all(&s1, " ");
    let s3 = paren_sfx_re().replace_all(&s2, " ");
    let s4 = s3.trim_start().strip_prefix(">>").unwrap_or(&s3);
    let compact_pre = s4.split_whitespace().collect::<Vec<_>>().join(" ");
    let s5 = leading_bare_sfx_re().replace(&compact_pre, "");
    let s6 = trailing_bare_sfx_re().replace(s5.trim(), "");
    let compact = s6.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.is_empty() || punct_only_re().is_match(&compact) {
        String::new()
    } else {
        compact
    }
}

fn strip_word_overlap(prev_text: &str, curr_text: &str) -> String {
    if prev_text.is_empty() || curr_text.is_empty() {
        return curr_text.to_string();
    }
    let prev_lower = prev_text.to_lowercase();
    let curr_lower = curr_text.to_lowercase();

    if curr_lower == prev_lower {
        return String::new();
    }
    if curr_lower.starts_with(&(prev_lower.clone() + " ")) {
        return curr_text
            .get(prev_text.len()..)
            .unwrap_or("")
            .trim()
            .to_string();
    }

    let prev_words: Vec<&str> = prev_text.split_whitespace().collect();
    let curr_words: Vec<&str> = curr_text.split_whitespace().collect();
    let max_check = 8.min(prev_words.len()).min(curr_words.len());

    for k in (2..=max_check).rev() {
        let prev_tail = prev_words[prev_words.len() - k..].join(" ").to_lowercase();
        let curr_head = curr_words[..k].join(" ").to_lowercase();
        if prev_tail == curr_head {
            return curr_words[k..].join(" ");
        }
    }
    curr_text.to_string()
}

fn ends_with_sentence_stop(text: &str) -> bool {
    let trimmed = text.trim();
    if !sentence_stop_re().is_match(trimmed) || decimal_end_re().is_match(trimmed) {
        return false;
    }
    let Some(last_word) = trimmed.split_whitespace().last() else {
        return true;
    };
    let clean_word = last_word
        .to_lowercase()
        .trim_end_matches(['"', '\'', '”', '’', ')', ']'])
        .to_string();

    if ABBREVIATIONS.contains(&clean_word.as_str()) {
        return false;
    }
    if clean_word.len() == 2 && clean_word.ends_with('.') && clean_word.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    true
}

fn ends_with_clause_stop(text: &str) -> bool {
    clause_stop_re().is_match(text.trim())
}

/// Merges fragmented subtitle cues into natural sentence segments ready for translation and TTS.
pub fn merge_cues(raw_cues: &[Cue], already_target_lang: bool) -> Vec<MergedSegment> {
    if raw_cues.is_empty() {
        return Vec::new();
    }

    let mut cleaned: Vec<Cue> = Vec::with_capacity(raw_cues.len());
    for cue in raw_cues {
        let mut text = clean_cue_text(&cue.text);
        if text.is_empty() {
            continue;
        }
        let start_ms = cue.start_ms;
        let mut end_ms = if cue.end_ms > start_ms {
            cue.end_ms
        } else {
            start_ms + 2000
        };

        if let Some(prev) = cleaned.last_mut() {
            if start_ms <= prev.end_ms + 150 {
                text = strip_word_overlap(&prev.text, &text);
                if text.is_empty() {
                    prev.end_ms = prev.end_ms.max(end_ms);
                    continue;
                }
            }
            if prev.end_ms > start_ms {
                prev.end_ms = start_ms.max(prev.start_ms + 200);
            }
        }

        if end_ms <= start_ms {
            end_ms = start_ms + 1500;
        }
        cleaned.push(Cue {
            start_ms,
            end_ms,
            text,
        });
    }

    if cleaned.is_empty() {
        return Vec::new();
    }

    let mut merged = Vec::new();
    let mut buf_text = String::new();
    let mut buf_start_ms: u64 = 0;
    let mut buf_end_ms: u64 = 0;

    let flush = |merged: &mut Vec<MergedSegment>,
                 buf_text: &mut String,
                 buf_start_ms: &mut u64,
                 buf_end_ms: &mut u64| {
        let final_str = buf_text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !final_str.is_empty() {
            let id = merged.len();
            merged.push(MergedSegment {
                id,
                start_ms: *buf_start_ms,
                end_ms: (*buf_end_ms).max(*buf_start_ms + 1000),
                text_translated: if already_target_lang {
                    Some(final_str.clone())
                } else {
                    None
                },
                text_src: final_str,
                speaker_id: None,
            });
        }
        buf_text.clear();
        *buf_start_ms = 0;
        *buf_end_ms = 0;
    };

    for i in 0..cleaned.len() {
        let cue = &cleaned[i];
        let next = cleaned.get(i + 1);

        if buf_text.is_empty() {
            buf_start_ms = cue.start_ms;
            buf_text.push_str(&cue.text);
            buf_end_ms = cue.end_ms;
        } else {
            buf_text.push(' ');
            buf_text.push_str(&cue.text);
            buf_end_ms = buf_end_ms.max(cue.end_ms);
        }

        let word_count = buf_text.split_whitespace().count();
        let gap_to_next_ms = next.map_or(99_999, |n| n.start_ms.saturating_sub(buf_end_ms));
        let duration_ms = buf_end_ms.saturating_sub(buf_start_ms);

        let should_flush = ends_with_sentence_stop(&buf_text)
            || buf_text.len() >= 115
            || (buf_text.len() >= 75 && ends_with_clause_stop(&buf_text))
            || (gap_to_next_ms >= 550 && (word_count >= 3 || ends_with_clause_stop(&buf_text)))
            || (duration_ms >= 5_500 && word_count >= 5);

        if should_flush {
            flush(&mut merged, &mut buf_text, &mut buf_start_ms, &mut buf_end_ms);
        }
    }

    flush(&mut merged, &mut buf_text, &mut buf_start_ms, &mut buf_end_ms);

    for i in 0..merged.len().saturating_sub(1) {
        let next_start = merged[i + 1].start_ms;
        if merged[i].end_ms > next_start {
            merged[i].end_ms = next_start.max(merged[i].start_ms + 600);
        }
    }

    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_fragments_into_sentences_and_strips_overlap() {
        let cues = vec![
            Cue { start_ms: 0, end_ms: 1500, text: "[Music] >> Welcome Dr.".to_string() },
            Cue { start_ms: 1500, end_ms: 3000, text: "Smith to CS224R today.".to_string() },
            Cue { start_ms: 3100, end_ms: 5000, text: "Let's learn reinforcement learning".to_string() },
            Cue { start_ms: 5050, end_ms: 7000, text: "learn reinforcement learning from scratch.".to_string() },
        ];
        let segs = merge_cues(&cues, false);
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].text_src, "Welcome Dr. Smith to CS224R today.");
        assert_eq!(segs[1].text_src, "Let's learn reinforcement learning from scratch.");
    }

    #[test]
    fn strips_music_and_sfx_labels_without_harming_real_speech() {
        assert_eq!(clean_cue_text("âm nhạc..."), "");
        assert_eq!(clean_cue_text("Âm nhạc... Xin chào các bạn"), "Xin chào các bạn");
        assert_eq!(clean_cue_text("(âm nhạc) Hôm nay chúng ta học Rust"), "Hôm nay chúng ta học Rust");
        assert_eq!(clean_cue_text("[Âm nhạc] ♪ Chào mừng ♪"), "Chào mừng");
        assert_eq!(clean_cue_text("♪ Hello world"), "Hello world");
        assert_eq!(clean_cue_text("Music... Let's begin."), "Let's begin.");
        assert_eq!(
            clean_cue_text("Âm nhạc giúp con người thư giãn mỗi ngày."),
            "Âm nhạc giúp con người thư giãn mỗi ngày."
        );
    }
}
