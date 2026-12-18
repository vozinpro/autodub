use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const LLAMA_TAG: &str = "b13435";

pub const MODEL_QWEN_05B_FILE: &str = "qwen2.5-0.5b-instruct-q4_k_m.gguf";
pub const MODEL_HYMT_18B_FILE: &str = "HY-MT1.5-1.8B-Q4_K_M.gguf";

const QWEN_MODELSCOPE_URL: &str = "https://modelscope.cn/models/Qwen/Qwen2.5-0.5B-Instruct-GGUF/resolve/master/qwen2.5-0.5b-instruct-q4_k_m.gguf";
const HYMT_MODELSCOPE_URL: &str = "https://modelscope.cn/models/Tencent-Hunyuan/HY-MT1.5-1.8B-GGUF/resolve/master/HY-MT1.5-1.8B-Q4_K_M.gguf";

pub fn llm_base_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("AutoDubTranslate").join("llm")
}

fn llama_bin_dir() -> PathBuf {
    #[cfg(target_arch = "aarch64")]
    {
        llm_base_dir().join("bin-arm64")
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        llm_base_dir().join("bin-x64")
    }
}

fn llama_zip_url() -> &'static str {
    #[cfg(target_arch = "aarch64")]
    {
        "https://github.com/ggml-org/llama.cpp/releases/download/b13435/llama-b13435-bin-win-cpu-arm64.zip"
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        "https://github.com/ggml-org/llama.cpp/releases/download/b13435/llama-b13435-bin-win-cpu-x64.zip"
    }
}

pub fn find_llama_server_exe() -> Option<PathBuf> {
    let dir = llama_bin_dir();
    let direct = dir.join("llama-server.exe");
    if direct.exists() {
        return Some(direct);
    }
    // Some zip layouts nest one level down
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let candidate = entry.path().join("llama-server.exe");
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Returns `(model_path, model_display_name)` preferring Tencent HY-MT1.5-1.8B, then Qwen2.5-0.5B.
pub fn find_installed_gguf() -> Option<(PathBuf, &'static str)> {
    let base = llm_base_dir();
    let hymt = base.join(MODEL_HYMT_18B_FILE);
    if hymt.exists() && std::fs::metadata(&hymt).is_ok_and(|m| m.len() > 200_000_000) {
        return Some((hymt, "HY-MT1.5-1.8B"));
    }
    let qwen = base.join(MODEL_QWEN_05B_FILE);
    if qwen.exists() && std::fs::metadata(&qwen).is_ok_and(|m| m.len() > 150_000_000) {
        return Some((qwen, "Qwen2.5-0.5B"));
    }
    None
}

pub fn is_local_llm_installed() -> bool {
    find_llama_server_exe().is_some() && find_installed_gguf().is_some()
}

/// Downloads `llama-server` (`win-cpu-arm64` / `x64`) and lightweight Chinese translation GGUF
/// (`Qwen2.5-0.5B` ~491MB or `HY-MT1.5-1.8B` ~1.13GB) from ModelScope China mirror.
pub async fn ensure_local_llm_installed<F>(use_hymt: bool, mut on_progress: F) -> Result<(), String>
where
    F: FnMut(&str) + Send,
{
    let base = llm_base_dir();
    std::fs::create_dir_all(&base).map_err(|e| format!("Cannot create llm dir: {e}"))?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    if find_llama_server_exe().is_none() {
        on_progress(&format!("Đang tải llama.cpp ({LLAMA_TAG})..."));
        let zip_path = base.join("llama-bin.zip");
        download_file(&client, llama_zip_url(), &zip_path).await?;
        let dest = llama_bin_dir();
        std::fs::create_dir_all(&dest).map_err(|e| format!("Cannot create bin dir: {e}"))?;
        expand_zip_silent(&zip_path, &dest)?;
        let _ = std::fs::remove_file(&zip_path);
    }

    if find_installed_gguf().is_none() {
        let (url, fname, label) = if use_hymt {
            (HYMT_MODELSCOPE_URL, MODEL_HYMT_18B_FILE, "HY-MT1.5-1.8B (~1.1GB)")
        } else {
            (QWEN_MODELSCOPE_URL, MODEL_QWEN_05B_FILE, "Qwen2.5-0.5B (~490MB)")
        };
        on_progress(&format!("Đang tải {label} từ ModelScope..."));
        download_file(&client, url, &base.join(fname)).await?;
    }

    if !is_local_llm_installed() {
        return Err("Cài đặt AI Local dịch thuật chưa hoàn tất.".into());
    }
    Ok(())
}

async fn download_file(client: &reqwest::Client, url: &str, dest: &Path) -> Result<(), String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Download error ({url}): {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {} downloading {url}", resp.status()));
    }
    let tmp = dest.with_extension("part");
    let bytes = resp.bytes().await.map_err(|e| format!("Read stream error: {e}"))?;
    std::fs::write(&tmp, &bytes).map_err(|e| format!("Write error: {e}"))?;
    std::fs::rename(&tmp, dest).map_err(|e| format!("Rename error: {e}"))?;
    Ok(())
}

