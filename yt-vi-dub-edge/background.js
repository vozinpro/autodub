'use strict';

importScripts('shared/languages.js');

const GA4_CONFIG = {
  measurementId: '__AUTODUB_GA_MEASUREMENT_ID__',
  apiSecret: '__AUTODUB_GA_API_SECRET__'
};

let sessionIdCache = String(Math.floor(Date.now() / 1000));

function isGa4Configured() {
  return Boolean(
    GA4_CONFIG.measurementId &&
    GA4_CONFIG.apiSecret &&
    !GA4_CONFIG.measurementId.startsWith('__') &&
    !GA4_CONFIG.apiSecret.startsWith('__')
  );
}

async function getAnalyticsClientId() {
  try {
    const stored = await chrome.storage.local.get('analyticsClientId');
    if (stored?.analyticsClientId) return stored.analyticsClientId;
    const cid = (crypto?.randomUUID ? crypto.randomUUID() : `${Date.now()}.${Math.floor(Math.random() * 1e9)}`);
    await chrome.storage.local.set({ analyticsClientId: cid });
    return cid;
  } catch {
    return `${Date.now()}.${Math.floor(Math.random() * 1e9)}`;
  }
}

async function sendGa4Event(eventName, params = {}) {
  if (!isGa4Configured() || !eventName) return false;
  try {
    const [clientId, settings] = await Promise.all([getAnalyticsClientId(), getSettings()]);
    const appVersion = chrome.runtime.getManifest?.().version || '1.2.0';
    const cleanName = String(eventName).toLowerCase().replace(/[^a-z0-9_]/g, '_').slice(0, 40) || 'event';
    const safeParams = {
      engagement_time_msec: 100,
      session_id: sessionIdCache,
      app_platform: 'extension',
      app_version: appVersion,
      plan_tier: 'free'
    };
    for (const [k, v] of Object.entries(params || {})) {
      if (v === undefined || v === null) continue;
      const sk = String(k).toLowerCase().replace(/[^a-z0-9_]/g, '_').slice(0, 40);
      if (sk) safeParams[sk] = typeof v === 'string' ? v.slice(0, 100) : v;
    }

    const url =
      `https://www.google-analytics.com/mp/collect` +
      `?measurement_id=${encodeURIComponent(GA4_CONFIG.measurementId)}` +
      `&api_secret=${encodeURIComponent(GA4_CONFIG.apiSecret)}`;

    const resp = await fetch(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        client_id: clientId,
        non_personalized_ads: true,
        user_properties: {
          app_platform: { value: 'extension' },
          app_version: { value: appVersion },
          target_lang: { value: String(settings.targetLang || 'auto').slice(0, 36) },
          voice_engine: { value: String(settings.ttsEngine || 'auto').slice(0, 36) },
          plan_tier: { value: 'free' }
        },
        events: [{ name: cleanName, params: safeParams }]
      })
    });
    return resp.ok;
  } catch {
    return false;
  }
}

const DEFAULT_SETTINGS = {
  enabled: true,
  targetLang: 'auto', // 'auto' (follows Edge UI language) | 'vi' | 'ko' | 'ja' | ...
  autoDetectLanguage: true,
  ttsEngine: 'auto', // 'auto' | 'edge_speech' | 'google_tts'
  preferredVoice: '',
  speechRate: 1.12,
  speechPitch: 1.0,
  autoSyncRate: true,
  duckVolume: 0.18,
  showSubtitleOverlay: true,
  translationMode: 'google_free', // 'google_free' | 'local_llm'
  localEndpoint: 'http://localhost:11434/v1/chat/completions',
  localModel: 'qwen2.5:3b'
};

const VIDEO_CONTENT_FILES = [
  'shared/languages.js',
  'shared/caption-parsers.js',
  'content/transcript.js',
  'content/html5-adapter.js',
  'content/merger.js',
  'content/dubber.js',
  'content/ui.js',
  'content/main.js'
];

