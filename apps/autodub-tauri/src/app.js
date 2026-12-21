(() => {
  'use strict';

  const invoke = window.__TAURI__?.core?.invoke;
  const listen = window.__TAURI__?.event?.listen;

  const I18N = {
    en: {
      waitingVideo: 'Waiting for YouTube video',
      openYtHint: 'Open YouTube in any browser',
      waitingBrowser: 'Waiting browser',
      waiting: 'Waiting',
      voiceBtn: 'Voice',
      subBtn: 'Sub',
      stopBtn: 'Stop',
      lblTargetLang: 'Dub Lang',
      lblVoicePref: 'Voice',
      lblHotkey: 'Dub Key',
      lblHotkeyVoice: 'Voice Key',
      lblHotkeySub: 'Sub Key',
      lblHotkeyOpacity: 'Sub BG +/-',
      lblSpeechRate: 'Speed',
      lblDuckVol: 'Orig Vol',
      lblOpacity: 'Sub BG',
      footerNote: 'Close to minimize to tray',
      copied: '✓ Copied',
      voiceAuto: 'Auto (18s eval)',
      voiceEdgeF: 'Edge Neural · Female',
      voiceEdgeM: 'Edge Neural · Male',
      voiceGoogle: 'Google TTS',
      voiceOfflinePiper: 'Offline · Piper AI',
      voiceOfflineWin: 'Windows Offline',
      voiceOfflineDownloading: 'Offline · Downloading...',
      voiceOfflineAutoVi: 'Offline · Piper AI (Auto 41MB)',
      voiceOfflineMissing: (l) => `Windows Offline (not installed: ${l})`,
      uiAuto: 'Auto (OS)',
      errPrefix: 'Error',
      disabled: (hk) => `Paused (${hk} to resume)`,
      sameLang: (l) => `Same language (${l}) — original audio`,
      subOnly: 'Subtitle only · original audio',
      paused: 'Paused',
      loadingCaps: 'Loading captions...',
      noCaps: 'No captions on this video',
      readyCount: (d, t) => `Ready (${d}/${t})`,
      calibrating: (s) => `Optimizing voice · ${s}s`,
      tipHotkey: 'Global toggle hotkey',
      tipAutoSwitch: 'Toggle Auto Dub',
      tipVoice: 'Toggle dubbed voice (off = subtitles + original audio)',
      tipSub: 'Show / Hide floating subtitle overlay',
      tipStop: 'Stop current sentence',
      tipDonate: 'Open PayPal donation form (admin@d3s.one)',
      tipUiLang: 'App interface language',
      coffeeLbl: '☕ Coffee',
      discussLbl: 'Community',
      issueLbl: 'Bug',
      copyInfoLbl: 'Info'
    },
    vi: {
      waitingVideo: 'Đang chờ video YouTube',
      openYtHint: 'Mở YouTube trên bất kỳ trình duyệt nào để tự chạy',
      waitingBrowser: 'Chờ trình duyệt',
      waiting: 'Đang chờ',
      voiceBtn: 'Voice',
      subBtn: 'Sub',
      stopBtn: 'Ngắt',
      lblTargetLang: 'Ngôn ngữ',
      lblVoicePref: 'Giọng đọc',
      lblHotkey: 'Phím tổng',
      lblHotkeyVoice: 'Phím Voice',
      lblHotkeySub: 'Phím Sub',
      lblHotkeyOpacity: 'Độ mờ +/-',
      lblSpeechRate: 'Tốc độ',
      lblDuckVol: 'Âm gốc',
      lblOpacity: 'Nền sub',
      footerNote: 'Đóng để ẩn xuống khay hệ thống',
      copied: '✓ Đã sao chép',
      voiceAuto: 'Tự động (18s đầu)',
      voiceEdgeF: 'Edge Neural · Nữ',
      voiceEdgeM: 'Edge Neural · Nam',
      voiceGoogle: 'Google TTS',
      voiceOfflinePiper: 'Offline · Piper AI',
      voiceOfflineWin: 'Windows Offline',
      voiceOfflineDownloading: 'Offline · Đang tải AI...',
      voiceOfflineAutoVi: 'Offline · Piper AI (Tự tải 41MB)',
      voiceOfflineMissing: (l) => `Windows Offline (chưa cài ${l})`,
      uiAuto: 'Tự động (OS)',
      errPrefix: 'Lỗi',
      disabled: (hk) => `Đã tắt (${hk} để bật)`,
      sameLang: (l) => `Cùng ngôn ngữ (${l}) — giữ âm gốc`,
      subOnly: 'Chỉ hiện phụ đề · giữ tiếng gốc',
      paused: 'Đang tạm dừng',
      loadingCaps: 'Đang tải phụ đề...',
      noCaps: 'Video này không có phụ đề',
      readyCount: (d, t) => `Sẵn sàng (${d}/${t} câu)`,
      calibrating: (s) => `Đang đánh giá giọng · ${s}s`,
      tipHotkey: 'Phím tắt bật / tắt',
      tipAutoSwitch: 'Bật / Tắt thuyết minh',
      tipVoice: 'Bật / Tắt giọng thuyết minh (tắt để chỉ xem sub)',
      tipSub: 'Hiện / Ẩn phụ đề nổi',
      tipStop: 'Ngắt câu đang đọc',
      tipDonate: 'Sao chép email PayPal',
      tipUiLang: 'Ngôn ngữ giao diện ứng dụng',
      coffeeLbl: '☕ Ủng hộ',
      discussLbl: 'Trao đổi',
      issueLbl: 'Báo lỗi',
      copyInfoLbl: 'Copy máy'
    },
    ja: {
      waitingVideo: 'YouTube動画を待機中',
      openYtHint: 'お好みのブラウザでYouTubeを開いてください',
      waitingBrowser: 'ブラウザ待機中',
      waiting: '待機中',
      voiceBtn: '音声',
      subBtn: '字幕',
      stopBtn: '停止',
      lblTargetLang: '翻訳言語',
      lblVoicePref: '音声エンジン',
      lblHotkey: '全体キー',
      lblHotkeyVoice: '音声キー',
      lblHotkeySub: '字幕キー',
      lblHotkeyOpacity: '背景透過 +/-',
      lblSpeechRate: '速度',
      lblDuckVol: '元音量',
      lblOpacity: '背景濃さ',
      footerNote: '閉じるとトレイに最小化されます',
      copied: '✓ コピー済み',
      voiceAuto: '自動 (18秒判定)',
      voiceEdgeF: 'Edge Neural · 女性',
      voiceEdgeM: 'Edge Neural · 男性',
      voiceGoogle: 'Google TTS',
      voiceOfflinePiper: 'Offline · Piper AI',
      voiceOfflineWin: 'Windows オフライン',
      voiceOfflineDownloading: 'Offline · ダウンロード中...',
      voiceOfflineAutoVi: 'Offline · Piper AI (自動取得)',
      voiceOfflineMissing: (l) => `Windows オフライン (未導入: ${l})`,
      uiAuto: '自動 (OS)',
      errPrefix: 'エラー',
      disabled: (hk) => `停止中 (${hk} で再開)`,
      sameLang: (l) => `同じ言語 (${l}) — 元音声を維持`,
      subOnly: '字幕のみ · 元音声を維持',
      paused: '一時停止中',
      loadingCaps: '字幕を読み込み中...',
      noCaps: 'この動画には字幕がありません',
      readyCount: (d, t) => `準備完了 (${d}/${t})`,
      calibrating: (s) => `音声最適化中 · ${s}秒`,
      tipHotkey: 'グローバル切替キー',
      tipAutoSwitch: '自動吹替 オン/オフ',
      tipVoice: '吹替音声 オン/オフ',
      tipSub: '字幕オーバーレイ表示切替',
      tipStop: '再生中の音声を停止',
      tipDonate: 'PayPalメールをコピー',
      tipUiLang: 'アプリ表示言語',
      coffeeLbl: '☕ 支援',
      discussLbl: '相談',
      issueLbl: '不具合',
      copyInfoLbl: '情報'
    },
    ko: {
      waitingVideo: 'YouTube 동영상 대기 중',
      openYtHint: '원하는 브라우저에서 YouTube를 여세요',
      waitingBrowser: '브라우저 대기',
      waiting: '대기 중',
      voiceBtn: '음성',
      subBtn: '자막',
      stopBtn: '정지',
      lblTargetLang: '번역 언어',
      lblVoicePref: '음성 선택',
      lblHotkey: '전체 키',
      lblHotkeyVoice: '음성 키',
      lblHotkeySub: '자막 키',
      lblHotkeyOpacity: '투명도 +/-',
      lblSpeechRate: '속도',
      lblDuckVol: '원음 크기',
      lblOpacity: '자막 배경',
      footerNote: '닫으면 시스템 트레이로 숨김',
      copied: '✓ 복사됨',
      voiceAuto: '자동 (18초 평가)',
      voiceEdgeF: 'Edge Neural · 여성',
      voiceEdgeM: 'Edge Neural · 남성',
      voiceGoogle: 'Google TTS',
      voiceOfflinePiper: 'Offline · Piper AI',
      voiceOfflineWin: 'Windows 오프라인',
      voiceOfflineDownloading: 'Offline · 다운로드 중...',
      voiceOfflineAutoVi: 'Offline · Piper AI (자동 설치)',
      voiceOfflineMissing: (l) => `Windows 오프라인 (미설치: ${l})`,
      uiAuto: '자동 (OS)',
      errPrefix: '오류',
      disabled: (hk) => `꺼짐 (${hk} 로 켜기)`,
      sameLang: (l) => `동일 언어 (${l}) — 원음 유지`,
      subOnly: '자막만 · 원음 유지',
      paused: '일시정지됨',
      loadingCaps: '자막 불러오는 중...',
      noCaps: '이 동영상에는 자막이 없습니다',
      readyCount: (d, t) => `준비됨 (${d}/${t})`,
      calibrating: (s) => `음성 최적화 중 · ${s}초`,
      tipHotkey: '전역 켜기/끄기 단축키',
      tipAutoSwitch: '자동 더빙 켜기 / 끄기',
      tipVoice: '더빙 음성 켜기 / 끄기',
      tipSub: '플로팅 자막 표시',
      tipStop: '현재 음성 정지',
      tipDonate: 'PayPal 이메일 복사',
      tipUiLang: '앱 인터페이스 언어'
    },
    'zh-CN': {
      waitingVideo: '等待 YouTube 视频',
      openYtHint: '请在任意浏览器中打开 YouTube',
      waitingBrowser: '等待浏览器',
      waiting: '等待中',
      voiceBtn: '配音',
      subBtn: '字幕',
      stopBtn: '停止',
      lblTargetLang: '目标语言',
      lblVoicePref: '语音引擎',
      lblHotkey: '总开关键',
      lblHotkeyVoice: '配音快捷键',
      lblHotkeySub: '字幕快捷键',
      lblHotkeyOpacity: '背景透明度 +/-',
      lblSpeechRate: '语速',
      lblDuckVol: '原声音量',
      lblOpacity: '字幕背景',
      footerNote: '关闭将最小化到系统托盘',
      copied: '✓ 已复制',
      voiceAuto: '自动 (前18秒评估)',
      voiceEdgeF: 'Edge Neural · 女声',
      voiceEdgeM: 'Edge Neural · 男声',
      voiceGoogle: 'Google TTS',
      voiceOfflinePiper: 'Offline · Piper AI',
      voiceOfflineWin: 'Windows 离线语音',
      voiceOfflineDownloading: 'Offline · 正在下载...',
      voiceOfflineAutoVi: 'Offline · Piper AI (自动下载)',
      voiceOfflineMissing: (l) => `Windows 离线语音 (未安装: ${l})`,
      uiAuto: '自动 (系统)',
      errPrefix: '错误',
      disabled: (hk) => `已关闭 (${hk} 开启)`,
      sameLang: (l) => `语言相同 (${l}) — 保留原声`,
      subOnly: '仅显示字幕 · 保留原声',
      paused: '已暂停',
      loadingCaps: '正在加载字幕...',
      noCaps: '该视频没有字幕',
      readyCount: (d, t) => `就绪 (${d}/${t})`,
      calibrating: (s) => `正在评估语音 · ${s}秒`,
      tipHotkey: '全局开关快捷键',
      tipAutoSwitch: '开启/关闭自动配音',
      tipVoice: '开启/关闭配音语音',
      tipSub: '显示/隐藏悬浮字幕',
      tipStop: '停止当前朗读',
      tipDonate: '复制 PayPal 邮箱',
      tipUiLang: '界面语言'
    },
    fr: {
      waitingVideo: 'En attente de YouTube',
      openYtHint: 'Ouvrez YouTube dans votre navigateur',
      waitingBrowser: 'En attente navigateur',
      waiting: 'En attente',
      voiceBtn: 'Voix',
      subBtn: 'Sous-titres',
      stopBtn: 'Stop',
      lblTargetLang: 'Langue',
      lblVoicePref: 'Voix TTS',
      lblHotkey: 'Raccourci',
      lblHotkeyVoice: 'Touche Voix',
      lblHotkeySub: 'Touche ST',
      lblHotkeyOpacity: 'Opacité +/-',
      lblSpeechRate: 'Vitesse',
      lblDuckVol: 'Vol. orig.',
      lblOpacity: 'Fond ST',
      footerNote: 'Fermer réduit dans la barre système',
      copied: '✓ Copié',
      voiceAuto: 'Auto (18s)',
      voiceEdgeF: 'Edge Neural · Femme',
      voiceEdgeM: 'Edge Neural · Homme',
      voiceGoogle: 'Google TTS',
      voiceOfflinePiper: 'Hors ligne · Piper AI',
      voiceOfflineWin: 'Windows Hors ligne',
      voiceOfflineDownloading: 'Hors ligne · Téléchargement...',
      voiceOfflineAutoVi: 'Offline · Piper AI (Auto 41Mo)',
      voiceOfflineMissing: (l) => `Windows Hors ligne (absent : ${l})`,
      uiAuto: 'Auto (OS)',
      errPrefix: 'Erreur',
      disabled: (hk) => `Désactivé (${hk} pour activer)`,
      sameLang: (l) => `Même langue (${l}) — audio original`,
      subOnly: 'Sous-titres seuls · audio original',
      paused: 'En pause',
      loadingCaps: 'Chargement des sous-titres...',
      noCaps: 'Aucun sous-titre disponible',
      readyCount: (d, t) => `Prêt (${d}/${t})`,
      calibrating: (s) => `Évaluation voix · ${s}s`,
      tipHotkey: 'Raccourci global',
      tipAutoSwitch: 'Activer / Désactiver Auto Dub',
      tipVoice: 'Activer / Couper la voix',
      tipSub: 'Afficher / Masquer les sous-titres',
      tipStop: 'Arrêter la phrase en cours',
      tipDonate: 'Copier l’e-mail PayPal',
      tipUiLang: 'Langue de l’interface'
    },
    de: {
      waitingVideo: 'Warte auf YouTube-Video',
      openYtHint: 'YouTube in einem Browser öffnen',
      waitingBrowser: 'Warte auf Browser',
      waiting: 'Wartet',
      voiceBtn: 'Stimme',
      subBtn: 'Untertitel',
      stopBtn: 'Stopp',
      lblTargetLang: 'Zielsprache',
      lblVoicePref: 'Sprecher',
      lblHotkey: 'Haupttaste',
      lblHotkeyVoice: 'Stimm-Taste',
      lblHotkeySub: 'UT-Taste',
      lblHotkeyOpacity: 'Deckkraft +/-',
      lblSpeechRate: 'Tempo',
      lblDuckVol: 'Orig.-Ton',
      lblOpacity: 'UT-Hintergr.',
      footerNote: 'Schließen minimiert in den Tray',
      copied: '✓ Kopiert',
      voiceAuto: 'Auto (18s Test)',
      voiceEdgeF: 'Edge Neural · Weiblich',
      voiceEdgeM: 'Edge Neural · Männlich',
      voiceGoogle: 'Google TTS',
      voiceOfflinePiper: 'Offline · Piper AI',
      voiceOfflineWin: 'Windows Offline',
      voiceOfflineDownloading: 'Offline · Lädt...',
      voiceOfflineAutoVi: 'Offline · Piper AI (Auto 41MB)',
      voiceOfflineMissing: (l) => `Windows Offline (fehlt: ${l})`,
      uiAuto: 'Auto (OS)',
      errPrefix: 'Fehler',
      disabled: (hk) => `Aus (${hk} zum Starten)`,
      sameLang: (l) => `Gleiche Sprache (${l}) — Originalton`,
      subOnly: 'Nur Untertitel · Originalton',
      paused: 'Pausiert',
      loadingCaps: 'Lade Untertitel...',
      noCaps: 'Keine Untertitel gefunden',
      readyCount: (d, t) => `Bereit (${d}/${t})`,
      calibrating: (s) => `Stimme prüfen · ${s}s`,
      tipHotkey: 'Globales Tastenkürzel',
      tipAutoSwitch: 'Auto Dub Ein / Aus',
      tipVoice: 'Sprachausgabe Ein / Aus',
      tipSub: 'Untertitel-Overlay umschalten',
      tipStop: 'Aktuellen Satz stoppen',
      tipDonate: 'PayPal-Adresse kopieren',
      tipUiLang: 'Programmsprache'
    },
    es: {
      waitingVideo: 'Esperando video de YouTube',
      openYtHint: 'Abre YouTube en cualquier navegador',
      waitingBrowser: 'Esperando navegador',
      waiting: 'Esperando',
      voiceBtn: 'Voz',
      subBtn: 'Subtítulos',
      stopBtn: 'Parar',
      lblTargetLang: 'Idioma',
      lblVoicePref: 'Voz TTS',
      lblHotkey: 'Atajo',
      lblHotkeyVoice: 'Tecla Voz',
      lblHotkeySub: 'Tecla Sub',
      lblHotkeyOpacity: 'Opacidad +/-',
      lblSpeechRate: 'Velocidad',
      lblDuckVol: 'Vol. orig.',
      lblOpacity: 'Fondo sub',
      footerNote: 'Cerrar minimiza a la bandeja',
      copied: '✓ Copiado',
      voiceAuto: 'Auto (18s)',
      voiceEdgeF: 'Edge Neural · Mujer',
      voiceEdgeM: 'Edge Neural · Hombre',
      voiceGoogle: 'Google TTS',
      voiceOfflinePiper: 'Offline · Piper AI',
      voiceOfflineWin: 'Windows Offline',
      voiceOfflineDownloading: 'Offline · Descargando...',
      voiceOfflineAutoVi: 'Offline · Piper AI (Auto 41MB)',
      voiceOfflineMissing: (l) => `Windows Offline (falta: ${l})`,
      uiAuto: 'Auto (OS)',
      errPrefix: 'Error',
      disabled: (hk) => `Pausado (${hk} para activar)`,
      sameLang: (l) => `Mismo idioma (${l}) — audio original`,
      subOnly: 'Solo subtítulos · audio original',
      paused: 'Pausado',
      loadingCaps: 'Cargando subtítulos...',
      noCaps: 'Video sin subtítulos',
      readyCount: (d, t) => `Listo (${d}/${t})`,
      calibrating: (s) => `Evaluando voz · ${s}s`,
      tipHotkey: 'Atajo global',
      tipAutoSwitch: 'Activar / Desactivar Auto Dub',
      tipVoice: 'Activar / Silenciar voz',
      tipSub: 'Mostrar / Ocultar subtítulos',
      tipStop: 'Detener frase actual',
      tipDonate: 'Copiar correo de PayPal',
      tipUiLang: 'Idioma de la aplicación'
    }
  };

  function getStrings(code) {
    if (!code) return I18N.en;
    if (I18N[code]) return I18N[code];
    const base = String(code).split('-')[0].toLowerCase();
    if (base === 'zh') return I18N['zh-CN'];
    return I18N[base] || I18N.en;
  }

  let currentUiLang = 'en';

  const els = {
    chkAutoDetect: document.getElementById('chkAutoDetect'),
    chkVoiceEnabled: document.getElementById('chkVoiceEnabled'),
    chkShowOverlay: document.getElementById('chkShowOverlay'),
    phaseText: document.getElementById('phaseText'),
    pillBrowser: document.getElementById('pillBrowser'),
    pillState: document.getElementById('pillState'),
    pillProgress: document.getElementById('pillProgress'),
    pillHotkey: document.getElementById('pillHotkey'),
    liveDot: document.getElementById('liveDot'),
    videoTitle: document.getElementById('videoTitle'),
    btnStopVoice: document.getElementById('btnStopVoice'),
    badgeVoice: document.getElementById('badgeVoice'),
    badgeVoiceText: document.getElementById('badgeVoiceText'),
    nowCard: document.getElementById('nowCard'),
    calibBarFill: document.getElementById('calibBarFill'),
    targetLangSelect: document.getElementById('targetLangSelect'),
    voicePrefSelect: document.getElementById('voicePrefSelect'),
    hotkeySelect: document.getElementById('hotkeySelect'),
    hotkeyVoiceSelect: document.getElementById('hotkeyVoiceSelect'),
    hotkeySubSelect: document.getElementById('hotkeySubSelect'),
    hotkeyOpacitySelect: document.getElementById('hotkeyOpacitySelect'),
    kbdVoiceBtn: document.getElementById('kbdVoiceBtn'),
    kbdSubBtn: document.getElementById('kbdSubBtn'),
    lblHotkeyVoice: document.getElementById('lblHotkeyVoice'),
    lblHotkeySub: document.getElementById('lblHotkeySub'),
    lblHotkeyOpacity: document.getElementById('lblHotkeyOpacity'),
    rateSlider: document.getElementById('rateSlider'),
    rateVal: document.getElementById('rateVal'),
    duckSlider: document.getElementById('duckSlider'),
    duckVal: document.getElementById('duckVal'),
    opacitySlider: document.getElementById('opacitySlider'),
    opacityVal: document.getElementById('opacityVal'),
    btnDonate: document.getElementById('btnDonate'),
    btnDonate2: document.getElementById('btnDonate2'),
    btnDonate5: document.getElementById('btnDonate5'),
    btnDonate10: document.getElementById('btnDonate10'),
    btnSupportDiscuss: document.getElementById('btnSupportDiscuss'),
    btnSupportIssue: document.getElementById('btnSupportIssue'),
    btnCopyDiag: document.getElementById('btnCopyDiag'),
    btnSupportEmail: document.getElementById('btnSupportEmail'),
    lblCoffeeStrip: document.getElementById('lblCoffeeStrip'),
    txtSupportDiscuss: document.getElementById('txtSupportDiscuss'),
    txtSupportIssue: document.getElementById('txtSupportIssue'),
    txtCopyDiag: document.getElementById('txtCopyDiag'),
    btnUpdate: document.getElementById('btnUpdate'),
    uiLangSelect: document.getElementById('uiLangSelect'),
    txtVoiceBtn: document.getElementById('txtVoiceBtn'),
    txtSubBtn: document.getElementById('txtSubBtn'),
    txtStopBtn: document.getElementById('txtStopBtn'),
    lblTargetLang: document.getElementById('lblTargetLang'),
    lblVoicePref: document.getElementById('lblVoicePref'),
    lblHotkey: document.getElementById('lblHotkey'),
    lblSpeechRate: document.getElementById('lblSpeechRate'),
    lblDuckVol: document.getElementById('lblDuckVol'),
    lblOpacity: document.getElementById('lblOpacity'),
    lblSwitchAuto: document.getElementById('lblSwitchAuto'),
    lblVoiceToggle: document.getElementById('lblVoiceToggle'),
    lblSubToggle: document.getElementById('lblSubToggle')
  };

  function applyStaticLocale(langCode) {
    currentUiLang = langCode || 'en';
    document.documentElement.lang = currentUiLang;
    const t = getStrings(currentUiLang);

    if (els.txtVoiceBtn) els.txtVoiceBtn.textContent = t.voiceBtn;
    if (els.txtSubBtn) els.txtSubBtn.textContent = t.subBtn;
    if (els.txtStopBtn) els.txtStopBtn.textContent = t.stopBtn;
    if (els.lblTargetLang) els.lblTargetLang.textContent = t.lblTargetLang;
    if (els.lblVoicePref) els.lblVoicePref.textContent = t.lblVoicePref;
    if (els.lblHotkey) els.lblHotkey.textContent = t.lblHotkey;
    if (els.lblHotkeyVoice) els.lblHotkeyVoice.textContent = t.lblHotkeyVoice || 'Voice Key';
    if (els.lblHotkeySub) els.lblHotkeySub.textContent = t.lblHotkeySub || 'Sub Key';
    if (els.lblHotkeyOpacity) els.lblHotkeyOpacity.textContent = t.lblHotkeyOpacity || 'Sub BG +/-';
    if (els.lblSpeechRate) els.lblSpeechRate.textContent = t.lblSpeechRate;
    if (els.lblDuckVol) els.lblDuckVol.textContent = t.lblDuckVol;
    if (els.lblOpacity) els.lblOpacity.textContent = t.lblOpacity;

    if (els.pillHotkey) els.pillHotkey.title = t.tipHotkey;
    if (els.lblSwitchAuto) els.lblSwitchAuto.title = t.tipAutoSwitch;
    if (els.lblVoiceToggle) els.lblVoiceToggle.title = t.tipVoice;
    if (els.lblSubToggle) els.lblSubToggle.title = t.tipSub;
    if (els.btnStopVoice) els.btnStopVoice.title = t.tipStop;
    if (els.btnDonate) els.btnDonate.title = t.tipDonate;
    if (els.lblCoffeeStrip) els.lblCoffeeStrip.textContent = t.coffeeLbl || '☕ Coffee';
    if (els.txtSupportDiscuss) els.txtSupportDiscuss.textContent = t.discussLbl || 'Community';
    if (els.txtSupportIssue) els.txtSupportIssue.textContent = t.issueLbl || 'Bug';
    if (els.txtCopyDiag) els.txtCopyDiag.textContent = t.copyInfoLbl || 'Info';
    if (els.uiLangSelect) {
      els.uiLangSelect.title = t.tipUiLang;
      const autoOpt = els.uiLangSelect.querySelector('option[value="auto"]');
      if (autoOpt) autoOpt.textContent = t.uiAuto;
    }

    if (els.voicePrefSelect) {
      const setOpt = (val, label) => {
        const opt = els.voicePrefSelect.querySelector(`option[value="${val}"]`);
        if (opt) opt.textContent = label;
      };
      setOpt('auto', t.voiceAuto);
      setOpt('female', t.voiceEdgeF);
      setOpt('male', t.voiceEdgeM);
      setOpt('google_tts', t.voiceGoogle);
    }
  }

  function formatMs(ms) {
    const sTotal = Math.max(0, Math.floor((ms || 0) / 1000));
    const m = Math.floor(sTotal / 60);
    const s = sTotal % 60;
    return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  }

  function shortBrowserName(name, t) {
    if (!name) return t.waiting;
    const lc = String(name).toLowerCase();
    if (lc.includes('youtube')) return 'YouTube';
    if (lc.includes('coccoc') || lc === 'browser.exe' || lc === 'browser') return 'Cốc Cốc';
    if (lc.includes('edge')) return 'Edge';
    if (lc.includes('chrome')) return 'Chrome';
    if (lc.includes('firefox')) return 'Firefox';
    if (lc.includes('brave')) return 'Brave';
    if (lc.includes('opera')) return 'Opera';
    if (lc.includes('vivaldi')) return 'Vivaldi';
    if (lc.includes('arc')) return 'Arc';
    if (lc.includes('yandex')) return 'Yandex';
    if (lc.includes('whale')) return 'Whale';
    if (lc.includes('zen')) return 'Zen';
    return String(name).replace(/\.exe$/i, '').slice(0, 14);
  }

  function compactPhase(snap, t) {
    if (snap.error) return `${t.errPrefix}: ${snap.error}`;
    if (!snap.config?.autoDetectEnabled) return t.disabled(snap.config?.hotkey || 'Alt+V');
    if (snap.alreadyTargetLang) return t.sameLang(snap.config?.targetLang || 'en');
    if (snap.config?.voiceEnabled === false) {
      return snap.currentSegment?.textTranslated || t.subOnly;
    }
    if (snap.currentSegment?.textTranslated) return snap.currentSegment.textTranslated;
    const raw = snap.phase || '';
    if (raw.includes('tạm dừng')) return t.paused;
    if (raw.includes('tải phụ đề')) return t.loadingCaps;
    if (raw.includes('Piper') && raw.includes('tải')) return raw;
    if (raw.includes('Windows chưa cài')) return raw;
    if (raw.includes('không có phụ đề')) return t.noCaps;
    if (snap.activeVideoId) return t.readyCount(snap.translatedSegments || 0, snap.totalSegments || 0);
    return t.openYtHint;
  }

  function decidedText(uiLang, src, rate) {
    const l = (uiLang || 'en').toLowerCase();
    const r = typeof rate === 'number' ? ` · ${rate.toFixed(2)}x` : '';
    if (l.startsWith('vi')) return `✓ Đã chọn: ${src}${r}`;
    if (l.startsWith('ja')) return `✓ 選択済み: ${src}${r}`;
    if (l.startsWith('ko')) return `✓ 선택됨: ${src}${r}`;
    if (l.startsWith('zh')) return `✓ 已选择: ${src}${r}`;
    if (l.startsWith('fr')) return `✓ Choisi : ${src}${r}`;
    if (l.startsWith('de')) return `✓ Gewählt: ${src}${r}`;
    if (l.startsWith('es')) return `✓ Elegido: ${src}${r}`;
    return `✓ Selected: ${src}${r}`;
  }

  function localizeVoiceBadge(snap, t) {
    if (snap.config?.voiceEnabled === false) {
      return snap.activeVoiceLabel || t.voiceBtn;
    }
    if (snap.selectedVoiceSource) {
      return snap.selectedVoiceSource;
    }
    const vp = snap.config?.voicePref;
    const raw = snap.activeVoiceLabel || '';
    if (vp === 'female') return t.voiceEdgeF;
    if (vp === 'male') return t.voiceEdgeM;
    if (vp === 'google_tts') return t.voiceGoogle;
    if (vp === 'os_tts') return raw;
    if (raw.includes('Google')) return 'Google TTS';
    if (raw.includes('Offline')) return 'Offline';
    if (raw.includes('Edge') || snap.edgeNeuralReady) return 'Edge Neural';
    return 'Edge Neural';
  }

  function renderSnapshot(snap) {
    if (!snap) return;

    if (snap.resolvedUiLang && snap.resolvedUiLang !== currentUiLang) {
      applyStaticLocale(snap.resolvedUiLang);
    }
    const t = getStrings(snap.resolvedUiLang || currentUiLang);

    if (els.uiLangSelect && snap.config?.uiLang && document.activeElement !== els.uiLangSelect) {
      els.uiLangSelect.value = snap.config.uiLang;
    }
    if (els.targetLangSelect && snap.config?.targetLang && document.activeElement !== els.targetLangSelect) {
      els.targetLangSelect.value = snap.config.targetLang;
    }
    if (els.voicePrefSelect && snap.config?.voicePref && document.activeElement !== els.voicePrefSelect) {
      els.voicePrefSelect.value = snap.config.voicePref;
    }
    if (snap.config && typeof snap.config.autoDetectEnabled === 'boolean') {
      els.chkAutoDetect.checked = snap.config.autoDetectEnabled;
    }
    if (els.chkVoiceEnabled && snap.config && typeof snap.config.voiceEnabled === 'boolean') {
      els.chkVoiceEnabled.checked = snap.config.voiceEnabled;
    }
    if (els.voicePrefSelect) {
      const osOpt = els.voicePrefSelect.querySelector('option[value="os_tts"]');
      if (osOpt) {
        const lang = (snap.config?.targetLang || 'en').toLowerCase();
        const isVi = lang === 'vi' || lang.startsWith('vi-');
        if (snap.osOfflineDownloading) {
          osOpt.textContent = t.voiceOfflineDownloading;
        } else if (snap.osOfflineAvailable) {
          osOpt.textContent = isVi ? t.voiceOfflinePiper : t.voiceOfflineWin;
        } else if (isVi) {
          osOpt.textContent = t.voiceOfflineAutoVi;
        } else {
          osOpt.textContent = t.voiceOfflineMissing(snap.config?.targetLang || lang);
        }
      }
    }
    if (els.chkShowOverlay && snap.config && typeof snap.config.showSubtitleOverlay === 'boolean') {
      els.chkShowOverlay.checked = snap.config.showSubtitleOverlay;
    }
    if (els.opacitySlider && snap.config && typeof snap.config.overlayOpacity === 'number' && document.activeElement !== els.opacitySlider) {
      const opPct = Math.round(snap.config.overlayOpacity * 100);
      els.opacitySlider.value = String(opPct);
      if (els.opacityVal) els.opacityVal.textContent = `${opPct}%`;
    }

    els.phaseText.textContent = compactPhase(snap, t);

    const isCalib = Boolean(snap.calibrating) && Boolean(snap.activeVideoId) && !snap.alreadyTargetLang;
    const isDecided = !isCalib && Boolean(snap.calibDecisionVisible) && Boolean(snap.activeVideoId) && !snap.alreadyTargetLang;
    if (els.nowCard) {
      els.nowCard.classList.toggle('calibrating', isCalib);
    }
    if (els.calibBarFill && isCalib) {
      const pct = Math.min(100, Math.max(5, Math.round((snap.calibrationProgress || 0.08) * 100)));
      els.calibBarFill.style.width = `${pct}%`;
    }

    if (els.badgeVoice) {
      els.badgeVoice.classList.toggle('ready', Boolean(snap.edgeNeuralReady || snap.config?.voicePref === 'google_tts' || snap.config?.voicePref === 'os_tts'));
      els.badgeVoice.classList.toggle('calibrating', isCalib);
      els.badgeVoice.classList.toggle('decided', isDecided);
      if (els.badgeVoiceText) {
        if (isCalib) {
          const rem = Math.max(1, Number(snap.calibrationRemainingSecs || 1));
          els.badgeVoiceText.textContent = (t.calibrating || ((s) => `Calibrating ${s}s`))(rem);
        } else if (isDecided) {
          const src = localizeVoiceBadge(snap, t);
          els.badgeVoiceText.textContent = decidedText(snap.resolvedUiLang || currentUiLang, src, snap.effectiveSpeechRate);
        } else {
          const rateTag = typeof snap.effectiveSpeechRate === 'number' && snap.activeVideoId
            ? ` ${snap.effectiveSpeechRate.toFixed(2)}x${snap.rateLocked ? '✓' : ''}`
            : '';
          els.badgeVoiceText.textContent = `${localizeVoiceBadge(snap, t)}${rateTag}`;
        }
      }
    }

    if (els.pillHotkey) {
      els.pillHotkey.textContent = snap.config?.hotkey || 'Alt+V';
      els.pillHotkey.classList.toggle('live', Boolean(snap.hotkeyRegistered));
    }
    if (els.kbdVoiceBtn) {
      els.kbdVoiceBtn.textContent = snap.config?.hotkeyVoice || 'Alt+M';
    }
    if (els.kbdSubBtn) {
      els.kbdSubBtn.textContent = snap.config?.hotkeySub || 'Alt+S';
    }
    if (els.hotkeySelect && snap.config?.hotkey && document.activeElement !== els.hotkeySelect) {
      els.hotkeySelect.value = snap.config.hotkey;
    }
    if (els.hotkeyVoiceSelect && snap.config?.hotkeyVoice && document.activeElement !== els.hotkeyVoiceSelect) {
      els.hotkeyVoiceSelect.value = snap.config.hotkeyVoice;
    }
    if (els.hotkeySubSelect && snap.config?.hotkeySub && document.activeElement !== els.hotkeySubSelect) {
      els.hotkeySubSelect.value = snap.config.hotkeySub;
    }
    if (els.hotkeyOpacitySelect && snap.config?.hotkeyOpacity && document.activeElement !== els.hotkeyOpacitySelect) {
      els.hotkeyOpacitySelect.value = snap.config.hotkeyOpacity;
    }

    const b = snap.browser || {};
    if (b.detected) {
      const appLabel = shortBrowserName(b.browserName || '', t);
      els.pillBrowser.textContent = snap.activeVideoId ? `${appLabel} • ${snap.activeVideoId}` : appLabel;
      els.pillBrowser.classList.add('live');
    } else {
      els.pillBrowser.textContent = t.waitingBrowser;
      els.pillBrowser.classList.remove('live');
    }

    const activePlay = b.smtcPresent ? b.isPlaying : (b.isPlaying || b.audioActive);
    if (els.liveDot) {
      els.liveDot.classList.toggle('playing', Boolean(activePlay && snap.activeVideoId));
    }
    els.pillState.textContent = formatMs(b.positionMs);
    els.pillState.classList.toggle('live', Boolean(activePlay));

    els.pillProgress.textContent = `${snap.translatedSegments || 0}/${snap.totalSegments || 0}`;

    if (els.videoTitle) {
      if (snap.activeTitle) {
        els.videoTitle.textContent = snap.activeTitle;
      } else if (b.smtcTitle && snap.activeVideoId) {
        els.videoTitle.textContent = b.smtcTitle;
      } else {
        els.videoTitle.textContent = t.waitingVideo;
      }
    }

    if (els.btnUpdate) {
      const ver = snap.appVersion || '0.1.0';
      els.btnUpdate.classList.toggle('has-update', Boolean(snap.updateAvailable));
      if (snap.updateInstalling) {
        els.btnUpdate.textContent = (currentUiLang || '').startsWith('vi') ? 'Đang cập nhật...' : 'Updating...';
      } else if (snap.updateChecking) {
        els.btnUpdate.textContent = (currentUiLang || '').startsWith('vi') ? 'Đang kiểm tra...' : 'Checking...';
      } else if (snap.updateAvailable) {
        const prefix = (currentUiLang || '').startsWith('vi') ? 'Cập nhật' : 'Update';
        els.btnUpdate.textContent = `↑ ${prefix} v${snap.updateAvailable.version}`;
        els.btnUpdate.title = snap.updateAvailable.notes || `v${snap.updateAvailable.version}`;
      } else if (snap.updateStatus === 'latest') {
        els.btnUpdate.textContent = `v${ver} ✓`;
      } else {
        els.btnUpdate.textContent = `v${ver}`;
      }
    }
  }

  async function pushConfig() {
    if (!invoke) return;
    const config = {
      autoDetectEnabled: els.chkAutoDetect.checked,
      voiceEnabled: els.chkVoiceEnabled ? els.chkVoiceEnabled.checked : true,
      showSubtitleOverlay: els.chkShowOverlay ? els.chkShowOverlay.checked : true,
      overlayOpacity: els.opacitySlider ? Number(els.opacitySlider.value) / 100 : 0.78,
      loopbackFallbackEnabled: false,
      targetLang: els.targetLangSelect.value || 'en',
      speechRate: Number(els.rateSlider.value) || 1.2,
      duckVolume: (Number(els.duckSlider.value) || 20) / 100,
      hotkey: els.hotkeySelect.value || 'Alt+V',
      hotkeyVoice: els.hotkeyVoiceSelect ? (els.hotkeyVoiceSelect.value || 'Alt+M') : 'Alt+M',
      hotkeySub: els.hotkeySubSelect ? (els.hotkeySubSelect.value || 'Alt+S') : 'Alt+S',
      hotkeyOpacity: els.hotkeyOpacitySelect ? (els.hotkeyOpacitySelect.value || 'Alt++/-') : 'Alt++/-',
      voicePref: els.voicePrefSelect ? els.voicePrefSelect.value : 'auto',
      uiLang: els.uiLangSelect ? els.uiLangSelect.value : 'auto'
    };
    const snap = await invoke('update_auto_config', { config });
    renderSnapshot(snap);
  }

  async function init() {
    applyStaticLocale((navigator.language || 'en').split('-')[0]);
    if (!invoke) return;
    const langs = await invoke('get_supported_languages');
    els.targetLangSelect.textContent = '';
    for (const l of langs) {
      const opt = document.createElement('option');
      opt.value = l.code;
      opt.textContent = `${l.label} (${l.code})`;
      els.targetLangSelect.appendChild(opt);
    }

    const snap = await invoke('get_auto_status');
    if (snap?.resolvedUiLang) {
      applyStaticLocale(snap.resolvedUiLang);
    }
    if (Array.isArray(snap?.hotkeyPresets)) {
      els.hotkeySelect.textContent = '';
      for (const hk of snap.hotkeyPresets) {
        const opt = document.createElement('option');
        opt.value = hk;
        opt.textContent = hk;
        els.hotkeySelect.appendChild(opt);
      }
    }
    if (els.hotkeyVoiceSelect && Array.isArray(snap?.hotkeyVoicePresets)) {
      els.hotkeyVoiceSelect.textContent = '';
      for (const hk of snap.hotkeyVoicePresets) {
        const opt = document.createElement('option');
        opt.value = hk;
        opt.textContent = hk;
        els.hotkeyVoiceSelect.appendChild(opt);
      }
    }
    if (els.hotkeySubSelect && Array.isArray(snap?.hotkeySubPresets)) {
      els.hotkeySubSelect.textContent = '';
      for (const hk of snap.hotkeySubPresets) {
        const opt = document.createElement('option');
        opt.value = hk;
        opt.textContent = hk;
        els.hotkeySubSelect.appendChild(opt);
      }
    }
    if (els.hotkeyOpacitySelect && Array.isArray(snap?.hotkeyOpacityPresets)) {
      els.hotkeyOpacitySelect.textContent = '';
      for (const hk of snap.hotkeyOpacityPresets) {
        const opt = document.createElement('option');
        opt.value = hk;
        opt.textContent = hk;
        els.hotkeyOpacitySelect.appendChild(opt);
      }
    }
    if (snap?.config?.targetLang) {
      els.targetLangSelect.value = snap.config.targetLang;
      if (snap.config.hotkey) els.hotkeySelect.value = snap.config.hotkey;
      if (els.hotkeyVoiceSelect && snap.config.hotkeyVoice) els.hotkeyVoiceSelect.value = snap.config.hotkeyVoice;
      if (els.hotkeySubSelect && snap.config.hotkeySub) els.hotkeySubSelect.value = snap.config.hotkeySub;
      if (els.hotkeyOpacitySelect && snap.config.hotkeyOpacity) els.hotkeyOpacitySelect.value = snap.config.hotkeyOpacity;
      if (els.voicePrefSelect && snap.config.voicePref) els.voicePrefSelect.value = snap.config.voicePref;
      if (els.uiLangSelect && snap.config.uiLang) els.uiLangSelect.value = snap.config.uiLang;
      els.chkAutoDetect.checked = snap.config.autoDetectEnabled;
      if (els.chkVoiceEnabled && typeof snap.config.voiceEnabled === 'boolean') {
        els.chkVoiceEnabled.checked = snap.config.voiceEnabled;
      }
      els.rateSlider.value = String(snap.config.speechRate);
      els.rateVal.textContent = `${Number(snap.config.speechRate).toFixed(2)}x`;
      const duckPct = Math.round((snap.config.duckVolume || 0.2) * 100);
      els.duckSlider.value = String(duckPct);
      els.duckVal.textContent = `${duckPct}%`;
      const opPct = Math.round((snap.config.overlayOpacity ?? 0.78) * 100);
      if (els.opacitySlider) els.opacitySlider.value = String(opPct);
      if (els.opacityVal) els.opacityVal.textContent = `${opPct}%`;
    }
    renderSnapshot(snap);

    if (listen) {
      await listen('autodub-status', (ev) => {
        renderSnapshot(ev.payload);
      });
    }
  }

  els.chkAutoDetect.addEventListener('change', pushConfig);
  if (els.chkVoiceEnabled) els.chkVoiceEnabled.addEventListener('change', pushConfig);
  if (els.chkShowOverlay) els.chkShowOverlay.addEventListener('change', pushConfig);
  els.targetLangSelect.addEventListener('change', pushConfig);
  if (els.voicePrefSelect) els.voicePrefSelect.addEventListener('change', pushConfig);
  if (els.uiLangSelect) els.uiLangSelect.addEventListener('change', pushConfig);
  els.hotkeySelect.addEventListener('change', pushConfig);
  if (els.hotkeyVoiceSelect) els.hotkeyVoiceSelect.addEventListener('change', pushConfig);
  if (els.hotkeySubSelect) els.hotkeySubSelect.addEventListener('change', pushConfig);
  if (els.hotkeyOpacitySelect) els.hotkeyOpacitySelect.addEventListener('change', pushConfig);
  els.rateSlider.addEventListener('input', () => {
    els.rateVal.textContent = `${Number(els.rateSlider.value).toFixed(2)}x`;
  });
  els.rateSlider.addEventListener('change', pushConfig);
  els.duckSlider.addEventListener('input', () => {
    els.duckVal.textContent = `${els.duckSlider.value}%`;
  });
  els.duckSlider.addEventListener('change', pushConfig);
  if (els.opacitySlider) {
    els.opacitySlider.addEventListener('input', () => {
      const pct = Number(els.opacitySlider.value);
      if (els.opacityVal) els.opacityVal.textContent = `${pct}%`;
      if (invoke) {
        invoke('set_overlay_opacity', { opacity: pct / 100 }).catch(() => {});
      }
    });
    els.opacitySlider.addEventListener('change', pushConfig);
  }
  els.btnStopVoice.addEventListener('click', async () => {
    if (!invoke) return;
    const snap = await invoke('stop_current_narration');
    renderSnapshot(snap);
  });
  if (els.btnUpdate) {
    els.btnUpdate.addEventListener('click', async () => {
      if (!invoke) return;
      try {
        if (els.btnUpdate.classList.contains('has-update')) {
          await invoke('install_app_update');
        } else {
          const snap = await invoke('check_app_update');
          renderSnapshot(snap);
        }
      } catch {}
    });
  }
  const donateButtons = [els.btnDonate, els.btnDonate2, els.btnDonate5, els.btnDonate10].filter(Boolean);
  for (const btn of donateButtons) {
    btn.addEventListener('click', async () => {
      const amtRaw = btn.dataset?.amount ? Number(btn.dataset.amount) : null;
      const amountUsd = Number.isFinite(amtRaw) && amtRaw > 0 ? amtRaw : null;
      if (invoke) {
        try {
          await invoke('open_donate_url', { amountUsd });
        } catch {}
      } else {
        const suffix = amountUsd ? `&amount=${amountUsd}` : '';
        window.open(`https://www.paypal.com/cgi-bin/webscr?cmd=_xclick&business=admin%40d3s.one&item_name=Support+Auto+Dub+Translate&no_shipping=1&currency_code=USD${suffix}`, '_blank');
      }
    });
  }

  if (els.btnSupportDiscuss) {
    els.btnSupportDiscuss.addEventListener('click', async () => {
      if (invoke) {
        try { await invoke('open_support_url', { kind: 'discussions' }); } catch {}
      } else {
        window.open('https://github.com/vozinpro/autodub/discussions', '_blank');
      }
    });
  }

  if (els.btnSupportIssue) {
    els.btnSupportIssue.addEventListener('click', async () => {
      if (invoke) {
        try { await invoke('open_support_url', { kind: 'issue' }); } catch {}
      } else {
        window.open('https://github.com/vozinpro/autodub/issues/new', '_blank');
      }
    });
  }

  if (els.btnCopyDiag) {
    els.btnCopyDiag.addEventListener('click', async () => {
      if (!invoke) return;
      try {
        const text = await invoke('get_diagnostics_text');
        await navigator.clipboard.writeText(text);
        const orig = els.txtCopyDiag?.textContent;
        if (els.txtCopyDiag) {
          els.txtCopyDiag.textContent = getStrings(currentUiLang).copied || '✓ Copied';
          setTimeout(() => {
            if (els.txtCopyDiag) els.txtCopyDiag.textContent = orig;
          }, 1500);
        }
      } catch {}
    });
  }

  if (els.btnSupportEmail) {
    els.btnSupportEmail.addEventListener('click', async () => {
      try {
        await navigator.clipboard.writeText('admin@d3s.one');
      } catch {}
      window.location.href = 'mailto:admin@d3s.one?subject=Auto%20Dub%20Translate%20Support';
    });
  }

  document.addEventListener('dragover', (e) => {
    e.preventDefault();
  });
  document.addEventListener('drop', async (e) => {
    e.preventDefault();
    const file = e.dataTransfer?.files?.[0];
    if (!file || !invoke) return;
    if (!/\.(srt|vtt|txt)$/i.test(file.name)) return;
    try {
      const rawText = await file.text();
      const snap = await invoke('activate_local_captions', {
        rawText,
        title: file.name,
        sourceLang: 'auto',
        targetLang: els.targetLangSelect?.value || 'en'
      });
      renderSnapshot(snap);
    } catch {}
  });

  window.addEventListener('DOMContentLoaded', init);
})();
