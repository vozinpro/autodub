use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageInfo {
    pub code: &'static str,
    pub label: &'static str,
    pub short: &'static str,
    pub bcp47: &'static str,
    pub chars_per_sec: f32,
}

pub const SUPPORTED_LANGUAGES: &[LanguageInfo] = &[
    LanguageInfo { code: "vi", label: "Tiếng Việt", short: "VI", bcp47: "vi-VN", chars_per_sec: 15.5 },
    LanguageInfo { code: "en", label: "English", short: "EN", bcp47: "en-US", chars_per_sec: 16.0 },
    LanguageInfo { code: "ko", label: "한국어", short: "KO", bcp47: "ko-KR", chars_per_sec: 6.5 },
    LanguageInfo { code: "ja", label: "日本語", short: "JA", bcp47: "ja-JP", chars_per_sec: 6.5 },
    LanguageInfo { code: "zh-CN", label: "中文 (简体)", short: "ZH", bcp47: "zh-CN", chars_per_sec: 5.5 },
    LanguageInfo { code: "zh-TW", label: "中文 (繁體)", short: "ZH", bcp47: "zh-TW", chars_per_sec: 5.5 },
    LanguageInfo { code: "fr", label: "Français", short: "FR", bcp47: "fr-FR", chars_per_sec: 15.5 },
    LanguageInfo { code: "de", label: "Deutsch", short: "DE", bcp47: "de-DE", chars_per_sec: 15.0 },
    LanguageInfo { code: "es", label: "Español", short: "ES", bcp47: "es-ES", chars_per_sec: 16.0 },
    LanguageInfo { code: "pt", label: "Português", short: "PT", bcp47: "pt-BR", chars_per_sec: 15.5 },
    LanguageInfo { code: "th", label: "ไทย", short: "TH", bcp47: "th-TH", chars_per_sec: 12.0 },
    LanguageInfo { code: "id", label: "Bahasa Indonesia", short: "ID", bcp47: "id-ID", chars_per_sec: 15.5 },
    LanguageInfo { code: "ru", label: "Русский", short: "RU", bcp47: "ru-RU", chars_per_sec: 14.0 },
    LanguageInfo { code: "hi", label: "हिन्दी", short: "HI", bcp47: "hi-IN", chars_per_sec: 13.0 },
    LanguageInfo { code: "ar", label: "العربية", short: "AR", bcp47: "ar-SA", chars_per_sec: 13.0 },
];

pub fn normalize_lang_code(raw: &str) -> String {
    let trimmed = raw.trim().replace('_', "-");
    if trimmed.is_empty() {
        return "en".to_string();
    }
    let lower = trimmed.to_lowercase();
    if lower == "zh-tw"
        || lower == "zh-hk"
        || lower == "zh-hant"
        || lower.starts_with("zh-hant-")
    {
        return "zh-TW".to_string();
    }
    if lower == "zh"
        || lower == "zh-cn"
        || lower == "zh-sg"
        || lower == "zh-hans"
        || lower.starts_with("zh-hans-")
    {
        return "zh-CN".to_string();
    }
    lower.split('-').next().unwrap_or("en").to_string()
}

pub fn get_base_lang(code: &str) -> String {
    code.trim()
        .to_lowercase()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_string()
}

pub fn get_language_info(code: &str) -> LanguageInfo {
    let norm = normalize_lang_code(code);
    if let Some(exact) = SUPPORTED_LANGUAGES
        .iter()
        .find(|l| l.code.eq_ignore_ascii_case(&norm))
    {
        return exact.clone();
    }
    let base = get_base_lang(&norm);
    if let Some(by_base) = SUPPORTED_LANGUAGES
        .iter()
        .find(|l| get_base_lang(l.code) == base)
    {
        return by_base.clone();
    }
    SUPPORTED_LANGUAGES[1].clone()
}

pub fn matches_language(lang_a: &str, lang_b: &str) -> bool {
    if lang_a.trim().is_empty() || lang_b.trim().is_empty() {
        return false;
    }
    let a_norm = normalize_lang_code(lang_a).to_lowercase();
    let b_norm = normalize_lang_code(lang_b).to_lowercase();
    if a_norm == b_norm {
        return true;
    }
    get_base_lang(&a_norm) == get_base_lang(&b_norm)
}

