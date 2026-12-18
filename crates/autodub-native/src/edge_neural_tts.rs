use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::{
    attach_worker_to_kill_job, is_pid_alive, restore_excluded_worker_volume,
    set_excluded_worker_pid, WorkerJobGuard,
};

static PROFILE_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeVoiceInfo {
    pub name: String,
    pub lang: String,
    pub is_online: bool,
}

enum CdpActorCmd {
    Eval {
        expression: String,
        await_promise: bool,
        reply: oneshot::Sender<Result<Value, String>>,
    },
    Shutdown,
}

struct WorkerState {
    child: Option<Child>,
    job: Option<WorkerJobGuard>,
    profile_dir: Option<PathBuf>,
    cmd_tx: Option<mpsc::Sender<CdpActorCmd>>,
    voices: Vec<EdgeVoiceInfo>,
}

impl Default for WorkerState {
    fn default() -> Self {
        Self {
            child: None,
            job: None,
            profile_dir: None,
            cmd_tx: None,
            voices: Vec::new(),
        }
    }
}

/// Manages a silent, windowless Microsoft Edge headless worker over localhost CDP
/// to unlock Edge's native high-quality Neural Online voices (e.g., Hoài My, Nam Minh, Aria, Nanami).
#[derive(Clone)]
pub struct EdgeNeuralTts {
    state: Arc<Mutex<WorkerState>>,
    start_lock: Arc<tokio::sync::Mutex<()>>,
    ready: Arc<AtomicBool>,
    speak_gen: Arc<AtomicU64>,
    client: reqwest::Client,
}

impl Default for EdgeNeuralTts {
    fn default() -> Self {
        Self::new()
    }
}