function setupContextMenus() {
  if (!chrome.contextMenus) return;
  try {
    chrome.contextMenus.removeAll(() => {
      chrome.contextMenus.create({
        id: 'autodub-read-selection',
        title: chrome.i18n?.getMessage('ctxReadSelection') || 'Auto Dub Translate: Translate & Read Selection',
        contexts: ['selection']
      });
    });
  } catch (err) {
    console.warn('[VI-Dub Background] Context menu setup warning:', err);
  }
}

chrome.runtime.onInstalled.addListener(async () => {
  setupContextMenus();
  try {
    const existing = await chrome.storage.sync.get(null);
    const toSet = {};
    for (const [key, value] of Object.entries(DEFAULT_SETTINGS)) {
      if (existing[key] === undefined) {
        toSet[key] = value;
      }
    }
    if (Object.keys(toSet).length > 0) {
      await chrome.storage.sync.set(toSet);
    }
  } catch (err) {
    console.warn('[VI-Dub Background] Failed to initialize settings:', err);
  }
  sendGa4Event('app_launch', { trigger: 'install_or_update' });
});

chrome.runtime.onStartup?.addListener(() => {
  setupContextMenus();
  sendGa4Event('app_launch', { trigger: 'browser_startup' });
});

if (chrome.contextMenus?.onClicked) {
  chrome.contextMenus.onClicked.addListener(async (info, tab) => {
    if (info.menuItemId !== 'autodub-read-selection' || !info.selectionText || !tab?.id) return;
    try {
      await chrome.scripting.executeScript({
        target: { tabId: tab.id },
        files: ['shared/languages.js', 'content/selection-reader.js']
      });
      await chrome.tabs.sendMessage(tab.id, {
        type: 'READ_SELECTION',
        text: info.selectionText
      });
    } catch (err) {
      console.warn('[VI-Dub Background] Read selection failed:', err.message);
    }
  });
}

async function getSettings() {
  try {
    const stored = await chrome.storage.sync.get(DEFAULT_SETTINGS);
    return { ...DEFAULT_SETTINGS, ...stored };
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

/**
 * Translate a single text via free Google Translate endpoint.
 */
async function translateSingleGoogle(text, sourceLang = 'auto', targetLang = 'vi') {
  const clean = text.replace(/\s+/g, ' ').trim();
  if (!clean) return '';

  const url = `https://translate.googleapis.com/translate_a/single?client=gtx&sl=${encodeURIComponent(sourceLang)}&tl=${encodeURIComponent(targetLang)}&dt=t`;
  const body = new URLSearchParams({ q: clean });

  const response = await fetch(url, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/x-www-form-urlencoded;charset=UTF-8'
    },
    body: body.toString()
  });

  if (!response.ok) {
    throw new Error(`Google Translate HTTP ${response.status}`);
  }

  const data = await response.json();
  if (!Array.isArray(data) || !Array.isArray(data[0])) {
    throw new Error('Unexpected Google Translate response shape');
  }

  return data[0]
    .map((part) => (Array.isArray(part) && typeof part[0] === 'string' ? part[0] : ''))
    .join('')
    .trim();
}

/**
 * Translate an array of sentences via free Google Translate in a batch,
 * falling back to parallel single translations if line alignment mismatches.
 */
