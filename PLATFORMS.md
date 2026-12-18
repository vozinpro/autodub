# Auto Dub Translate — Multi-Platform Architecture & Auto-Update Guide

## 1. Triết lý phát triển: "1 Lõi Rust Tối Giản — Vỏ Native Mỏng Theo Từng Hệ Điều Hành"

Thay vì ép mọi hệ điều hành phải dùng lại các cơ chế phức tạp của Windows (WebView2, SMTC, WASAPI, Edge CDP), toàn bộ dự án tách gọn thành 2 tầng:

1. **Lõi chung 100% (`crates/autodub-core` + `crates/autodub-ffi`):**
   - Tải và phân tích phụ đề YouTube (`JSON3`, `SRV1/3`, `VTT`, `SRT`), phát hiện trùng ngôn ngữ đích để tự bỏ qua, gộp câu (`merge_cues`), dịch trượt (`translator`), canh tốc độ nói chuẩn (`calibrate_video_speech_rate`) và lịch đọc (`next_playback_directive_fixed`).
   - Xuất sẵn thư viện C-ABI (`autodub_ffi.h`, `.dll` / `.dylib` / `.so` / `.a`) để bất kỳ app native nào chỉ cần nhúng 1 file thư viện và gọi 6 hàm JSON, không phải viết lại bất kỳ logic nghiệp vụ nào.

2. **Mỗi nền tảng chỉ là một lớp vỏ giao diện + tận dụng engine có sẵn của OS:**

| Nền tảng | Giao diện & Overlay | Phát hiện YouTube đang chạy | Voice & Giảm âm gốc | Auto-Update |
|---|---|---|---|---|
| **Windows** (`apps/autodub-tauri`) | Tauri v2 + WebView2 (đã hoàn chỉnh) | SMTC + UIA + WASAPI | Edge Neural + Google + Piper AI (`sherpa-onnx`) | Tự động kiểm tra `latest.json` trên GitHub Releases, xác thực SHA-256 & tự thay `.exe` |
| **macOS** (`apps/autodub-macos`, Swift/SwiftUI) | `SwiftUI` + `MenuBarExtra` + `NSWindow` (floating transparent) | `NSAppleScript` đọc tab Safari/Chrome/Edge + `MediaRemote` / DOM `currentTime` | `AVSpeechSynthesizer` (giọng Siri/Enhanced Neural có sẵn của macOS, free 100%) | **Sparkle** (`SUUpdater`) trỏ tới GitHub Releases |
| **Android** (`apps/autodub-android`, Kotlin/Compose) | Jetpack Compose + `SYSTEM_ALERT_WINDOW` (sub nổi trên app YouTube) | `Share Intent` từ app YouTube + `MediaSessionManager` (`NotificationListenerService`) | `android.speech.tts.TextToSpeech` (Google TTS máy) + `AudioFocusRequest` | Play Store In-App Updates hoặc tải `.apk` từ `latest.json` (`FileProvider`) |
| **iOS** (`apps/autodub-ios`, Swift/SwiftUI) | SwiftUI + `AVPictureInPictureController` | `Share Extension` từ app YouTube iOS + `WKWebView` / Player | `AVSpeechSynthesizer` + `AVAudioSession` | App Store / TestFlight |

---

## 2. Quy trình Git, CI/CD & Auto-Update

### Cấu hình Git lần đầu (khi đã cài Git & có repo GitHub)
```powershell
git init
git branch -M main
git add .
git commit -m "feat: core stability fixes, updater, and cross-platform autodub-ffi"
git remote add origin https://github.com/<USER>/<REPO>.git
git push -u origin main
```

### Phát hành bản cập nhật mới (1 lệnh tag duy nhất)
File workflow `.github/workflows/release.yml` tự động chạy khi đẩy tag `v*`:
```powershell
# 1. Tăng version trong Cargo.toml và apps/autodub-tauri/src-tauri/tauri.conf.json (ví dụ 0.1.1)
# 2. Commit & gắn tag:
git add Cargo.toml apps/autodub-tauri/src-tauri/tauri.conf.json
git commit -m "chore: release v0.1.1"
git tag v0.1.1
git push origin main --tags
```
GitHub Actions sẽ tự động:
1. Chạy `cargo test --workspace`.
2. Build `AutoDubTranslate-win-x64.exe`, `AutoDubTranslate-win-arm64.exe` (gắn sẵn `AUTODUB_UPDATE_URL` của repo GitHub).
3. Build `libautodub_ffi-macos-universal.dylib`, `autodub-ffi-android-jniLibs.zip`, `autodub_ffi.h`.
4. Tạo file `latest.json` kèm mã **SHA-256** và đăng toàn bộ lên **GitHub Releases**.
5. Người dùng đang mở bản cũ trên Windows sẽ tự thấy nút xanh `↑ Cập nhật v0.1.1` ở góc dưới bên phải app (hoặc bấm vào số phiên bản `v0.1.0` để kiểm tra thủ công) -> bấm là tự tải, kiểm SHA-256, thay file và khởi động lại.

---

## 3. Hướng dẫn tạo nhanh dự án cho macOS & Android (chỉ cần UI)

### A. Trên macOS (Xcode — mất ~15 phút dựng khung)
1. Chạy `cargo build --release -p autodub-ffi` (hoặc tải `libautodub_ffi-macos-universal.dylib` + `autodub_ffi.h` từ GitHub Releases).
2. Mở Xcode -> tạo **macOS App (SwiftUI)** trong `apps/autodub-macos`, kéo `.dylib` + `.h` vào project.
3. Gọi FFI bằng Swift thuần (~50 dòng wrapper):
   - `autodub_load_video_session_json(url, targetLang, 1.2)` khi AppleScript lấy được link YouTube.
   - `autodub_translate_batch_json(...)` theo lô 10 câu.
   - Đọc bằng `AVSpeechSynthesizer` + hiện sub qua `NSPanel` (`level = .floating`, `.nonactivatingPanel`).
4. Gắn package `Sparkle` (Swift Package Manager) để có auto-update chuẩn macOS.

### B. Trên Android (Android Studio — Template Empty Activity Jetpack Compose)
1. Tải `autodub-ffi-android-jniLibs.zip` từ GitHub Releases giải nén vào `app/src/main/jniLibs/` (`arm64-v8a/libautodub_ffi.so`), hoặc build cục bộ bằng `cargo ndk -t arm64-v8a -o app/src/main/jniLibs build -p autodub-ffi --release`.
2. Thêm dependency `net.java.dev.jna:jna:5.14.0@aar` (gọi thẳng hàm C trong `autodub_ffi.h` không cần viết code C/JNI thủ công!).
3. Tạo 3 thành phần Android chuẩn:
   - `ShareReceiverActivity` nhận URL khi user bấm **Share -> Auto Dub** trong app YouTube.
   - `SubtitleOverlayService` dùng `WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY` hiện phụ đề nổi.
   - `MediaPlaybackTracker` dùng `MediaSessionManager` + `android.speech.tts.TextToSpeech`.
