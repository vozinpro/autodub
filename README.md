# Auto Dub Translate

**Real-time YouTube AI dubbing & floating subtitle overlay app** powered by a lightweight shared Rust core — **no browser extension required**.

[![Release](https://img.shields.io/github/v/release/vozinpro/autodub?label=Release)](https://github.com/vozinpro/autodub/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

Auto Dub Translate automatically detects when you watch a YouTube video in **Edge, Chrome, Firefox, Brave, or Opera**, fetches & merges captions into natural sentences, translates on the fly, and reads synchronized voiceovers while softly ducking the original video volume.

---

## Key Features

- **Zero-Extension Automatic Detection**
  - Detects playing YouTube tabs/PWAs automatically on Windows via **SMTC + UI Automation + WASAPI**.
  - Auto-pauses voice & hides subtitles when paused or switching virtual desktops; recovers cleanly on seeks and supports multi-hour uninterrupted playback.
- **3-Tier Hybrid Voice Engine (100% Free Client-Side)**
  - **Edge Neural Voices** (natural online voices like `Hoài My`, `Nam Minh`, `Aria`, `Nanami`, etc.) isolated on its own WASAPI volume group for clear loudness.
  - **Google TTS** low-latency pre-fetched streaming fallback.
  - **Offline Piper VITS AI** (`sherpa-onnx` built-in for Vietnamese with auto-download) + Windows OneCore offline voices.
- **Smart Auto Calibration & Language Skip**
  - Evaluates the best available voice source during the first ~18s and locks one consistent speaking pace (`1.20x` default) across the video (~30s window) so voice speed never fluctuates wildly.
  - Displays live calibration status and selected voice source directly on the video overlay & app header.
  - Automatically skips dubbing & hides overlay when the video already matches your target language.
- **Crisp Floating Subtitle Overlay**
  - Transparent always-on-top subtitle bar (dual-line translated + crisp original captions), draggable anywhere, persists font size (`A+` / `A-`) and background opacity (`0%–100%`).
- **Global Hotkeys (Customizable)**
  - `Alt+V` — Toggle Auto Dub on/off
  - `Alt+M` — Toggle Voice (keep subtitles only)
  - `Alt+S` — Show/Hide floating subtitle overlay
  - `Alt++/-` — Increase / decrease subtitle background opacity (supports top row `=`/`-` and Numpad `+`/`-`)
- **Built-In Auto-Update & Localization**
  - Checks `latest.json` on GitHub Releases, verifies **SHA-256**, and self-updates portable Windows binaries seamlessly.
  - Interface localized in **8 languages** (`en`, `vi`, `ja`, `ko`, `zh-CN`, `fr`, `de`, `es`), defaulting to your OS language.

---

## Download & Quick Start (Windows)

Download the latest portable executable for your PC from [**Releases**](https://github.com/vozinpro/autodub/releases/latest):

- **Windows ARM64 (Snapdragon / Copilot+ PCs):** `AutoDubTranslate-win-arm64.exe`
- **Windows x64 (Intel / AMD):** `AutoDubTranslate-win-x64.exe`

Just launch the `.exe`, open any YouTube video in your browser, and Auto Dub Translate starts automatically. Close minimizes to the system tray.

---

## Multi-Platform Architecture (`1 Rust Core — Thin Native Shells`)

Instead of forcing Windows-specific browser/audio hooks onto other OSes, the core logic lives in a pure cross-platform Rust library while each platform uses its native UI and OS TTS/media APIs:

| Crate / App | Role | Status |
|---|---|---|
| `crates/autodub-core` | Pure Rust core: YouTube Innertube client, caption parsers (`JSON3`/`SRV`/`VTT`/`SRT`), sentence merger, language detection, streaming translator, pace scheduler | Ready |
| `crates/autodub-ffi` | Tiny C-ABI FFI bridge (`autodub_ffi.h`, `.dll`/`.dylib`/`.so`/`.a`) exposing 8 JSON/C functions for SwiftUI & Kotlin | Ready |
| `crates/autodub-native` | Windows OS layer (SMTC/UIA/WASAPI ducking, global hotkeys, Piper ONNX, Edge Neural CDP, local LLM/STT helpers) | Ready |
| `apps/autodub-tauri` | Windows Desktop UI + floating subtitle overlay + SHA-256 self-updater | **Released (ARM64 & x64)** |
| macOS / Android / iOS | Thin native UI shells calling `autodub-ffi` + native `AVSpeechSynthesizer` / `android.speech.tts.TextToSpeech` + `Sparkle` / Play Updates | See [PLATFORMS.md](PLATFORMS.md) |

See [PLATFORMS.md](PLATFORMS.md) and [ROADMAP_PLAN.md](ROADMAP_PLAN.md) for the platform integration guides and future optional IDC GPU voice-cloning roadmap.

---

## Build From Source & Test

Prerequisites: **Rust (stable)** + **Visual Studio Build Tools (C++ desktop + ARM64 if targeting ARM64)**.

```powershell
# Run all workspace unit tests
cargo test --workspace

# Build Windows Tauri release binary (native host target)
cargo build --release -p autodub-tauri --features tauri/custom-protocol

# Build shared cross-platform C-ABI FFI library (cdylib/staticlib)
cargo build --release -p autodub-ffi
```

Releasing a new version via GitHub Actions ([.github/workflows/release.yml](.github/workflows/release.yml)):

```powershell
git tag -a v0.1.1 -m "Release v0.1.1"
git push origin v0.1.1
```

---

## Support & License

- Support development / buy a coffee via PayPal (`admin@d3s.one`): [**Support Auto Dub Translate**](https://www.paypal.com/cgi-bin/webscr?cmd=_xclick&business=admin%40d3s.one&item_name=Support+Auto+Dub+Translate&no_shipping=1&currency_code=USD)
- Licensed under the [**MIT License**](LICENSE).