async function translateBatchGoogle(texts, sourceLang = 'auto', targetLang = 'vi') {
  const normalized = texts.map((t) => String(t || '').replace(/\s+/g, ' ').trim());
  const nonEmptyIndices = [];
  const nonEmptyTexts = [];

  normalized.forEach((t, idx) => {
    if (t.length > 0) {
      nonEmptyIndices.push(idx);
      nonEmptyTexts.push(t);
    }
  });

  if (nonEmptyTexts.length === 0) {
    return normalized;
  }

  const results = new Array(normalized.length).fill('');

  if (nonEmptyTexts.length === 1) {
    results[nonEmptyIndices[0]] = await translateSingleGoogle(nonEmptyTexts[0], sourceLang, targetLang);
    return results;
  }

  try {
    const joined = nonEmptyTexts.join('\n');
    const url = `https://translate.googleapis.com/translate_a/single?client=gtx&sl=${encodeURIComponent(sourceLang)}&tl=${encodeURIComponent(targetLang)}&dt=t`;
    const body = new URLSearchParams({ q: joined });

    const response = await fetch(url, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/x-www-form-urlencoded;charset=UTF-8'
      },
      body: body.toString()
    });

    if (!response.ok) {
      throw new Error(`Google Translate HTTP ${response.status}`);
    }

    const data = await response.json();
    const translatedBlock = Array.isArray(data?.[0])
      ? data[0].map((part) => (Array.isArray(part) && typeof part[0] === 'string' ? part[0] : '')).join('')
      : '';

    const lines = translatedBlock.split(/\r?\n/).map((line) => line.trim());

    if (lines.length === nonEmptyTexts.length) {
      nonEmptyIndices.forEach((origIdx, i) => {
        results[origIdx] = lines[i] || nonEmptyTexts[i];
      });
      return results;
    }
  } catch (err) {
    console.warn('[VI-Dub Background] Batch Google translate fallback to per-line:', err.message);
  }

  // Fallback: translate lines individually (propagate error if ALL fail so MyMemory fallback runs)
  let successCount = 0;
  const translatedSingles = await Promise.all(
    nonEmptyTexts.map((line) =>
      translateSingleGoogle(line, sourceLang, targetLang)
        .then((res) => {
          successCount++;
          return res;
        })
        .catch(() => null)
    )
  );
  if (successCount === 0) {
    throw new Error('Google Translate unavailable or rate-limited');
  }
  nonEmptyIndices.forEach((origIdx, i) => {
    results[origIdx] = translatedSingles[i] || nonEmptyTexts[i];
  });
  return results;
}

async function translateSingleMyMemory(text, sourceLang = 'en', targetLang = 'vi') {
  const clean = text.replace(/\s+/g, ' ').trim();
  if (!clean) return '';
  const sl = (!sourceLang || sourceLang === 'auto') ? 'en' : sourceLang.split('-')[0];
  const tl = (targetLang === 'zh-CN' || targetLang === 'zh-TW') ? targetLang : (targetLang.split('-')[0] || 'en');
  const url = `https://api.mymemory.translated.net/get?langpair=${encodeURIComponent(`${sl}|${tl}`)}&q=${encodeURIComponent(clean)}`;
  const resp = await fetch(url);
  if (!resp.ok) {
    throw new Error(`MyMemory HTTP ${resp.status}`);
  }
  const data = await resp.json();
  if (data?.responseStatus && Number(data.responseStatus) !== 200) {
    throw new Error(`MyMemory status ${data.responseStatus}`);
  }
  const translated = data?.responseData?.translatedText;
  if (
    typeof translated !== 'string' ||
    !translated.trim() ||
    /MYMEMORY WARNING/i.test(translated)
  ) {
    throw new Error('MyMemory quota/warning response');
  }
  return translated.trim();
}

async function translateBatchMyMemory(texts, sourceLang = 'en', targetLang = 'vi') {
  const results = new Array(texts.length).fill('');
  const concurrency = 4;
  let successCount = 0;
  for (let i = 0; i < texts.length; i += concurrency) {
    const slice = texts.slice(i, i + concurrency);
    const translated = await Promise.all(
      slice.map((t) =>
        t && t.trim()
          ? translateSingleMyMemory(t, sourceLang, targetLang)
              .then((res) => {
                successCount++;
                return res;
              })
              .catch(() => '')
          : Promise.resolve('')
      )
    );
    translated.forEach((val, offset) => {
      results[i + offset] = val || texts[i + offset];
    });
  }
  if (successCount === 0 && texts.some((t) => t && t.trim())) {
    throw new Error('MyMemory unavailable or rate-limited');
  }
  return results;
}

/**
 * Translate an array of sentences via local OpenAI-compatible or Ollama endpoint (NPU/local mode).
 */
