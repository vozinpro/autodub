(() => {
  'use strict';

  const NS = (window.YtViDub = window.YtViDub || {});

  function findLargestVideo() {
    const videos = Array.from(document.querySelectorAll('video'));
    if (videos.length === 0) return null;
    videos.sort((a, b) => {
      const ra = a.getBoundingClientRect();
      const rb = b.getBoundingClientRect();
      return rb.width * rb.height - ra.width * ra.height;
    });
    return videos[0];
  }

  function pickBestTrackElement(trackEls, targetLang) {
    const Lang = window.YtViDubLang;
    const valid = trackEls.filter((el) => {
      const kind = (el.getAttribute('kind') || 'subtitles').toLowerCase();
      return kind === 'captions' || kind === 'subtitles' || kind === '';
    });
    if (valid.length === 0) return null;

    const targetMatch = valid.find((el) => Lang?.matchesLanguage(el.srclang, targetLang));
    if (targetMatch) return { el: targetMatch, alreadyTargetLang: true };

    const enMatch = valid.find((el) => /^en\b/i.test(el.srclang || ''));
    if (enMatch) return { el: enMatch, alreadyTargetLang: Lang?.matchesLanguage('en', targetLang) || false };

    const def = valid.find((el) => el.default) || valid[0];
    return {
      el: def,
      alreadyTargetLang: Boolean(def.srclang && Lang?.matchesLanguage(def.srclang, targetLang))
    };
  }

  function pickBestTextTrack(textTracks, targetLang) {
    const Lang = window.YtViDubLang;
    const list = Array.from(textTracks || []).filter((t) => {
      const kind = (t.kind || '').toLowerCase();
      return kind === 'captions' || kind === 'subtitles';
    });
    if (list.length === 0) return null;

    const targetMatch = list.find((t) => Lang?.matchesLanguage(t.language, targetLang));
    if (targetMatch) return { track: targetMatch, alreadyTargetLang: true };

    const enMatch = list.find((t) => /^en\b/i.test(t.language || ''));
    if (enMatch) return { track: enMatch, alreadyTargetLang: Lang?.matchesLanguage('en', targetLang) || false };

    const showing = list.find((t) => t.mode === 'showing') || list[0];
    return {
      track: showing,
      alreadyTargetLang: Boolean(showing.language && Lang?.matchesLanguage(showing.language, targetLang))
    };
  }

  function cuesFromTextTrack(track) {
    if (!track?.cues || track.cues.length === 0) return [];
    return Array.from(track.cues)
      .map((c) => ({
        startMs: Math.max(0, Math.round((c.startTime || 0) * 1000)),
        endMs: Math.max(500, Math.round((c.endTime || (c.startTime || 0) + 2) * 1000)),
        text: String(c.text || '').replace(/<[^>]+>/g, '').replace(/\r?\n/g, ' ').trim()
      }))
      .filter((c) => c.text.length > 0);
  }

  async function fetchTrackText(src) {
    try {
      const resp = await fetch(src, { credentials: 'include' });
      if (resp.ok) {
        const text = await resp.text();
        if (text && text.trim()) return text;
      }
    } catch {
      // Fallback to background fetch for cross-origin CDN tracks
    }
    try {
      const bgRes = await chrome.runtime.sendMessage({ type: 'FETCH_URL_TEXT', url: src });
      if (bgRes?.ok && bgRes.text) return bgRes.text;
    } catch {
      // Ignore
    }
    return '';
  }

  async function fetchHtml5Transcript(video, targetLang = 'en') {
    if (!video) return { cues: [], reason: 'no_video' };

    // 1. Try <track src="..."> elements first
    const trackEls = Array.from(video.querySelectorAll('track'));
    const pickedEl = pickBestTrackElement(trackEls, targetLang);
    if (pickedEl?.el?.src) {
      const rawText = await fetchTrackText(pickedEl.el.src);
      if (rawText && window.YtViDubParsers) {
        const cues = window.YtViDubParsers.parseCaptionBody(rawText);
        if (cues.length > 0) {
          return {
            cues,
            languageCode: pickedEl.el.srclang || 'en',
            alreadyTargetLang: pickedEl.alreadyTargetLang,
            title: document.title
          };
        }
      }
    }

    // 2. Try live video.textTracks (including dynamically injected cues)
    const pickedTrack = pickBestTextTrack(video.textTracks, targetLang);
    if (pickedTrack?.track) {
      const tr = pickedTrack.track;
      const prevMode = tr.mode;
      if (tr.mode === 'disabled') {
        tr.mode = 'hidden';
      }
      // Wait briefly for browser to populate TextTrackCueList
      for (let i = 0; i < 8; i++) {
        const cues = cuesFromTextTrack(tr);
        if (cues.length > 0) {
          if (prevMode === 'disabled') tr.mode = 'hidden';
          return {
            cues,
            languageCode: tr.language || 'en',
            alreadyTargetLang: pickedTrack.alreadyTargetLang,
            title: document.title
          };
        }
        await new Promise((r) => setTimeout(r, 250));
      }
    }

    return { cues: [], reason: 'no_captions', title: document.title };
  }

  NS.html5Adapter = {
    findLargestVideo,
    fetchHtml5Transcript
  };
})();
