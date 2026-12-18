# PLAN: Edge YouTube Vietnamese Auto-Dubbing Extension (NBC-Style)

## 1. Mục tiêu & Ràng buộc hệ thống
- **Môi trường đích:** Windows 11 ARM64 (Zenbook 14 Snapdragon), trình duyệt **Microsoft Edge (ARM64 Native)**.
- **Mục tiêu:** Tự động thuyết minh tiếng Việt rõ ràng như phát thanh viên ngay khi mở video/bài giảng tiếng Anh trên YouTube.
- **Ràng buộc cốt lõi:**
  - **Miễn phí 100%, không dùng API trả phí.**
  - **Nhẹ nhất & Ổn định nhất:** Mặc định chạy thuần trong trình duyệt (0% tải NPU/GPU), tận dụng giọng đọc Neural miễn phí tích hợp sẵn của Microsoft Edge (`Microsoft HoaiMy Online (Natural)` / `Microsoft NamMinh Online (Natural)`).
  - **Zero-build:** Dùng thuần HTML/CSS/Vanilla JS (Manifest V3) để load trực tiếp qua `edge://extensions` (Load unpacked) mà không cần Webpack/Vite.
  - **Hỗ trợ SPA của YouTube:** Tự động reset và chạy lại mượt mà khi chuyển video mới mà không cần F5.

---

## 2. Cấu trúc thư mục dự án
```text
yt-vi-dub-edge/
├── manifest.json           # Cấu hình Manifest V3
├── background.js           # Service worker (quản lý settings mặc định & proxy gọi localhost nếu bật NPU)
├── injected.js             # Chạy ở Main World để đọc window.ytInitialPlayerResponse
├── content/
│   ├── transcript.js       # Lấy & parse phụ đề JSON3 từ YouTube timedtext
│   ├── merger.js           # Gom các mảnh phụ đề ngắn thành câu hoàn chỉnh
│   ├── dubber.js           # Engine TTS (Web Speech API), Audio Ducking & Sync tốc độ
│   ├── ui.js               # Nút bật/tắt ngay trên thanh player YouTube + trạng thái
│   └── main.js             # Điều phối vòng đời video & sự kiện YouTube SPA
├── popup/
│   ├── popup.html          # Giao diện cấu hình nhanh
│   ├── popup.css           # Dark mode gọn nhẹ
│   └── popup.js            # Lưu/đọc cấu hình qua chrome.storage.sync
└── icons/
    └── icon48.png          # Icon tối giản