impl EdgeNeuralTts {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(WorkerState::default())),
            start_lock: Arc::new(tokio::sync::Mutex::new(())),
            ready: Arc::new(AtomicBool::new(false)),
            speak_gen: Arc::new(AtomicU64::new(0)),
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(3))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }

    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Relaxed)
    }

    pub fn available_voices(&self) -> Vec<EdgeVoiceInfo> {
        self.state
            .lock()
            .map(|g| g.voices.clone())
            .unwrap_or_default()
    }

    pub fn stop(&self) {
        self.speak_gen.fetch_add(1, Ordering::SeqCst);
        let tx = self.state.lock().ok().and_then(|g| g.cmd_tx.clone());
        if let Some(tx) = tx {
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn(async move {
                    let (reply_tx, _reply_rx) = oneshot::channel();
                    let _ = tx
                        .send(CdpActorCmd::Eval {
                            expression: "window.__autodubStop ? window.__autodubStop() : speechSynthesis.cancel()"
                                .to_string(),
                            await_promise: false,
                            reply: reply_tx,
                        })
                        .await;
                });
            }
        }
    }

    pub fn shutdown(&self) {
        self.stop();
        self.ready.store(false, Ordering::SeqCst);
        set_excluded_worker_pid(0);
        let old_dir = if let Ok(mut guard) = self.state.lock() {
            if let Some(tx) = guard.cmd_tx.take() {
                let _ = tx.try_send(CdpActorCmd::Shutdown);
            }
            guard.job.take();
            if let Some(mut child) = guard.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            guard.profile_dir.take()
        } else {
            None
        };
        if let Some(dir) = old_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// Starts the silent Edge headless worker in background; safe for concurrent callers.
    pub async fn ensure_started(&self) -> Result<(), String> {
        if self.ready.load(Ordering::Relaxed) {
            return Ok(());
        }
        let _start_guard = self.start_lock.lock().await;
        if self.ready.load(Ordering::Relaxed) {
            return Ok(());
        }
        self.start_inner().await
    }

    async fn start_inner(&self) -> Result<(), String> {
        let Some(edge_exe) = find_msedge_exe() else {
            return Err("Microsoft Edge executable not found".into());
        };

        // Tear down any previous worker & release its Job Object BEFORE spawning a replacement.
        let prev_dir = if let Ok(mut guard) = self.state.lock() {
            if let Some(tx) = guard.cmd_tx.take() {
                let _ = tx.try_send(CdpActorCmd::Shutdown);
            }
            guard.job.take();
            if let Some(mut old) = guard.child.take() {
                let _ = old.kill();
                let _ = old.wait();
            }
            guard.profile_dir.take()
        } else {
            None
        };
        if let Some(dir) = prev_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
        cleanup_stale_edge_profiles();

        let port = pick_free_port()?;
        let profile_dir = next_edge_profile_dir();
        let _ = std::fs::create_dir_all(&profile_dir);

        let mut cmd = Command::new(&edge_exe);
        cmd.args([
            "--headless=new",
            "--autoplay-policy=no-user-gesture-required",
            "--edge-skip-compat-layer-relaunch",
            &format!("--remote-debugging-port={port}"),
            &format!("--user-data-dir={}", profile_dir.display()),
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-timer-throttling",
            "--disable-renderer-backgrounding",
            "--disable-gpu",
            "about:blank",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let child = cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn Edge TTS worker: {e}"))?;
        let pid = child.id();
        #[cfg(target_os = "windows")]
        let job = {
            use std::os::windows::io::AsRawHandle;
            attach_worker_to_kill_job(child.as_raw_handle() as usize)
        };
        #[cfg(not(target_os = "windows"))]
        let job = attach_worker_to_kill_job(0);

        set_excluded_worker_pid(pid);
        restore_excluded_worker_volume();

        {
            let mut guard = self.state.lock().map_err(|_| "Worker mutex error".to_string())?;
            guard.job = job;
            guard.child = Some(child);
            guard.profile_dir = Some(profile_dir);
        }

        // Wait up to 6s for CDP /json endpoint
        let ws_url = self.wait_for_cdp_ws(port).await?;
        let tx = spawn_cdp_actor(&ws_url).await?;

        {
            let mut guard = self.state.lock().map_err(|_| "Worker mutex error".to_string())?;
            guard.cmd_tx = Some(tx.clone());
        }

        // Wait for Edge Online Neural voices to populate inside speechSynthesis (up to 4s)
        let init_expr = r#"new Promise((resolve) => {
            window.__autodubGen = 0;
            window.__autodubStop = () => {
                window.__autodubGen++;
                try { speechSynthesis.cancel(); } catch {}
            };
            let settled = false;
            const collect = () => speechSynthesis.getVoices().map(v => ({
                name: v.name || "",
                lang: v.lang || "",
                isOnline: /online|natural/i.test(v.name || "") || v.localService === false
            }));
            const finish = () => {
                if (settled) return;
                settled = true;
                speechSynthesis.onvoiceschanged = null;
                resolve(collect());
            };
            const check = () => {
                const list = collect();
                if (list.some(v => v.isOnline)) {
                    finish();
                    return true;
                }
                return false;
            };
            if (!check()) {
                speechSynthesis.onvoiceschanged = () => check();
                setTimeout(finish, 4000);
            }
        })"#;

        if let Ok(val) = eval_on_tx(&tx, init_expr.to_string(), true).await {
            if let Ok(voices) = serde_json::from_value::<Vec<EdgeVoiceInfo>>(val) {
                if let Ok(mut guard) = self.state.lock() {
                    guard.voices = voices;
                }
            }
        }

        self.ready.store(true, Ordering::SeqCst);
        Ok(())
    }

    async fn wait_for_cdp_ws(&self, port: u16) -> Result<String, String> {
        let json_url = format!("http://127.0.0.1:{port}/json");
        for _ in 0..30 {
            if let Ok(resp) = self.client.get(&json_url).send().await {
                if let Ok(pages) = resp.json::<Vec<Value>>().await {
                    if let Some(ws) = pages.iter().find_map(|p| {
                        let is_page = p.get("type").and_then(|v| v.as_str()) == Some("page");
                        if is_page {
                            p.get("webSocketDebuggerUrl")
                                .and_then(|v| v.as_str())
                                .map(ToString::to_string)
                        } else {
                            None
                        }
                    }) {
                        return Ok(ws);
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(180)).await;
        }
        Err("Timed out waiting for Edge Neural CDP endpoint".into())
    }

    /// Speaks `text` using Microsoft Edge's Online Neural Voice (`Hoài My`, `Nam Minh`, etc.).
    /// Returns `Ok(true)` if finished naturally, `Ok(false)` if cancelled mid-utterance.
    pub async fn speak(
        &self,
        text: &str,
        target_lang: &str,
        voice_pref: &str,
        rate: f32,
    ) -> Result<bool, String> {
        if !self.ready.load(Ordering::Relaxed) {
            self.ensure_started().await?;
        }
        let tx = self
            .state
            .lock()
            .ok()
            .and_then(|g| g.cmd_tx.clone())
            .ok_or_else(|| "Edge Neural worker not connected".to_string())?;

        restore_excluded_worker_volume();
        let my_gen = self.speak_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let text_json = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
        let lang_json = serde_json::to_string(target_lang).unwrap_or_else(|_| "\"vi\"".into());
        let pref_json = serde_json::to_string(voice_pref).unwrap_or_else(|_| "\"auto\"".into());
        let clamped_rate = rate.clamp(0.75, 2.1);
        let watchdog_ms = ((text.chars().count() as u64).saturating_mul(95) + 6500).clamp(10_000, 26_000);

        let expr = format!(
            r#"new Promise((resolve) => {{
                const text = {text_json};
                const targetLang = {lang_json};
                const voicePref = {pref_json};
                const rate = {clamped_rate:.2};
                window.__autodubGen = (window.__autodubGen || 0) + 1;
                const myToken = window.__autodubGen;

                const wasBusy = speechSynthesis.speaking || speechSynthesis.pending;
                try {{ speechSynthesis.cancel(); }} catch {{}}

                const base = targetLang.split('-')[0].toLowerCase();
                const selectFromVoices = (voices) => {{
                    const matching = (voices || []).filter(v => (v.lang || '').toLowerCase().startsWith(base));
                    if (matching.length === 0) return {{ voice: null, isOnline: false }};
                    if (voicePref && voicePref !== 'auto' && voicePref !== 'female' && voicePref !== 'male') {{
                        const exact = matching.find(v => v.name === voicePref);
                        if (exact) return {{ voice: exact, isOnline: /online|natural/i.test(exact.name || '') || exact.localService === false }};
                    }}
                    const online = matching
                        .filter(v => /online|natural/i.test(v.name || '') || v.localService === false)
                        .sort((a, b) => (a.name || '').localeCompare(b.name || ''));
                    const pool = online.length > 0 ? online : matching.slice().sort((a, b) => (a.name || '').localeCompare(b.name || ''));
                    const prefKey = base + '|' + voicePref;
                    if (window.__autodubLockedVoice && window.__autodubLockedVoice.key === prefKey) {{
                        const pinned = pool.find(v => v.name === window.__autodubLockedVoice.name);
                        if (pinned) return {{ voice: pinned, isOnline: online.length > 0 }};
                    }}
                    let picked = null;
                    if (voicePref === 'male') {{
                        picked = pool.find(v => /nam minh|namminh|guy|andrew|brian|keita|injoon|yunxi|henri|conrad|jorge|antonio|niwat|ardi|dmitry|madhur|hamed/i.test(v.name || ''));
                    }} else if (voicePref === 'female' || voicePref === 'auto') {{
                        picked = pool.find(v => /hoài my|hoaimy|aria|jenny|ava|nanami|sunhi|xiaoxiao|denise|katja|elvira|francisca|premwadee|gadis|svetlana|swara|zariyah/i.test(v.name || ''));
                    }}
                    picked = picked || pool[0];
                    if (picked && online.length > 0) {{
                        window.__autodubLockedVoice = {{ key: prefKey, name: picked.name }};
                    }}
                    return {{ voice: picked, isOnline: online.length > 0 }};
                }};

                const waitForVoice = (cb) => {{
                    const first = selectFromVoices(speechSynthesis.getVoices());
                    if (first.voice && first.isOnline) return cb(first.voice);
                    let done = false;
                    const finish = () => {{
                        if (done) return;
                        done = true;
                        speechSynthesis.onvoiceschanged = null;
                        cb(selectFromVoices(speechSynthesis.getVoices()).voice);
                    }};
                    speechSynthesis.onvoiceschanged = () => {{
                        const cur = selectFromVoices(speechSynthesis.getVoices());
                        if (cur.voice && cur.isOnline) finish();
                    }};
                    setTimeout(finish, first.voice ? 1200 : 2000);
                }};

                const beginWithVoice = (chosen) => {{
                    if (window.__autodubGen !== myToken) return resolve("CANCELLED");
                    if (!chosen) return resolve("NO_VOICE");

                    // Split safely below Chrome/Edge's 15s speechSynthesis pause limit
                    const chunks = [];
                    let cur = '';
                    for (const w of text.trim().split(/\s+/)) {{
                        if (!w) continue;
                        if ((cur.length + w.length + 1) > 170 && cur) {{
                            chunks.push(cur);
                            cur = w;
                        }} else {{
                            cur = cur ? (cur + ' ' + w) : w;
                        }}
                    }}
                    if (cur) chunks.push(cur);
                    if (chunks.length === 0) return resolve("DONE");

                    let idx = 0;
                    let retriedChunk = false;
                    const watchdog = setTimeout(() => {{
                        if (window.__autodubGen === myToken) {{
                            try {{ speechSynthesis.cancel(); }} catch {{}}
                            resolve("WATCHDOG_TIMEOUT");
                        }}
                    }}, {watchdog_ms});

                    const next = () => {{
                        if (window.__autodubGen !== myToken) {{
                            clearTimeout(watchdog);
                            return resolve("CANCELLED");
                        }}
                        if (idx >= chunks.length) {{
                            clearTimeout(watchdog);
                            return resolve("DONE");
                        }}
                        const chunkIdx = idx++;
                        const u = new SpeechSynthesisUtterance(chunks[chunkIdx]);
                        u.voice = chosen;
                        u.lang = chosen.lang || targetLang;
                        u.volume = 1.0;
                        u.rate = rate;
                        u.onend = () => {{
                            retriedChunk = false;
                            next();
                        }};
                        u.onerror = () => {{
                            if (window.__autodubGen !== myToken) {{
                                clearTimeout(watchdog);
                                return resolve("CANCELLED");
                            }}
                            if (!retriedChunk) {{
                                retriedChunk = true;
                                idx = chunkIdx;
                                setTimeout(next, 120);
                                return;
                            }}
                            clearTimeout(watchdog);
                            resolve("ERR");
                        }};
                        speechSynthesis.speak(u);
                    }};
                    if (wasBusy) {{
                        setTimeout(next, 35);
                    }} else {{
                        next();
                    }}
                }};

                waitForVoice(beginWithVoice);
            }})"#
        );

        let eval_res = match tokio::time::timeout(
            Duration::from_secs(30),
            eval_on_tx(&tx, expr, true),
        )
        .await
        {
            Ok(inner) => inner,
            Err(_) => Err("Edge Neural utterance timed out".to_string()),
        };
        let res = match eval_res {
            Ok(v) => v,
            Err(e) => {
                // Edge process or websocket dropped/timed out; mark unready so next call respawns cleanly.
                self.ready.store(false, Ordering::SeqCst);
                if let Ok(mut guard) = self.state.lock() {
                    guard.cmd_tx = None;
                }
                return Err(e);
            }
        };
        let status_str = res.as_str().unwrap_or("");
        if status_str == "WATCHDOG_TIMEOUT" {
            self.ready.store(false, Ordering::SeqCst);
            if let Ok(mut guard) = self.state.lock() {
                guard.cmd_tx = None;
            }
            return Err("Edge Neural synthesis stalled".into());
        }
        if status_str == "NO_VOICE" {
            return Err(format!("No Edge voice found for {target_lang}"));
        }
        if status_str == "ERR" {
            return Err("Edge Neural synthesis error".into());
        }
        if self.speak_gen.load(Ordering::SeqCst) != my_gen || status_str == "CANCELLED" {
            return Ok(false);
        }
        Ok(true)
    }
}

