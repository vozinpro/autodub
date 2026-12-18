# Desktop Companion App (Windows ARM64/x64 & macOS) — Phase 4

- **Recommended Stack:** Tauri v2 (Rust) or Flutter Desktop + Rust Audio/AI Core.
- **Capabilities:**
  - System-wide audio capture: **WASAPI Loopback** (Windows) / **ScreenCaptureKit** (macOS) for Zoom, Microsoft Teams, Google Meet, VLC, and games.
  - Local Speech-to-Text (`whisper.cpp` / `sherpa-onnx` via Qualcomm QNN / DirectML on Snapdragon ARM64 or CoreML on Apple Silicon).
  - Real-time translation + Piper ONNX / Cloud TTS playback with automatic audio ducking.
