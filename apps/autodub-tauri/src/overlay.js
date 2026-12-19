(() => {
  'use strict';

  const invoke = window.__TAURI__?.core?.invoke;
  const listen = window.__TAURI__?.event?.listen;

  const els = {
    overlayCard: document.getElementById('overlayCard'),
    dragHint: document.getElementById('overlayDragHint'),
    btnOverlayVoice: document.getElementById('btnOverlayVoice'),
    overlayVoiceSelect: document.getElementById('overlayVoiceSelect'),
    overlayLangSelect: document.getElementById('overlayLangSelect'),
    calibText: document.getElementById('calibText'),
    calibFill: document.getElementById('calibFill'),
    subTr: document.getElementById('overlaySubTr'),
    subSrc: document.getElementById('overlaySubSrc'),
    btnSnapOverlay: document.getElementById('btnSnapOverlay'),
    btnOpDown: document.getElementById('btnOpDown'),
    btnOpUp: document.getElementById('btnOpUp'),
    btnFontDown: document.getElementById('btnFontDown'),
    btnFontUp: document.getElementById('btnFontUp'),
    btnHideOverlay: document.getElementById('btnHideOverlay')
  };

  const FONT_KEY = 'autodub_overlay_font_px';
  const savedFont = Number(localStorage.getItem(FONT_KEY));
  let fontSizePx = Number.isFinite(savedFont) && savedFont >= 14 && savedFont <= 34 ? savedFont : 21;
  let cardOpacity = 0.80;

  function voiceOptionLabels(uiLang, snap) {
    const l = (uiLang || 'en').toLowerCase();
    const isViUi = l.startsWith('vi');
    const lang = (snap?.config?.targetLang || 'en').toLowerCase();
    const isViTarget = lang === 'vi' || lang.startsWith('vi-');
    let offlineLbl = isViUi ? 'Offline · Piper AI' : 'Offline · Piper AI';
    if (snap?.osOfflineDownloading) {
      offlineLbl = isViUi ? 'Offline · Đang tải...' : 'Offline · Downloading...';
    } else if (!snap?.osOfflineAvailable) {
      offlineLbl = isViTarget
        ? (isViUi ? 'Offline · Piper AI (41MB)' : 'Offline · Piper (41MB)')
        : (isViUi ? `Offline (chưa cài ${lang})` : `Offline (missing ${lang})`);
    } else if (!isViTarget) {
      offlineLbl = 'Windows Offline';
    }
    return isViUi
      ? {
          auto: 'Tự động (18s)',
          female: 'Edge · Nữ',
          male: 'Edge · Nam',
          google_tts: 'Google TTS',
          os_tts: offlineLbl,
          voiceTip: 'Bật / Tắt giọng thuyết minh',
          voiceSelectTip: 'Chọn nguồn giọng đọc',
          langSelectTip: 'Chọn ngôn ngữ dịch'
        }
      : {
          auto: 'Auto (18s)',
          female: 'Edge · Female',
          male: 'Edge · Male',
          google_tts: 'Google TTS',
          os_tts: offlineLbl,
          voiceTip: 'Toggle dubbed voice',
          voiceSelectTip: 'Select voice engine',
          langSelectTip: 'Select dubbing language'
        };
  }

  function applyFont() {
    els.subTr.style.fontSize = `${fontSizePx}px`;
    els.subSrc.style.fontSize = `${Math.max(13, Math.round(fontSizePx * 0.76))}px`;
  }

  function calibLabel(uiLang, rem) {
    const l = (uiLang || 'en').toLowerCase();
    if (l.startsWith('vi')) return `Đang đánh giá giọng & nhịp · ${rem}s`;
    if (l.startsWith('ja')) return `音声・速度を最適化中 · ${rem}秒`;
    if (l.startsWith('ko')) return `음성·속도 최적화 중 · ${rem}초`;
    if (l.startsWith('zh')) return `正在评估音色与语速 · ${rem}秒`;
    if (l.startsWith('fr')) return `Évaluation voix & débit · ${rem}s`;
    if (l.startsWith('de')) return `Stimme & Tempo prüfen · ${rem}s`;
    if (l.startsWith('es')) return `Evaluando voz y ritmo · ${rem}s`;
    return `Calibrating voice & pace · ${rem}s`;
  }

  function decidedLabel(uiLang, src, rate) {
    const l = (uiLang || 'en').toLowerCase();
    const r = typeof rate === 'number' ? ` · ${rate.toFixed(2)}x` : '';
    if (l.startsWith('vi')) return `Đã chọn: ${src}${r}`;
    if (l.startsWith('ja')) return `選択済み: ${src}${r}`;
    if (l.startsWith('ko')) return `선택됨: ${src}${r}`;
    if (l.startsWith('zh')) return `已选择: ${src}${r}`;
    if (l.startsWith('fr')) return `Choisi : ${src}${r}`;
    if (l.startsWith('de')) return `Gewählt: ${src}${r}`;
    if (l.startsWith('es')) return `Elegido: ${src}${r}`;
    return `Selected: ${src}${r}`;
  }

  function initStageLabels(uiLang, stage, voiceOn, snap) {
    const l = (uiLang || 'en').toLowerCase();
    const d = Number(snap?.translatedSegments || 0);
    const t = Number(snap?.totalSegments || 0);
    if (l.startsWith('vi')) {
      if (stage === 'loading_sub') {
        return {
          pill: 'Đang lấy & dịch phụ đề...',
          sub: voiceOn ? 'Đang chuẩn bị test giọng đọc...' : 'Đang đồng bộ phụ đề hiển thị...'
        };
      }
      if (stage === 'preparing_voice') {
        return {
          pill: 'Đang chuẩn bị test giọng đọc...',
          sub: t > 0 ? `Đã tải ${d}/${t} câu phụ đề — chờ lời thoại...` : 'Đang chờ câu thoại đầu tiên...'
        };
      }
      if (stage === 'translating_sub') {
        return {
          pill: 'Đang dịch phụ đề...',
          sub: 'Đang dịch câu hiện tại...'
        };
      }
      if (stage === 'sub_waiting') {
        return {
          pill: '',
          sub: t > 0 ? `Phụ đề sẵn sàng (${d}/${t} câu) — đang chờ lời thoại...` : 'Đang chờ phụ đề...'
        };
      }
      return {
        pill: '',
        sub: 'Đang test giọng đọc tối ưu cho video...'
      };
    }
    if (stage === 'loading_sub') {
      return {
        pill: 'Fetching & translating subtitles...',
        sub: voiceOn ? 'Preparing voice test...' : 'Syncing subtitle display...'
      };
    }
    if (stage === 'preparing_voice') {
      return {
        pill: 'Preparing voice test...',
        sub: t > 0 ? `Subtitles ready (${d}/${t}) — waiting for speech...` : 'Waiting for first dialogue...'
      };
    }
    if (stage === 'translating_sub') {
      return {
        pill: 'Translating subtitles...',
        sub: 'Translating current line...'
      };
    }
    if (stage === 'sub_waiting') {
      return {
        pill: '',
        sub: t > 0 ? `Subtitles ready (${d}/${t}) — waiting for speech...` : 'Waiting for subtitles...'
      };
    }
    return {
      pill: '',
      sub: 'Testing optimal voice for this video...'
    };
  }

  function applyOpacity(val, pillOnly = false) {
    cardOpacity = Math.min(1, Math.max(0, Number(val)));
    if (!els.overlayCard) return;
    if (pillOnly) {
      els.overlayCard.style.background = 'transparent';
      els.overlayCard.style.borderColor = 'transparent';
      els.overlayCard.style.backdropFilter = 'none';
      return;
    }
    els.overlayCard.style.background = `rgba(12, 13, 16, ${cardOpacity.toFixed(2)})`;
    els.overlayCard.style.borderColor = `rgba(255, 255, 255, ${(cardOpacity * 0.14).toFixed(2)})`;
    els.overlayCard.style.backdropFilter = 'none';
  }

  function renderSnapshot(snap) {
    if (!snap) return;
    const rawOp = typeof snap.config?.overlayOpacity === 'number' ? snap.config.overlayOpacity : cardOpacity;
    const hk = snap.config?.hotkey || 'Alt+V';
    const hkOp = snap.config?.hotkeyOpacity || 'Alt++/-';
    els.dragHint.textContent = `⋮⋮ ${Math.round(rawOp * 100)}% • ${hk} • ${hkOp}`;

    const voiceOn = snap.config?.voiceEnabled !== false;
    if (els.btnOverlayVoice) {
      els.btnOverlayVoice.textContent = voiceOn ? '🔊' : '🔇';
      els.btnOverlayVoice.classList.toggle('active', voiceOn);
      els.btnOverlayVoice.classList.toggle('muted', !voiceOn);
    }

    const vLbls = voiceOptionLabels(snap.resolvedUiLang, snap);
    if (els.btnOverlayVoice) els.btnOverlayVoice.title = vLbls.voiceTip;
    if (els.overlayVoiceSelect) {
      els.overlayVoiceSelect.title = vLbls.voiceSelectTip;
      for (const opt of els.overlayVoiceSelect.options) {
        if (vLbls[opt.value]) opt.textContent = vLbls[opt.value];
      }
      if (snap.config?.voicePref && document.activeElement !== els.overlayVoiceSelect) {
        els.overlayVoiceSelect.value = snap.config.voicePref;
      }
      els.overlayVoiceSelect.disabled = !voiceOn;
    }
    if (els.overlayLangSelect) {
      els.overlayLangSelect.title = vLbls.langSelectTip;
      if (snap.config?.targetLang && document.activeElement !== els.overlayLangSelect) {
        els.overlayLangSelect.value = snap.config.targetLang;
      }
    }

    const active = Boolean(snap.config?.autoDetectEnabled) && !snap.alreadyTargetLang;
    const stage = active ? (snap.overlayStage || '') : '';
    const isLoadingInit = stage === 'loading_sub' || stage === 'preparing_voice' || stage === 'translating_sub';
    const isCalib = active && (Boolean(snap.calibrating) || stage === 'calibrating_voice');
    const isDecided = active && !isCalib && !isLoadingInit && Boolean(snap.calibDecisionVisible);
    const hasSub = active && Boolean(snap.currentSegment && snap.currentSegment.textTranslated);
    const hasSrcOnly = active && !hasSub && Boolean(snap.currentSegment && snap.currentSegment.textSrc);
    const pillOnly = isDecided && !hasSub && !hasSrcOnly;

    if (els.overlayCard) {
      els.overlayCard.classList.toggle('loading-init', isLoadingInit);
      els.overlayCard.classList.toggle('calibrating', isCalib);
      els.overlayCard.classList.toggle('decided', isDecided);
      els.overlayCard.classList.toggle('pill-only', pillOnly);
    }
    const effectiveOp = isLoadingInit ? Math.max(rawOp, 0.72) : rawOp;
    applyOpacity(effectiveOp, pillOnly);

    const stageTxt = initStageLabels(snap.resolvedUiLang, stage, voiceOn, snap);
    if (isLoadingInit) {
      if (els.calibText) els.calibText.textContent = stageTxt.pill;
      if (els.calibFill) els.calibFill.style.width = '';
    } else if (isCalib) {
      const rem = Math.max(1, Number(snap.calibrationRemainingSecs || 1));
      if (els.calibText) els.calibText.textContent = calibLabel(snap.resolvedUiLang, rem);
      if (els.calibFill) {
        const pct = Math.min(100, Math.max(5, Math.round((snap.calibrationProgress || 0.08) * 100)));
        els.calibFill.style.width = `${pct}%`;
      }
    } else if (isDecided) {
      const src = snap.selectedVoiceSource || 'Edge Neural';
      if (els.calibText) els.calibText.textContent = decidedLabel(snap.resolvedUiLang, src, snap.effectiveSpeechRate);
      if (els.calibFill) els.calibFill.style.width = '100%';
    }

    if (hasSub) {
      els.subTr.classList.remove('sub-status');
      els.subTr.textContent = snap.currentSegment.textTranslated;
      els.subSrc.textContent = snap.currentSegment.textSrc || '';
    } else if (hasSrcOnly) {
      els.subTr.classList.add('sub-status');
      els.subTr.textContent = stageTxt.sub;
      els.subSrc.textContent = snap.currentSegment.textSrc || '';
    } else if (isLoadingInit || isCalib || stage === 'sub_waiting') {
      els.subTr.classList.add('sub-status');
      els.subTr.textContent = stageTxt.sub;
      els.subSrc.textContent = snap.activeTitle || snap.browser?.smtcTitle || '';
    } else {
      els.subTr.classList.remove('sub-status');
      els.subTr.textContent = '';
      els.subSrc.textContent = '';
    }
  }

  async function init() {
    applyFont();
    applyOpacity(cardOpacity);
    if (!invoke) return;
    try {
      const langs = await invoke('get_supported_languages');
      if (els.overlayLangSelect && Array.isArray(langs)) {
        els.overlayLangSelect.innerHTML = '';
        for (const lang of langs) {
          const opt = document.createElement('option');
          opt.value = lang.code;
          opt.textContent = lang.nativeName || lang.name || lang.code;
          els.overlayLangSelect.appendChild(opt);
        }
      }
    } catch (_) {}
    const snap = await invoke('get_auto_status');
    renderSnapshot(snap);
    if (listen) {
      await listen('autodub-status', (ev) => renderSnapshot(ev.payload));
    }
    document.addEventListener('visibilitychange', async () => {
      if (document.visibilityState === 'visible' && invoke) {
        renderSnapshot(await invoke('get_auto_status'));
      }
    });
  }

  for (const ctrl of [els.btnOverlayVoice, els.overlayVoiceSelect, els.overlayLangSelect]) {
    if (!ctrl) continue;
    ctrl.addEventListener('mousedown', (e) => e.stopPropagation());
    ctrl.addEventListener('pointerdown', (e) => e.stopPropagation());
  }

  if (els.btnOverlayVoice) {
    els.btnOverlayVoice.addEventListener('click', async (e) => {
      e.stopPropagation();
      if (!invoke) return;
      const nextVoice = !els.btnOverlayVoice.classList.contains('active');
      const snap = await invoke('set_overlay_quick_options', { voiceEnabled: nextVoice });
      renderSnapshot(snap);
    });
  }

  if (els.overlayVoiceSelect) {
    els.overlayVoiceSelect.addEventListener('change', async (e) => {
      e.stopPropagation();
      if (!invoke) return;
      const snap = await invoke('set_overlay_quick_options', {
        voicePref: els.overlayVoiceSelect.value
      });
      renderSnapshot(snap);
    });
  }

  if (els.overlayLangSelect) {
    els.overlayLangSelect.addEventListener('change', async (e) => {
      e.stopPropagation();
      if (!invoke) return;
      const snap = await invoke('set_overlay_quick_options', {
        targetLang: els.overlayLangSelect.value
      });
      renderSnapshot(snap);
    });
  }

  if (els.btnSnapOverlay) {
    els.btnSnapOverlay.addEventListener('click', async (e) => {
      e.stopPropagation();
      if (invoke) await invoke('reset_overlay_position');
    });
  }

  if (els.btnOpDown) {
    els.btnOpDown.addEventListener('click', async (e) => {
      e.stopPropagation();
      const next = Math.max(0, Math.round((cardOpacity - 0.1) * 100) / 100);
      applyOpacity(next);
      if (invoke) await invoke('set_overlay_opacity', { opacity: next });
    });
  }

  if (els.btnOpUp) {
    els.btnOpUp.addEventListener('click', async (e) => {
      e.stopPropagation();
      const next = Math.min(1, Math.round((cardOpacity + 0.1) * 100) / 100);
      applyOpacity(next);
      if (invoke) await invoke('set_overlay_opacity', { opacity: next });
    });
  }

  els.btnFontUp.addEventListener('click', (e) => {
    e.stopPropagation();
    fontSizePx = Math.min(34, fontSizePx + 2);
    localStorage.setItem(FONT_KEY, String(fontSizePx));
    applyFont();
  });

  els.btnFontDown.addEventListener('click', (e) => {
    e.stopPropagation();
    fontSizePx = Math.max(14, fontSizePx - 2);
    localStorage.setItem(FONT_KEY, String(fontSizePx));
    applyFont();
  });

  els.btnHideOverlay.addEventListener('click', async (e) => {
    e.stopPropagation();
    if (invoke) {
      await invoke('set_overlay_visible', { visible: false });
    }
  });

  init();
})();
