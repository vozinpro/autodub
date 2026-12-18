# MASTER PLAN: Auto Dub Translate — 1 App Duy Nhất (Tauri v2 + Rust Core)

## 1. Kiến trúc cốt lõi: "1 App — 1 Lõi Rust — Mọi Nền Tảng"
Bỏ hoàn toàn Browser Extension để không phân tán nguồn lực. Toàn bộ sản phẩm chỉ là **1 ứng dụng duy nhất (`apps/autodub-tauri`)** dùng chung **1 lõi Rust (`crates/autodub-core`)** kết hợp **Tauri v2** (dùng WebView có sẵn của hệ điều hành -> bộ cài gọn nhẹ vài MB, ít tốn RAM):

- **Tái sử dụng 90%+ code trong `crates/autodub-core`:**
  - Viết bằng Rust thuần, không phụ thuộc UI hay OS cụ thể.
  - Biên dịch trực tiếp sang **Native** cho cả 5 nền tảng: **Windows (ARM64/x64), macOS (Apple Silicon/Intel), Linux, Android (`.so`), iOS (`.a`)**.
- **Kiến trúc Pluggable Engine ("Free mặc định — Cắm Cloud IDC sau"):**
  - **Free Mặc Định (0đ hạ tầng — Triển khai ngay):** Toàn bộ giọng đọc thông thường (OS/Edge TTS, Piper ONNX offline), Google Free/MyMemory và Local NPU/STT chạy 100% trên thiết bị người dùng, miễn phí vĩnh viễn.
  - **Chuẩn bị sẵn Hook cho Premium IDC (Triển khai ở Giai đoạn 4):** Định nghĩa sẵn trait `TranslatorEngine` & `VoiceSynthEngine`, packet `DubAudioPacket` (`Opus`/`MP3` + `speaker_id` + `duration_ms`), và `cloud_client.rs` (feature flag `idc_premium`, mặc định tắt). Khi dựng xong cụm **RTX 5060 Ti tại IDC**, chỉ cần cắm endpoint API mà không phải sửa lại kiến trúc app.
- **Mỗi nền tảng chỉ viết thêm 1 lớp vỏ mỏng (`crates/autodub-native` + Tauri Mobile Plugin):**
  - **Windows:** `WASAPI Loopback` (thu âm Zoom, Teams, Meet, trình duyệt, VLC, game) + NPU Snapdragon (`ONNX Runtime / QNN / DirectML`) + cửa sổ phụ đề nổi trong suốt.
  - **macOS:** `ScreenCaptureKit` (thu âm toàn hệ thống) + CoreML / Metal.
  - **Android:** Tauri Kotlin plugin (`Share Intent` từ YouTube/TikTok + `AudioPlaybackCapture` + `Floating Overlay` + Live Mic).
  - **iOS:** Tauri Swift plugin (`Share Extension` từ YouTube + `ReplayKit Broadcast` + `AVAudioSession` Live Mic Interpreter).

---

## 2. Cấu trúc Monorepo chuẩn (Tauri v2 Workspace)

