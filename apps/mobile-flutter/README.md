# Mobile App Target (iOS & Android) — Phase 3

- **Recommended Stack:** Flutter + Rust Core (`flutter_rust_bridge`) or React Native + Native Audio Modules.
- **Shared Core:** Reuse the parsing (`JSON3`, `SRV3`, `VTT`, `SRT`), sentence merging, language detection, and translation pipeline designed in `yt-vi-dub-edge/shared/` and `yt-vi-dub-edge/content/`.
- **Platform Specifics:**
  - **iOS:** Safari Web Extension (Xcode wrapper around `yt-vi-dub-edge/`), Share Sheet In-App Player, ReplayKit Broadcast Upload Extension, and Live Mic Interpreter.
  - **Android:** `AudioPlaybackCapture` Foreground Service + Floating Overlay (`SYSTEM_ALERT_WINDOW`) + Share Sheet + Live Mic Interpreter (plus Firefox Android running `auto-dub-translate-firefox-v*.zip` directly).