async function translateBatchLocalLLM(texts, settings, targetLang = 'vi') {
  const endpoint = (settings.localEndpoint || DEFAULT_SETTINGS.localEndpoint).trim();
  const model = (settings.localModel || DEFAULT_SETTINGS.localModel).trim();
  const langInfo = self.YtViDubLang?.getLanguageInfo?.(targetLang);
  const targetName = langInfo?.label || targetLang;

  const numberedInput = texts
    .map((t, i) => `[${i}] ${String(t || '').replace(/\s+/g, ' ').trim()}`)
    .join('\n');

  const systemPrompt =
    `You are a professional broadcast news translator. Translate the numbered lines [0], [1], ... into natural, concise, spoken ${targetName} suitable for live voice-over dubbing. Preserve the exact [i] prefix at the start of each line and return only the translated lines.`;

  const isOllamaGenerate = endpoint.endsWith('/api/generate');
  const payload = isOllamaGenerate
    ? {
        model,
        prompt: `${systemPrompt}\n\n${numberedInput}`,
        stream: false
      }
    : {
        model,
        temperature: 0.2,
        messages: [
          { role: 'system', content: systemPrompt },
          { role: 'user', content: numberedInput }
        ]
      };

  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 15000);

  try {
    const response = await fetch(endpoint, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
      signal: controller.signal
    });

    if (!response.ok) {
      throw new Error(`Local LLM HTTP ${response.status}`);
    }

    const data = await response.json();
    const rawContent = isOllamaGenerate
      ? data.response || ''
      : data.choices?.[0]?.message?.content || '';

    const mapped = new Array(texts.length).fill('');
    const lineRegex = /^\[(\d+)\]\s*(.+)$/;
    for (const line of rawContent.split(/\r?\n/)) {
      const match = line.trim().match(lineRegex);
      if (match) {
        const idx = Number(match[1]);
        if (idx >= 0 && idx < texts.length) {
          mapped[idx] = match[2].trim();
        }
      }
    }

    const allFilled = mapped.every((m, idx) => m.length > 0 || !texts[idx]?.trim());
    if (!allFilled) {
      throw new Error('Local LLM returned incomplete numbered lines');
    }

    return mapped;
  } finally {
    clearTimeout(timeout);
  }
}

async function handleTranslateBatch(message) {
  const { texts = [], sourceLang = 'auto' } = message;
  if (!Array.isArray(texts) || texts.length === 0) {
    return { ok: true, translations: [] };
  }

  const settings = await getSettings();
  const targetLang = self.YtViDubLang
    ? self.YtViDubLang.resolveTargetLanguage(message.targetLang || settings.targetLang)
    : (message.targetLang || 'vi');

  if (settings.translationMode === 'local_llm') {
    try {
      const translations = await translateBatchLocalLLM(texts, settings, targetLang);
      return { ok: true, translations, engine: 'local_llm' };
    } catch (err) {
      console.warn('[VI-Dub Background] Local LLM failed, falling back to Google Free:', err.message);
    }
  }

  try {
    const translations = await translateBatchGoogle(texts, sourceLang, targetLang);
    return { ok: true, translations, engine: 'google_free' };
  } catch (googleErr) {
    console.warn('[VI-Dub Background] Google Free failed, falling back to MyMemory:', googleErr.message);
    const translations = await translateBatchMyMemory(texts, sourceLang, targetLang);
    return { ok: true, translations, engine: 'mymemory' };
  }
}

async function handleTestLocalLLM(message) {
  const settings = {
    localEndpoint: message.localEndpoint || DEFAULT_SETTINGS.localEndpoint,
    localModel: message.localModel || DEFAULT_SETTINGS.localModel
  };
  const sample = await translateBatchLocalLLM(['Hello, welcome to today\'s lecture.'], settings);
  return { ok: true, sample: sample[0] || '' };
}

function splitTtsChunks(text, maxLen = 175) {
  const clean = String(text || '').replace(/\s+/g, ' ').trim();
  if (!clean) return [];
  if (clean.length <= maxLen) return [clean];

  const chunks = [];
  let remaining = clean;
  while (remaining.length > maxLen) {
    let splitIdx = -1;
    // Prefer splitting on punctuation near the end of window
    for (let i = maxLen; i >= Math.floor(maxLen * 0.45); i--) {
      if (/[.,!?;:]/.test(remaining[i])) {
        splitIdx = i + 1;
        break;
      }
    }
    if (splitIdx === -1) {
      splitIdx = remaining.lastIndexOf(' ', maxLen);
    }
    if (splitIdx <= 0) {
      splitIdx = maxLen;
    }
    chunks.push(remaining.slice(0, splitIdx).trim());
    remaining = remaining.slice(splitIdx).trim();
  }
  if (remaining) chunks.push(remaining);
  return chunks;
}