async fn eval_on_tx(
    tx: &mpsc::Sender<CdpActorCmd>,
    expression: String,
    await_promise: bool,
) -> Result<Value, String> {
    let (reply_tx, reply_rx) = oneshot::channel();
    tx.send(CdpActorCmd::Eval {
        expression,
        await_promise,
        reply: reply_tx,
    })
    .await
    .map_err(|_| "CDP actor channel closed".to_string())?;
    reply_rx
        .await
        .map_err(|_| "CDP actor response dropped".to_string())?
}

async fn spawn_cdp_actor(ws_url: &str) -> Result<mpsc::Sender<CdpActorCmd>, String> {
    let (ws_stream, _) = connect_async(ws_url)
        .await
        .map_err(|e| format!("Failed to connect CDP WebSocket: {e}"))?;

    let (mut write, mut read) = ws_stream.split();
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<CdpActorCmd>(32);

    tokio::spawn(async move {
        let mut next_id: u64 = 1;
        let mut pending: HashMap<u64, oneshot::Sender<Result<Value, String>>> = HashMap::new();

        loop {
            tokio::select! {
                cmd_opt = cmd_rx.recv() => {
                    let Some(cmd) = cmd_opt else { break; };
                    match cmd {
                        CdpActorCmd::Shutdown => {
                            let _ = write.close().await;
                            break;
                        }
                        CdpActorCmd::Eval { expression, await_promise, reply } => {
                            let id = next_id;
                            next_id += 1;
                            pending.insert(id, reply);
                            let payload = json!({
                                "id": id,
                                "method": "Runtime.evaluate",
                                "params": {
                                    "expression": expression,
                                    "awaitPromise": await_promise,
                                    "returnByValue": true
                                }
                            });
                            if write.send(Message::text(payload.to_string())).await.is_err() {
                                if let Some(tx) = pending.remove(&id) {
                                    let _ = tx.send(Err("CDP send failed".into()));
                                }
                                break;
                            }
                        }
                    }
                }
                msg_opt = read.next() => {
                    let Some(msg_res) = msg_opt else { break; };
                    let Ok(msg) = msg_res else { break; };
                    if msg.is_text() {
                        if let Ok(text) = msg.to_text() {
                            if let Ok(val) = serde_json::from_str::<Value>(text) {
                                if let Some(id) = val.get("id").and_then(|v| v.as_u64()) {
                                    if let Some(reply_tx) = pending.remove(&id) {
                                        if let Some(err) = val.get("error") {
                                            let _ = reply_tx.send(Err(err.to_string()));
                                        } else {
                                            let inner = val
                                                .pointer("/result/result/value")
                                                .cloned()
                                                .unwrap_or(Value::Null);
                                            let _ = reply_tx.send(Ok(inner));
                                        }
                                    }
                                }
                            }
                        }
                    } else if msg.is_close() {
                        break;
                    }
                }
            }
        }

        for (_, tx) in pending {
            let _ = tx.send(Err("CDP connection closed".into()));
        }
    });

    Ok(cmd_tx)
}

