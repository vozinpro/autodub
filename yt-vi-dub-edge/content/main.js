(() => {
  'use strict';

  if (window.__YT_VI_DUB_MAIN_LOADED__) return;
  window.__YT_VI_DUB_MAIN_LOADED__ = true;

  const NS = (window.YtViDub = window.YtViDub || {});
  const isYouTubeHost = /(^|\.)youtube\.com$/i.test(window.location.hostname);

  const INITIAL_BATCH_SIZE = 8;
  const PREFETCH_BATCH_SIZE = 10;
  const MAX_LOOKAHEAD_SEGMENTS = 28;

  let settings = {
    enabled: true,
    targetLang: 'auto',
    autoDetectLanguage: true,
    preferredVoice: '',
    speechRate: 1.12,
    speechPitch: 1.0,
    autoSyncRate: true,
    duckVolume: 0.18,
    showSubtitleOverlay: true,
    translationMode: 'google_free'
  };

  function getResolvedTargetLang() {
    return window.YtViDubLang ? window.YtViDubLang.resolveTargetLanguage(settings.targetLang) : 'vi';
  }

  function getTargetLangShort() {
    return window.YtViDubLang ? window.YtViDubLang.getLanguageInfo(getResolvedTargetLang()).short : 'VI';
  }

  let currentVideoId = null;
  let activeSessionId = 0;
  let activeAbortController = null;
  let segments = [];
  let sourceLang = 'en';
  let translatingIndices = new Set();
  let isTranslating = false;
  let activeVideoEl = null;
  let tickTimer = null;
  let lastStatus = 'off';
  let lastError = '';
  let loadingStep = '';
  let settingsLoaded = false;
  let forceDubCurrentVideo = false;

  function t(key, subs = [], fb = '') {
    return window.YtViDubLang?.t ? window.YtViDubLang.t(key, subs, fb) : (fb || key);
  }

  const ui = new NS.PlayerUI({
    onToggle: () => {
      if (lastStatus === 'skipped_same_lang' && settings.enabled) {
        forceDubCurrentVideo = true;
        ui.showToast(t('toastForce', [getTargetLangShort()], `Auto-Dub (${getTargetLangShort()}): Forced on`));
        initializeForVideo(currentVideoId, true);
      } else {
        toggleEnabled();
      }
    },
    onRetryAudio: () => dubber.retryAfterUserInteraction()
  });

  const dubber = new NS.DubberEngine({
    onStatus: (st) => updateStatus(st),
    onSubtitle: (text) => ui.setSubtitle(text),
    onNeedTranslation: (segId) => {
      prioritizeTranslationAround(segId);
    }
  });

  function updateStatus(status) {
    const prev = lastStatus;
    lastStatus = status;
    ui.setStatus(status);
    if (status === 'blocked_autoplay' && prev !== 'blocked_autoplay') {
      ui.showToast(t('toastBlocked', [], 'Auto-Dub: Click video to allow speech audio'), 3500);
    }
  }

  function isAdPlaying() {
    const player = document.getElementById('movie_player');
    if (!player) return false;
    return (
      player.classList.contains('ad-showing') ||
      player.classList.contains('ad-interrupting')
    );
  }

  function findMainVideo() {
    if (isYouTubeHost) {
      return (
        document.querySelector('#movie_player video.html5-main-video') ||
        document.querySelector('video.html5-main-video')
      );
    }
    return NS.html5Adapter ? NS.html5Adapter.findLargestVideo() : document.querySelector('video');
  }

  async function detectPageMediaId() {
    if (isYouTubeHost) {
      return NS.transcript.detectCurrentVideoId();
    }
    const vidEl = findMainVideo();
    return vidEl ? `html5:${window.location.pathname}${window.location.search}` : null;
  }

  function attachVideoListeners(video) {
    if (activeVideoEl === video) return;
    detachVideoListeners();
    if (!video) return;

    activeVideoEl = video;
    dubber.attachVideo(video);

    video.addEventListener('play', handleVideoPlay);
    video.addEventListener('playing', handleVideoPlay);
    video.addEventListener('pause', handleVideoPause);
    video.addEventListener('seeked', handleVideoSeeked);
    video.addEventListener('ended', handleVideoEnded);
    video.addEventListener('ratechange', handleRateChange);
  }

  function detachVideoListeners() {
    if (!activeVideoEl) return;
    activeVideoEl.removeEventListener('play', handleVideoPlay);
    activeVideoEl.removeEventListener('playing', handleVideoPlay);
    activeVideoEl.removeEventListener('pause', handleVideoPause);
    activeVideoEl.removeEventListener('seeked', handleVideoSeeked);
    activeVideoEl.removeEventListener('ended', handleVideoEnded);
    activeVideoEl.removeEventListener('ratechange', handleRateChange);
    activeVideoEl = null;
    dubber.detachVideo();
  }

  function handleVideoPlay() {
    dubber.retryAfterUserInteraction();
    startTickLoop();
    if (settings.enabled && segments.length > 0 && lastStatus !== 'speaking') {
      updateStatus('active');
    }
  }

  function handleVideoPause() {
    stopTickLoop();
    dubber.stopSpeech(true);
    if (settings.enabled && segments.length > 0) {
      updateStatus('active');
    }
  }

  function handleVideoSeeked() {
    if (!activeVideoEl) return;
    const currentMs = activeVideoEl.currentTime * 1000;
    dubber.onSeeked(currentMs);

    if (settings.enabled && segments.length > 0) {
      const idx = findSegmentIndexAt(currentMs);
      prioritizeTranslationAround(idx);
    }
  }

  function handleVideoEnded() {
    stopTickLoop();
    dubber.stopSpeech(false);
    ui.setSubtitle('');
    if (settings.enabled && segments.length > 0) {
      updateStatus('active');
    }
  }

  function handleRateChange() {
    // Next segment will automatically adapt to new video.playbackRate
  }

  function startTickLoop() {
    if (tickTimer) return;
    tickTimer = setInterval(() => {
      if (!activeVideoEl || !settings.enabled) return;
      if (isAdPlaying()) {
        if (dubber.isSpeaking) {
          dubber.stopSpeech(true);
          ui.setSubtitle('');
        }
        return;
      }
      const curMs = activeVideoEl.currentTime * 1000;
      dubber.tick(curMs);
      // Keep lookahead translation buffer topped up for ANY untranslated segment in the upcoming window
      const targetLang = getResolvedTargetLang();
      const sourceIsTarget = window.YtViDubLang
        ? window.YtViDubLang.matchesLanguage(sourceLang, targetLang)
        : sourceLang === targetLang;
      if (!isTranslating && segments.length > 0 && !sourceIsTarget && Date.now() >= translationRetryAfter) {
        const curIdx = findSegmentIndexAt(curMs);
        const checkEnd = Math.min(segments.length, curIdx + 16);
        let needsMore = false;
        for (let i = curIdx; i < checkEnd; i++) {
          if (!segments[i].textVi) {
            needsMore = true;
            break;
          }
        }
        if (needsMore) {
          runTranslationPump(activeSessionId);
        }
      }
    }, 140);
  }

  function stopTickLoop() {
    if (tickTimer) {
      clearInterval(tickTimer);
      tickTimer = null;
    }
  }

  function findSegmentIndexAt(ms) {
    for (let i = 0; i < segments.length; i++) {
      if (segments[i].endMs >= ms) return i;
    }
    return Math.max(0, segments.length - 1);
  }

  async function translateRange(startIdx, count, sessionId) {
    if (sessionId !== activeSessionId || segments.length === 0) return;

    const batchIndices = [];
    const batchTexts = [];

    for (let i = startIdx; i < segments.length && batchIndices.length < count; i++) {
      const seg = segments[i];
      if (!seg.textVi && !translatingIndices.has(i)) {
        translatingIndices.add(i);
        batchIndices.push(i);
        batchTexts.push(seg.textSrc);
      }
    }

    if (batchIndices.length === 0) return;

    try {
      const response = await chrome.runtime.sendMessage({
        type: 'TRANSLATE_BATCH',
        texts: batchTexts,
        sourceLang: sourceLang || 'auto',
        targetLang: getResolvedTargetLang()
      });

      if (sessionId !== activeSessionId) return;

      if (response?.ok && Array.isArray(response.translations)) {
        translationRetryAfter = 0;
        batchIndices.forEach((segIdx, pos) => {
          const translated = response.translations[pos];
          if (segments[segIdx]) {
            segments[segIdx].textVi = translated || segments[segIdx].textSrc;
          }
        });
        return true;
      } else {
        translationRetryAfter = Date.now() + 2500;
        console.warn('[VI-Dub] Translation batch returned error:', response?.error);
        return false;
      }
    } catch (err) {
      translationRetryAfter = Date.now() + 2500;
      console.warn('[VI-Dub] Translation request failed:', err.message);
      return false;
    } finally {
      batchIndices.forEach((i) => translatingIndices.delete(i));
    }
  }

  let priorityQueueStart = null;
  let translationRetryAfter = 0;

  function prioritizeTranslationAround(segIndex) {
    if (segments.length === 0) return;
    priorityQueueStart = Math.max(0, Math.min(segIndex, segments.length - 1));
    runTranslationPump(activeSessionId);
  }

  async function runTranslationPump(sessionId) {
    if (isTranslating || sessionId !== activeSessionId || segments.length === 0) return;
    isTranslating = true;

    try {
      while (sessionId === activeSessionId && settings.enabled) {
        let nextStart = -1;

        // 1. Check explicit seek/priority target first
        if (priorityQueueStart !== null) {
          const p = priorityQueueStart;
          priorityQueueStart = null;
          for (let i = p; i < segments.length; i++) {
            if (!segments[i].textVi && !translatingIndices.has(i)) {
              nextStart = i;
              break;
            }
          }
        }

        // 2. Otherwise find first untranslated segment within lookahead window from current playback
        if (nextStart === -1) {
          const curMs = activeVideoEl ? activeVideoEl.currentTime * 1000 : 0;
          const curIdx = findSegmentIndexAt(curMs);
          const windowEnd = Math.min(segments.length, curIdx + MAX_LOOKAHEAD_SEGMENTS);

          for (let i = curIdx; i < windowEnd; i++) {
            if (!segments[i].textVi && !translatingIndices.has(i)) {
              nextStart = i;
              break;
            }
          }
        }

        if (nextStart === -1) {
          break; // Lookahead buffer is full!
        }

        const isNearPlayback =
          activeVideoEl &&
          segments[nextStart].startMs - activeVideoEl.currentTime * 1000 < 25000;

        if (!dubber.isSpeaking && lastStatus === 'loading') {
          updateStatus('translating');
        }

        const batchSize = isNearPlayback ? INITIAL_BATCH_SIZE : PREFETCH_BATCH_SIZE;
        const ok = await translateRange(nextStart, batchSize, sessionId);

        if (sessionId !== activeSessionId) break;
        if (!ok) {
          await new Promise((r) => setTimeout(r, 2500));
          continue;
        }
        if (!dubber.isSpeaking && lastStatus === 'translating') {
          updateStatus('active');
        }

        // Gentle pacing to avoid rate limits
        await new Promise((r) => setTimeout(r, isNearPlayback ? 120 : 450));
      }
    } finally {
      isTranslating = false;
    }
  }

  async function loadSettings() {
    try {
      const resp = await chrome.runtime.sendMessage({ type: 'GET_SETTINGS' });
      if (resp?.ok && resp.settings) {
        settings = { ...settings, ...resp.settings };
        dubber.updateSettings(settings);
        ui.setTargetBadge(getTargetLangShort());
      }
    } catch {
      // Fallback to defaults
    } finally {
      settingsLoaded = true;
    }
  }

  async function toggleEnabled(forcedState = null, persist = true) {
    const nextEnabled = typeof forcedState === 'boolean' ? forcedState : !settings.enabled;
    settings.enabled = nextEnabled;
    dubber.updateSettings(settings);

    if (persist) {
      try {
        await chrome.storage.sync.set({ enabled: nextEnabled });
      } catch {
        // Ignore storage error
      }
    }

    if (!nextEnabled) {
      stopTickLoop();
      updateStatus('off');
      ui.showToast(t('toastOff', [getTargetLangShort()], `Auto-Dub (${getTargetLangShort()}): Off`));
      return;
    }

    const voiceLabel = dubber.activeVoice?.name?.split(' - ')[0] || getTargetLangShort();
    ui.showToast(t('toastOn', [getTargetLangShort(), voiceLabel], `Auto-Dub (${getTargetLangShort()}): On (${voiceLabel})`));

    const vid = currentVideoId || (await detectPageMediaId());
    if (vid && segments.length === 0) {
      await initializeForVideo(vid, true);
    } else if (segments.length > 0) {
      updateStatus('active');
      if (activeVideoEl && !activeVideoEl.paused) {
        startTickLoop();
        prioritizeTranslationAround(findSegmentIndexAt(activeVideoEl.currentTime * 1000));
      }
    }
  }

  function resetVideoState() {
    activeSessionId++;
    if (activeAbortController) {
      activeAbortController.abort();
      activeAbortController = null;
    }
    stopTickLoop();
    dubber.setSegments([]);
    segments = [];
    translatingIndices.clear();
    isTranslating = false;
    priorityQueueStart = null;
    ui.setSubtitle('');
  }

  async function initializeForVideo(videoId, forceReload = false) {
    if (!videoId) {
      currentVideoId = null;
      lastError = '';
      resetVideoState();
      updateStatus('off');
      return;
    }

    if (!forceReload && videoId === currentVideoId && segments.length > 0) {
      return;
    }

    currentVideoId = videoId;
    if (!forceReload) {
      forceDubCurrentVideo = false;
    }
    lastError = '';
    resetVideoState();
    const sessionId = activeSessionId;
    const controller = new AbortController();
    activeAbortController = controller;

    try {
      try {
        ui.ensureMounted();
        ui.startObserver();
      } catch (uiErr) {
        console.warn('[VI-Dub] UI mount warning:', uiErr);
      }

      // Wait briefly for <video> element in SPA transitions
      let video = findMainVideo();
      for (let i = 0; i < 10 && !video; i++) {
        if (sessionId !== activeSessionId) return;
        await new Promise((r) => setTimeout(r, 250));
        video = findMainVideo();
      }
      if (video) {
        attachVideoListeners(video);
      }

      if (!settingsLoaded) {
        await loadSettings();
      }

      if (!settings.enabled) {
        updateStatus('off');
        return;
      }

      // If a pre-roll ad is currently playing, wait until it finishes before poking/fetching main video captions
      if (isAdPlaying()) {
        loadingStep = t('stepWaitingAd', [], 'waiting for ad');
        updateStatus('loading');
        while (isAdPlaying()) {
          if (sessionId !== activeSessionId || !settings.enabled) return;
          await new Promise((r) => setTimeout(r, 400));
        }
      }

      loadingStep = t('stepInit', [], 'initializing');
      updateStatus('loading');

      const targetLang = getResolvedTargetLang();
      ui.setTargetBadge(getTargetLangShort());

      const result = isYouTubeHost
        ? await NS.transcript.fetchTranscript(
            videoId,
            controller.signal,
            (step) => {
              if (sessionId === activeSessionId) {
                loadingStep = step;
              }
            },
            {
              targetLang,
              ignoreLanguageCheck: !settings.autoDetectLanguage || forceDubCurrentVideo
            }
          )
        : await NS.html5Adapter.fetchHtml5Transcript(video || findMainVideo(), targetLang);
      if (sessionId !== activeSessionId) return;

      if (result?.reason === 'same_language_audio') {
        lastError = '';
        updateStatus('skipped_same_lang');
        ui.showToast(t('toastSkipped', [getTargetLangShort()], `Auto-Dub (${getTargetLangShort()}): Same language (skipped)`), 2200);
        return;
      }

      if (!result || !result.cues || result.cues.length === 0) {
        const st = result?.reason === 'no_captions' ? 'no_captions' : 'error';
        lastError = result?.reason || 'empty_cues';
        updateStatus(st);
        ui.showToast(
          st === 'no_captions'
            ? t('toastNoCap', [], 'Auto-Dub: This video has no captions')
            : t('toastCapErr', [], 'Auto-Dub: Could not load captions'),
          3200
        );
        return;
      }

      sourceLang = result.languageCode || 'en';
      const alreadyTarget = Boolean(result.alreadyTargetLang ?? result.alreadyVietnamese);
      segments = NS.merger.mergeCues(result.cues, alreadyTarget);

      if (segments.length === 0) {
        lastError = 'empty_merged_segments';
        updateStatus('no_captions');
        ui.showToast(t('toastNoCap', [], 'Auto-Dub: This video has no captions'), 2500);
        return;
      }

      dubber.setSegments(segments);

      if (!alreadyTarget) {
        updateStatus('translating');
        const startIdx = activeVideoEl ? findSegmentIndexAt(activeVideoEl.currentTime * 1000) : 0;
        await translateRange(startIdx, INITIAL_BATCH_SIZE, sessionId);
        if (sessionId !== activeSessionId) return;
        console.info('[VI-Dub] Ready:', segments.length, 'segments ->', targetLang, '; sample:', segments[startIdx]?.textVi);
        chrome.runtime.sendMessage({
          type: 'TRACK_EVENT',
          name: 'dub_session_start',
          params: {
            source_lang: sourceLang || 'auto',
            target_lang: targetLang || 'vi',
            voice_engine: settings.ttsEngine || 'auto',
            segment_count: segments.length
          }
        }).catch(() => {});
        runTranslationPump(sessionId);
      } else {
        console.info('[VI-Dub] Ready (native target captions):', segments.length, 'segments');
      }

      updateStatus('active');
      ui.showToast(t('toastReady', [getTargetLangShort(), segments.length], `Auto-Dub (${getTargetLangShort()}): Ready (${segments.length} lines)`), 2000);
      if (activeVideoEl && !activeVideoEl.paused) {
        startTickLoop();
      }
    } catch (err) {
      if (err?.name === 'AbortError' || sessionId !== activeSessionId) return;
      lastError = err?.message || String(err);
      console.warn('[VI-Dub] Failed to initialize video captions:', err);
      updateStatus('error');
      ui.showToast(`${t('toastCapErr', [], 'Auto-Dub: Error')} (${lastError})`, 3200);
    }
  }

  async function handleNavigation() {
    const vid = await detectPageMediaId();
    if (vid !== currentVideoId) {
      initializeForVideo(vid);
    } else if (vid) {
      ui.ensureMounted();
      const video = findMainVideo();
      if (video && video !== activeVideoEl) {
        attachVideoListeners(video);
      }
    }
  }

  // Listen to settings changes from popup
  chrome.storage.onChanged.addListener((changes, area) => {
    if (area !== 'sync') return;
    const updated = {};
    let changed = false;
    for (const [key, { newValue }] of Object.entries(changes)) {
      updated[key] = newValue;
      changed = true;
    }
    if (!changed) return;

    const wasEnabled = settings.enabled;
    const prevMode = settings.translationMode;
    const prevAutoDetect = settings.autoDetectLanguage;
    const prevTargetLang = settings.targetLang;
    if (updated.preferredVoice) {
      dubber.avoidOnlineVoice = false;
    }
    settings = { ...settings, ...updated };
    dubber.updateSettings(settings);
    ui.setTargetBadge(getTargetLangShort());

    if (wasEnabled !== settings.enabled) {
      toggleEnabled(settings.enabled, false);
    } else if (
      (prevTargetLang !== settings.targetLang || prevAutoDetect !== settings.autoDetectLanguage) &&
      settings.enabled &&
      currentVideoId
    ) {
      forceDubCurrentVideo = false;
      initializeForVideo(currentVideoId, true);
    } else if (prevMode !== settings.translationMode && settings.enabled && currentVideoId) {
      // Re-translate upcoming segments with new translation engine
      for (const seg of segments) {
        seg.textVi = null;
      }
      if (activeVideoEl) {
        prioritizeTranslationAround(findSegmentIndexAt(activeVideoEl.currentTime * 1000));
      }
    }
  });

  // Respond to popup queries
  chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
    if (!message?.type) return false;
    if (message.type === 'GET_TAB_STATUS') {
      dubber._refreshVoices();
      sendResponse({
        ok: true,
        videoId: currentVideoId,
        pagePath: window.location.pathname,
        status: lastStatus,
        segmentCount: segments.length,
        translatedCount: segments.filter((s) => Boolean(s.textVi)).length,
        enabled: settings.enabled,
        activeVoice: dubber.activeVoice?.name || '',
        targetVoicesCount: dubber.targetVoicesCount || 0,
        targetLang: getResolvedTargetLang(),
        lastSpeechEvent: dubber.lastSpeechEvent || 'idle',
        loadingStep,
        lastError
      });
      return false;
    }
    if (message.type === 'TOGGLE_DUBBING') {
      toggleEnabled(typeof message.enabled === 'boolean' ? message.enabled : null)
        .then(() => sendResponse({ ok: true, enabled: settings.enabled }))
        .catch((err) => sendResponse({ ok: false, error: err.message }));
      return true;
    }
    return false;
  });

  // Unlock Edge SpeechSynthesis automatically on any user gesture if blocked by autoplay
  window.addEventListener('pointerdown', () => {
    dubber.retryAfterUserInteraction();
  }, { passive: true });

  // Keyboard shortcut: Alt+V to toggle dubbing quickly
  window.addEventListener('keydown', (e) => {
    dubber.retryAfterUserInteraction();
    if (e.altKey && !e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 'v') {
      const tag = document.activeElement?.tagName?.toLowerCase();
      if (tag === 'input' || tag === 'textarea' || document.activeElement?.isContentEditable) {
        return;
      }
      e.preventDefault();
      toggleEnabled();
    }
  });

  // YouTube SPA navigation events + URL polling fallback (for Shorts/history.replaceState)
  let lastSeenHref = window.location.href;
  let wasAdPlaying = false;
  function checkNavigation() {
    lastSeenHref = window.location.href;
    handleNavigation();
  }
  window.addEventListener('yt-navigate-finish', checkNavigation);
  window.addEventListener('yt-page-data-updated', checkNavigation);
  window.addEventListener('popstate', checkNavigation);
  setInterval(() => {
    if (window.location.href !== lastSeenHref) {
      checkNavigation();
      return;
    }
    // Self-healing supervisor: recover after mid-roll ads or YouTube <video> element swaps
    const nowAd = isAdPlaying();
    if (wasAdPlaying && !nowAd && activeVideoEl && segments.length > 0) {
      dubber.onSeeked(activeVideoEl.currentTime * 1000);
    }
    wasAdPlaying = nowAd;

    if (currentVideoId && settings.enabled && segments.length > 0 && lastStatus !== 'skipped_same_lang') {
      const video = findMainVideo();
      if (video && video !== activeVideoEl) {
        attachVideoListeners(video);
      }
      if (activeVideoEl && !activeVideoEl.paused && !activeVideoEl.ended && !nowAd && !tickTimer) {
        startTickLoop();
      }
    }
  }, 600);

  // Also ensure audio volume is restored if user closes/leaves tab
  window.addEventListener('beforeunload', () => {
    stopTickLoop();
    dubber.destroy();
  });

  // Bootstrap
  (async () => {
    await loadSettings();
    handleNavigation();
  })();
})();
