((globalScope) => {
  'use strict';

  const SUPPORTED_LANGUAGES = [
    { code: 'vi', label: 'Tiếng Việt', short: 'VI', bcp47: 'vi-VN', charsPerSec: 15.5, sampleText: 'Xin chào, đây là giọng thuyết minh tự động trên Microsoft Edge.' },
    { code: 'en', label: 'English', short: 'EN', bcp47: 'en-US', charsPerSec: 16.0, sampleText: 'Hello, this is the automatic voice narration on Microsoft Edge.' },
    { code: 'ko', label: '한국어', short: 'KO', bcp47: 'ko-KR', charsPerSec: 6.5, sampleText: '안녕하세요, 마이크로소프트 엣지 자동 더빙 음성입니다.' },
    { code: 'ja', label: '日本語', short: 'JA', bcp47: 'ja-JP', charsPerSec: 6.5, sampleText: 'こんにちは、これはマイクロソフトエッジの自動音声吹き替えです。' },
    { code: 'zh-CN', label: '中文 (简体)', short: 'ZH', bcp47: 'zh-CN', charsPerSec: 5.5, sampleText: '你好，这是 Microsoft Edge 上的自动语音配音。' },
    { code: 'zh-TW', label: '中文 (繁體)', short: 'ZH', bcp47: 'zh-TW', charsPerSec: 5.5, sampleText: '你好，這是 Microsoft Edge 上的自動語音配音。' },
    { code: 'fr', label: 'Français', short: 'FR', bcp47: 'fr-FR', charsPerSec: 15.5, sampleText: 'Bonjour, ceci est le doublage vocal automatique sur Microsoft Edge.' },
    { code: 'de', label: 'Deutsch', short: 'DE', bcp47: 'de-DE', charsPerSec: 15.0, sampleText: 'Hallo, dies ist die automatische Sprachausgabe in Microsoft Edge.' },
    { code: 'es', label: 'Español', short: 'ES', bcp47: 'es-ES', charsPerSec: 16.0, sampleText: 'Hola, este es el doblaje automático de voz en Microsoft Edge.' },
    { code: 'pt', label: 'Português', short: 'PT', bcp47: 'pt-BR', charsPerSec: 15.5, sampleText: 'Olá, esta é a dublagem automática de voz no Microsoft Edge.' },
    { code: 'th', label: 'ไทย', short: 'TH', bcp47: 'th-TH', charsPerSec: 12.0, sampleText: 'สวัสดี นี่คือเสียงพากย์อัตโนมัติบน Microsoft Edge' },
    { code: 'id', label: 'Bahasa Indonesia', short: 'ID', bcp47: 'id-ID', charsPerSec: 15.5, sampleText: 'Halo, ini adalah sulih suara otomatis di Microsoft Edge.' },
    { code: 'ru', label: 'Русский', short: 'RU', bcp47: 'ru-RU', charsPerSec: 14.0, sampleText: 'Здравствуйте, это автоматическая озвучка в Microsoft Edge.' },
    { code: 'hi', label: 'हिन्दी', short: 'HI', bcp47: 'hi-IN', charsPerSec: 13.0, sampleText: 'नमस्ते, यह माइक्रोसॉफ्ट एज पर स्वचालित वॉयस डबिंग है।' },
    { code: 'ar', label: 'العربية', short: 'AR', bcp47: 'ar-SA', charsPerSec: 13.0, sampleText: 'مرحبًا، هذا هو الدبلجة الصوتية التلقائية على مايكروسوفت إيدج.' }
  ];

  const SCRIPT_REGEXES = {
    vi: /[ăâđêôơưàáạảãầấậẩẫằắặẳẵèéẹẻẽềếệểễìíịỉĩòóọỏõồốộổỗờớợởỡùúụủũừứựửữỳýỵỷỹ]/gi,
    ko: /[\uAC00-\uD7AF\u1100-\u11FF\u3130-\u318F]/g,
    ja: /[\u3040-\u309F\u30A0-\u30FF]/g,
    zh: /[\u4E00-\u9FFF]/g,
    th: /[\u0E00-\u0E7F]/g,
    ru: /[\u0400-\u04FF]/g,
    hi: /[\u0900-\u097F]/g,
    ar: /[\u0600-\u06FF]/g
  };

  function normalizeLangCode(raw) {
    const str = String(raw || '').trim().replace('_', '-');
    if (!str) return 'en';
    const lower = str.toLowerCase();
    if (lower === 'zh-tw' || lower === 'zh-hk' || lower === 'zh-hant' || lower.startsWith('zh-hant-')) {
      return 'zh-TW';
    }
    if (lower === 'zh' || lower === 'zh-cn' || lower === 'zh-sg' || lower === 'zh-hans' || lower.startsWith('zh-hans-')) {
      return 'zh-CN';
    }
    return lower.split('-')[0];
  }

  function getBaseLang(code) {
    return String(code || '').toLowerCase().split('-')[0];
  }

  function getEdgeDefaultLanguage() {
    let raw = '';
    try {
      if (typeof chrome !== 'undefined' && chrome.i18n?.getUILanguage) {
        raw = chrome.i18n.getUILanguage();
      }
    } catch {
      raw = '';
    }
    if (!raw && typeof navigator !== 'undefined') {
      raw = navigator.language || (Array.isArray(navigator.languages) ? navigator.languages[0] : '') || 'en';
    }
    return normalizeLangCode(raw || 'en');
  }

  function resolveTargetLanguage(settingValue) {
    if (!settingValue || settingValue === 'auto') {
      return getEdgeDefaultLanguage();
    }
    return normalizeLangCode(settingValue);
  }

  function getLanguageInfo(code) {
    const norm = normalizeLangCode(code);
    const exact = SUPPORTED_LANGUAGES.find((l) => l.code.toLowerCase() === norm.toLowerCase());
    if (exact) return exact;
    const base = getBaseLang(norm);
    const byBase = SUPPORTED_LANGUAGES.find((l) => getBaseLang(l.code) === base);
    if (byBase) return byBase;
    return {
      code: norm || 'en',
      label: (norm || 'en').toUpperCase(),
      short: (base || 'EN').toUpperCase().slice(0, 2),
      bcp47: norm || 'en-US',
      charsPerSec: 15.0,
      sampleText: 'Hello, this is automatic voice dubbing.'
    };
  }

  function matchesLanguage(langA, langB) {
    if (!langA || !langB) return false;
    const aNorm = normalizeLangCode(langA).toLowerCase();
    const bNorm = normalizeLangCode(langB).toLowerCase();
    if (aNorm === bNorm) return true;
    return getBaseLang(aNorm) === getBaseLang(bNorm);
  }

  function textMatchesLanguageScript(text, langCode) {
    if (!text) return false;
    const base = getBaseLang(langCode);
    const re = SCRIPT_REGEXES[base];
    if (!re) return false;
    // Special guard: Japanese uses Kanji (\u4E00-\u9FFF) too, so 'zh' check requires no Kana/Hangul
    if (base === 'zh' && (SCRIPT_REGEXES.ja.test(text) || SCRIPT_REGEXES.ko.test(text))) {
      return false;
    }
    const matches = text.match(re);
    return Boolean(matches && matches.length >= 2);
  }

  function t(key, subs = [], fallback = '') {
    try {
      if (typeof chrome !== 'undefined' && chrome.i18n?.getMessage) {
        const msg = chrome.i18n.getMessage(key, Array.isArray(subs) ? subs.map(String) : [String(subs)]);
        if (msg) return msg;
      }
    } catch {
      // Ignore
    }
    return fallback || key;
  }

  globalScope.YtViDubLang = {
    SUPPORTED_LANGUAGES,
    normalizeLangCode,
    getBaseLang,
    getEdgeDefaultLanguage,
    resolveTargetLanguage,
    getLanguageInfo,
    matchesLanguage,
    textMatchesLanguageScript,
    t
  };
})(typeof window !== 'undefined' ? window : self);