```text
vievts/
├── Cargo.toml                       # Rust workspace root (quản lý tất cả crates)
├── ROADMAP_PLAN.md                  # Bản kế hoạch kiến trúc này
├── crates/
│   ├── autodub-core/                # [LÕI CHUNG 100%] Rust thuần
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── models.rs            # Cue, MergedSegment, DubSettings (có engine_mode), DubAudioPacket
│   │       ├── traits.rs            # Trait TranslatorEngine & VoiceSynthEngine (dễ cắm IDC sau)
│   │       ├── parser.rs            # Giải mã JSON3, XML srv1/srv3, WebVTT, SRT
│   │       ├── merger.rs            # Gom mảnh phụ đề thành câu hoàn chỉnh
│   │       ├── lang.rs              # 15+ ngôn ngữ, script detector, tự bỏ qua cùng ngôn ngữ
│   │       ├── translator.rs        # Google Free, MyMemory, Local LLM (Ollama/OpenAI)
│   │       ├── youtube.rs           # Innertube client lấy captionTracks & audioTrack gốc
│   │       ├── cloud_client.rs      # [STUB / READY] Client WebSocket/Opus cho IDC Cloud sau này
│   │       └── scheduler.rs         # Đồng bộ timeline, tốc độ đọc, trạng thái Audio Ducking
│   └── autodub-native/              # [LÕI NATIVE] Audio Capture + STT (Whisper/Sherpa-ONNX) + TTS
│       └── src/
│           ├── capture_win.rs       # Windows WASAPI Loopback
│           ├── capture_mac.rs       # macOS ScreenCaptureKit bridge
│           ├── stt_onnx.rs          # Speech-to-Text thời gian thực (tận dụng NPU/GPU)
│           └── tts_engine.rs        # OS/Edge TTS + Piper ONNX offline + Opus cloud stream
├── apps/
│   └── autodub-tauri/               # [APP ĐA NỀN TẢNG DUY NHẤT] Tauri v2 (Win/Mac/Linux/Android/iOS)
│       ├── src/                     # Giao diện Web dùng chung (Desktop + Mobile responsive)
│       └── src-tauri/               # Tauri v2 Rust host + mobile plugins (Kotlin / Swift)
├── services/
│   └── autodub-idc-cloud/           # [BACKEND IDC RTX 5060 Ti - GIAI ĐOẠN 4] Gateway + Workers + Cache
│       ├── api-gateway/             # Auth (JWT), Quota/Minutes, CDN Video Dub Cache
│       ├── gpu-workers/             # vLLM (dịch) + faster-whisper/diarization + Streaming Neural TTS
│       └── deploy/                  # Docker Compose / K8s + NVIDIA Container Toolkit + Triton
└── dist/                            # Chứa bộ cài phát hành (.msix/.exe, .dmg, .apk, .ipa)
```

---

## 3. Thiết kế sẵn cho Cụm IDC GPU (RTX 5060 Ti) — Triển khai sau (Plug-and-Play)

> **Nguyên tắc:** Giọng thuyết minh thông thường vẫn **Free hoàn toàn** ở phía người dùng. Phần IDC GPU chỉ cần thiết kế sẵn **interface & giao thức trong `autodub-core` ngay từ Giai đoạn 1**, còn việc dựng cụm server thực tế thực hiện ở Giai đoạn 4.

### 3.1. Những gì chuẩn bị sẵn ngay trong `autodub-core`
1. **Abstraction qua Trait (`traits.rs`):** Mọi luồng dịch và phát tiếng đi qua `TranslatorEngine` và `VoiceSynthEngine`, không hard-code vào OS TTS.
2. **Packet Audio chuẩn hóa (`DubAudioPacket`):** Luồng phát trong `scheduler.rs` nhận thống nhất hai nguồn: lệnh đọc text local **hoặc** luồng byte audio nén (`Opus`/`MP3` kèm `speaker_id`, `cue_id`, `duration_ms`) để Audio Ducking hoạt động y hệt nhau.
3. **Cache Key chuẩn từ đầu:** Chuẩn hóa khóa `(source_platform, video_id_or_hash, target_lang, voice_profile)` trong `models.rs` để sau này trỏ request lên CDN/MinIO IDC là tái sử dụng được ngay.
4. **Feature Flag an toàn:** `DubSettings.engine_mode` mặc định là `free_standard`; chế độ `idc_premium` chỉ hiện trên UI khi server trả về cấu hình khả dụng.

### 3.2. Bộ Model AI dự kiến chạy trên RTX 5060 Ti (khi bật Giai đoạn 4)
1. **Voice & Neural TTS (Trái tim gói Premium):**
   - **Giọng siêu tự nhiên & Nhân bản giọng gốc (Zero-shot Voice Cloning):** `CosyVoice 2`, `Fish Speech 1.5`, `F5-TTS` hoặc `Chatterbox` (lấy 3–5 giây giọng diễn giả gốc để giữ âm sắc nam/nữ, độ trầm bổng và cảm xúc).
   - **Giọng độ trễ thấp (Low-latency Streaming):** `Kokoro-82M` / model tiếng Việt chuyên biệt (`VieNeu-TTS` / `F5-TTS-Vietnamese`) đạt **Time-to-First-Audio < 300ms** cho livestream & cuộc họp.
   - **Nén băng thông:** Encode sang **Opus (24–32 kbps)** bằng CPU IDC mạnh -> 1 giờ thuyết minh chỉ ~12 MB, chạy mượt trên 4G Mobile.