fn expand_zip_silent(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let mut cmd = Command::new("tar");
    cmd.args(["-xf"]).arg(zip_path).arg("-C").arg(dest);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().map_err(|e| format!("tar unzip error: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "Unzip failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

#[derive(Default)]
struct LlmServerState {
    child: Option<Child>,
    endpoint: Option<(String, String)>,
}

/// Manages a silent local `llama-server.exe` process (or detects an already-running Ollama instance)
/// so translation keeps running 100% offline with zero rate limits (`HY-MT1.5-1.8B` / `Qwen2.5`).
#[derive(Clone)]
pub struct LocalLlmManager {
    state: Arc<Mutex<LlmServerState>>,
    client: reqwest::Client,
}

impl Default for LocalLlmManager {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalLlmManager {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(LlmServerState::default())),
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(3))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }

    pub fn active_endpoint(&self) -> Option<(String, String)> {
        self.state.lock().ok().and_then(|g| g.endpoint.clone())
    }

    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.endpoint = None;
            if let Some(mut child) = guard.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    /// Ensures a local OpenAI-compatible translation endpoint is available:
    /// 1. Checks if Ollama (`127.0.0.1:11434`) is already running with any model.
    /// 2. Otherwise starts silent `llama-server.exe` if installed in `%LOCALAPPDATA%\AutoDubTranslate\llm`.
    pub async fn ensure_ready(&self) -> Option<(String, String)> {
        if let Some(ep) = self.active_endpoint() {
            return Some(ep);
        }

        // Probe user's local Ollama if running
        if let Ok(resp) = self.client.get("http://127.0.0.1:11434/api/tags").send().await {
            if resp.status().is_success() {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    if let Some(models) = json.get("models").and_then(|v| v.as_array()) {
                        let picked = models
                            .iter()
                            .filter_map(|m| m.get("name").and_then(|v| v.as_str()))
                            .find(|n| n.to_lowercase().contains("hy-mt") || n.to_lowercase().contains("qwen"))
                            .or_else(|| {
                                models
                                    .first()
                                    .and_then(|m| m.get("name").and_then(|v| v.as_str()))
                            });
                        if let Some(model_name) = picked {
                            let ep = ("http://127.0.0.1:11434".to_string(), model_name.to_string());
                            if let Ok(mut g) = self.state.lock() {
                                g.endpoint = Some(ep.clone());
                            }
                            return Some(ep);
                        }
                    }
                }
            }
        }

        let Some(exe) = find_llama_server_exe() else {
            return None;
        };
        let Some((model_path, model_name)) = find_installed_gguf() else {
            return None;
        };
        let Ok(port) = pick_free_port() else {
            return None;
        };

        let mut cmd = Command::new(&exe);
        cmd.args([
            "-m",
            &model_path.to_string_lossy(),
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
            "--ctx-size",
            "2048",
            "--threads",
            "4",
            "--parallel",
            "2",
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

        let Ok(child) = cmd.spawn() else {
            return None;
        };
        {
            if let Ok(mut g) = self.state.lock() {
                if let Some(mut old) = g.child.take() {
                    let _ = old.kill();
                }
                g.child = Some(child);
            }
        }

        let health_url = format!("http://127.0.0.1:{port}/health");
        for _ in 0..40 {
            if let Ok(resp) = self.client.get(&health_url).send().await {
                if resp.status().is_success() {
                    let ep = (format!("http://127.0.0.1:{port}"), model_name.to_string());
                    if let Ok(mut g) = self.state.lock() {
                        g.endpoint = Some(ep.clone());
                    }
                    return Some(ep);
                }
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }

        self.shutdown();
        None
    }
}

fn pick_free_port() -> Result<u16, String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Failed to bind port: {e}"))?;
    listener
        .local_addr()
        .map(|a| a.port())
        .map_err(|e| format!("Failed to read port: {e}"))
}