fn is_vi_diacritic(c: char) -> bool {
    matches!(
        c,
        'ă' | 'â' | 'đ' | 'ê' | 'ô' | 'ơ' | 'ư'
            | 'à' | 'á' | 'ạ' | 'ả' | 'ã'
            | 'ầ' | 'ấ' | 'ậ' | 'ẩ' | 'ẫ'
            | 'ằ' | 'ắ' | 'ặ' | 'ẳ' | 'ẵ'
            | 'è' | 'é' | 'ẹ' | 'ẻ' | 'ẽ'
            | 'ề' | 'ế' | 'ệ' | 'ể' | 'ễ'
            | 'ì' | 'í' | 'ị' | 'ỉ' | 'ĩ'
            | 'ò' | 'ó' | 'ọ' | 'ỏ' | 'õ'
            | 'ồ' | 'ố' | 'ộ' | 'ổ' | 'ỗ'
            | 'ờ' | 'ớ' | 'ợ' | 'ở' | 'ỡ'
            | 'ù' | 'ú' | 'ụ' | 'ủ' | 'ũ'
            | 'ừ' | 'ứ' | 'ự' | 'ử' | 'ữ'
            | 'ỳ' | 'ý' | 'ỵ' | 'ỷ' | 'ỹ'
            | 'Ă' | 'Â' | 'Đ' | 'Ê' | 'Ô' | 'Ơ' | 'Ư'
            | 'À' | 'Á' | 'Ạ' | 'Ả' | 'Ã'
            | 'Ầ' | 'Ấ' | 'Ậ' | 'Ẩ' | 'Ẫ'
            | 'Ằ' | 'Ắ' | 'Ặ' | 'Ẳ' | 'Ẵ'
            | 'È' | 'É' | 'Ẹ' | 'Ẻ' | 'Ẽ'
            | 'Ề' | 'Ế' | 'Ệ' | 'Ể' | 'Ễ'
            | 'Ì' | 'Í' | 'Ị' | 'Ỉ' | 'Ĩ'
            | 'Ò' | 'Ó' | 'Ọ' | 'Ỏ' | 'Õ'
            | 'Ồ' | 'Ố' | 'Ộ' | 'Ổ' | 'Ỗ'
            | 'Ờ' | 'Ớ' | 'Ợ' | 'Ở' | 'Ỡ'
            | 'Ù' | 'Ú' | 'Ụ' | 'Ủ' | 'Ũ'
            | 'Ừ' | 'Ứ' | 'Ự' | 'Ử' | 'Ữ'
            | 'Ỳ' | 'Ý' | 'Ỵ' | 'Ỷ' | 'Ỹ'
    )
}

fn is_hangul(c: char) -> bool {
    matches!(c as u32, 0xAC00..=0xD7AF | 0x1100..=0x11FF | 0x3130..=0x318F)
}

fn is_kana(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x309F | 0x30A0..=0x30FF)
}

fn is_cjk_ideograph(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF)
}

/// Checks whether a text contains at least two script-specific characters for `lang_code`.
pub fn text_matches_language_script(text: &str, lang_code: &str) -> bool {
    if text.trim().is_empty() {
        return false;
    }
    let base = get_base_lang(lang_code);
    if base == "zh" && text.chars().any(|c| is_kana(c) || is_hangul(c)) {
        return false;
    }

    let count = match base.as_str() {
        "vi" => text.chars().filter(|&c| is_vi_diacritic(c)).count(),
        "ko" => text.chars().filter(|&c| is_hangul(c)).count(),
        "ja" => text.chars().filter(|&c| is_kana(c)).count(),
        "zh" => text.chars().filter(|&c| is_cjk_ideograph(c)).count(),
        "th" => text.chars().filter(|&c| matches!(c as u32, 0x0E00..=0x0E7F)).count(),
        "ru" => text.chars().filter(|&c| matches!(c as u32, 0x0400..=0x04FF)).count(),
        "hi" => text.chars().filter(|&c| matches!(c as u32, 0x0900..=0x097F)).count(),
        "ar" => text.chars().filter(|&c| matches!(c as u32, 0x0600..=0x06FF)).count(),
        _ => return false,
    };
    count >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_variants() {
        assert_eq!(normalize_lang_code("vi-VN"), "vi");
        assert_eq!(normalize_lang_code("zh_Hant_TW"), "zh-TW");
        assert_eq!(normalize_lang_code("zh-CN"), "zh-CN");
        assert!(matches_language("en-US", "en"));
        assert!(!matches_language("vi", "en"));
    }

    #[test]
    fn detects_scripts_and_guards_kanji() {
        assert!(text_matches_language_script("Xin chào Việt Nam", "vi"));
        assert!(!text_matches_language_script("Hello Stanford CS224R", "vi"));
        assert!(text_matches_language_script("こんにちは世界", "ja"));
        assert!(!text_matches_language_script("東京からこんにちは", "zh-CN"));
        assert!(text_matches_language_script("你好世界", "zh-CN"));
    }
}
