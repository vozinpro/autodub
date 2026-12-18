(() => {
  'use strict';

  const invoke = window.__TAURI__?.core?.invoke;
  const listen = window.__TAURI__?.event?.listen;

  const els = {
    overlayCard: document.getElementById('overlayCard'),
    dragHint: document.getElementById('overlayDragHint'),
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
  let cardOpacity = 0.78;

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

    const active = Boolean(snap.config?.autoDetectEnabled) && !snap.alreadyTargetLang;
    const isCalib = active && Boolean(snap.calibrating);
    const isDecided = active && !isCalib && Boolean(snap.calibDecisionVisible);
    const showPill = isCalib || isDecided;
    const hasSub = active && Boolean(snap.currentSegment && snap.currentSegment.textTranslated);

    if (els.overlayCard) {
      els.overlayCard.classList.toggle('calibrating', isCalib);
      els.overlayCard.classList.toggle('decided', isDecided);
      els.overlayCard.classList.toggle('pill-only', showPill && !hasSub);
    }
    applyOpacity(rawOp, showPill && !hasSub);

    if (isCalib) {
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
      els.subTr.textContent = snap.currentSegment.textTranslated;
      els.subSrc.textContent = snap.currentSegment.textSrc || '';
    } else {
      els.subTr.textContent = '';
      els.subSrc.textContent = '';
    }
  }

  async function init() {
    applyFont();
    applyOpacity(cardOpacity);
    if (!invoke) return;
    const snap = await invoke('get_auto_status');
    renderSnapshot(snap);
    if (listen) {
      await listen('autodub-status', (ev) => renderSnapshot(ev.payload));
    }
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