fn pick_free_port() -> Result<u16, String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Failed to bind local port: {e}"))?;
    listener
        .local_addr()
        .map(|a| a.port())
        .map_err(|e| format!("Failed to read port: {e}"))
}

fn autodub_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("AutoDubTranslate")
}

fn next_edge_profile_dir() -> PathBuf {
    let seq = PROFILE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    autodub_data_dir().join(format!("edge-neural-tts-{}-{seq}", std::process::id()))
}

fn cleanup_stale_edge_profiles() {
    let root = autodub_data_dir();
    let Ok(entries) = std::fs::read_dir(&root) else {
        return;
    };
    let my_pid = std::process::id();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(rest) = name.strip_prefix("edge-neural-tts-") else {
            if name == "edge-neural-tts" {
                let _ = std::fs::remove_dir_all(&path);
            }
            continue;
        };
        let owner_pid = rest
            .split('-')
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        if owner_pid != 0 && owner_pid != my_pid && !is_pid_alive(owner_pid) {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_dir_increments_cleanly_for_respawns() {
        let p1 = next_edge_profile_dir();
        let p2 = next_edge_profile_dir();
        assert_ne!(p1, p2);
    }
}

fn find_msedge_exe() -> Option<PathBuf> {
    let candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.exists() {
            return Some(p);
        }
    }
    None
}
