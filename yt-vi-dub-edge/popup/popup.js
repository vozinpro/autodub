'use strict';

(() => {
  const Lang = window.YtViDubLang;
  const t = (key, subs = [], fb = '') => Lang.t(key, subs, fb);

  const els = {
    headerBadge: document.getElementById('headerBadge'),
    siteEnableBar: document.getElementById('siteEnableBar'),
    enableSiteBtn: document.getElementById('enableSiteBtn'),
    enabledToggle: document.getElementById('enabledToggle'),
    tabStatusText: document.getElementById('tabStatusText'),
    targetLangSelect: document.getElementById('targetLangSelect'),
    ttsEngineSelect: document.getElementById('ttsEngineSelect'),
    voiceSelect: document.getElementById('voiceSelect'),
    voiceHintText: document.getElementById('voiceHintText'),
    testVoiceBtn: document.getElementById('testVoiceBtn'),
    rateRange: document.getElementById('rateRange'),
    rateValue: document.getElementById('rateValue'),
    autoSyncToggle: document.getElementById('autoSyncToggle'),
    duckRange: document.getElementById('duckRange'),
    duckValue: document.getElementById('duckValue'),
    subtitleToggle: document.getElementById('subtitleToggle'),
    autoDetectToggle: document.getElementById('autoDetectToggle'),
    modeSelect: document.getElementById('modeSelect'),
    localLlmBox: document.getElementById('localLlmBox'),
    localEndpointInput: document.getElementById('localEndpointInput'),
    localModelInput: document.getElementById('localModelInput'),
    testLocalBtn: document.getElementById('testLocalBtn'),
    localTestStatus: document.getElementById('localTestStatus'),
    donateBtn: document.getElementById('donateBtn'),
    resetBtn: document.getElementById('resetBtn')
  };

  const DONATE_URL =
    'https://www.paypal.com/donate/?business=admin%40d3s.one&no_recurring=0&item_name=Support+Auto+Dub+Translate&currency_code=USD';

  let currentSettings = {};

  function applyI18n() {
    document.querySelectorAll('[data-i18n]').forEach((el) => {
      const key = el.getAttribute('data-i18n');
      const translated = t(key, [], el.textContent);
      if (translated) el.textContent = translated;
    });
  }

  function getResolvedLang() {
    return Lang.resolveTargetLanguage(els.targetLangSelect.value || currentSettings.targetLang || 'auto');
  }

  function populateTargetLanguages(selectedValue) {
    const edgeLang = Lang.getEdgeDefaultLanguage();
    const edgeInfo = Lang.getLanguageInfo(edgeLang);

    els.targetLangSelect.innerHTML = '';

    const autoOpt = document.createElement('option');
    autoOpt.value = 'auto';
    autoOpt.textContent = t('optAutoEdge', [edgeInfo.label], `Auto (Edge: ${edgeInfo.label})`);
    els.targetLangSelect.appendChild(autoOpt);

    for (const lang of Lang.SUPPORTED_LANGUAGES) {
      const opt = document.createElement('option');
      opt.value = lang.code;
      opt.textContent = lang.label;
      els.targetLangSelect.appendChild(opt);
    }

    els.targetLangSelect.value = selectedValue || 'auto';
    if (!els.targetLangSelect.value) {
      els.targetLangSelect.value = 'auto';
    }
    updateHeaderBadge();
  }

  function updateHeaderBadge() {
    const info = Lang.getLanguageInfo(getResolvedLang());
    els.headerBadge.textContent = info.short;
  }

  function populateVoices(preferredVoice) {
    const targetLang = getResolvedLang();
    const info = Lang.getLanguageInfo(targetLang);
    const allVoices = ('speechSynthesis' in window) ? window.speechSynthesis.getVoices() : [];
    const targetVoices = allVoices.filter((v) => Lang.matchesLanguage(v.lang, targetLang));

    els.voiceSelect.innerHTML = '';

    if (targetVoices.length > 0) {
      els.voiceHintText.textContent = t('hintVoices', [targetVoices.length, info.short], `${targetVoices.length} Edge voice(s) ready for ${info.short}.`);
      targetVoices.sort((a, b) => {
        const aNat = /online.*natural/i.test(a.name) ? 0 : 1;
        const bNat = /online.*natural/i.test(b.name) ? 0 : 1;
        return aNat - bNat || a.name.localeCompare(b.name);
      });

      for (const voice of targetVoices) {
        const opt = document.createElement('option');
        opt.value = voice.name;
        opt.textContent = voice.name.replace(/\s*-\s*[^-]+$/, '');
        els.voiceSelect.appendChild(opt);
      }
    } else {
      els.voiceHintText.textContent = t('hintNoVoice', [info.short], `0 Edge voices for ${info.short} -> Using Google TTS MP3.`);
      const opt = document.createElement('option');
      opt.value = '';
      opt.textContent = t('autoGoogleOpt', [info.short], `Auto (Google TTS ${info.short})`);
      els.voiceSelect.appendChild(opt);
    }

    if (preferredVoice && targetVoices.length > 0) {
      const match = Array.from(els.voiceSelect.options).find(
        (o) => o.value === preferredVoice || o.value.toLowerCase().includes(preferredVoice.toLowerCase())
      );
      if (match) {
        els.voiceSelect.value = match.value;
      }
    }
  }

  function renderSettings(s) {
    currentSettings = s;
    els.enabledToggle.checked = Boolean(s.enabled);
    populateTargetLanguages(s.targetLang || 'auto');
    els.ttsEngineSelect.value = s.ttsEngine || 'auto';
    els.rateRange.value = String(s.speechRate ?? 1.12);
    els.rateValue.textContent = `${Number(s.speechRate ?? 1.12).toFixed(2)}x`;
    els.autoSyncToggle.checked = Boolean(s.autoSyncRate);
    els.duckRange.value = String(s.duckVolume ?? 0.18);
    els.duckValue.textContent = `${Math.round(Number(s.duckVolume ?? 0.18) * 100)}%`;
    els.subtitleToggle.checked = Boolean(s.showSubtitleOverlay);
    els.autoDetectToggle.checked = s.autoDetectLanguage !== false;
    els.modeSelect.value = s.translationMode || 'google_free';
    els.localEndpointInput.value = s.localEndpoint || 'http://localhost:11434/v1/chat/completions';
    els.localModelInput.value = s.localModel || 'qwen2.5:3b';
    els.localLlmBox.classList.toggle('hidden', els.modeSelect.value !== 'local_llm');
    populateVoices(s.preferredVoice);
  }

  async function savePartial(partial) {
    currentSettings = { ...currentSettings, ...partial };
    await chrome.storage.sync.set(partial);
  }

  async function refreshTabStatus() {
    try {
      const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
      if (!tab?.id) {
        els.siteEnableBar.classList.add('hidden');
        els.tabStatusText.textContent = t('stOpenYt', [], 'Open a video page to start dubbing');
        return;
      }
      const res = await chrome.tabs.sendMessage(tab.id, { type: 'GET_TAB_STATUS' });
      if (!res?.ok) {
        if (tab.url && /^https?:\/\//i.test(tab.url)) {
          els.siteEnableBar.classList.remove('hidden');
        }
        els.tabStatusText.textContent = t('stOpenYt', [], 'Open a video page to start dubbing');
        return;
      }
      els.siteEnableBar.classList.add('hidden');

      if (!res.videoId) {
        els.tabStatusText.textContent = t('stNoVid', [res.pagePath || 'YouTube'], `Open a video page (${res.pagePath || 'YouTube'})`);
        return;
      }
      const shortLang = Lang.getLanguageInfo(res.targetLang || getResolvedLang()).short;
      const statusLabels = {
        off: res.enabled
          ? t('stWaiting', [res.videoId], `Waiting to start (${res.videoId})`)
          : t('stOff', [], 'Paused on this tab'),
        loading: res.loadingStep
          ? `${t('stLoading', [], 'Loading captions...')} (${res.loadingStep})`
          : t('stLoading', [], 'Loading captions...'),
        translating: t('stTranslating', [shortLang], `Translating to ${shortLang}...`),
        active: t('stReady', [shortLang, res.translatedCount, res.segmentCount], `Ready ${shortLang} (${res.translatedCount}/${res.segmentCount})`),
        speaking: t('stSpeaking', [shortLang, res.translatedCount, res.segmentCount], `Dubbing ${shortLang} (${res.translatedCount}/${res.segmentCount})`),
        skipped_same_lang: t('stSkipped', [shortLang], `Same language (${shortLang}) - skipped`),
        no_captions: t('stNoCap', [], 'No captions available for this video'),
        blocked_autoplay: t('stBlocked', [], 'Click the video to allow audio'),
        error: t('stError', [], 'Could not load captions')
      };
      const baseLabel = statusLabels[res.status] || t('stOpenYt', [], 'Ready');
      const errDetail = res.lastError ? ` [${res.lastError}]` : '';
      const extra = res.lastSpeechEvent && res.lastSpeechEvent.startsWith('error:')
        ? ` • ${res.lastSpeechEvent}`
        : '';
      els.tabStatusText.textContent = baseLabel + errDetail + extra;
    } catch {
      try {
        const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
        if (tab?.url && /^https?:\/\//i.test(tab.url) && !/youtube\.com/i.test(tab.url)) {
          els.siteEnableBar.classList.remove('hidden');
        }
      } catch {}
      els.tabStatusText.textContent = t('stOpenYt', [], 'Edge Neural TTS');
    }
  }

  async function testAudioFallback() {
    const targetLang = getResolvedLang();
    const info = Lang.getLanguageInfo(targetLang);
    els.voiceHintText.textContent = t('msgTestLoading', [info.short], `Loading test audio (${info.short})...`);
    try {
      const res = await chrome.runtime.sendMessage({
        type: 'FETCH_TTS_AUDIO',
        text: info.sampleText,
        targetLang
      });
      if (!res?.ok || !Array.isArray(res.chunks) || res.chunks.length === 0) {
        els.voiceHintText.textContent = t('msgTestErr', [res?.error || 'No audio'], 'Test failed');
        return;
      }
      const bin = atob(res.chunks[0]);
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      const url = URL.createObjectURL(new Blob([bytes], { type: 'audio/mpeg' }));
      const audio = new Audio(url);
      audio.playbackRate = Number(els.rateRange.value || 1.12);
      audio.onended = () => {
        URL.revokeObjectURL(url);
        els.voiceHintText.textContent = t('msgTestOk', [info.short], `Test audio OK (${info.short})`);
      };
      audio.onerror = () => {
        URL.revokeObjectURL(url);
        els.voiceHintText.textContent = t('msgTestErr', ['Audio error'], 'Test failed');
      };
      els.voiceHintText.textContent = t('msgTestPlaying', [info.short], `Playing test audio (${info.short})...`);
      await audio.play();
    } catch (err) {
      els.voiceHintText.textContent = t('msgTestErr', [err.message], `Test failed: ${err.message}`);
    }
  }

  function testVoice() {
    const targetLang = getResolvedLang();
    const info = Lang.getLanguageInfo(targetLang);
    const engine = els.ttsEngineSelect.value;
    const synth = ('speechSynthesis' in window) ? window.speechSynthesis : null;
    const voices = synth ? synth.getVoices() : [];
    const chosenName = els.voiceSelect.value;
    const targetVoice =
      voices.find((v) => v.name === chosenName && Lang.matchesLanguage(v.lang, targetLang)) ||
      voices.find((v) => Lang.matchesLanguage(v.lang, targetLang));

    if (engine === 'google_tts' || (engine === 'auto' && !targetVoice)) {
      testAudioFallback();
      return;
    }

    if (!synth) {
      testAudioFallback();
      return;
    }
    if (synth.speaking || synth.pending) {
      synth.cancel();
    }
    const utt = new SpeechSynthesisUtterance(info.sampleText);
    if (targetVoice) {
      utt.voice = targetVoice;
      utt.lang = targetVoice.lang;
      els.voiceHintText.textContent = t('msgSpeakingEdge', [targetVoice.name], `Testing: ${targetVoice.name}`);
    } else {
      utt.lang = info.bcp47;
      els.voiceHintText.textContent = t('msgTestPlaying', [info.short], `Testing (${info.short})...`);
    }
    utt.rate = Number(els.rateRange.value || 1.12);
    utt.onend = () => {
      els.voiceHintText.textContent = t('msgTestOk', [targetVoice?.name || info.short], 'Test OK');
    };
    utt.onerror = (ev) => {
      els.voiceHintText.textContent = t('msgTestErr', [ev?.error || 'unknown'], 'Error, trying MP3...');
      if (engine === 'auto') {
        testAudioFallback();
      }
    };
    setTimeout(() => {
      if (synth.paused) synth.resume();
      synth.speak(utt);
    }, 45);
  }

  // Event listeners
  els.enableSiteBtn.addEventListener('click', async () => {
    try {
      const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
      if (!tab?.id || !tab.url || !/^https?:\/\//i.test(tab.url)) return;
      const u = new URL(tab.url);
      const originPattern = `${u.origin}/*`;
      const granted = await chrome.permissions.request({ origins: [originPattern] });
      if (!granted) return;
      await chrome.runtime.sendMessage({
        type: 'INJECT_ACTIVE_SITE',
        tabId: tab.id,
        originPattern
      });
      els.siteEnableBar.classList.add('hidden');
      setTimeout(refreshTabStatus, 500);
    } catch (err) {
      els.tabStatusText.textContent = err.message;
    }
  });

  els.enabledToggle.addEventListener('change', async () => {
    const enabled = els.enabledToggle.checked;
    await savePartial({ enabled });
    try {
      const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
      if (tab?.id) {
        await chrome.tabs.sendMessage(tab.id, { type: 'TOGGLE_DUBBING', enabled });
      }
    } catch {
      // Ignore non-YouTube tab
    }
    setTimeout(refreshTabStatus, 300);
  });

  els.targetLangSelect.addEventListener('change', async () => {
    const targetLang = els.targetLangSelect.value;
    updateHeaderBadge();
    populateVoices('');
    await savePartial({ targetLang, preferredVoice: els.voiceSelect.value || '' });
    setTimeout(refreshTabStatus, 450);
  });

  els.ttsEngineSelect.addEventListener('change', () => {
    savePartial({ ttsEngine: els.ttsEngineSelect.value });
  });

  els.voiceSelect.addEventListener('change', () => {
    savePartial({ preferredVoice: els.voiceSelect.value });
  });

  els.testVoiceBtn.addEventListener('click', testVoice);

  els.rateRange.addEventListener('input', () => {
    els.rateValue.textContent = `${Number(els.rateRange.value).toFixed(2)}x`;
  });
  els.rateRange.addEventListener('change', () => {
    savePartial({ speechRate: Number(els.rateRange.value) });
  });

  els.autoSyncToggle.addEventListener('change', () => {
    savePartial({ autoSyncRate: els.autoSyncToggle.checked });
  });

  els.duckRange.addEventListener('input', () => {
    els.duckValue.textContent = `${Math.round(Number(els.duckRange.value) * 100)}%`;
  });
  els.duckRange.addEventListener('change', () => {
    savePartial({ duckVolume: Number(els.duckRange.value) });
  });

  els.subtitleToggle.addEventListener('change', () => {
    savePartial({ showSubtitleOverlay: els.subtitleToggle.checked });
  });

  els.autoDetectToggle.addEventListener('change', () => {
    savePartial({ autoDetectLanguage: els.autoDetectToggle.checked });
    setTimeout(refreshTabStatus, 450);
  });

  els.modeSelect.addEventListener('change', () => {
    const mode = els.modeSelect.value;
    els.localLlmBox.classList.toggle('hidden', mode !== 'local_llm');
    savePartial({ translationMode: mode });
  });

  els.localEndpointInput.addEventListener('change', () => {
    savePartial({ localEndpoint: els.localEndpointInput.value.trim() });
  });

  els.localModelInput.addEventListener('change', () => {
    savePartial({ localModel: els.localModelInput.value.trim() });
  });

  els.testLocalBtn.addEventListener('click', async () => {
    els.localTestStatus.textContent = '...';
    try {
      const resp = await chrome.runtime.sendMessage({
        type: 'TEST_LOCAL_LLM',
        localEndpoint: els.localEndpointInput.value.trim(),
        localModel: els.localModelInput.value.trim()
      });
      if (resp?.ok) {
        els.localTestStatus.textContent = `OK: "${resp.sample}"`;
      } else {
        els.localTestStatus.textContent = `Error: ${resp?.error || 'Failed'}`;
      }
    } catch (err) {
      els.localTestStatus.textContent = `Error: ${err.message}`;
    }
  });

  els.donateBtn.addEventListener('click', () => {
    chrome.tabs.create({ url: DONATE_URL });
  });

  els.resetBtn.addEventListener('click', async () => {
    const resp = await chrome.runtime.sendMessage({ type: 'GET_DEFAULT_SETTINGS' });
    if (resp?.ok && resp.settings) {
      await chrome.storage.sync.set(resp.settings);
      renderSettings(resp.settings);
      setTimeout(refreshTabStatus, 350);
    }
  });

  if ('speechSynthesis' in window) {
    window.speechSynthesis.addEventListener('voiceschanged', () => {
      populateVoices(currentSettings.preferredVoice);
    });
  }

  (async () => {
    applyI18n();
    const resp = await chrome.runtime.sendMessage({ type: 'GET_SETTINGS' });
    if (resp?.ok && resp.settings) {
      renderSettings(resp.settings);
    }
    refreshTabStatus();
  })();
})();