2. **Dịch thuật ngữ cảnh bằng LLM:** `Qwen2.5-7B-Instruct` hoặc `14B-AWQ/FP8` qua **vLLM / SGLang** -> dịch đúng chuyên ngành, xưng hô tự nhiên, canh độ dài vừa khớp nhịp nói (**Time-aligned Translation**).
3. **Cloud STT + Speaker Diarization:** `faster-whisper (large-v3-turbo)` + `pyannote / wespeaker` + Silero VAD -> tách từng người nói (`Speaker A/B/C`) để gán nhiều giọng lồng tiếng khác nhau.

### 3.3. Cơ chế tối ưu chi phí tại IDC (khi triển khai sau)
- **Video/Transcript Dub Cache (MinIO / Ceph + CDN):** Lưu kết quả dịch + audio Opus theo `(video_id / audio_hash, target_lang, voice_profile)`. 1.000 người xem cùng 1 video thì **GPU 5060 Ti chỉ render 1 lần**, 999 lượt sau phát từ cache với chi phí GPU = `0`.
- **Pre-fetch Pipeline & QoS Queue (Redis):** Ưu tiên tuyệt đối `Priority High` cho cuộc họp Realtime / Live Mic (< 500ms); video VOD chạy `Priority Normal` theo batch để tối đa GPU utilization.

### 3.4. Đóng gói các gói cước (Free giữ nguyên — Pro/Creator mở sau)
| Gói | Nguồn xử lý | Tính năng nổi bật |
|---|---|---|
| **Free (Mặc định)** | 100% Client (App trên máy) | **Giữ nguyên miễn phí** giọng thông thường (OS/Edge TTS), nhận diện ngôn ngữ tự động, dịch phụ đề, Live NPU nếu có + Donate `admin@d3s.one`. |
| **Pro (Mở sau)** | Hybrid (App + IDC 5060 Ti) | Giọng AI siêu tự nhiên đa cảm xúc, dịch ngữ cảnh LLM, **Multi-speaker**, Live Meeting STT (Zoom/Meet/Teams), hạn mức X giờ/tháng (video đã cache không trừ hạn mức). |
| **Ultra / Creator (Mở sau)** | Ưu tiên cụm IDC 5060 Ti | **Zero-shot Voice Cloning** giữ giọng gốc của diễn giả, xuất file audio/video lồng tiếng riêng (`.mp3`/`.wav`/`.mp4`), không giới hạn giờ. |

---

## 4. Kế hoạch triển khai theo từng giai đoạn (Milestones)

### Giai đoạn 0 — Chuẩn bị Toolchain trên Windows 11 ARM64 (Zenbook Snapdragon)
- Cài **Visual Studio Build Tools** (Desktop development with C++ + **ARM64 build tools**).
- Cài **Rust (`rustup`)** target `aarch64-pc-windows-msvc` (bổ sung `aarch64-linux-android` khi build Android).
- Cài **Node.js (ARM64)** cho Tauri v2 CLI (`@tauri-apps/cli`).
- *(Khi build Android: cài Android Studio + NDK; khi build iOS/macOS: dùng máy macOS có Xcode).*

### Giai đoạn 1 — Khởi tạo Monorepo & Lõi `crates/autodub-core` (Tuần 1–2)
1. Tạo workspace `Cargo.toml` và toàn bộ `crates/autodub-core`:
   - Chuyển toàn bộ logic cốt lõi (`parser`, `merger`, `lang`, `youtube`, `translator`, `scheduler`) sang Rust thuần.
   - Thiết kế sẵn `traits.rs`, `DubAudioPacket`, `engine_mode` và stub `cloud_client.rs` (mặc định chạy 100% Free local, không cần server).
