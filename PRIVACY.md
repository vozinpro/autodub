# Privacy Policy — Auto Dub Translate

**Effective Date:** December 16, 2026

**Auto Dub Translate** respects your privacy and is designed to operate with minimal data access and zero tracking.

## 1. Data We Do Not Collect
- We do **not** collect, store, sell, or share your browsing history, YouTube watch history, video URLs, video titles, account credentials, IP address, or any personally identifiable information.
- We do **not** use advertising SDKs, tracking pixels, or cross-site ad profiling.

## 2. Anonymous Usage Analytics
- When configured for official builds, the app and extension send minimal, anonymous Google Analytics 4 (GA4) Measurement Protocol usage counts (`app_launch`, `dub_session_start`, feature toggles, OS/platform, app version, target language code, and voice engine tier) using a random per-install `client_id` with `non_personalized_ads: true`.
- Video IDs, titles, URLs, and subtitle text are **never** included in analytics events.

## 3. How Permissions Are Used
- **`storage` (`chrome.storage.sync`):** Stores only your extension preferences locally and via your browser's built-in sync (target language, selected voice, speech rate, ducking volume, subtitle overlay toggle, and optional translation settings).
- **`https://www.youtube.com/*`:** Reads publicly available video caption metadata on the active YouTube page you are watching and displays the on-player control button and optional translated subtitle bar.
- **`https://translate.googleapis.com/*` and `https://api.mymemory.translated.net/*`:** Sends only the current video's subtitle sentences for on-demand translation into your chosen language (and optional fallback speech synthesis). Requests are triggered only for the video you actively choose to dub.
- **`http://localhost/*` and `http://127.0.0.1/*`:** Used **only** if you explicitly enable the optional Local NPU / Ollama translation mode in settings; no data leaves your device in that mode.

## 4. Contact
If you have questions about this Privacy Policy, please open an issue on the extension's support repository or contact the developer listed on the Microsoft Edge Add-ons store page.
