(() => {
  'use strict';

  if (window.__YT_VI_DUB_INJECTED__) return;
  window.__YT_VI_DUB_INJECTED__ = true;

  const MSG_PREFIX = 'YT_VI_DUB_';
  const capturedByVideo = new Map(); // videoId -> { url, payload, lang, tlang, fmt, updatedAt }

  function isCaptionPayload(text) {
    if (typeof text !== 'string') return false;
    const trimmed = text.trim();
    return (
      trimmed.startsWith('{') ||
      trimmed.startsWith('<') ||
      trimmed.startsWith('WEBVTT')
    );
  }

  function recordTimedtext(urlStr, payloadText) {
    try {
      const url = new URL(urlStr, window.location.origin);
      if (!url.pathname.includes('/api/timedtext')) return;
      const videoId = url.searchParams.get('v');
      if (!videoId) return;

      const existing = capturedByVideo.get(videoId) || {};
      const validPayload = isCaptionPayload(payloadText) ? payloadText : null;

      const newLang = url.searchParams.get('lang') || existing.lang || '';
      const newTlang = url.searchParams.get('tlang') || '';
      const sameTrack = existing.lang === newLang && existing.tlang === newTlang;

      const entry = {
        url: url.toString(),
        lang: newLang,
        tlang: newTlang,
        fmt: url.searchParams.get('fmt') || '',
        payload: validPayload || (sameTrack ? existing.payload || null : null),
        updatedAt: Date.now()
      };
      capturedByVideo.set(videoId, entry);

      if (capturedByVideo.size > 15) {
        const oldestKey = capturedByVideo.keys().next().value;
        capturedByVideo.delete(oldestKey);
      }
    } catch {
      // Ignore malformed URLs
    }
  }

  function extractXhrText(xhr) {
    try {
      const rt = xhr.responseType;
      if (!rt || rt === 'text') {
        return typeof xhr.responseText === 'string' ? xhr.responseText : '';
      }
      if (rt === 'arraybuffer' && xhr.response instanceof ArrayBuffer) {
        return new TextDecoder('utf-8').decode(xhr.response);
      }
      if (rt === 'json' && xhr.response && typeof xhr.response === 'object') {
        return JSON.stringify(xhr.response);
      }
      if (rt === 'document' && xhr.response?.documentElement) {
        return new XMLSerializer().serializeToString(xhr.response.documentElement);
      }
      if (rt === 'blob' && xhr.response instanceof Blob) {
        return xhr.response.text(); // returns Promise<string>
      }
    } catch {
      // Ignore
    }
    return '';
  }

  function findTimedtextInPerformance(videoId) {
    if (!videoId || typeof performance?.getEntriesByType !== 'function') return null;
    try {
      const entries = performance.getEntriesByType('resource');
      for (let i = entries.length - 1; i >= 0; i--) {
        const name = entries[i]?.name || '';
        if (name.includes('/api/timedtext') && name.includes(`v=${videoId}`)) {
          return name;
        }
      }
    } catch {
      // Ignore
    }
    return null;
  }

  // Wrap fetch to passively capture YouTube's signed timedtext requests (with pot token)
  const originalFetch = window.fetch;
  if (typeof originalFetch === 'function') {
    window.fetch = async function (...args) {
      const reqUrl = typeof args[0] === 'string' ? args[0] : args[0]?.url;
      const response = await originalFetch.apply(this, args);
      if (reqUrl && reqUrl.includes('/api/timedtext')) {
        try {
          const clone = response.clone();
          clone.text().then((text) => {
            recordTimedtext(reqUrl, text);
          }).catch(() => {
            recordTimedtext(reqUrl, null);
          });
        } catch {
          recordTimedtext(reqUrl, null);
        }
      }
      return response;
    };
  }

  // Wrap XHR as well (safely supporting arraybuffer / json / text / blob responseTypes)
  const origXhrOpen = XMLHttpRequest.prototype.open;
  const origXhrSend = XMLHttpRequest.prototype.send;

  XMLHttpRequest.prototype.open = function (method, url, ...rest) {
    this.__ytViDubUrl = typeof url === 'string' ? url : String(url || '');
    return origXhrOpen.call(this, method, url, ...rest);
  };

  XMLHttpRequest.prototype.send = function (...args) {
    if (this.__ytViDubUrl && this.__ytViDubUrl.includes('/api/timedtext')) {
      this.addEventListener('load', () => {
        try {
          const result = extractXhrText(this);
          if (result && typeof result.then === 'function') {
            result.then((txt) => recordTimedtext(this.__ytViDubUrl, txt)).catch(() => {
              recordTimedtext(this.__ytViDubUrl, null);
            });
          } else {
            recordTimedtext(this.__ytViDubUrl, result);
          }
        } catch {
          recordTimedtext(this.__ytViDubUrl, null);
        }
      });
    }
    return origXhrSend.apply(this, args);
  };

  function extractAudioIdLang(audioTrack) {
    const rawId = String(audioTrack?.id || '').split('.')[0].trim();
    if (rawId) return rawId;
    const disp = String(audioTrack?.displayName || '').toLowerCase();
    if (disp.includes('vietnamese')) return 'vi';
    if (disp.includes('korean')) return 'ko';
    if (disp.includes('japanese')) return 'ja';
    if (disp.includes('english')) return 'en';
    if (disp.includes('chinese')) return 'zh';
    return '';
  }

  function detectOriginalAudioLanguage(playerData) {
    if (!playerData || typeof playerData !== 'object') {
      return { lang: 'unknown', asrLangs: [], title: '', source: 'none' };
    }

    const title = playerData.videoDetails?.title || '';
    const tracks = playerData.captions?.playerCaptionsTracklistRenderer?.captionTracks;
    const asrLangs = Array.isArray(tracks)
      ? tracks.filter((t) => t.kind === 'asr' && t.languageCode).map((t) => t.languageCode)
      : [];

    // 1. Check adaptiveFormats audioTrack metadata (distinguishes original audio from YouTube auto-dubbed tracks)
    const formats = playerData.streamingData?.adaptiveFormats;
    if (Array.isArray(formats)) {
      const audioTracks = [];
      for (const f of formats) {
        if (f?.audioTrack) audioTracks.push(f.audioTrack);
      }
      if (audioTracks.length > 0) {
        const originalTrack =
          audioTracks.find((a) => /original/i.test(a.displayName || '') && a.isAutoDubbed !== true) ||
          audioTracks.find((a) => a.isAutoDubbed === false) ||
          audioTracks.find((a) => a.isAutoDubbed !== true && !/\.10$/.test(a.id || ''));

        if (originalTrack) {
          const detected = extractAudioIdLang(originalTrack);
          if (detected) {
            return { lang: detected, asrLangs, title, source: 'audioTrack' };
          }
        }
      }
    }

    // 2. Check single ASR track (ASR always transcribes spoken audio)
    if (asrLangs.length === 1) {
      return { lang: asrLangs[0], asrLangs, title, source: 'single_asr' };
    }
    if (asrLangs.length > 1) {
      return { lang: 'multi_asr', asrLangs, title, source: 'multi_asr' };
    }

    return { lang: 'unknown', asrLangs: [], title, source: 'none' };
  }

  function extractCaptionTracksFromResponse(resp, targetVideoId) {
    if (!resp || typeof resp !== 'object') return null;
    const vid = resp.videoDetails?.videoId;
    if (targetVideoId && vid && vid !== targetVideoId) {
      return null;
    }
    const tracks = resp.captions?.playerCaptionsTracklistRenderer?.captionTracks;
    if (Array.isArray(tracks)) {
      return tracks.map((t) => ({
        baseUrl: t.baseUrl,
        languageCode: t.languageCode,
        vssId: t.vssId || '',
        kind: t.kind || '',
        isTranslatable: Boolean(t.isTranslatable),
        name: t.name?.simpleText || t.name?.runs?.map((r) => r.text).join('') || t.languageCode
      }));
    }
    return [];
  }

  function getTracksForVideo(targetVideoId) {
    const player = document.getElementById('movie_player');

    if (player && typeof player.getPlayerResponse === 'function') {
      try {
        const resp = player.getPlayerResponse();
        const tracks = extractCaptionTracksFromResponse(resp, targetVideoId);
        if (tracks !== null) {
          return {
            source: 'movie_player',
            videoId: resp?.videoDetails?.videoId || targetVideoId,
            title: resp?.videoDetails?.title || document.title,
            audioDetection: detectOriginalAudioLanguage(resp),
            tracks
          };
        }
      } catch {
        // Continue
      }
    }

    const watchFlexy = document.querySelector('ytd-watch-flexy');
    if (watchFlexy?.playerData?.playerResponse) {
      const resp = watchFlexy.playerData.playerResponse;
      const tracks = extractCaptionTracksFromResponse(resp, targetVideoId);
      if (tracks !== null) {
        return {
          source: 'watch_flexy',
          videoId: resp?.videoDetails?.videoId || targetVideoId,
          title: resp?.videoDetails?.title || document.title,
          audioDetection: detectOriginalAudioLanguage(resp),
          tracks
        };
      }
    }

    if (window.ytInitialPlayerResponse) {
      const resp = window.ytInitialPlayerResponse;
      const tracks = extractCaptionTracksFromResponse(resp, targetVideoId);
      if (tracks !== null) {
        return {
          source: 'initial_response',
          videoId: resp?.videoDetails?.videoId || targetVideoId,
          title: resp?.videoDetails?.title || document.title,
          audioDetection: detectOriginalAudioLanguage(resp),
          tracks
        };
      }
    }

    return null;
  }

  function waitMs(ms) {
    return new Promise((r) => setTimeout(r, ms));
  }

  async function pokeCaptionsModule(videoId, preferredLang) {
    const player = document.getElementById('movie_player');
    if (!player) return false;

    const subBtn = player.querySelector('.ytp-subtitles-button');
    const wasPressed = subBtn?.getAttribute('aria-pressed') === 'true';
    const captionWin = player.querySelector('.ytp-caption-window-container');
    const prevOpacity = captionWin ? captionWin.style.opacity : '';

    try {
      if (typeof player.loadModule === 'function') {
        player.loadModule('captions');
      }

      if (!wasPressed && captionWin) {
        captionWin.style.opacity = '0';
      }

      // If CC was already ON but we missed the initial request, cycle it OFF -> ON to capture pot-signed request
      if (wasPressed) {
        if (subBtn) {
          subBtn.click();
          await waitMs(120);
          subBtn.click();
        } else if (typeof player.toggleSubtitles === 'function') {
          player.toggleSubtitles();
          await waitMs(120);
          player.toggleSubtitles();
        }
      } else {
        if (subBtn) {
          subBtn.click();
        } else if (typeof player.toggleSubtitles === 'function') {
          player.toggleSubtitles();
        }
      }

      await waitMs(250);
      if (preferredLang && typeof player.setOption === 'function') {
        try {
          const tracklist = player.getOption?.('captions', 'tracklist');
          if (Array.isArray(tracklist) && tracklist.length > 0) {
            const match =
              tracklist.find((t) => t.languageCode === preferredLang && t.kind !== 'asr') ||
              tracklist.find((t) => t.languageCode === preferredLang) ||
              tracklist.find((t) => /^en\b/i.test(t.languageCode));
            if (match) {
              player.setOption('captions', 'track', match);
            }
          }
        } catch {
          // Ignore setOption error
        }
      }

      for (let i = 0; i < 24; i++) {
        const cap = capturedByVideo.get(videoId);
        if (cap?.payload) {
          return true;
        }
        if (i % 3 === 2) {
          const perfUrl = findTimedtextInPerformance(videoId);
          if (perfUrl) {
            recordTimedtext(perfUrl, null);
            return true;
          }
        }
        await waitMs(100);
      }

      const perfUrl = findTimedtextInPerformance(videoId);
      if (perfUrl) {
        recordTimedtext(perfUrl, null);
        return true;
      }

      return Boolean(capturedByVideo.get(videoId));
    } catch {
      return false;
    } finally {
      if (!wasPressed) {
        const nowPressed = subBtn?.getAttribute('aria-pressed') === 'true';
        if (nowPressed) {
          if (subBtn) {
            subBtn.click();
          } else if (typeof player.toggleSubtitles === 'function') {
            player.toggleSubtitles();
          }
        }
        if (captionWin) {
          setTimeout(() => {
            captionWin.style.opacity = prevOpacity;
          }, 80);
        }
      }
    }
  }

  function isLangMatch(trackCode, targetLang) {
    const a = String(trackCode || '').toLowerCase().replace('_', '-');
    const b = String(targetLang || '').toLowerCase().replace('_', '-');
    if (!a || !b) return false;
    if (a === b) return true;
    const baseA = a.split('-')[0];
    const baseB = b.split('-')[0];
    if (baseA === 'zh' && baseB === 'zh') {
      const aTw = a.includes('tw') || a.includes('hk') || a.includes('hant');
      const bTw = b.includes('tw') || b.includes('hk') || b.includes('hant');
      return aTw === bTw;
    }
    return baseA === baseB;
  }

  function pickBestAndroidTrack(tracks, targetLang = 'vi') {
    if (!Array.isArray(tracks) || tracks.length === 0) return null;
    const targetManual = tracks.find((t) => isLangMatch(t.languageCode, targetLang) && t.kind !== 'asr');
    if (targetManual) return { track: targetManual, alreadyTargetLang: true };
    const enManual = tracks.find((t) => /^en\b/i.test(t.languageCode) && t.kind !== 'asr');
    const enAsr = tracks.find((t) => /^en\b/i.test(t.languageCode) && t.kind === 'asr');
    const anyManual = tracks.find((t) => t.kind !== 'asr');
    const primary = enManual || enAsr || anyManual || tracks[0];
    return { track: primary, alreadyTargetLang: isLangMatch(primary.languageCode, targetLang) };
  }

  async function fetchAndroidCaptionInPage(videoId, providedApiKey, targetLang = 'vi') {
    let apiKey = providedApiKey || '';
    if (!apiKey) {
      try {
        apiKey = window.ytcfg?.get?.('INNERTUBE_API_KEY') || '';
      } catch {
        apiKey = '';
      }
    }
    if (!apiKey) {
      const watchResp = await originalFetch(`https://www.youtube.com/watch?v=${encodeURIComponent(videoId)}`, {
        credentials: 'include'
      });
      if (watchResp.ok) {
        const html = await watchResp.text();
        const m = html.match(/"INNERTUBE_API_KEY":"([^"]+)"/);
        if (m) apiKey = m[1];
      }
    }
    if (!apiKey) {
      throw new Error('Missing INNERTUBE_API_KEY');
    }

    const playerResp = await originalFetch(
      `https://www.youtube.com/youtubei/v1/player?key=${encodeURIComponent(apiKey)}`,
      {
        method: 'POST',
        credentials: 'omit',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          context: {
            client: {
              clientName: 'ANDROID',
              clientVersion: '20.10.38',
              androidSdkVersion: 34,
              hl: 'en',
              gl: 'US'
            }
          },
          videoId
        })
      }
    );

    if (!playerResp.ok) {
      throw new Error(`Innertube player HTTP ${playerResp.status}`);
    }

    const data = await playerResp.json();
    const audioDetection = detectOriginalAudioLanguage(data);
    const tracks = data?.captions?.playerCaptionsTracklistRenderer?.captionTracks || [];
    if (tracks.length === 0) {
      return { ok: true, reason: 'no_captions', rawText: '', audioDetection };
    }

    const picked = pickBestAndroidTrack(tracks, targetLang);
    if (!picked?.track?.baseUrl) {
      return { ok: true, reason: 'no_captions', rawText: '', audioDetection };
    }

    const capResp = await originalFetch(picked.track.baseUrl, { credentials: 'omit' });
    if (!capResp.ok) {
      throw new Error(`Timedtext HTTP ${capResp.status}`);
    }
    const rawText = await capResp.text();
    return {
      ok: true,
      rawText,
      languageCode: picked.track.languageCode || 'en',
      alreadyTargetLang: picked.alreadyTargetLang,
      title: data?.videoDetails?.title || '',
      audioDetection
    };
  }

  window.addEventListener('message', async (event) => {
    if (event.source !== window) return;
    const data = event.data;
    if (
      !data ||
      typeof data.type !== 'string' ||
      !data.type.startsWith(MSG_PREFIX) ||
      data.type.endsWith('_RESULT')
    ) {
      return;
    }

    const { type, requestId, videoId, url, preferredLang, apiKey, targetLang } = data;
    if (!requestId) return;

    if (type === `${MSG_PREFIX}FETCH_ANDROID_CAPTION`) {
      try {
        const res = await fetchAndroidCaptionInPage(videoId, apiKey, targetLang);
        window.postMessage(
          {
            type: `${MSG_PREFIX}FETCH_ANDROID_CAPTION_RESULT`,
            requestId,
            ...res
          },
          '*'
        );
      } catch (err) {
        window.postMessage(
          {
            type: `${MSG_PREFIX}FETCH_ANDROID_CAPTION_RESULT`,
            requestId,
            ok: false,
            error: err.message
          },
          '*'
        );
      }
      return;
    }

    if (type === `${MSG_PREFIX}GET_ACTIVE_VIDEO_ID`) {
      const player = document.getElementById('movie_player');
      let activeId = null;
      try {
        activeId =
          player?.getVideoData?.()?.video_id ||
          player?.getPlayerResponse?.()?.videoDetails?.videoId ||
          window.ytInitialPlayerResponse?.videoDetails?.videoId ||
          null;
      } catch {
        activeId = null;
      }
      window.postMessage(
        {
          type: `${MSG_PREFIX}GET_ACTIVE_VIDEO_ID_RESULT`,
          requestId,
          videoId: activeId
        },
        '*'
      );
      return;
    }

    if (type === `${MSG_PREFIX}GET_TRACKS`) {
      const result = getTracksForVideo(videoId);
      let captured = videoId ? capturedByVideo.get(videoId) || null : null;
      if (!captured && videoId) {
        const perfUrl = findTimedtextInPerformance(videoId);
        if (perfUrl) {
          recordTimedtext(perfUrl, null);
          captured = capturedByVideo.get(videoId) || null;
        }
      }
      let apiKey = '';
      try {
        apiKey = window.ytcfg?.get?.('INNERTUBE_API_KEY') || '';
      } catch {
        apiKey = '';
      }
      window.postMessage(
        {
          type: `${MSG_PREFIX}GET_TRACKS_RESULT`,
          requestId,
          result,
          captured,
          apiKey
        },
        '*'
      );
      return;
    }

    if (type === `${MSG_PREFIX}POKE_CAPTIONS`) {
      const ok = await pokeCaptionsModule(videoId, preferredLang);
      const captured = videoId ? capturedByVideo.get(videoId) || null : null;
      window.postMessage(
        {
          type: `${MSG_PREFIX}POKE_CAPTIONS_RESULT`,
          requestId,
          ok,
          captured
        },
        '*'
      );
      return;
    }

    if (type === `${MSG_PREFIX}FETCH_TIMEDTEXT`) {
      try {
        const resp = await originalFetch(url, { credentials: 'include' });
        const text = await resp.text();
        window.postMessage(
          {
            type: `${MSG_PREFIX}FETCH_TIMEDTEXT_RESULT`,
            requestId,
            ok: resp.ok,
            status: resp.status,
            text
          },
          '*'
        );
      } catch (err) {
        window.postMessage(
          {
            type: `${MSG_PREFIX}FETCH_TIMEDTEXT_RESULT`,
            requestId,
            ok: false,
            status: 0,
            error: err.message
          },
          '*'
        );
      }
    }
  });
})();