2. Viết unit test đầy đủ (`cargo test`) kiểm chứng bằng dữ liệu thật (JSON3, XML `srv1`/`srv3`, WebVTT, SRT, kiểm tra lọc cùng ngôn ngữ).

### Giai đoạn 2 — Tauri v2 Desktop App: Windows ARM64/x64 & macOS (Tuần 3–5)
1. Dựng `apps/autodub-tauri` nối trực tiếp vào `autodub-core` + `autodub-native`:
   - **Chế độ 1 (Link / File có phụ đề):** Dán bất kỳ link YouTube/URL nào hoặc mở file video + `.srt/.vtt` cục bộ để nghe thuyết minh Free ngay.
   - **Chế độ 2 (Live System Audio — dịch MỌI THỨ trên máy):**
     - Windows **WASAPI Loopback** (`capture_win.rs`) / macOS **ScreenCaptureKit** (`capture_mac.rs`) bắt âm thanh từ **Zoom, Microsoft Teams, Google Meet, trình duyệt, VLC, game**.
     - **VAD + STT (`sherpa-onnx` / `whisper.cpp`)** tối ưu **NPU Snapdragon** (`ort` QNN / DirectML) -> dịch -> đọc thuyết minh + **cửa sổ phụ đề nổi trong suốt (Always-on-top Floating Subtitle)** ở đáy màn hình.

### Giai đoạn 3 — Mở rộng cùng `apps/autodub-tauri` sang Mobile: Android & iOS (Tuần 6–9)
1. Chạy `npx tauri android init` & `npx tauri ios init` trên chính codebase `apps/autodub-tauri`.
2. **Android Plugin (Kotlin):**
   - `Share Intent`: bấm **Chia sẻ** từ app YouTube/TikTok -> mở thẳng vào Auto Dub để phát kèm thuyết minh đa ngôn ngữ.
   - `AudioPlaybackCapture` Foreground Service + **Floating Subtitle Overlay**: nghe âm thanh app khác và hiện phụ đề nổi / đọc thuyết minh đè lên.
   - **Live Mic Interpreter:** Thông dịch viên 2 chiều qua micro.
3. **iOS Plugin (Swift):**
   - `Share Extension` (qua App Group) + In-App Player: chia sẻ link từ app YouTube iOS -> mở & thuyết minh ngay.
   - `ReplayKit` Broadcast Upload Extension: nghe âm thanh màn hình khi bật Broadcast trong Control Center.
   - **Live Mic Interpreter:** Thông dịch hội thoại trực tiếp qua micro.

### Giai đoạn 4 — Kích hoạt Cụm IDC GPU (RTX 5060 Ti) & Thanh toán (Tuần 10+)
1. Dựng `services/autodub-idc-cloud` trên cụm RTX 5060 Ti (`vLLM` + `faster-whisper/diarization` + `CosyVoice2/F5-TTS/Kokoro` streaming Opus + `MinIO/Redis` cache).
2. Bật `cloud_client.rs` qua feature flag `idc_premium` để App Desktop & Mobile kết nối trực tiếp tới cụm IDC.
3. Tích hợp 1 tài khoản + thanh toán xuyên nền tảng: RevenueCat (Apple IAP + Google Play) + LemonSqueezy/Stripe/VietQR (Windows/macOS), theo dõi quota theo phút render thực tế (video đã có trong Cache IDC không trừ hạn mức).

---

## 5. Việc có thể làm ngay lập tức
1. Cài Rust (`rustup`) + VS Build Tools (ARM64) + Node.js (ARM64) trên Zenbook để bắt đầu khởi tạo workspace `Cargo.toml` và chạy `cargo test` cho `crates/autodub-core`.
2. *(Nếu muốn gọn thư mục dự án, có thể dọn/archive các thư mục extension cũ `yt-vi-dub-edge/`, `store-assets/`, `scripts/` khi không dùng nữa).*
