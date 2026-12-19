# Hướng dẫn đưa Auto Dub Translate lên Google Play Store & Microsoft Store

> Lưu ý: Repo đã có sẵn bản build tương thích Store cho cả Android (`play` flavor dùng Google Play Billing & xuất `.aab`) và Windows (Win32 `.exe` + script tạo `.msix`). Xem thêm [STORE_SUBMIT.md](STORE_SUBMIT.md) cho phần Chrome/Edge/Firefox Extension.

---

## Phần A — Đưa app Android lên Google Play Store

### 1. Tạo tài khoản Google Play Console
1. Đăng ký tại: https://play.google.com/console/signup (phí **25 USD một lần**, xác minh danh tính bằng CCCD/Hộ chiếu).
2. Nếu là tài khoản cá nhân mới (tạo sau 11/2023), Google Play yêu cầu **Closed Testing ít nhất 12 tester liên tục trong 14 ngày** trước khi bấm *Apply for Production*.

### 2. Tạo Upload Keystore cố định (bắt buộc để không lỗi chữ ký khi update)
- Không được dùng `debug.keystore` để nộp Play Store.
- Chạy script có sẵn:
  ```powershell
  powershell -ExecutionPolicy Bypass -File scripts/generate-android-keystore.ps1
  ```
- Script tạo ra `dist/keystore/autodub-upload.jks` và file `dist/keystore/SECRETS_DO_NOT_COMMIT.txt` chứa 4 GitHub Secrets:
  - `ANDROID_KEYSTORE_BASE64`
  - `ANDROID_KEYSTORE_PASSWORD`
  - `ANDROID_KEY_ALIAS`
  - `ANDROID_KEY_PASSWORD`
- Vào **GitHub Repo → Settings → Secrets and variables → Actions** thêm 4 secrets trên.
- Từ lần push/release sau, CI tự động xuất cả:
  - `AutoDubTranslate-android.apk` (`direct` flavor — có PayPal trực tiếp)
  - `AutoDubTranslate-android-play.aab` (`play` flavor — dùng **Google Play Billing** cho gói `$2`/`$5`/`$10`, không gắn link PayPal ngoài, đúng Payments Policy của Google Play).

### 3. Khai báo trên Play Console (tránh bị từ chối)
- **Privacy Policy URL:** `https://github.com/vozinpro/autodub/blob/main/PRIVACY.md`
- **Data Safety:**
  - Chọn *Yes* cho thu thập dữ liệu ẩn danh **App activity / Device or other IDs** (chỉ gửi GA4 `client_id` ngẫu nhiên, ngôn ngữ đích, nền tảng — không thu thập tên, email, lịch sử xem YouTube hay URL video; *not shared with third parties* hoặc đánh dấu *Analytics*).
- **App Access / Permissions Declaration:**
  - `SYSTEM_ALERT_WINDOW` (Hiển thị trên ứng dụng khác): dùng để vẽ hộp phụ đề nổi dịch thuật phía trên YouTube.
  - `BIND_NOTIFICATION_LISTENER_SERVICE` (Đọc thông báo media): dùng để nhận diện tiêu đề/trạng thái Play/Pause từ `MediaSessionManager` của YouTube (không đọc tin nhắn/thông báo cá nhân).
  - `FOREGROUND_SERVICE_MEDIA_PLAYBACK`: giữ dịch vụ đồng bộ phụ đề & đọc thuyết minh TTS ổn định khi xem video.
  - **Mẹo duyệt nhanh:** Quay 1 clip màn hình ~30 giây quay từ lúc mở app → cấp 3 quyền trong Wizard → mở YouTube hiện phụ đề & đọc tiếng, up lên YouTube Unlisted để dán link vào form App Review của Play Console.
- **Tạo 3 gói In-App Products (Play Console → Monetize → Products → In-app products):**
  - `coffee_2` ($2)
  - `coffee_5` ($5)
  - `coffee_10` ($10)

---

## Phần B — Đưa app Windows lên Microsoft Store (Miễn phí $0)

### 1. Đăng ký tài khoản Microsoft Store miễn phí ($0)
1. Truy cập cổng đăng ký miễn phí dành cho cá nhân: **https://storedeveloper.microsoft.com** (không đăng ký qua trang Partner Center thu phí cũ).
2. Chọn **Get started for free → Individual developer ($0)**, đăng nhập Microsoft Account và xác minh danh tính bằng CCCD + selfie trên điện thoại.

### 2. Đóng gói & nộp bằng **MSIX** (Khuyên dùng — $0 phí ký số, không cần URL tải ngoài)
> Lưu ý: Không chọn mục *Traditional desktop app (EXE/MSI URL)* vì GitHub Releases trả về `302 Redirect` (bị Partner Center báo *"The package URL redirects to another URL"*) và chế độ EXE URL bắt buộc file phải ký bằng chứng chỉ thương mại (CA trả phí). Khi nộp bằng **MSIX**, bạn upload trực tiếp file `.msix` lên Partner Center — Microsoft tự host và tự ký số miễn phí!

1. Trong Partner Center → tạo app **MSIX / Store App** → vào **Product management → Product identity** để lấy 3 giá trị:
   - `Package/Identity/Name`
   - `Package/Identity/Publisher` (`CN=...`)
   - `PublisherDisplayName`
2. Chạy lệnh tạo luôn cả 2 file `.msix` (`x64` + `arm64`) từ bản release mới nhất:
   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts/build-msix.ps1 -Arch all -IdentityName "<Name>" -Publisher "<CN=...>" -PublisherDisplayName "<DisplayName>"
   ```
3. Upload `dist/AutoDubTranslate-win-x64.msix` và `dist/AutoDubTranslate-win-arm64.msix` vào mục **Packages** trong Partner Center.

### 3. Ghi chú cho Microsoft Store Reviewer (Notes for certification)
```text
Auto Dub Translate is a YouTube subtitle translator & voice dubbing companion app:
1. Launches minimized to the Windows System Tray (shows a ready toast notification). Left-clicking the tray icon opens the control panel.
2. Uses Windows UI Automation (UIA) and SystemMediaTransportControls (SMTC) solely to detect YouTube playback state in Edge/Chrome so translated captions align with the video.
3. Supports Edge Neural TTS, Google TTS, and optional local Piper/Whisper ONNX inference. Anonymous GA4 analytics collects only platform, version, and target language code (no URLs or personal data).
```
