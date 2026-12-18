(() => {
  'use strict';

  const NS = (window.YtViDub = window.YtViDub || {});

  function base64ToBlobUrl(b64) {
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) {
      bytes[i] = bin.charCodeAt(i);
    }
    const blob = new Blob([bytes], { type: 'audio/mpeg' });
    return URL.createObjectURL(blob);
  }

  class DubberEngine {
    constructor(callbacks = {}) {
      this.callbacks = callbacks; // { onStatus, onSubtitle, onNeedTranslation }
      this.video = null;
      this.settings = {
        enabled: true,
        targetLang: 'auto',
        ttsEngine: 'auto', // 'auto' | 'edge_speech' | 'google_tts'
        preferredVoice: '',
        speechRate: 1.12,
        speechPitch: 1.0,
        autoSyncRate: true,
        duckVolume: 0.18,
        showSubtitleOverlay: true
      };

      this.segments = [];
      this.spokenIds = new Set();
      this.isSpeaking = false;
      this.speakingSegId = null;
      this.currentUtterance = null;
      this.watchdogTimer = null;
      this.startTimeoutTimer = null;
      this.speechGeneration = 0;

      // Audio ducking state
      this.isDucked = false;
      this.originalVolume = 1.0;
      this.duckRafId = null;
      this.internalVolumeChange = false;

      // Edge SpeechSynthesis state
      this.voices = [];
      this.activeVoice = null;
      this.targetVoicesCount = 0;
      this.voicesLoadedOnce = false;
      this.blockedByAutoplay = false;
      this.avoidOnlineVoice = false;
      this.edgeCooldownCount = 0;
      this.consecutiveEdgeFailures = 0;
      this.speakStartedAt = 0;
      this.speakDelayTimer = null;
      this.lastSpeechEvent = 'idle';

      // Google TTS Audio fallback state + prefetch cache (segId -> Promise<string[] base64>)
      this.ttsAudioCache = new Map();
      this.activeAudioEl = null;
      this.activeBlobUrls = [];

      this._onVolumeChange = this._onVolumeChange.bind(this);
      this._onVoicesChanged = this._onVoicesChanged.bind(this);

      if ('speechSynthesis' in window) {
        this._refreshVoices();
        window.speechSynthesis.addEventListener('voiceschanged', this._onVoicesChanged);
      }
    }

    _onVoicesChanged() {
      this._refreshVoices();
    }

    _refreshVoices() {
      if (!('speechSynthesis' in window)) return;
      const list = window.speechSynthesis.getVoices() || [];
      if (list.length > 0) {
        this.voices = list;
        this.voicesLoadedOnce = true;
        this.activeVoice = this.resolveVoice(this.settings.preferredVoice);
      }
    }

    _getResolvedTargetLang() {
      const Lang = window.YtViDubLang;
      return Lang ? Lang.resolveTargetLanguage(this.settings.targetLang) : 'vi';
    }

    resolveVoice(preferredName) {
      const list = this.voices.length > 0
        ? this.voices
        : (window.speechSynthesis?.getVoices?.() || []);

      if (list.length === 0) return null;

      const Lang = window.YtViDubLang;
      const targetLang = this._getResolvedTargetLang();
      const targetVoices = list.filter((v) =>
        Lang ? Lang.matchesLanguage(v.lang, targetLang) : /^vi\b/i.test(v.lang)
      );
      this.targetVoicesCount = targetVoices.length;
      if (targetVoices.length === 0) return null;

      if (this.avoidOnlineVoice) {
        const localVoice = targetVoices.find((v) => v.localService);
        if (localVoice) return localVoice;
      }

      if (preferredName) {
        const normalize = (s) =>
          String(s || '')
            .normalize('NFD')
            .replace(/[\u0300-\u036f]/g, '')
            .replace(/đ/gi, 'd')
            .replace(/\s+/g, '')
            .toLowerCase();

        const prefNorm = normalize(preferredName);
        const exact = targetVoices.find((v) => v.name.toLowerCase() === preferredName.toLowerCase());
        if (exact) return exact;
        const normMatch = targetVoices.find((v) => normalize(v.name).includes(prefNorm) || prefNorm.includes(normalize(v.name)));
        if (normMatch) return normMatch;
      }

      const onlineNatural = targetVoices.find((v) => /online.*natural/i.test(v.name));
      if (onlineNatural) return onlineNatural;

      return targetVoices[0];
    }

    getTargetVoices() {
      this._refreshVoices();
      const Lang = window.YtViDubLang;
      const targetLang = this._getResolvedTargetLang();
      return this.voices.filter((v) =>
        Lang ? Lang.matchesLanguage(v.lang, targetLang) : /^vi\b/i.test(v.lang)
      );
    }

    _shouldUseAudioFallback() {
      const mode = this.settings.ttsEngine || 'auto';
      if (mode === 'google_tts') return true;
      if (mode === 'edge_speech') return false;

      this._refreshVoices();
      if (this.edgeCooldownCount > 0) {
        this.edgeCooldownCount--;
        return true;
      }
      if (this.voicesLoadedOnce && this.targetVoicesCount === 0) return true;
      if (!('speechSynthesis' in window)) return true;
      return false;
    }

    updateSettings(newSettings) {
      const prevEnabled = this.settings.enabled;
      const prevEngine = this.settings.ttsEngine;
      const prevTargetLang = this._getResolvedTargetLang();
      this.settings = { ...this.settings, ...newSettings };
      const nextTargetLang = this._getResolvedTargetLang();
      this.activeVoice = this.resolveVoice(this.settings.preferredVoice);

      if (prevEngine !== this.settings.ttsEngine || prevTargetLang !== nextTargetLang) {
        this.edgeCooldownCount = 0;
        this.consecutiveEdgeFailures = 0;
        this.ttsAudioCache.clear();
      }

      if (prevEnabled && !this.settings.enabled) {
        this.stopSpeech();
        this.unduck(true);
        this.callbacks.onSubtitle?.('');
      }
    }

    attachVideo(videoEl) {
      if (this.video === videoEl) return;
      this.detachVideo();
      this.video = videoEl;
      if (this.video) {
        this.originalVolume = this.video.volume;
        this.video.addEventListener('volumechange', this._onVolumeChange);
      }
    }

    detachVideo() {
      this.stopSpeech();
      if (this.video) {
        this.unduck(true);
        this.video.removeEventListener('volumechange', this._onVolumeChange);
      }
      this.video = null;
    }

    _onVolumeChange() {
      if (!this.video || this.internalVolumeChange) return;
      if (!this.isDucked) {
        this.originalVolume = this.video.volume;
      } else {
        const factor = Math.max(0.05, this.settings.duckVolume);
        if (this.video.volume > this.originalVolume * factor + 0.08) {
          this.originalVolume = this.video.volume;
        }
      }
    }

    setSegments(segments) {
      this.stopSpeech();
      this.segments = Array.isArray(segments) ? segments : [];
      this.spokenIds.clear();
      this.ttsAudioCache.clear();
      this.blockedByAutoplay = false;
    }

    resetPlaybackState() {
      this.stopSpeech();
      this.spokenIds.clear();
      this.blockedByAutoplay = false;
      this.callbacks.onSubtitle?.('');
    }

    onSeeked(currentMs) {
      this.stopSpeech();
      this.callbacks.onSubtitle?.('');
      for (const id of Array.from(this.spokenIds)) {
        const seg = this.segments[id];
        if (!seg || seg.endMs >= currentMs - 300) {
          this.spokenIds.delete(id);
        }
      }
    }

    _rampVolume(targetVol, durationMs = 140) {
      if (!this.video) return;
      if (this.duckRafId) {
        cancelAnimationFrame(this.duckRafId);
        this.duckRafId = null;
      }

      const startVol = this.video.volume;
      const clampedTarget = Math.max(0, Math.min(1, targetVol));
      if (Math.abs(startVol - clampedTarget) < 0.01 || durationMs <= 0) {
        this.internalVolumeChange = true;
        this.video.volume = clampedTarget;
        this.internalVolumeChange = false;
        return;
      }

      const startTime = performance.now();
      const step = (now) => {
        if (!this.video) return;
        const progress = Math.min(1, (now - startTime) / durationMs);
        const eased = progress * (2 - progress);
        this.internalVolumeChange = true;
        this.video.volume = Math.max(0, Math.min(1, startVol + (clampedTarget - startVol) * eased));
        this.internalVolumeChange = false;

        if (progress < 1) {
          this.duckRafId = requestAnimationFrame(step);
        } else {
          this.duckRafId = null;
        }
      };
      this.duckRafId = requestAnimationFrame(step);
    }

    duck() {
      if (!this.video) return;
      if (!this.isDucked) {
        this.originalVolume = this.video.volume;
        this.isDucked = true;
      }
      const duckRatio = Math.max(0, Math.min(1, Number(this.settings.duckVolume ?? 0.18)));
      const target = this.originalVolume * duckRatio;
      this._rampVolume(target, 120);
    }

    unduck(immediate = false) {
      if (!this.video || !this.isDucked) return;
      const restoreTo = Math.max(0, Math.min(1, this.originalVolume));
      this.isDucked = false;
      this._rampVolume(restoreTo, immediate ? 0 : 200);
    }

    _cleanupActiveAudio() {
      if (this.activeAudioEl) {
        try {
          this.activeAudioEl.onended = null;
          this.activeAudioEl.onerror = null;
          this.activeAudioEl.pause();
          this.activeAudioEl.src = '';
        } catch {
          // Ignore
        }
        this.activeAudioEl = null;
      }
      for (const url of this.activeBlobUrls) {
        try {
          URL.revokeObjectURL(url);
        } catch {
          // Ignore
        }
      }
      this.activeBlobUrls = [];
    }

    stopSpeech(markUnfinishedAsUnspoken = true) {
      this.speechGeneration++;
      if (this.speakDelayTimer) {
        clearTimeout(this.speakDelayTimer);
        this.speakDelayTimer = null;
      }
      if (this.startTimeoutTimer) {
        clearTimeout(this.startTimeoutTimer);
        this.startTimeoutTimer = null;
      }
      if (this.watchdogTimer) {
        clearTimeout(this.watchdogTimer);
        this.watchdogTimer = null;
      }

      if (markUnfinishedAsUnspoken && this.isSpeaking && this.speakingSegId !== null) {
        this.spokenIds.delete(this.speakingSegId);
      }

      this.isSpeaking = false;
      this.speakingSegId = null;
      this.currentUtterance = null;

      this._cleanupActiveAudio();

      if ('speechSynthesis' in window) {
        try {
          window.speechSynthesis.cancel();
        } catch {
          // Ignore
        }
      }
      this.unduck(false);
    }

    _computeRate(seg, currentMs) {
      const videoRate = this.video?.playbackRate || 1.0;
      const userRate = Number(this.settings.speechRate || 1.12);
      let rate = userRate * videoRate;

      if (this.settings.autoSyncRate && seg.textVi) {
        const nextSeg = this.segments[seg.id + 1] || null;
        const windowEndMs = nextSeg
          ? Math.max(seg.endMs, Math.min(nextSeg.startMs + 350, seg.endMs + 1400))
          : seg.endMs + 1400;
        const availableSec = Math.max(0.85, (windowEndMs - currentMs) / 1000);

        const Lang = window.YtViDubLang;
        const cps = Lang ? Lang.getLanguageInfo(this._getResolvedTargetLang()).charsPerSec : 15.5;
        const estDurationAt1x = Math.max(0.8, seg.textVi.length / cps);
        const estDurationAtRate = estDurationAt1x / Math.max(0.75, rate);

        if (estDurationAtRate > availableSec) {
          const neededRate = estDurationAt1x / availableSec;
          const maxBoost = Math.min(2.2, rate * 1.38);
          rate = Math.min(maxBoost, Math.max(rate, neededRate));
        }
      }

      return Math.max(0.75, Math.min(2.2, Number(rate.toFixed(2))));
    }

    _getTtsAudioChunks(seg) {
      if (!seg?.textVi) return Promise.resolve([]);
      if (this.ttsAudioCache.has(seg.id)) {
        return this.ttsAudioCache.get(seg.id);
      }

      const targetLang = this._getResolvedTargetLang();
      const promise = chrome.runtime
        .sendMessage({ type: 'FETCH_TTS_AUDIO', text: seg.textVi, targetLang })
        .then((res) => {
          if (res?.ok && Array.isArray(res.chunks) && res.chunks.length > 0) {
            return res.chunks;
          }
          throw new Error(res?.error || 'No TTS chunks returned');
        })
        .catch((err) => {
          this.ttsAudioCache.delete(seg.id);
          throw err;
        });

      this.ttsAudioCache.set(seg.id, promise);

      // Keep cache bounded
      if (this.ttsAudioCache.size > 16) {
        const oldestKey = this.ttsAudioCache.keys().next().value;
        this.ttsAudioCache.delete(oldestKey);
      }

      return promise;
    }

    _prefetchNextAudio(segId) {
      for (let offset = 1; offset <= 2; offset++) {
        const nextSeg = this.segments[segId + offset];
        if (nextSeg?.textVi && !this.ttsAudioCache.has(nextSeg.id)) {
          this._getTtsAudioChunks(nextSeg).catch(() => {});
        }
      }
    }

    async _speakViaAudioTTS(seg, currentMs, generation) {
      this.isSpeaking = true;
      this.speakingSegId = seg.id;
      this.speakStartedAt = Date.now();
      this.spokenIds.add(seg.id);
      this.lastSpeechEvent = 'audio:fetching';

      // Prefetch upcoming segments silently
      this._prefetchNextAudio(seg.id);

      try {
        const b64Chunks = await this._getTtsAudioChunks(seg);
        if (generation !== this.speechGeneration || !this.settings.enabled) return;

        if (!b64Chunks || b64Chunks.length === 0) {
          this.isSpeaking = false;
          this.speakingSegId = null;
          this.unduck(false);
          return;
        }

        const rate = this._computeRate(seg, currentMs);
        this.duck();
        this.lastSpeechEvent = 'speaking:audio';
        this.callbacks.onStatus?.('speaking');
        if (this.settings.showSubtitleOverlay) {
          this.callbacks.onSubtitle?.(seg.textVi);
        }

        for (let i = 0; i < b64Chunks.length; i++) {
          if (generation !== this.speechGeneration) return;
          const blobUrl = base64ToBlobUrl(b64Chunks[i]);
          this.activeBlobUrls.push(blobUrl);

          await new Promise((resolve, reject) => {
            if (generation !== this.speechGeneration) {
              resolve();
              return;
            }
            const audio = new Audio(blobUrl);
            audio.playbackRate = rate;
            audio.volume = 1.0;
            this.activeAudioEl = audio;

            const chunkGuard = setTimeout(() => resolve(), 18000);
            audio.onended = () => {
              clearTimeout(chunkGuard);
              resolve();
            };
            audio.onerror = () => {
              clearTimeout(chunkGuard);
              reject(new Error('Audio element playback error'));
            };

            const playPromise = audio.play();
            if (playPromise && typeof playPromise.catch === 'function') {
              playPromise.catch((e) => {
                clearTimeout(chunkGuard);
                reject(e);
              });
            }
          });
        }

        if (generation !== this.speechGeneration) return;
        this.lastSpeechEvent = 'ended:audio';
        this.isSpeaking = false;
        this.speakingSegId = null;
        this._cleanupActiveAudio();
        this.unduck(false);
        this.callbacks.onStatus?.('active');
      } catch (err) {
        if (generation !== this.speechGeneration) return;
        this._cleanupActiveAudio();
        this.isSpeaking = false;
        this.speakingSegId = null;
        this.unduck(false);

        if (err?.name === 'NotAllowedError') {
          this.lastSpeechEvent = 'error:not-allowed';
          this.blockedByAutoplay = true;
          this.spokenIds.delete(seg.id);
          this.callbacks.onStatus?.('blocked_autoplay');
        } else {
          this.lastSpeechEvent = `error:audio:${err?.message || 'failed'}`;
          console.warn('[VI-Dub] Audio TTS playback failed:', err);
          // Reset Edge cooldown so next segment immediately tries Edge TTS again if audio endpoint failed
          this.edgeCooldownCount = 0;
          this.callbacks.onStatus?.('active');
        }
      }
    }

    _speakSegment(seg, currentMs) {
      if (!seg?.textVi) return;

      const generation = ++this.speechGeneration;
      this._cleanupActiveAudio();

      if (this._shouldUseAudioFallback()) {
        this._speakViaAudioTTS(seg, currentMs, generation);
        return;
      }

      this._refreshVoices();
      if (this.speakDelayTimer) {
        clearTimeout(this.speakDelayTimer);
        this.speakDelayTimer = null;
      }
      if (this.startTimeoutTimer) {
        clearTimeout(this.startTimeoutTimer);
        this.startTimeoutTimer = null;
      }

      const synth = window.speechSynthesis;
      const needsCancel = synth.speaking || synth.pending;
      if (needsCancel) {
        try {
          synth.cancel();
        } catch {
          // Ignore
        }
      }

      const utterance = new SpeechSynthesisUtterance(seg.textVi);
      this.currentUtterance = utterance;
      this.isSpeaking = true;
      this.speakingSegId = seg.id;
      this.speakStartedAt = Date.now();
      this.spokenIds.add(seg.id);

      const Lang = window.YtViDubLang;
      const targetLang = this._getResolvedTargetLang();
      const langInfo = Lang ? Lang.getLanguageInfo(targetLang) : { bcp47: 'vi-VN', charsPerSec: 15.5 };

      if (!this.activeVoice) {
        this.activeVoice = this.resolveVoice(this.settings.preferredVoice);
      }
      if (this.activeVoice && !(this.avoidOnlineVoice && !this.activeVoice.localService)) {
        utterance.voice = this.activeVoice;
        utterance.lang = this.activeVoice.lang;
      } else {
        utterance.lang = langInfo.bcp47;
      }

      utterance.rate = this._computeRate(seg, currentMs);
      utterance.pitch = Number(this.settings.speechPitch || 1.0);
      utterance.volume = 1.0;

      const minCps = Math.max(2.5, langInfo.charsPerSec * 0.45);
      const estimatedMs = Math.max(7000, Math.round((seg.textVi.length / minCps) * 1000) + 4500);
      if (this.watchdogTimer) clearTimeout(this.watchdogTimer);
      this.watchdogTimer = setTimeout(() => {
        if (generation !== this.speechGeneration) return;
        console.warn('[VI-Dub] Speech watchdog triggered, recovering queue.');
        this.consecutiveEdgeFailures++;
        if (this.consecutiveEdgeFailures >= 2) {
          this.edgeCooldownCount = 4;
        }
        this.stopSpeech(false);
        this.callbacks.onStatus?.('active');
      }, estimatedMs);

      utterance.onstart = () => {
        if (generation !== this.speechGeneration) return;
        if (this.startTimeoutTimer) {
          clearTimeout(this.startTimeoutTimer);
          this.startTimeoutTimer = null;
        }
        this.consecutiveEdgeFailures = 0;
        this.lastSpeechEvent = 'speaking:edge';
        this.blockedByAutoplay = false;
        this.duck();
        this.callbacks.onStatus?.('speaking');
        if (this.settings.showSubtitleOverlay) {
          this.callbacks.onSubtitle?.(seg.textVi);
        }
      };

      utterance.onend = () => {
        if (generation !== this.speechGeneration) return;
        this.lastSpeechEvent = 'ended:edge';
        if (this.startTimeoutTimer) {
          clearTimeout(this.startTimeoutTimer);
          this.startTimeoutTimer = null;
        }
        if (this.watchdogTimer) {
          clearTimeout(this.watchdogTimer);
          this.watchdogTimer = null;
        }
        this.isSpeaking = false;
        this.speakingSegId = null;
        this.currentUtterance = null;
        this.unduck(false);
        this.callbacks.onStatus?.('active');
      };

      utterance.onerror = (event) => {
        if (generation !== this.speechGeneration) return;
        if (this.startTimeoutTimer) {
          clearTimeout(this.startTimeoutTimer);
          this.startTimeoutTimer = null;
        }
        if (this.watchdogTimer) {
          clearTimeout(this.watchdogTimer);
          this.watchdogTimer = null;
        }
        const errCode = event?.error || 'unknown';
        this.lastSpeechEvent = `error:${errCode}`;
        this.isSpeaking = false;
        this.speakingSegId = null;
        this.currentUtterance = null;
        this.unduck(false);

        if (errCode === 'not-allowed') {
          this.blockedByAutoplay = true;
          this.spokenIds.delete(seg.id);
          this.callbacks.onStatus?.('blocked_autoplay');
        } else if (errCode !== 'interrupted' && errCode !== 'canceled') {
          console.warn('[VI-Dub] Edge SpeechSynthesis error:', errCode);
          if (this.settings.ttsEngine === 'auto') {
            this.consecutiveEdgeFailures++;
            if (this.consecutiveEdgeFailures >= 2) {
              this.edgeCooldownCount = 4;
            }
            this.spokenIds.delete(seg.id);
            const nextGen = ++this.speechGeneration;
            this._speakViaAudioTTS(seg, currentMs, nextGen);
            return;
          }
          this.callbacks.onStatus?.('active');
        }
      };

      const startSpeak = () => {
        if (generation !== this.speechGeneration) return;
        this.lastSpeechEvent = 'queued:edge';
        this.duck();
        try {
          if (synth.paused) synth.resume();
          synth.speak(utterance);

          // If Edge Web Speech API stays silent (> 3800ms without onstart) in 'auto' mode, fallback temporarily
          if (this.settings.ttsEngine === 'auto') {
            this.startTimeoutTimer = setTimeout(() => {
              if (generation !== this.speechGeneration) return;
              if (this.lastSpeechEvent === 'queued:edge') {
                console.warn('[VI-Dub] Edge SpeechSynthesis silent timeout, temporary audio fallback.');
                this.consecutiveEdgeFailures++;
                if (this.consecutiveEdgeFailures >= 2) {
                  this.edgeCooldownCount = 4;
                }
                try { synth.cancel(); } catch {}
                const nextGen = ++this.speechGeneration;
                this._speakViaAudioTTS(seg, currentMs, nextGen);
              }
            }, 3800);
          }
        } catch (err) {
          this.lastSpeechEvent = `throw:${err.message}`;
          console.warn('[VI-Dub] synth.speak threw:', err);
          if (this.settings.ttsEngine === 'auto') {
            this.edgeCooldownCount = 4;
            const nextGen = ++this.speechGeneration;
            this._speakViaAudioTTS(seg, currentMs, nextGen);
            return;
          }
          this.isSpeaking = false;
          this.speakingSegId = null;
          this.unduck(false);
        }
      };

      if (needsCancel) {
        this.speakDelayTimer = setTimeout(() => {
          this.speakDelayTimer = null;
          startSpeak();
        }, 45);
      } else {
        startSpeak();
      }
    }

    /**
     * Called frequently while video is playing.
     */
    tick(currentMs) {
      if (!this.settings.enabled || !this.video || this.video.paused || this.video.ended) {
        return;
      }
      if (this.segments.length === 0 || this.blockedByAutoplay) return;

      if (this.settings.showSubtitleOverlay && !this.isSpeaking) {
        const activeSeg = this._findActiveOverlaySegment(currentMs);
        this.callbacks.onSubtitle?.(activeSeg?.textVi || '');
      } else if (!this.settings.showSubtitleOverlay) {
        this.callbacks.onSubtitle?.('');
      }

      if (this.isSpeaking) {
        if (this.speakStartedAt > 0 && Date.now() - this.speakStartedAt > 24000) {
          console.warn('[VI-Dub] Absolute speaking guard triggered, resetting speech queue.');
          this.stopSpeech(false);
        } else {
          return;
        }
      }

      const candidate = this._findNextSpeakableSegment(currentMs);
      if (!candidate) return;

      if (candidate.textVi) {
        this._speakSegment(candidate, currentMs);
      } else {
        this.callbacks.onNeedTranslation?.(candidate.id);
      }
    }

    _findActiveOverlaySegment(currentMs) {
      for (let i = 0; i < this.segments.length; i++) {
        const seg = this.segments[i];
        if (currentMs >= seg.startMs - 100 && currentMs <= seg.endMs + 400) {
          return seg;
        }
        if (seg.startMs > currentMs + 200) break;
      }
      return null;
    }

    _findNextSpeakableSegment(currentMs) {
      for (let i = 0; i < this.segments.length; i++) {
        const seg = this.segments[i];
        if (this.spokenIds.has(seg.id)) continue;

        if (seg.endMs < currentMs - 1200) {
          this.spokenIds.add(seg.id);
          continue;
        }

        if (seg.startMs > currentMs + 180) {
          break;
        }

        return seg;
      }
      return null;
    }

    retryAfterUserInteraction() {
      if (this.blockedByAutoplay) {
        this.blockedByAutoplay = false;
        this.callbacks.onStatus?.('active');
        if (this.video && !this.video.paused) {
          this.tick(this.video.currentTime * 1000);
        }
      }
    }

    destroy() {
      this.detachVideo();
      this.ttsAudioCache.clear();
      if ('speechSynthesis' in window) {
        window.speechSynthesis.removeEventListener('voiceschanged', this._onVoicesChanged);
      }
    }
  }

  NS.DubberEngine = DubberEngine;
})();
