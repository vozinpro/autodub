(() => {
  'use strict';

  const NS = (window.YtViDub = window.YtViDub || {});
  const MSG_PREFIX = 'YT_VI_DUB_';

  let injectPromise = null;
  const pendingRequests = new Map();

  window.addEventListener('message', (event) => {
    if (event.source !== window) return;
    const data = event.data;
    if (
      !data ||
      typeof data.type !== 'string' ||
      !data.type.startsWith(MSG_PREFIX) ||
      !data.type.endsWith('_RESULT')
    ) {
      return;
    }
    const { requestId } = data;
    if (!requestId || !pendingRequests.has(requestId)) return;

    const { resolve, timer } = pendingRequests.get(requestId);
    clearTimeout(timer);
    pendingRequests.delete(requestId);
    resolve(data);
  });

  function ensureInjected() {
    // injected.js is registered in manifest.json with world: "MAIN" & run_at: "document_start".
    // Keep lightweight fallback injection just in case of an already-open tab before reload.
    if (injectPromise) return injectPromise;
    injectPromise = Promise.resolve();
    return injectPromise;
  }

  async function requestFromPage(type, payload = {}, timeoutMs = 6000) {
    await ensureInjected();
    return new Promise((resolve, reject) => {
      const requestId = `${Date.now()}_${Math.random().toString(36).slice(2, 9)}`;
      const timer = setTimeout(() => {
        pendingRequests.delete(requestId);
        reject(new Error(`Timeout waiting for ${type}`));
      }, timeoutMs);

      pendingRequests.set(requestId, { resolve, reject, timer });
      window.postMessage({ type: `${MSG_PREFIX}${type}`, requestId, ...payload }, '*');
    });
  }

  function getVideoIdFromUrl(urlStr = window.location.href) {
    try {
      const url = new URL(urlStr, window.location.origin);
      const vParam = url.searchParams.get('v');
      if (vParam && /^[a-zA-Z0-9_-]{11}$/.test(vParam)) {
        return vParam;
      }
      const pathMatch = url.pathname.match(/^\/(?:shorts|live|embed|v)\/([a-zA-Z0-9_-]{11})/);
      if (pathMatch) return pathMatch[1];
    } catch {
      // Ignore
    }
    return null;
  }

  async function detectCurrentVideoId() {
    const fromUrl = getVideoIdFromUrl(window.location.href);
    if (fromUrl) return fromUrl;

    const flexy = document.querySelector('ytd-watch-flexy');
    const flexyId = flexy?.getAttribute('video-id');
    if (flexyId && !flexy.hasAttribute('hidden')) return flexyId;

    try {
      const res = await requestFromPage('GET_ACTIVE_VIDEO_ID', {}, 1500);
      if (res?.videoId) return res.videoId;
    } catch {
      // Ignore
    }
    return null;
  }

  function sleep(ms, signal) {
    return new Promise((resolve, reject) => {
      if (signal?.aborted) {
        reject(new DOMException('Aborted', 'AbortError'));
        return;
      }
      const timer = setTimeout(resolve, ms);
      signal?.addEventListener(
        'abort',
        () => {
          clearTimeout(timer);
          reject(new DOMException('Aborted', 'AbortError'));
        },
        { once: true }
      );
    });
  }

  function pickBestTracks(tracks, targetLang = 'vi') {
    if (!Array.isArray(tracks) || tracks.length === 0) return { targetManual: null, primary: null };
    const Lang = window.YtViDubLang;

    const targetManual = tracks.find(
      (t) => (Lang ? Lang.matchesLanguage(t.languageCode, targetLang) : /^vi\b/i.test(t.languageCode)) && t.kind !== 'asr'
    ) || null;

    const enManual = tracks.find(
      (t) => /^en\b/i.test(t.languageCode) && t.kind !== 'asr'
    );
    const enAsr = tracks.find(
      (t) => /^en\b/i.test(t.languageCode) && t.kind === 'asr'
    );
    const anyManual = tracks.find((t) => t.kind !== 'asr');
    const primary = enManual || enAsr || anyManual || tracks[0];

    return { targetManual, primary };
  }

  function parseCaptionBody(rawText) {
    return window.YtViDubParsers ? window.YtViDubParsers.parseCaptionBody(rawText) : [];
  }

  async function fetchTimedtextViaPage(baseUrl, forceJson3 = true) {
    const url = new URL(baseUrl, window.location.origin);
    if (forceJson3) {
      url.searchParams.set('fmt', 'json3');
    }

    const res = await requestFromPage('FETCH_TIMEDTEXT', { url: url.toString() }, 8000);
    if (res?.ok && res.text && res.text.trim().length > 0) {
      const cues = parseCaptionBody(res.text);
      if (cues.length > 0) return cues;
    }
    return null;
  }

  async function fetchTracksFromWatchHtml(videoId) {
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), 5000);
    try {
      const resp = await fetch(`https://www.youtube.com/watch?v=${encodeURIComponent(videoId)}`, {
        credentials: 'include',
        signal: ctrl.signal
      });
      if (!resp.ok) return [];
      const html = await resp.text();
      const marker = 'ytInitialPlayerResponse = ';
      const idx = html.indexOf(marker);
      if (idx === -1) return [];

      const slice = html.slice(idx + marker.length);
      let depth = 0;
      let inString = false;
      let escaped = false;
      let endIdx = -1;

      for (let i = 0; i < slice.length && i < 600000; i++) {
        const ch = slice[i];
        if (inString) {
          if (escaped) {
            escaped = false;
          } else if (ch === '\\') {
            escaped = true;
          } else if (ch === '"') {
            inString = false;
          }
          continue;
        }
        if (ch === '"') {
          inString = true;
        } else if (ch === '{') {
          depth++;
        } else if (ch === '}') {
          depth--;
          if (depth === 0) {
            endIdx = i + 1;
            break;
          }
        }
      }

      if (endIdx === -1) return [];
      const parsed = JSON.parse(slice.slice(0, endIdx));
      if (parsed?.videoDetails?.videoId && parsed.videoDetails.videoId !== videoId) {
        return [];
      }
      return parsed?.captions?.playerCaptionsTracklistRenderer?.captionTracks || [];
    } catch {
      return [];
    } finally {
      clearTimeout(timer);
    }
  }

  function extractPotFromUrl(urlStr) {
    try {
      return new URL(urlStr).searchParams.get('pot') || '';
    } catch {
      return '';
    }
  }

  async function tryConsumeCaptured(cap, title, targetLang = 'vi') {
    if (!cap) return null;
    const Lang = window.YtViDubLang;
    const capLang = cap.tlang || cap.lang || '';
    const isTarget = Lang ? Lang.matchesLanguage(capLang, targetLang) : /^vi\b/i.test(capLang);

    if (cap.payload) {
      const cues = parseCaptionBody(cap.payload);
      if (cues.length > 0) {
        return {
          cues,
          languageCode: cap.lang || 'en',
          alreadyTargetLang: isTarget,
          title
        };
      }
    }
    if (cap.url) {
      const exactCues = await fetchTimedtextViaPage(cap.url, false).catch(() => null);
      if (exactCues && exactCues.length > 0) {
        return {
          cues: exactCues,
          languageCode: cap.lang || 'en',
          alreadyTargetLang: isTarget,
          title
        };
      }
      const json3Cues = await fetchTimedtextViaPage(cap.url, true).catch(() => null);
      if (json3Cues && json3Cues.length > 0) {
        return {
          cues: json3Cues,
          languageCode: cap.lang || 'en',
          alreadyTargetLang: isTarget,
          title
        };
      }
    }
    return null;
  }

  function isAudioSameAsTarget(audioDetection, targetLang, fallbackTitle = '') {
    const Lang = window.YtViDubLang;
    if (!Lang || !audioDetection) return false;

    const title = audioDetection.title || fallbackTitle || '';
    const titleMentionsSub = /\b(vietsub|engsub|sub|dub|thuyết minh|lồng tiếng|phụ đề|자막|字幕)\b/i.test(title);

    if (audioDetection.lang && audioDetection.lang !== 'unknown' && audioDetection.lang !== 'multi_asr') {
      return Lang.matchesLanguage(audioDetection.lang, targetLang);
    }

    if (audioDetection.lang === 'multi_asr' && Array.isArray(audioDetection.asrLangs)) {
      const hasTargetAsr = audioDetection.asrLangs.some((l) => Lang.matchesLanguage(l, targetLang));
      if (!hasTargetAsr) return false;
      if (Lang.textMatchesLanguageScript(title, targetLang) && !titleMentionsSub) {
        return true;
      }
      return false;
    }

    if (Lang.textMatchesLanguageScript(title, targetLang) && !titleMentionsSub) {
      return true;
    }

    return false;
  }

  function cuesMatchTargetScript(cues, targetLang) {
    const Lang = window.YtViDubLang;
    if (!Lang || !Array.isArray(cues) || cues.length === 0) return false;
    const sample = cues.slice(0, 12);
    let hits = 0;
    for (const c of sample) {
      if (Lang.textMatchesLanguageScript(c.text || '', targetLang)) {
        hits++;
      }
    }
    return hits >= Math.min(3, sample.length);
  }

  /**
   * Fetch captions for the given YouTube videoId.
   * Returns { cues, languageCode, alreadyTargetLang, title, audioDetection } or { cues: [], reason }.
   */
  async function fetchTranscript(videoId, signal, onProgress = null, options = {}) {
    const Lang = window.YtViDubLang;
    const targetLang = options?.targetLang || (Lang ? Lang.resolveTargetLanguage('auto') : 'vi');
    let trackData = null;
    let captured = null;
    let apiKey = '';
    const checkLang = !options?.ignoreLanguageCheck;

    const t = (k, fb) => (Lang?.t ? Lang.t(k, [], fb) : fb);
    onProgress?.(t('stepDetectLang', 'checking language'));

    for (let attempt = 0; attempt < 4; attempt++) {
      if (signal?.aborted) throw new DOMException('Aborted', 'AbortError');
      const res = await requestFromPage('GET_TRACKS', { videoId }, 2500).catch(() => null);
      if (res?.captured) captured = res.captured;
      if (res?.apiKey) apiKey = res.apiKey;
      if (res?.result && res.result.videoId === videoId) {
        trackData = res.result;
        break;
      }
      await sleep(250, signal);
    }

    const title = trackData?.title || '';
    let audioDetection = trackData?.audioDetection || { lang: 'unknown', asrLangs: [], title };
    let tracks = trackData?.tracks || [];

    if (checkLang && isAudioSameAsTarget(audioDetection, targetLang, title)) {
      return { cues: [], reason: 'same_language_audio', detectedLang: audioDetection.lang, audioDetection, title };
    }

    // 1. If YouTube's player already fetched a valid payload in our target language, use it immediately!
    const { targetManual, primary } = pickBestTracks(tracks, targetLang);
    const preferredLang = targetManual?.languageCode || primary?.languageCode || 'en';
    if (captured?.payload && (!captured.tlang || (Lang ? Lang.matchesLanguage(captured.tlang, targetLang) : /^vi\b/i.test(captured.tlang)))) {
      const capOk =
        !preferredLang ||
        !captured.lang ||
        captured.lang.toLowerCase().startsWith(preferredLang.split('-')[0].toLowerCase());
      if (capOk) {
        onProgress?.(t('stepCache', 'reading cache'));
        const directCaptured = await tryConsumeCaptured(captured, title, targetLang);
        if (directCaptured) {
          if (checkLang && audioDetection.lang === 'unknown' && !targetManual && cuesMatchTargetScript(directCaptured.cues, targetLang)) {
            return { cues: [], reason: 'same_language_audio', detectedLang: targetLang, audioDetection: { lang: targetLang, source: 'cues_sample' }, title };
          }
          return { ...directCaptured, audioDetection };
        }
      }
    }

    // 2. Primary fast path: Innertube ANDROID client in MAIN world (youtube.com Origin, no pot token needed!)
    onProgress?.(t('stepFetchSub', 'fetching captions'));
    try {
      const androidRes = await requestFromPage(
        'FETCH_ANDROID_CAPTION',
        { videoId, apiKey, targetLang },
        8000
      );
      if (signal?.aborted) throw new DOMException('Aborted', 'AbortError');
      if (androidRes?.audioDetection && androidRes.audioDetection.lang !== 'unknown') {
        audioDetection = androidRes.audioDetection;
      }
      if (checkLang && isAudioSameAsTarget(audioDetection, targetLang, androidRes?.title || title)) {
        return { cues: [], reason: 'same_language_audio', detectedLang: audioDetection.lang, audioDetection, title: androidRes?.title || title };
      }

      console.info('[VI-Dub] ANDROID res:', JSON.stringify({
        ok: androidRes?.ok,
        err: androidRes?.error,
        reason: androidRes?.reason,
        rawLen: androidRes?.rawText?.length || 0,
        lang: androidRes?.languageCode,
        targetLang,
        audio: audioDetection
      }));
      if (androidRes?.ok && androidRes.rawText) {
        const cues = parseCaptionBody(androidRes.rawText);
        console.info('[VI-Dub] Parsed ANDROID cues:', cues.length);
        if (cues.length > 0) {
          if (
            checkLang &&
            audioDetection.lang === 'unknown' &&
            !androidRes.alreadyTargetLang &&
            cuesMatchTargetScript(cues, targetLang)
          ) {
            return {
              cues: [],
              reason: 'same_language_audio',
              detectedLang: targetLang,
              audioDetection: { lang: targetLang, source: 'cues_sample' },
              title: androidRes.title || title
            };
          }
          return {
            cues,
            languageCode: androidRes.languageCode || 'en',
            alreadyTargetLang: Boolean(androidRes.alreadyTargetLang),
            title: androidRes.title || title,
            audioDetection
          };
        }
      }
    } catch (err) {
      if (err?.name === 'AbortError') throw err;
      console.warn('[VI-Dub] Android caption fetch fallback:', err?.message);
    }

    if (tracks.length === 0) {
      onProgress?.(t('stepWatchHtml', 'reading watch page'));
      tracks = await fetchTracksFromWatchHtml(videoId);
    }

    if (signal?.aborted) throw new DOMException('Aborted', 'AbortError');

    if (tracks.length === 0 && !captured?.payload && !captured?.url) {
      return { cues: [], reason: 'no_captions', title };
    }

    // 3. Fallback: try pot-signed URL or POKE_CAPTIONS (for age-restricted / private cookies videos)
    const fallbackTracks = pickBestTracks(tracks, targetLang);
    const fbLang = fallbackTracks.targetManual?.languageCode || fallbackTracks.primary?.languageCode || 'en';
    const knownPot = captured?.url ? extractPotFromUrl(captured.url) : '';
    if (knownPot) {
      const cand = fallbackTracks.targetManual || fallbackTracks.primary;
      if (cand) {
        const u = new URL(cand.baseUrl, window.location.origin);
        u.searchParams.set('pot', knownPot);
        const cues = await fetchTimedtextViaPage(u.toString(), true).catch(() => null);
        if (cues && cues.length > 0) {
          return {
            cues,
            languageCode: cand.languageCode,
            alreadyTargetLang: Boolean(fallbackTracks.targetManual) || (Lang ? Lang.matchesLanguage(cand.languageCode, targetLang) : false),
            title
          };
        }
      }
    }

    onProgress?.(t('stepTokenCc', 'activating captions'));
    const pokeRes = await requestFromPage(
      'POKE_CAPTIONS',
      { videoId, preferredLang: fbLang },
      5500
    ).catch(() => null);

    if (signal?.aborted) throw new DOMException('Aborted', 'AbortError');

    const finalCap = pokeRes?.captured || captured;
    const fromPoke = await tryConsumeCaptured(finalCap, title, targetLang);
    if (fromPoke) return fromPoke;

    return { cues: [], reason: 'fetch_failed', title };
  }

  NS.transcript = {
    getVideoIdFromUrl,
    detectCurrentVideoId,
    fetchTranscript,
    parseCaptionBody
  };
})();
