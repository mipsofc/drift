# Drift

A small Windows browser built with Rust, Tauri, Svelte and WebView2. Put tabs across the top or along the side, keep the toolbar minimal, and make the new tab page your own.

[Download Drift for Windows](https://github.com/mipsofc/drift/releases/latest)

Under **Assets**, download the file ending in `x64-setup.exe`. Drift targets 64-bit Windows with WebView2. The installer does not currently have a Windows publisher certificate. Drift verifies its in-app updates separately.

## Use Drift

- Press **Ctrl+Shift+Y** and drag around a QR code on the current page. Review the decoded URL before opening it. You can also scan from the active tab’s right-click menu. Images are processed locally.
- Right-click the active tab to copy a clean link or change page zoom.
- Put two pages side by side or use Sleep Tab to unload a page. Drift restores your tab list and loads background tabs when selected.
- Load Chrome extensions in **Settings → Extensions** by pasting a Chrome Web Store link or choosing an unpacked folder. Content scripts and background pages run. Extensions that declare a popup or options page get **Config** / **Options** in their ⋯ menu, opened in a small window sharing the browsing profile. One verified limit: from inside a popup, `chrome.tabs.query({active: true, currentWindow: true})` returns the popup itself rather than your page in this WebView2 runtime, so extensions that look up the current tab from their popup may not work as they do in Chrome. Toolbar buttons themselves still have no place to appear.
- **Settings → Browsing → Cookies** imports and backs up all cookies as encrypted `.ckz` files compatible with the “Cookie Backup and Restore” Chrome extension (SJCL/AES-CCM). Backing up requires Windows Hello or a PIN.
- Import bookmarks from an HTML export in **Settings → Shortcuts**. Check for updates in **Settings → About**.

Drift is an early preview, not an audited daily browser.

## Build from source

Install [Rust](https://www.rust-lang.org/tools/install), [Node.js](https://nodejs.org/), and the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/). From PowerShell:

```powershell
npm.cmd ci
./build.ps1
node --test web/session.test.mjs web/page-tools.test.mjs
```

The executable is at `src-tauri/target/release/drift-browser.exe`. To try extension loading, point **Settings → Extensions** at `tests/fixtures/drift-test-extension`, which adds a small badge to each page. For an unsigned local installer:

```powershell
npm.cmd run tauri -- build --bundles nsis --target x86_64-pc-windows-msvc --config src-tauri/tauri.installer.conf.json
```

[Report a bug](https://github.com/mipsofc/drift/issues/new) with your Drift version and steps to reproduce it.

## License

Drift's source code is MIT-licensed. The bundled courtyard wallpaper and app icon are not covered by the MIT license; this repository does not grant separate rights to reuse that artwork.

## Release workflow

The Windows build workflow runs the frontend and Rust checks. To publish from GitHub Actions, keep the app version and the first heading of RELEASE_NOTES.md in sync, configure the existing updater signing key and password as the TAURI_SIGNING_PRIVATE_KEY and TAURI_SIGNING_PRIVATE_KEY_PASSWORD Actions secrets, then run **Windows release** from the main branch with that version. It uploads the signed installer, manifest, and notices to a draft before publishing.

To stage a signed Windows release locally, run ./release-windows.ps1. It accepts the same signing environment variables or the local DriftSigning key files.
