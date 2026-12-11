# Drift extension test fixture

An unpacked Manifest V3 extension for checking Drift's Chrome extension support.

1. Open **Settings → Extensions** in Drift.
2. Choose **Load unpacked…**.
3. Select this folder (the one containing `manifest.json`).
4. Open or reload any HTTP or HTTPS page. A "Drift extension active" badge appears in the bottom-right corner.

The extension is intentionally small: it only uses a content script, which is the most
reliable extension surface in WebView2.
