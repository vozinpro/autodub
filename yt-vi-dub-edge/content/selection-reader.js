(() => {
  'use strict';

  if (window.__YT_VI_DUB_READER_LOADED__) return;
  window.__YT_VI_DUB_READER_LOADED__ = true;

  const Lang = window.YtViDubLang;
  const t = (k, subs = [], fb = '') => (Lang?.t ? Lang.t(k, subs, fb) : fb || k);

  let readerBox = null;
  let statusEl = null;
  let textEl = null;
  let stopBtn = null;
  let activeRunId = 0;
  let activeAudio = null;
  let activeBlobUrl = null;

  function splitSentences(raw) {
    const clean = String(raw || '').replace(/\s+/g, ' ').trim();
    if (!clean) return [];
    const parts = clean.match(/[^.!?。！？\n]+[.!?。！？]?/g) || [clean];
    const chunks = [];
    let buf = '';
    for (const part of parts) {
      const p = part.trim();
      if (!p) continue;
      if (buf && (buf.length + p.length + 1 > 190)) {
        chunks.push(buf);
        buf = p;
      } else {
        buf = buf ? `${buf} ${p}` : p;
      }
    }
    if (buf) chunks.push(buf);
    return chunks;
  }

  function stopReading() {
    activeRunId++;
    if ('speechSynthesis' in window) {
      try { window.speechSynthesis.cancel(); } catch {}
    }
    if (activeAudio) {
      try {
        activeAudio.onended = null;
        activeAudio.onerror = null;
        activeAudio.pause();
        activeAudio.src = '';
      } catch {}
      activeAudio = null;
    }
    if (activeBlobUrl) {
      try { URL.revokeObjectURL(activeBlobUrl); } catch {}
      activeBlobUrl = null;
    }
  }

  function ensureReaderBox() {
    if (readerBox && document.body.contains(readerBox)) return;

    readerBox = document.createElement('div');
    readerBox.id = 'autodub-selection-reader';
    readerBox.style.cssText = [
      'position:fixed',
      'right:20px',
      'bottom:20px',
      'width:min(360px, calc(100vw - 32px))',
      'background:rgba(15,17,23,0.94)',
      'color:#f1f5f9',
      'border:1px solid rgba(255,255,255,0.14)',
      'border-radius:12px',
      'padding:12px 14px',
      'box-shadow:0 12px 32px rgba(0,0,0,0.45)',
      'z-index:2147483647',
      'font-family:"Segoe UI",system-ui,sans-serif',
      'font-size:13px',
      'line-height:1.45',
      'backdrop-filter:blur(8px)'
    ].join(';');

    const header = document.createElement('div');
    header.style.cssText = 'display:flex;align-items:center;justify-content:space-between;margin-bottom:6px;gap:8px;';

    statusEl = document.createElement('strong');
    statusEl.style.cssText = 'font-size:12px;color:#3ea6ff;';

    const actions = document.createElement('div');
    actions.style.cssText = 'display:flex;gap:6px;';

    stopBtn = document.createElement('button');
    stopBtn.type = 'button';
    stopBtn.textContent = 'Stop';
    stopBtn.style.cssText = 'background:#262c38;color:#f1f5f9;border:none;border-radius:6px;padding:3px 9px;font-size:11px;cursor:pointer;';
    stopBtn.addEventListener('click', () => {
      stopReading();
      readerBox?.remove();
    });

    actions.appendChild(stopBtn);
    header.appendChild(statusEl);
    header.appendChild(actions);

    textEl = document.createElement('div');
    textEl.style.cssText = 'max-height:130px;overflow-y:auto;color:#e2e8f0;font-size:13px;';

    readerBox.appendChild(header);
    readerBox.appendChild(textEl);
    document.body.appendChild(readerBox);
  }

  async function speakSentence(sentence, targetLang, settings, runId) {
    if (runId !== activeRunId) return;
    const info = Lang ? Lang.getLanguageInfo(targetLang) : { bcp47: 'en-US' };
    const rate = Number(settings?.speechRate || 1.12);
    const engine = settings?.ttsEngine || 'auto';
    const synth = 'speechSynthesis' in window ? window.speechSynthesis : null;
    const voices = synth ? synth.getVoices() : [];
    const targetVoice = voices.find((v) =>
      settings?.preferredVoice && v.name === settings.preferredVoice && Lang?.matchesLanguage(v.lang, targetLang)
    ) || voices.find((v) => Lang?.matchesLanguage(v.lang, targetLang) && /online.*natural/i.test(v.name))
      || voices.find((v) => Lang?.matchesLanguage(v.lang, targetLang));

    const useEdge = engine !== 'google_tts' && synth && (targetVoice || engine === 'edge_speech');

    if (useEdge) {
      const ok = await new Promise((resolve) => {
        if (runId !== activeRunId) { resolve(false); return; }
        const utt = new SpeechSynthesisUtterance(sentence);
        if (targetVoice) {
          utt.voice = targetVoice;
          utt.lang = targetVoice.lang;
        } else {
          utt.lang = info.bcp47;
        }
        utt.rate = rate;
        let settled = false;
        const guard = setTimeout(() => {
          if (!settled) { settled = true; try { synth.cancel(); } catch {} resolve(false); }
        }, 14000);
        utt.onend = () => { if (!settled) { settled = true; clearTimeout(guard); resolve(true); } };
        utt.onerror = () => { if (!settled) { settled = true; clearTimeout(guard); resolve(false); } };
        if (synth.paused) synth.resume();
        synth.speak(utt);
      });
      if (ok || engine === 'edge_speech' || runId !== activeRunId) return;
    }

    // Fallback to Google TTS MP3
    const res = await chrome.runtime.sendMessage({ type: 'FETCH_TTS_AUDIO', text: sentence, targetLang });
    if (runId !== activeRunId || !res?.ok || !res.chunks?.length) return;
    for (const b64 of res.chunks) {
      if (runId !== activeRunId) return;
      const bin = atob(b64);
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      activeBlobUrl = URL.createObjectURL(new Blob([bytes], { type: 'audio/mpeg' }));
      await new Promise((resolve) => {
        const audio = new Audio(activeBlobUrl);
        audio.playbackRate = rate;
        activeAudio = audio;
        const done = () => {
          if (activeBlobUrl) { try { URL.revokeObjectURL(activeBlobUrl); } catch {} activeBlobUrl = null; }
          activeAudio = null;
          resolve();
        };
        audio.onended = done;
        audio.onerror = done;
        audio.play().catch(done);
      });
    }
  }

  async function startReadSelection(rawText) {
    stopReading();
    const runId = activeRunId;
    ensureReaderBox();

    const settingsResp = await chrome.runtime.sendMessage({ type: 'GET_SETTINGS' }).catch(() => null);
    const settings = settingsResp?.settings || {};
    const targetLang = Lang ? Lang.resolveTargetLanguage(settings.targetLang || 'auto') : 'en';
    const short = Lang ? Lang.getLanguageInfo(targetLang).short : 'EN';

    statusEl.textContent = `${t('extName', [], 'Auto Dub Translate')} (${short})`;
    textEl.textContent = t('stTranslating', [short], `Translating to ${short}...`);

    const sentences = splitSentences(rawText);
    if (sentences.length === 0) return;

    const trResp = await chrome.runtime.sendMessage({
      type: 'TRANSLATE_BATCH',
      texts: sentences,
      sourceLang: 'auto',
      targetLang
    }).catch(() => null);

    if (runId !== activeRunId) return;
    const translated = trResp?.ok && Array.isArray(trResp.translations) ? trResp.translations : sentences;
    textEl.textContent = translated.join(' ');

    for (let i = 0; i < translated.length; i++) {
      if (runId !== activeRunId) return;
      statusEl.textContent = `${t('extName', [], 'Auto Dub Translate')} (${short}) • ${i + 1}/${translated.length}`;
      await speakSentence(translated[i], targetLang, settings, runId);
    }

    if (runId === activeRunId) {
      statusEl.textContent = `${t('extName', [], 'Auto Dub Translate')} (${short}) ✓`;
    }
  }

  chrome.runtime.onMessage.addListener((msg) => {
    if (msg?.type === 'READ_SELECTION' && msg.text) {
      startReadSelection(msg.text);
    }
  });
})();
