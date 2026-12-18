((globalScope) => {
  'use strict';

  function decodeEntities(str) {
    if (!str || !str.includes('&')) return str || '';
    const named = {
      amp: '&',
      lt: '<',
      gt: '>',
      quot: '"',
      apos: "'",
      nbsp: ' '
    };
    return str
      .replace(/&#x([0-9a-fA-F]+);/g, (_, hex) => {
        const code = parseInt(hex, 16);
        return Number.isFinite(code) ? String.fromCodePoint(code) : '';
      })
      .replace(/&#(\d+);/g, (_, dec) => {
        const code = parseInt(dec, 10);
        return Number.isFinite(code) ? String.fromCodePoint(code) : '';
      })
      .replace(/&([a-zA-Z]+);/g, (full, name) => named[name] ?? full);
  }

  function parseJson3(rawText) {
    const json = JSON.parse(rawText);
    const events = Array.isArray(json?.events) ? json.events : [];
    const cues = [];

    for (const ev of events) {
      if (!Array.isArray(ev.segs) || ev.segs.length === 0) continue;
      const text = ev.segs
        .map((s) => (typeof s.utf8 === 'string' ? s.utf8 : ''))
        .join('')
        .replace(/\r?\n/g, ' ')
        .trim();

      if (!text) continue;

      const startMs = Math.max(0, Number(ev.tStartMs || 0));
      const durMs = Number(ev.dDurationMs || 0);
      const endMs = durMs > 0 ? startMs + durMs : startMs + 2500;

      cues.push({ startMs, endMs, text });
    }
    return cues;
  }

  function parseXmlCaptions(rawText) {
    const parser = new DOMParser();
    const doc = parser.parseFromString(rawText, 'text/xml');
    const cues = [];

    // 1. Standard srv1 format: <text start="1.23" dur="2.5">...</text>
    const textNodes = Array.from(doc.querySelectorAll('text'));
    if (textNodes.length > 0) {
      for (const node of textNodes) {
        const text = decodeEntities(node.textContent || '').replace(/\r?\n/g, ' ').trim();
        if (!text) continue;
        const startSec = parseFloat(node.getAttribute('start') || '0');
        const durSec = parseFloat(node.getAttribute('dur') || '2.5');
        const startMs = Math.max(0, Math.round(startSec * 1000));
        const endMs = Math.round((startSec + (Number.isFinite(durSec) && durSec > 0 ? durSec : 2.5)) * 1000);
        cues.push({ startMs, endMs, text });
      }
      return cues;
    }

    // 2. YouTube srv3 format: <p t="1230" d="3450">...<s>word</s>...</p>
    const pNodes = Array.from(doc.querySelectorAll('p'));
    for (const node of pNodes) {
      const startMs = Math.max(0, parseInt(node.getAttribute('t') || '0', 10));
      const durMs = parseInt(node.getAttribute('d') || '2500', 10);
      const rawContent = node.textContent || '';
      const text = decodeEntities(rawContent).replace(/\r?\n/g, ' ').trim();
      if (!text) continue;
      const endMs = startMs + (Number.isFinite(durMs) && durMs > 0 ? durMs : 2500);
      cues.push({ startMs, endMs, text });
    }

    return cues;
  }

  function parseTimestampMs(ts) {
    const normalized = String(ts || '').trim().replace(',', '.');
    const parts = normalized.split(':');
    let sec = 0;
    if (parts.length === 3) {
      sec = Number(parts[0]) * 3600 + Number(parts[1]) * 60 + parseFloat(parts[2]);
    } else if (parts.length === 2) {
      sec = Number(parts[0]) * 60 + parseFloat(parts[1]);
    }
    return Number.isFinite(sec) ? Math.max(0, Math.round(sec * 1000)) : 0;
  }

  function parseVttOrSrtCaptions(rawText) {
    const lines = String(rawText || '').replace(/^\uFEFF/, '').replace(/\r/g, '').split('\n');
    const cues = [];
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i].trim();
      if (!line.includes('-->')) continue;
      const [startStr, endStrRaw] = line.split('-->');
      const endStr = (endStrRaw || '').trim().split(/\s+/)[0];
      const startMs = parseTimestampMs(startStr);
      const endMs = Math.max(startMs + 500, parseTimestampMs(endStr));

      const textLines = [];
      while (i + 1 < lines.length && lines[i + 1].trim() !== '') {
        i++;
        const cleaned = lines[i].replace(/<[^>]+>/g, '').trim();
        if (cleaned) textLines.push(cleaned);
      }
      const text = decodeEntities(textLines.join(' ').trim());
      if (text) {
        cues.push({ startMs, endMs, text });
      }
    }
    return cues;
  }

  function parseCaptionBody(rawText) {
    const trimmed = String(rawText || '').replace(/^\uFEFF/, '').trim();
    if (!trimmed) return [];
    if (trimmed.startsWith('{')) {
      return parseJson3(trimmed);
    }
    if (trimmed.startsWith('<')) {
      return parseXmlCaptions(trimmed);
    }
    if (trimmed.startsWith('WEBVTT') || /^\d+\s*\r?\n\d{2}:\d{2}:\d{2}[,.]\d{3}\s+-->/m.test(trimmed)) {
      return parseVttOrSrtCaptions(trimmed);
    }
    return [];
  }

  globalScope.YtViDubParsers = {
    decodeEntities,
    parseJson3,
    parseXmlCaptions,
    parseVttOrSrtCaptions,
    parseCaptionBody
  };
})(typeof window !== 'undefined' ? window : self);
