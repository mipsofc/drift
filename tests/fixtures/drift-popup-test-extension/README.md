# Drift popup test fixture

An unpacked Manifest V3 extension for checking extension popups and options
pages in Drift, and specifically what `chrome.tabs.query({active: true,
currentWindow: true})` returns when run from the popup (the user's page, the
popup itself, nothing, or an error). The popup writes its answer into the
`#result` element in `popup.html`.

Load it from **Settings → Extensions → Load from folder**, then use the
extension's ⋯ menu in that same list: **Config** or **Options**.
