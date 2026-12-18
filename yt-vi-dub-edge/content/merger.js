(() => {
  'use strict';

  const NS = (window.YtViDub = window.YtViDub || {});

  const ABBREVIATIONS = new Set([
    'mr.', 'mrs.', 'ms.', 'dr.', 'prof.', 'sr.', 'jr.', 'st.',
    'vs.', 'etc.', 'e.g.', 'i.e.', 'u.s.', 'u.k.', 'no.', 'fig.',
    'inc.', 'ltd.', 'co.', 'dept.', 'est.', 'approx.'
  ]);

  function cleanCueText(raw) {
    if (!raw) return '';
    let text = raw
      .replace(/[\u200B-\u200D\uFEFF]/g, '')
      .replace(/♪[^♪]*♪/g, ' ')
      .replace(/\[[^\]]{1,40}\]/g, ' ')
      .replace(/\((music|applause|laughter|cheering|sighs|groans|inaudible)[^)]*\)/gi, ' ')
      .replace(/^\s*>>\s*/g, '')
      .replace(/\s+/g, ' ')
      .trim();

    if (/^[♪♫\s.,!?;:\-]+$/.test(text)) {
      return '';
    }
    return text;
  }

  function stripWordOverlap(prevText, currText) {
    if (!prevText || !currText) return currText;
    const prevLower = prevText.toLowerCase();
    const currLower = currText.toLowerCase();

    if (currLower === prevLower) return '';
    if (currLower.startsWith(prevLower + ' ')) {
      return currText.slice(prevText.length).trim();
    }

    const prevWords = prevText.split(/\s+/);
    const currWords = currText.split(/\s+/);
    const maxCheck = Math.min(8, prevWords.length, currWords.length);

    for (let k = maxCheck; k >= 2; k--) {
      const prevTail = prevWords.slice(-k).join(' ').toLowerCase();
      const currHead = currWords.slice(0, k).join(' ').toLowerCase();
      if (prevTail === currHead) {
        return currWords.slice(k).join(' ').trim();
      }
    }
    return currText;
  }

  function endsWithSentenceStop(text) {
    const trimmed = text.trim();
    if (!/[.!?…]["'”’)\]]*$/.test(trimmed)) return false;

    // Ignore decimal numbers like "3." or "v2."
    if (/\d\.$/.test(trimmed)) return false;

    const lastWordMatch = trimmed.match(/(\S+)$/);
    if (!lastWordMatch) return true;

    const lastWord = lastWordMatch[1].toLowerCase().replace(/["'”’)\]]+$/, '');
    if (ABBREVIATIONS.has(lastWord)) return false;

    // Single capital letter initial like "A." or "J."
    if (/^[a-z]\.$/.test(lastWord)) return false;

    return true;
  }

  function endsWithClauseStop(text) {
    return /[,;:\-—]["'”’)\]]*$/.test(text.trim());
  }

  /**
   * Merge raw caption cues into complete, announcer-ready sentence segments.
   * @param {Array<{startMs: number, endMs: number, text: string}>} rawCues
   * @param {boolean} alreadyVietnamese
   * @returns {Array<{id: number, startMs: number, endMs: number, textSrc: string, textVi: string|null}>}
   */
  function mergeCues(rawCues, alreadyVietnamese = false) {
    if (!Array.isArray(rawCues) || rawCues.length === 0) return [];

    // Step 1: Clean and deduplicate rolling captions
    const cleaned = [];
    for (const cue of rawCues) {
      let text = cleanCueText(cue.text);
      if (!text) continue;

      const startMs = Math.max(0, Number(cue.startMs) || 0);
      let endMs = Number(cue.endMs) || startMs + 2000;
      if (endMs <= startMs) endMs = startMs + 1500;

      if (cleaned.length > 0) {
        const prev = cleaned[cleaned.length - 1];
        const overlapsTime = startMs <= prev.endMs + 150;
        if (overlapsTime) {
          text = stripWordOverlap(prev.text, text);
          if (!text) {
            prev.endMs = Math.max(prev.endMs, endMs);
            continue;
          }
        }
        if (prev.endMs > startMs) {
          prev.endMs = Math.max(prev.startMs + 200, startMs);
        }
      }

      cleaned.push({ startMs, endMs, text });
    }

    if (cleaned.length === 0) return [];

    // Step 2: Merge fragments into natural sentences
    const merged = [];
    let bufText = '';
    let bufStartMs = 0;
    let bufEndMs = 0;

    function flushBuffer() {
      const finalStr = bufText.replace(/\s+/g, ' ').trim();
      if (finalStr) {
        const idx = merged.length;
        merged.push({
          id: idx,
          startMs: bufStartMs,
          endMs: Math.max(bufEndMs, bufStartMs + 1000),
          textSrc: finalStr,
          textVi: alreadyVietnamese ? finalStr : null
        });
      }
      bufText = '';
      bufStartMs = 0;
      bufEndMs = 0;
    }

    for (let i = 0; i < cleaned.length; i++) {
      const cue = cleaned[i];
      const next = cleaned[i + 1] || null;

      if (!bufText) {
        bufStartMs = cue.startMs;
        bufText = cue.text;
        bufEndMs = cue.endMs;
      } else {
        bufText = `${bufText} ${cue.text}`;
        bufEndMs = Math.max(bufEndMs, cue.endMs);
      }

      const wordCount = bufText.split(/\s+/).length;
      const gapToNextMs = next ? next.startMs - bufEndMs : 99999;
      const durationMs = bufEndMs - bufStartMs;

      const shouldFlush =
        endsWithSentenceStop(bufText) ||
        bufText.length >= 200 ||
        (bufText.length >= 135 && endsWithClauseStop(bufText)) ||
        (gapToNextMs >= 850 && (wordCount >= 4 || endsWithClauseStop(bufText))) ||
        (durationMs >= 11000 && wordCount >= 6);

      if (shouldFlush) {
        flushBuffer();
      }
    }

    flushBuffer();

    // Ensure non-overlapping segment boundaries where appropriate
    for (let i = 0; i < merged.length - 1; i++) {
      if (merged[i].endMs > merged[i + 1].startMs) {
        merged[i].endMs = Math.max(merged[i].startMs + 600, merged[i + 1].startMs);
      }
    }

    return merged;
  }

  NS.merger = {
    mergeCues,
    cleanCueText
  };
})();