function arrayBufferToBase64(buffer) {
  const bytes = new Uint8Array(buffer);
  let binary = '';
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    binary += String.fromCharCode.apply(null, bytes.subarray(i, i + chunkSize));
  }
  return btoa(binary);
}

async function handleFetchTtsAudio(message) {
  const text = String(message?.text || '').trim();
  if (!text) return { ok: true, chunks: [] };

  const settings = await getSettings();
  const targetLang = self.YtViDubLang
    ? self.YtViDubLang.resolveTargetLanguage(message.targetLang || settings.targetLang)
    : (message.targetLang || 'vi');

  const parts = splitTtsChunks(text, 175);
  const chunks = [];

  for (let idx = 0; idx < parts.length; idx++) {
    const part = parts[idx];
    const url =
      `https://translate.googleapis.com/translate_tts?ie=UTF-8&client=gtx&tl=${encodeURIComponent(targetLang)}` +
      `&total=${parts.length}&idx=${idx}&textlen=${part.length}&q=${encodeURIComponent(part)}`;

    const resp = await fetch(url);
    if (!resp.ok) {
      throw new Error(`TTS HTTP ${resp.status}`);
    }
    const buf = await resp.arrayBuffer();
    if (!buf || buf.byteLength === 0) {
      throw new Error('Empty TTS audio buffer');
    }
    chunks.push(arrayBufferToBase64(buf));
  }

  return { ok: true, chunks };
}

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  if (!message || !message.type) return false;

  if (message.type === 'GET_SETTINGS') {
    getSettings()
      .then((settings) => sendResponse({ ok: true, settings }))
      .catch((err) => sendResponse({ ok: false, error: err.message }));
    return true;
  }

  if (message.type === 'GET_DEFAULT_SETTINGS') {
    sendResponse({ ok: true, settings: DEFAULT_SETTINGS });
    return false;
  }

  if (message.type === 'TRANSLATE_BATCH') {
    handleTranslateBatch(message)
      .then((res) => sendResponse(res))
      .catch((err) => sendResponse({ ok: false, error: err.message }));
    return true;
  }

  if (message.type === 'FETCH_TTS_AUDIO') {
    handleFetchTtsAudio(message)
      .then((res) => sendResponse(res))
      .catch((err) => sendResponse({ ok: false, error: err.message }));
    return true;
  }

  if (message.type === 'TEST_LOCAL_LLM') {
    handleTestLocalLLM(message)
      .then((res) => sendResponse(res))
      .catch((err) => sendResponse({ ok: false, error: err.message }));
    return true;
  }

  if (message.type === 'FETCH_URL_TEXT') {
    fetch(message.url)
      .then(async (resp) => {
        if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
        return { ok: true, text: await resp.text() };
      })
      .then((res) => sendResponse(res))
      .catch((err) => sendResponse({ ok: false, error: err.message }));
    return true;
  }

  if (message.type === 'INJECT_ACTIVE_SITE') {
    (async () => {
      if (!message.tabId) throw new Error('Missing tabId');
      await chrome.scripting.executeScript({
        target: { tabId: message.tabId },
        files: VIDEO_CONTENT_FILES
      });
      if (message.originPattern && chrome.scripting.registerContentScripts) {
        const scriptId = `site_${message.originPattern.replace(/[^a-z0-9]/gi, '_')}`;
        try {
          await chrome.scripting.registerContentScripts([{
            id: scriptId,
            matches: [message.originPattern],
            js: VIDEO_CONTENT_FILES,
            runAt: 'document_idle'
          }]);
        } catch {
          // Ignore if already registered
        }
      }
      return { ok: true };
    })()
      .then((res) => sendResponse(res))
      .catch((err) => sendResponse({ ok: false, error: err.message }));
    return true;
  }

  if (message.type === 'TRACK_EVENT') {
    sendGa4Event(message.name, message.params || {})
      .then((ok) => sendResponse({ ok }))
      .catch(() => sendResponse({ ok: false }));
    return true;
  }

  return false;
});
