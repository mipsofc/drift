# Drift 0.1.19

- uBlock Origin Lite is now built in. Drift ships with it and installs it into your browsing profile on first run, so content blocking works out of the box.
- Extensions in Settings moved to their own Beta category (collapsed by default), since extension support is still buggy.
- Updated app icon, plus bug fixes and polish throughout.

# Drift 0.1.18

- A new Drift icon.
- Search suggestions as you type in the address bar, blending your history and shortcuts with suggestions from your chosen search engine. Text that looks like a password, an email address, a URL, or a file path is never sent to a suggestion service.
- The new-tab wallpaper now tints the window chrome to match its dominant colour.
- Bug fixes and UI polish throughout.

# Drift 0.1.17

- Extension popups and options pages now open from an extension's ⋯ menu in Settings in a small window sharing the browsing profile. One verified limit: WebView2 reports the popup itself as the active tab to `chrome.tabs.query`, so extensions that look up the current tab from their popup may not work as they do in Chrome.
- Per-tab volume boost from 0–600% in the tab menu, using Web Audio. Media that can't be routed safely (cross-origin without CORS) is left at its own volume and marked unavailable; at 100% a fresh page's audio is untouched.
- Settings → Browsing → Cookies imports and backs up all cookies as encrypted .ckz files compatible with the “Cookie Backup and Restore” Chrome extension (SJCL). Backing up requires Windows Hello or a PIN.
- Right-click menus are now Drift's own styled menus everywhere, loading tabs show a progress line, Settings is grouped into collapsible categories, and animations across panels, menus, tabs, and lists are unified and respect reduced-motion settings.

# Drift 0.1.16

- Settings has a new Themes tab. Christmas 2026 gives the new tab a festive scene, and it stays off unless you turn it on.
- Reinstalling an extension from the Chrome Web Store now replaces the existing copy instead of reporting a load error. uBlock Origin Lite updates cleanly.
- Settings text fields keep their dark fill when focused instead of turning white.

Download the Windows x64 installer under **Assets**, or update in Drift under **Settings → About → Check for updates**.
