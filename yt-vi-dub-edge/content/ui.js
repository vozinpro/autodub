(() => {
  'use strict';

  const NS = (window.YtViDub = window.YtViDub || {});

  function getStatusMeta(status) {
    const t = (k, fb) => (window.YtViDubLang?.t ? window.YtViDubLang.t(k, [], fb) : fb);
    const map = {
      off: { label: t('btnTooltipOff', 'Auto-Dub: Off (Alt+V)'), color: '#8e8e93', pulse: false },
      loading: { label: t('btnTooltipLoading', 'Auto-Dub: Loading captions...'), color: '#f5a623', pulse: true },
      translating: { label: t('btnTooltipTranslating', 'Auto-Dub: Translating...'), color: '#3ea6ff', pulse: true },
      active: { label: t('btnTooltipActive', 'Auto-Dub: Active (Alt+V)'), color: '#2ba640', pulse: false },
      speaking: { label: t('btnTooltipSpeaking', 'Auto-Dub: Dubbing...'), color: '#ff3b30', pulse: true },
      skipped_same_lang: { label: t('btnTooltipSkipped', 'Auto-Dub: Same language (click to force)'), color: '#0ea5e9', pulse: false },
      no_captions: { label: t('btnTooltipNoCap', 'Auto-Dub: No captions'), color: '#636366', pulse: false },
      blocked_autoplay: { label: t('btnTooltipBlocked', 'Auto-Dub: Click to enable audio'), color: '#ffcc00', pulse: true },
      error: { label: t('btnTooltipError', 'Auto-Dub: Failed to load captions'), color: '#ff453a', pulse: false }
    };
    return map[status] || map.off;
  }

  class PlayerUI {
    constructor({ onToggle, onRetryAudio } = {}) {
      this.onToggle = onToggle;
      this.onRetryAudio = onRetryAudio;
      this.button = null;
      this.badgeEl = null;
      this.dotEl = null;
      this.subtitleEl = null;
      this.toastEl = null;
      this.toastTimer = null;
      this.currentStatus = 'off';
      this.badgeText = window.YtViDubLang
        ? window.YtViDubLang.getLanguageInfo(window.YtViDubLang.getEdgeDefaultLanguage()).short
        : 'AD';
      this.mountObserver = null;

      this._injectStyles();
    }

    _injectStyles() {
      if (document.getElementById('yt-vi-dub-styles')) return;
      const style = document.createElement('style');
      style.id = 'yt-vi-dub-styles';
      style.textContent = `
        .ytp-vi-dub-btn {
          position: relative;
          display: inline-flex !important;
          align-items: center;
          justify-content: center;
          width: 48px;
          height: 100%;
          padding: 0;
          border: none;
          background: transparent;
          color: #fff;
          cursor: pointer;
          opacity: 0.92;
          transition: opacity 0.15s ease, transform 0.12s ease;
          vertical-align: top;
        }
        .ytp-vi-dub-btn:hover {
          opacity: 1;
        }
        .ytp-vi-dub-btn[data-status="off"],
        .ytp-vi-dub-btn[data-status="no_captions"],
        .ytp-vi-dub-btn[data-status="skipped_same_lang"] {
          opacity: 0.65;
        }
        .ytp-vi-dub-icon-wrap {
          position: relative;
          display: inline-flex;
          align-items: center;
          justify-content: center;
          width: 28px;
          height: 22px;
        }
        .ytp-vi-dub-badge {
          position: absolute;
          bottom: -2px;
          right: -3px;
          font-size: 9px;
          font-weight: 700;
          line-height: 1;
          padding: 1px 3px;
          border-radius: 3px;
          background: rgba(15, 15, 15, 0.88);
          color: #fff;
          border: 1px solid rgba(255, 255, 255, 0.25);
          letter-spacing: 0.3px;
          font-family: Roboto, Arial, sans-serif;
        }
        .ytp-vi-dub-dot {
          position: absolute;
          top: 1px;
          right: -2px;
          width: 7px;
          height: 7px;
          border-radius: 50%;
          background: #8e8e93;
          box-shadow: 0 0 0 1.5px rgba(0, 0, 0, 0.75);
        }
        .ytp-vi-dub-dot.is-pulsing {
          animation: ytViDubPulse 1.2s infinite ease-in-out;
        }
        @keyframes ytViDubPulse {
          0%, 100% { transform: scale(1); opacity: 1; }
          50% { transform: scale(1.35); opacity: 0.65; }
        }
        .yt-vi-dub-subtitle-box {
          position: absolute;
          left: 50%;
          bottom: 66px;
          transform: translateX(-50%);
          max-width: min(82%, 780px);
          padding: 6px 14px;
          border-radius: 8px;
          background: rgba(10, 12, 16, 0.78);
          backdrop-filter: blur(6px);
          color: #f8fafc;
          font-family: "Segoe UI", Roboto, Arial, sans-serif;
          font-size: 16px;
          font-weight: 500;
          line-height: 1.4;
          text-align: center;
          text-shadow: 0 1px 2px rgba(0, 0, 0, 0.85);
          pointer-events: none;
          z-index: 55;
          opacity: 0;
          transition: opacity 0.16s ease;
          border: 1px solid rgba(255, 255, 255, 0.08);
        }
        .yt-vi-dub-subtitle-box.is-visible {
          opacity: 1;
        }
        .ytp-big-mode .yt-vi-dub-subtitle-box {
          bottom: 84px;
          font-size: 20px;
          padding: 8px 18px;
        }
        .yt-vi-dub-toast {
          position: absolute;
          top: 16px;
          right: 16px;
          padding: 7px 13px;
          border-radius: 8px;
          background: rgba(15, 18, 24, 0.88);
          color: #f1f5f9;
          font-family: "Segoe UI", Roboto, Arial, sans-serif;
          font-size: 13px;
          font-weight: 600;
          pointer-events: none;
          z-index: 60;
          opacity: 0;
          transform: translateY(-6px);
          transition: opacity 0.18s ease, transform 0.18s ease;
          border: 1px solid rgba(255, 255, 255, 0.14);
          box-shadow: 0 4px 14px rgba(0, 0, 0, 0.35);
        }
        .yt-vi-dub-toast.is-visible {
          opacity: 1;
          transform: translateY(0);
        }
        .ytp-vi-dub-floating-btn {
          position: fixed;
          top: 16px;
          right: 16px;
          width: 46px;
          height: 38px;
          border-radius: 10px;
          background: rgba(15, 17, 23, 0.85);
          border: 1px solid rgba(255, 255, 255, 0.16);
          box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35);
          z-index: 2147483645;
          backdrop-filter: blur(6px);
        }
        .yt-vi-dub-subtitle-box.is-fixed {
          position: fixed;
          bottom: 24px;
          z-index: 2147483645;
        }
        .yt-vi-dub-toast.is-fixed {
          position: fixed;
          top: 64px;
          right: 16px;
          z-index: 2147483646;
        }
      `;
      (document.head || document.documentElement).appendChild(style);
    }

    _createButton(extraClass = '') {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = `ytp-button ytp-vi-dub-btn ${extraClass}`.trim();
      btn.setAttribute('aria-label', window.YtViDubLang?.t?.('extName', [], 'Auto Dub Translate') || 'Auto Dub Translate');
      btn.dataset.status = this.currentStatus;

      const wrap = document.createElement('span');
      wrap.className = 'ytp-vi-dub-icon-wrap';

      const svgNS = 'http://www.w3.org/2000/svg';
      const svg = document.createElementNS(svgNS, 'svg');
      svg.setAttribute('viewBox', '0 0 24 24');
      svg.setAttribute('width', '22');
      svg.setAttribute('height', '22');
      svg.setAttribute('fill', 'none');
      svg.setAttribute('stroke', 'currentColor');
      svg.setAttribute('stroke-width', '2');
      svg.setAttribute('stroke-linecap', 'round');
      svg.setAttribute('stroke-linejoin', 'round');
      svg.setAttribute('aria-hidden', 'true');

      for (const d of [
        'M12 2a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3z',
        'M19 10v1a7 7 0 0 1-14 0v-1'
      ]) {
        const path = document.createElementNS(svgNS, 'path');
        path.setAttribute('d', d);
        svg.appendChild(path);
      }
      for (const [x1, y1, x2, y2] of [
        ['12', '18', '12', '22'],
        ['8', '22', '16', '22']
      ]) {
        const line = document.createElementNS(svgNS, 'line');
        line.setAttribute('x1', x1);
        line.setAttribute('y1', y1);
        line.setAttribute('x2', x2);
        line.setAttribute('y2', y2);
        svg.appendChild(line);
      }

      const badge = document.createElement('span');
      badge.className = 'ytp-vi-dub-badge';
      badge.textContent = this.badgeText || 'EN';

      const dot = document.createElement('span');
      dot.className = 'ytp-vi-dub-dot';

      wrap.appendChild(svg);
      wrap.appendChild(badge);
      wrap.appendChild(dot);
      btn.appendChild(wrap);

      btn.addEventListener('click', (e) => {
        e.stopPropagation();
        if (this.currentStatus === 'blocked_autoplay') {
          this.onRetryAudio?.();
        } else {
          this.onToggle?.();
        }
      });

      return { btn, badge, dot };
    }

    ensureMounted() {
      const player = document.getElementById('movie_player');
      const rightControls = player?.querySelector('.ytp-right-controls');
      const isYoutubePlayer = Boolean(player && rightControls);
      const container = isYoutubePlayer ? player : (document.body || document.documentElement);
      if (!container) return false;

      if (isYoutubePlayer) {
        if (!this.button || !rightControls.contains(this.button)) {
          const { btn, badge, dot } = this._createButton();
          const anchor =
            rightControls.querySelector('.ytp-subtitles-button') ||
            rightControls.querySelector('.ytp-settings-button') ||
            rightControls.firstElementChild;

          if (anchor && anchor.parentNode) {
            anchor.parentNode.insertBefore(btn, anchor);
          } else {
            rightControls.appendChild(btn);
          }

          this.button = btn;
          this.badgeEl = badge;
          this.dotEl = dot;
          this.setStatus(this.currentStatus);
        }
      } else if (document.querySelector('video')) {
        if (!this.button || !container.contains(this.button)) {
          const { btn, badge, dot } = this._createButton('ytp-vi-dub-floating-btn');
          container.appendChild(btn);
          this.button = btn;
          this.badgeEl = badge;
          this.dotEl = dot;
          this.setStatus(this.currentStatus);
        }
      }

      if (!this.subtitleEl || !container.contains(this.subtitleEl)) {
        const sub = document.createElement('div');
        sub.className = isYoutubePlayer ? 'yt-vi-dub-subtitle-box' : 'yt-vi-dub-subtitle-box is-fixed';
        container.appendChild(sub);
        this.subtitleEl = sub;
      }

      if (!this.toastEl || !container.contains(this.toastEl)) {
        const toast = document.createElement('div');
        toast.className = isYoutubePlayer ? 'yt-vi-dub-toast' : 'yt-vi-dub-toast is-fixed';
        container.appendChild(toast);
        this.toastEl = toast;
      }

      return true;
    }

    startObserver() {
      if (this.mountObserver) return;
      this.mountObserver = new MutationObserver(() => {
        if (!this.button || !document.contains(this.button)) {
          this.ensureMounted();
        }
      });
      this.mountObserver.observe(document.body || document.documentElement, {
        childList: true,
        subtree: true
      });
    }

    stopObserver() {
      if (this.mountObserver) {
        this.mountObserver.disconnect();
        this.mountObserver = null;
      }
    }

    setTargetBadge(shortCode) {
      this.badgeText = String(shortCode || 'VI').toUpperCase().slice(0, 2);
      if (this.badgeEl) {
        this.badgeEl.textContent = this.badgeText;
      }
    }

    setStatus(status) {
      this.currentStatus = status;
      const meta = getStatusMeta(status);

      if (this.button) {
        this.button.dataset.status = status;
        this.button.title = meta.label;
        this.button.setAttribute('aria-label', meta.label);
        this.button.setAttribute('aria-pressed', String(status !== 'off'));
      }
      if (this.dotEl) {
        this.dotEl.style.background = meta.color;
        this.dotEl.classList.toggle('is-pulsing', Boolean(meta.pulse));
      }
    }

    setSubtitle(text) {
      if (!this.subtitleEl) return;
      const clean = (text || '').trim();
      if (!clean) {
        this.subtitleEl.textContent = '';
        this.subtitleEl.classList.remove('is-visible');
      } else {
        this.subtitleEl.textContent = clean;
        this.subtitleEl.classList.add('is-visible');
      }
    }

    showToast(text, durationMs = 2000) {
      try {
        if (!this.ensureMounted() || !this.toastEl) return;
        this.toastEl.textContent = text;
        this.toastEl.classList.add('is-visible');
        if (this.toastTimer) clearTimeout(this.toastTimer);
        this.toastTimer = setTimeout(() => {
          this.toastEl?.classList.remove('is-visible');
        }, durationMs);
      } catch {
        // Never let UI toast crash playback initialization
      }
    }

    destroy() {
      this.stopObserver();
      if (this.toastTimer) clearTimeout(this.toastTimer);
      this.button?.remove();
      this.subtitleEl?.remove();
      this.toastEl?.remove();
      this.button = null;
      this.dotEl = null;
      this.subtitleEl = null;
      this.toastEl = null;
    }
  }

  NS.PlayerUI = PlayerUI;
})();
