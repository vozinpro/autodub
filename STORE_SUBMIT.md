# Hướng dẫn đưa Auto Dub Translate lên Microsoft Edge Add-ons

## 1. File đã đóng gói sẵn sàng upload
- **Gói extension (`.zip`):**
  - **Microsoft Edge Add-ons:** `dist/auto-dub-translate-edge-v1.2.0.zip`
  - **Chrome Web Store (dùng cho Chrome, Brave, Cốc Cốc, Opera, Vivaldi):** `dist/auto-dub-translate-chrome-v1.2.0.zip`
  - **Firefox Add-ons (AMO):** `dist/auto-dub-translate-firefox-v1.2.0.zip` (đã chuyển đổi `background.scripts` + `gecko` ID `autodub-translate@d3s.one`, hỗ trợ Firefox >= 128)
- **Logo Store 300×300:** `store-assets/logo-300.png` (Edge Add-ons yêu cầu `300x300` PNG; Chrome Web Store yêu cầu `128x128` PNG từ `yt-vi-dub-edge/icons/icon128.png`).
- **Promotional & Screenshots:** `store-assets/promo-small-440x280.png`, `store-assets/promo-large-1400x560.png`, `store-assets/screenshot-1-player-1280x800.png`, `store-assets/screenshot-2-popup-1280x800.png`.

---

## 2. Nộp lên 3 chợ trình duyệt Desktop
### A. Microsoft Edge Add-ons (Miễn phí $0)
1. Truy cập **Microsoft Partner Center**: https://partner.microsoft.com/dashboard/microsoftedge
2. Tạo extension -> Upload `dist/auto-dub-translate-edge-v1.2.0.zip` -> điền Store Listings & Privacy từ mục 3–4 bên dưới.

### B. Chrome Web Store (Phí đăng ký developer $5 một lần — phủ sóng Chrome, Brave, Cốc Cốc, Opera, Vivaldi)
1. Truy cập **Chrome Web Store Developer Dashboard**: https://chrome.google.com/webstore/devconsole
2. Upload `dist/auto-dub-translate-chrome-v1.2.0.zip`.
3. Upload ảnh `1280x800` trong `store-assets/` + Promo `440x280` + `1400x560`, dán Privacy Policy URL và giải trình quyền bên dưới.

### C. Firefox Add-ons (AMO — Miễn phí $0)
1. Truy cập **Firefox Add-on Developer Hub**: https://addons.mozilla.org/developers/
2. Upload `dist/auto-dub-translate-firefox-v1.2.0.zip` (chọn **On this site** -> Submit a New Add-on).
3. Dán thông tin mô tả + giải trình quyền tương tự bên dưới.

---

## 3. Nội dung mẫu điền Store Listing

### English (Global Listing — Recommended)
- **Name:** `Auto Dub Translate`
- **Short description:**
  > Automatically translate and dub YouTube videos with natural voice-over narration in your language and custom voices.
- **Description:**
```text
Auto Dub Translate lets you listen to clear, natural voice-over narration in your preferred language while watching foreign-language videos and lectures on YouTube.

Key Features:
• Natural voice-over narration tailored to your Edge browser language (Vietnamese, Korean, Japanese, English, Chinese, French, German, Spanish, and more) — with customizable voice & speed options.
• Smart Language Detection: automatically pauses on videos already in your language and activates on foreign-language videos.
• Merges fragmented captions into complete sentences before translating for natural phrasing.
• Smooth Audio Ducking & auto speed sync to match video playback rate (1.0x, 1.25x, 1.5x...).
• Native YouTube player button + quick shortcut Alt + V + full SPA navigation support.
```

### Tiếng Việt
- **Mô tả ngắn:**
  > Tự động dịch và thuyết minh video YouTube với giọng đọc tự nhiên theo ngôn ngữ của bạn, tùy chọn giọng linh hoạt.

---

## 4. Giải trình quyền (Notes for Certification / Reviewer)
```text
- storage: Saves user preferences (target language, selected voice, speech rate, ducking level, auto-skip same-language toggle).
- contextMenus, activeTab, scripting: Lets the user right-click selected text on any page to translate & read it aloud, or explicitly inject Auto Dub Translate into a user-approved HTML5 video site.
- optional_host_permissions (https://*/*, http://*/*): Requested on demand only when the user clicks "Enable Auto-Dub on this site" in the popup for non-YouTube HTML5 video platforms (e.g. Coursera, Udemy).
- host_permissions (https://www.youtube.com/*): Reads video caption metadata on YouTube watch/shorts pages and mounts the player toggle button.
- host_permissions (https://translate.googleapis.com/*, https://api.mymemory.translated.net/*): Translates merged subtitle sentences into the user's chosen language on demand and provides optional fallback TTS audio; no browsing history or personal data is collected.
- host_permissions (http://localhost/*, http://127.0.0.1/*): Optional local-only endpoint when the user explicitly selects Local NPU / Ollama mode in settings.
```

---

## 5. Lưu ý về kiếm tiền (Monetization)
- **Kênh ủng hộ (Donate) tích hợp sẵn:** Nút **☕ Mời cà phê / Buy me a coffee** nằm gọn ở chân popup, mở thẳng trang PayPal Donate tới `admin@d3s.one` (`https://www.paypal.com/donate/?business=admin%40d3s.one&no_recurring=0&item_name=Support+Auto+Dub+Translate&currency_code=USD`).
- Microsoft Edge Add-ons **không thu phí trực tiếp trên Store** cho tiện ích mở rộng như app desktop, nên ngoài nút Donate trong popup bạn có thể mở rộng thêm mô hình **Freemium**:
  - **Bản miễn phí (Free):** Toàn bộ tính năng hiện tại (giọng Edge Neural + dịch tự động đa ngôn ngữ).
  - **Bản Pro (bán License Key qua Lemon Squeezy / Gumroad / PayOS):** Dịch ngữ cảnh chuyên ngành bằng LLM, đa giọng cho từng người nói, tóm tắt bài giảng kèm xuất ghi chú.
