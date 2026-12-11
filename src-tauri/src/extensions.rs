use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, Webview};

const HOST_LABEL: &str = "extension-host";
#[cfg(not(windows))]
const WINDOWS_ONLY: &str = "Chrome extensions are available in the Windows app.";

/// Serializes creation of the hidden page that owns Drift's browsing profile.
#[derive(Default)]
pub struct ExtensionHost(Mutex<()>);

/// WebView2 refuses to create two environments for one user-data folder at
/// once (`0x8007139F`), so every webview that shares the browsing profile —
/// pages, the extension host, popups — creates under this one lock.
pub(crate) fn with_creation_lock<R>(app: &AppHandle, create: impl FnOnce() -> R) -> R {
    let gate = app.state::<ExtensionHost>();
    let _guard = gate.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    create()
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionInfo {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub description: String,
    pub icon: Option<String>,
    pub built_in: bool,
    pub popup: Option<String>,
    pub options_page: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionPageInfo {
    pub kind: String,
    pub id: String,
    pub page: String,
    pub url: String,
    pub open: bool,
}

/// Geometry/identity of an open popup or options webview, so window resizes can
/// reposition it and focus loss can dismiss a popup.
#[derive(Default)]
pub struct ExtensionPages(pub Mutex<std::collections::HashMap<String, ExtensionPageState>>);

#[derive(Clone, Debug)]
pub struct ExtensionPageState {
    pub kind: String,
    pub id: String,
    pub page: String,
    pub width: f64,
    pub height: f64,
}

/// One Drift tab as reported to an extension popup (see extension_tabs_web.js).
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionTabInput {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub active: bool,
    pub index: i64,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub sleeping: bool,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TabsSnapshot {
    window_id: i64,
    tabs: Vec<TabSnapshot>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TabSnapshot {
    id: i64,
    url: String,
    title: String,
    active: bool,
    index: i64,
    window_id: i64,
    pinned: bool,
    discarded: bool,
    status: &'static str,
    muted: bool,
    audible: bool,
    highlighted: bool,
}

pub fn extension_page_label(kind: &str) -> Option<&'static str> {
    match kind {
        "popup" => Some("extension-popup"),
        "options" => Some("extension-options"),
        _ => None,
    }
}

/// Logical (x, y, width, height) for an extension page inside a window of the
/// given logical size: popups hug the top-right, options pages are centered.
fn extension_page_rect(kind: &str, window_width: f64, window_height: f64, width: f64, height: f64) -> (f64, f64, f64, f64) {
    let width = width.clamp(120.0, (window_width - 16.0).max(120.0));
    let height = height.clamp(120.0, (window_height - 16.0).max(120.0));
    let x = if kind == "popup" {
        (window_width - width - 12.0).max(8.0)
    } else {
        ((window_width - width) / 2.0).max(8.0)
    };
    let y = if kind == "popup" {
        48.0f64.min((window_height - height - 8.0).max(8.0))
    } else {
        ((window_height - height) / 2.0).max(48.0).min((window_height - height - 8.0).max(8.0))
    };
    (x, y, width, height)
}

/// A manifest page path worth exposing: a relative path inside the extension
/// folder, with no scheme, query, fragment, or `..` segments.
fn sanitize_page_path(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 1024 || raw.contains('\\') || raw.contains(['?', '#', '<', '>', '"'])
        || raw.chars().any(char::is_control) || raw.starts_with('/')
    {
        return None;
    }
    if raw.contains("://") {
        return None;
    }
    let mut segments = Vec::new();
    for segment in raw.split('/') {
        match segment {
            "" | "." => {}
            ".." => return None,
            _ => {
                if segment.contains(':') {
                    return None;
                }
                segments.push(segment);
            }
        }
    }
    if segments.is_empty() {
        None
    } else {
        Some(segments.join("/"))
    }
}

/// `action.default_popup` (MV3), falling back to MV2's `browser_action`.
#[cfg(windows)]
fn manifest_popup(manifest: &serde_json::Value) -> Option<String> {
    manifest.get("action").and_then(|a| a.get("default_popup")).and_then(|v| v.as_str())
        .or_else(|| manifest.get("browser_action").and_then(|a| a.get("default_popup")).and_then(|v| v.as_str()))
        .and_then(sanitize_page_path)
}

/// `options_ui.page` (MV3), falling back to MV2's top-level `options_page`.
#[cfg(windows)]
fn manifest_options_page(manifest: &serde_json::Value) -> Option<String> {
    manifest.get("options_ui").and_then(|o| o.get("page")).and_then(|v| v.as_str())
        .or_else(|| manifest.get("options_page").and_then(|v| v.as_str()))
        .and_then(sanitize_page_path)
}

fn extension_page_url(id: &str, page: &str) -> Option<url::Url> {
    let mut url = url::Url::parse(&format!("chrome-extension://{id}/")).ok()?;
    url.path_segments_mut().ok()?.extend(page.split('/'));
    Some(url)
}

/// Component extensions every WebView2 (Edge) profile ships with: Microsoft's
/// clipboard helper and Edge's PDF viewer. WebView2 exposes no built-in flag on
/// `ICoreWebView2BrowserExtension`, so these stable IDs are the identifier; in
/// the profile's Secure Preferences both are `location` 5 (component) entries.
pub(crate) const BUNDLED_UBLOCK_LITE_ID: &str = "ddkjiahejlhfcafbddmgiahcphecmpfh";

const BUILTIN_EXTENSION_IDS: &[&str] = &[
    "dgiklkfkllikcanfonkcabmbdfmgleag", // Microsoft Clipboard Extension
    "mhjfbmdgcfjbbpaeojofohoefgiehjai", // Microsoft Edge PDF Viewer
    BUNDLED_UBLOCK_LITE_ID,            // uBlock Origin Lite, bundled in the app
];

fn is_builtin_id(id: &str) -> bool {
    BUILTIN_EXTENSION_IDS.contains(&id)
}

/// Remembers which WebView2 extension ID came from which unpacked store folder, so a
/// reinstall can update in place instead of adding a duplicate entry.
#[derive(Clone, Debug)]
struct StoreInstall {
    loaded_id: String,
    folder: String,
}

#[tauri::command]
pub async fn extensions_list(caller: Webview, app: AppHandle) -> Result<Vec<ExtensionInfo>, String> {
    crate::caller_ok(&caller)?;
    #[cfg(windows)]
    {
        list_impl(&app).await
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err(WINDOWS_ONLY.into())
    }
}

#[tauri::command]
pub async fn extensions_install(caller: Webview, app: AppHandle) -> Result<Option<Vec<ExtensionInfo>>, String> {
    crate::caller_ok(&caller)?;
    #[cfg(windows)]
    {
        let Some(folder) = choose_folder(&app).await? else { return Ok(None); };
        let _ = add_or_confirm(&app, &folder).await?;
        Ok(Some(list_impl(&app).await?))
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err(WINDOWS_ONLY.into())
    }
}

#[tauri::command]
pub async fn extensions_remove(caller: Webview, app: AppHandle, id: String) -> Result<Vec<ExtensionInfo>, String> {
    crate::caller_ok(&caller)?;
    #[cfg(windows)]
    {
        validate_id(&id)?;
        if is_builtin_id(&id) {
            return Err("Built-in extensions can't be removed.".into());
        }
        remove_impl(&app, id.clone()).await?;
        forget_store_install(&app, &id);
        list_impl(&app).await
    }
    #[cfg(not(windows))]
    {
        let _ = (app, id);
        Err(WINDOWS_ONLY.into())
    }
}

#[tauri::command]
pub async fn extensions_set_enabled(caller: Webview, app: AppHandle, id: String, enabled: bool) -> Result<Vec<ExtensionInfo>, String> {
    crate::caller_ok(&caller)?;
    #[cfg(windows)]
    {
        validate_id(&id)?;
        set_enabled_impl(&app, id, enabled).await?;
        list_impl(&app).await
    }
    #[cfg(not(windows))]
    {
        let _ = (app, id, enabled);
        Err(WINDOWS_ONLY.into())
    }
}

#[tauri::command]
pub async fn extensions_install_webstore(caller: Webview, app: AppHandle, input: String) -> Result<Vec<ExtensionInfo>, String> {
    crate::caller_ok(&caller)?;
    #[cfg(windows)]
    {
        let id = store_id(&input)?;
        install_store_package(&app, &id).await?;
        list_impl(&app).await
    }
    #[cfg(not(windows))]
    {
        let _ = (app, input);
        Err(WINDOWS_ONLY.into())
    }
}

#[tauri::command]
pub async fn extensions_open_page(caller: Webview, app: AppHandle, id: String, kind: String, tabs: Option<Vec<ExtensionTabInput>>) -> Result<ExtensionPageInfo, String> {
    crate::caller_ok(&caller)?;
    #[cfg(windows)]
    {
        open_page_impl(&app, id, kind, tabs.unwrap_or_default()).await
    }
    #[cfg(not(windows))]
    {
        let _ = (app, id, kind, tabs);
        Err(WINDOWS_ONLY.into())
    }
}

#[tauri::command]
pub async fn extensions_close_page(caller: Webview, app: AppHandle, kind: String) -> Result<(), String> {
    crate::caller_ok(&caller)?;
    #[cfg(windows)]
    {
        let Some(label) = extension_page_label(&kind) else { return Err("Unknown extension page.".into()); };
        close_extension_page(&app, label);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, kind);
        Err(WINDOWS_ONLY.into())
    }
}

/// Loads an unpacked folder; used by the `DRIFT_TEST_EXTENSION` startup hook
/// (see main.rs) so automated tests can load a fixture without the folder picker.
#[cfg(windows)]
pub(crate) async fn install_folder(app: &AppHandle, folder: &std::path::Path) -> Result<ExtensionInfo, String> {
    add_or_confirm(app, folder).await
}

#[cfg(windows)]
fn close_extension_page(app: &AppHandle, label: &str) {
    if let Ok(mut pages) = app.state::<ExtensionPages>().0.lock() {
        pages.remove(label);
    }
    if let Some(page) = app.get_webview(label) {
        let _ = page.close();
    }
}

#[cfg(windows)]
fn notify_extension_page(app: &AppHandle, kind: &str, open: bool) {
    let Some(chrome) = app.get_webview("main") else { return; };
    let kind = serde_json::to_string(kind).unwrap_or_else(|_| "\"popup\"".into());
    let _ = chrome.eval(format!(
        "window.dispatchEvent(new CustomEvent('drift-extension-page',{{detail:{{open:{open},kind:{kind}}}}}))"
    ));
}

#[cfg(windows)]
async fn open_page_impl(app: &AppHandle, id: String, kind: String, tabs: Vec<ExtensionTabInput>) -> Result<ExtensionPageInfo, String> {
    use tauri::{LogicalSize, Position, Size};

    validate_id(&id)?;
    let Some(label) = extension_page_label(&kind) else {
        return Err("Unknown extension page.".into());
    };
    let (popup, options_page) = extension_pages(app, &id);
    let page = match kind.as_str() {
        "popup" => popup,
        _ => options_page,
    }
    .ok_or_else(|| if kind == "popup" {
        "This extension has no popup page.".to_owned()
    } else {
        "This extension has no options page.".to_owned()
    })?;
    let url = extension_page_url(&id, &page)
        .ok_or_else(|| "That extension page address could not be opened.".to_owned())?;

    // Opening one kind replaces the other; opening the same page again closes it.
    let other = if kind == "popup" { "extension-options" } else { "extension-popup" };
    close_extension_page(app, other);
    if let Some(existing) = app.get_webview(label) {
        if existing.url().ok().as_ref() == Some(&url) {
            close_extension_page(app, label);
            return Ok(ExtensionPageInfo { kind, id, page, url: url.to_string(), open: false });
        }
        // Recreate so the tabs shim below gets this opening's tab snapshot.
        close_extension_page(app, label);
    }

    let extensions = list_impl(app).await?;
    let extension = extensions.into_iter().find(|extension| extension.id == id)
        .ok_or_else(|| "That extension is no longer loaded.".to_owned())?;
    if !extension.enabled {
        return Err(format!("Enable {} to open its {}.", extension.name, if kind == "popup" { "popup" } else { "options page" }));
    }

    let window = app.get_window("main").ok_or_else(|| "Drift's window was closed.".to_owned())?;
    let scale = window.scale_factor().unwrap_or(1.0);
    let inner = window.inner_size().map_err(|e| e.to_string())?;
    let window_width = f64::from(inner.width) / scale;
    let window_height = f64::from(inner.height) / scale;
    let (desired_width, desired_height) = if kind == "popup" { (360.0, 500.0) } else { (820.0, 600.0) };
    let (x, y, width, height) = extension_page_rect(&kind, window_width, window_height, desired_width, desired_height);

    let data = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("browsing-profile");
    let nav_id = id.clone();
    let new_window_app = app.clone();
    let tabs_snapshot = TabsSnapshot {
        window_id: 1,
        tabs: tabs.iter().map(|tab| TabSnapshot {
            id: tab.id,
            url: tab.url.clone(),
            title: tab.title.clone(),
            active: tab.active,
            index: tab.index,
            window_id: 1,
            pinned: false,
            discarded: tab.sleeping,
            status: if tab.sleeping { "unloaded" } else { "complete" },
            muted: tab.muted,
            audible: false,
            highlighted: tab.active,
        }).collect(),
    };
    let tabs_json = serde_json::to_string(&tabs_snapshot).unwrap_or_else(|_| "{\"windowId\":1,\"tabs\":[]}".into());
    let tabs_init = format!("window.__driftExtensionTabs = {tabs_json};\n{}", include_str!("extension_tabs_web.js"));
    let builder = tauri::webview::WebviewBuilder::new(label, tauri::WebviewUrl::External(url.clone()))
        .data_directory(data)
        .browser_extensions_enabled(true)
        .initialization_script(tabs_init)
        .initialization_script(crate::page_tools::CONTEXT_MENU_INIT)
        .disable_drag_drop_handler()
        .on_navigation(move |target| {
            match target.scheme() {
                "chrome-extension" => target.host_str() == Some(nav_id.as_str()),
                "about" | "blob" | "data" | "http" | "https" => true,
                _ => false,
            }
        })
        .on_new_window(move |target, _| {
            if matches!(target.scheme(), "http" | "https") {
                if let Some(chrome) = new_window_app.get_webview("main") {
                    if let Ok(payload) = serde_json::to_string(&target.to_string()) {
                        let _ = chrome.eval(format!("window.dispatchEvent(new CustomEvent('drift-open-url',{{detail:{payload}}}))"));
                    }
                }
            }
            tauri::webview::NewWindowResponse::Deny
        });
    let page_webview = with_creation_lock(app, || {
        window.add_child(
            builder,
            Position::Logical(tauri::LogicalPosition::new(x, y)),
            Size::Logical(LogicalSize::new(width, height)),
        ).map_err(|e| e.to_string())
    })?;
    crate::page_tools::disable_default_context_menus(&page_webview);
    if let Ok(mut pages) = app.state::<ExtensionPages>().0.lock() {
        pages.insert(label.to_owned(), ExtensionPageState {
            kind: kind.clone(), id: id.clone(), page: page.clone(), width, height,
        });
    }
    watch_escape_close(&page_webview, kind.clone());
    let _ = page_webview.show();
    let _ = page_webview.set_focus();
    Ok(ExtensionPageInfo { kind, id, page, url: url.to_string(), open: true })
}

/// Esc inside the extension page dismisses it, like a browser popup.
#[cfg(windows)]
fn watch_escape_close(page: &Webview, kind: String) {
    use webview2_com::{AcceleratorKeyPressedEventHandler, Microsoft::Web::WebView2::Win32::*};
    let app = page.app_handle().clone();
    page.with_webview(move |platform| unsafe {
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()); };
            let mut kind_code = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
            args.KeyEventKind(&mut kind_code)?;
            if kind_code != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN { return Ok(()); }
            let mut key = 0;
            args.VirtualKey(&mut key)?;
            if key != 0x1B { return Ok(()); } // VK_ESCAPE
            args.SetHandled(true)?;
            let app = app.clone();
            let label = extension_page_label(&kind).unwrap_or("extension-popup").to_owned();
            let notify_kind = kind.clone();
            tauri::async_runtime::spawn(async move {
                close_extension_page(&app, &label);
                notify_extension_page(&app, &notify_kind, false);
            });
            Ok(())
        }));
        let mut token = 0;
        let _ = platform.controller().add_AcceleratorKeyPressed(&handler, &mut token);
    }).ok();
}

/// Keeps extension pages inside the window on resize and dismisses a popup
/// when Drift's window loses focus.
pub(crate) fn handle_window_event(app: &AppHandle, window: &tauri::Window, event: &tauri::WindowEvent) {
    #[cfg(windows)]
    {
        match event {
            tauri::WindowEvent::Resized(_) => {
                use tauri::{Position, Size};
                let Ok(scale) = window.scale_factor() else { return; };
                let Ok(inner) = window.inner_size() else { return; };
                let (ww, wh) = (f64::from(inner.width) / scale, f64::from(inner.height) / scale);
                let pages: Vec<(String, ExtensionPageState)> = match app.state::<ExtensionPages>().0.lock() {
                    Ok(pages) => pages.iter().map(|(label, state)| (label.clone(), state.clone())).collect(),
                    Err(_) => return,
                };
                for (label, state) in pages {
                    let (x, y, width, height) = extension_page_rect(&state.kind, ww, wh, state.width, state.height);
                    if let Some(page) = app.get_webview(&label) {
                        let _ = page.set_bounds(tauri::Rect {
                            position: Position::Logical(tauri::LogicalPosition::new(x, y)),
                            size: Size::Logical(tauri::LogicalSize::new(width, height)),
                        });
                    }
                }
            }
            // Note: no close-on-focus-loss for popups. Windows reports
            // Focused(false) during startup and when a child webview takes
            // focus, which would dismiss a popup the moment it opens. Popups
            // close via Esc inside the page, toggling, or Drift's chrome
            // handling clicks and navigations outside them.
            _ => {}
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, window, event);
    }
}

pub(crate) fn store_host(host: &str) -> bool {
    matches!(host, "chromewebstore.google.com" | "chrome.google.com")
}

/// A link that the Chrome Web Store page hands to Drift instead of trying to install
/// through Chrome's own Web Store API, which WebView2 does not provide.
pub(crate) fn store_install_target(url: &url::Url) -> Option<String> {
    if url.scheme() != "drift-ext" {
        return None;
    }
    let id = url.path().trim_start_matches('/').to_ascii_lowercase();
    (id.len() == 32 && id.bytes().all(|byte| matches!(byte, b'a'..=b'p'))).then_some(id)
}

/// Installs a store extension in the background and reports the outcome to Drift's chrome.
/// Tells any open store page webview to update its "Add to Drift" button.
#[cfg(windows)]
fn notify_store_pages(app: &tauri::AppHandle, id: &str, state: &str) {
    let id = serde_json::to_string(id).unwrap_or_else(|_| "\"\"".into());
    let state = serde_json::to_string(state).unwrap_or_else(|_| "\"\"".into());
    let script = "window.dispatchEvent(new CustomEvent('drift-store-install-state',{detail:{id:".to_owned()
        + &id + ",state:" + &state + "}}))";
    for (label, webview) in app.webviews() {
        if label == "main" { continue; }
        let _ = webview.eval(&script);
    }
}

pub(crate) fn install_from_store(app: tauri::AppHandle, id: String) {
    #[cfg(windows)]
    tauri::async_runtime::spawn(async move {
        let result = install_store_package(&app, &id).await;
        notify_store_pages(&app, &id, if result.is_ok() { "added" } else { "error" });
        notify_extension(&app, result);
    });
    #[cfg(not(windows))]
    {
        let _ = (app, id);
    }
}

#[cfg(windows)]
fn notify_extension(app: &tauri::AppHandle, result: Result<ExtensionInfo, String>) {
    use tauri::Manager;
    let (ok, message) = match result {
        Ok(info) => (true, format!("{} installed. Reload open pages to apply it.", info.name)),
        Err(error) => (false, error),
    };
    let Some(chrome) = app.get_webview("main") else { return; };
    let message = serde_json::to_string(&message).unwrap_or_else(|_| "\"Extension installed.\"".into());
    let _ = chrome.eval(format!(
        "window.dispatchEvent(new CustomEvent('drift-extension',{{detail:{{ok:{ok},message:{message}}}}}))"
    ));
}

/// Runs in store pages. Turns the store's own install button, which cannot work in
/// WebView2, into a request Drift handles, and adds a visible fallback button.
pub(crate) const STORE_BRIDGE: &str = include_str!("store_bridge_web.js");

fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 512 || id.chars().any(char::is_control) {
        Err("That extension could not be found.".into())
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn valid_folder(folder: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let folder = std::fs::canonicalize(folder)
        .map_err(|_| "That extension folder could not be opened.".to_owned())?;
    if !folder.is_dir() || !folder.join("manifest.json").is_file() {
        return Err("Choose the folder that contains the extension's manifest.json.".into());
    }
    Ok(folder)
}

/// Adds an unpacked folder. If WebView2 reports the load failed because an equal
/// extension is already present, treat that as success instead of surfacing an error.
#[cfg(windows)]
async fn add_or_confirm(app: &AppHandle, folder: &std::path::Path) -> Result<ExtensionInfo, String> {
    match add_impl(app, folder).await {
        Ok(info) => Ok(info),
        Err(error) => {
            let Some(name) = manifest_name(folder) else { return Err(error); };
            let Ok(list) = list_impl(app).await else { return Err(error); };
            list.into_iter().find(|extension| extension.name == name).ok_or(error)
        }
    }
}

/// Reads a Chrome Web Store link or a bare 32-character extension ID.
#[cfg(windows)]
fn store_id(input: &str) -> Result<String, String> {
    let input = input.trim();
    if input.is_empty() || input.len() > 2048 {
        return Err("Enter a Chrome Web Store link or extension ID.".into());
    }
    let candidate = match url::Url::parse(input) {
        Ok(url) => {
            let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
            if !matches!(url.scheme(), "https" | "http") || !store_host(&host) {
                return Err("Enter a link from chromewebstore.google.com.".into());
            }
            url.path_segments()
                .and_then(|segments| segments.filter(|part| !part.is_empty()).last())
                .map(str::to_owned)
                .unwrap_or_default()
        }
        Err(_) => input.rsplit('/').next().unwrap_or_default().to_owned(),
    };
    if candidate.len() != 32 || !candidate.bytes().all(|b| matches!(b, b'a'..=b'p')) {
        return Err("Enter a Chrome Web Store link or 32-character extension ID.".into());
    }
    Ok(candidate)
}

#[cfg(windows)]
async fn download_crx(id: &str) -> Result<Vec<u8>, String> {
    use std::time::Duration;
    const MAX: usize = 200 * 1024 * 1024;

    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .referer(false)
        .build()
        .map_err(|_| "The Chrome Web Store could not be reached.".to_owned())?;
    let url = format!("https://clients2.google.com/service/update2/crx?response=redirect&prodversion=131.0&acceptformat=crx3&x=id%3D{id}%26installsource%3Dondemand%26uc");
    let mut response = client.get(url).send().await
        .map_err(|_| "The Chrome Web Store could not be reached.".to_owned())?
        .error_for_status()
        .map_err(|_| "That extension is not available from the Chrome Web Store.".to_owned())?;
    if response.content_length().is_some_and(|length| length > MAX as u64) {
        return Err("That extension package is too large.".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await
        .map_err(|_| "The extension package did not finish downloading.".to_owned())?
    {
        if bytes.len().saturating_add(chunk.len()) > MAX {
            return Err("That extension package is too large.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.is_empty() {
        return Err("The Chrome Web Store returned an empty package.".into());
    }
    Ok(bytes)
}

/// CRX3 wraps a ZIP after a header; CRX2 wraps it after key and signature blocks.
#[cfg(windows)]
fn crx_payload(package: &[u8]) -> Result<&[u8], String> {
    if package.len() < 12 || &package[..4] != b"Cr24" {
        return Err("That package is not a Chrome extension.".into());
    }
    let version = u32::from_le_bytes(package[4..8].try_into().expect("four bytes"));
    let start = match version {
        2 => {
            if package.len() < 16 {
                return Err("That extension package is incomplete.".into());
            }
            let key = u32::from_le_bytes(package[8..12].try_into().expect("four bytes")) as usize;
            let signature = u32::from_le_bytes(package[12..16].try_into().expect("four bytes")) as usize;
            16usize.checked_add(key).and_then(|value| value.checked_add(signature))
        }
        3 => {
            let header = u32::from_le_bytes(package[8..12].try_into().expect("four bytes")) as usize;
            12usize.checked_add(header)
        }
        _ => None,
    }
    .ok_or_else(|| "That extension package uses an unsupported format.".to_owned())?;
    package.get(start..).filter(|payload| payload.starts_with(b"PK"))
        .filter(|payload| payload.len() >= 22)
        .ok_or_else(|| "That extension package is incomplete.".into())
}

#[cfg(windows)]
fn store_root(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path().app_local_data_dir()
        .map_err(|error| error.to_string())
        .map(|dir| dir.join("extensions").join("webstore"))
}

#[cfg(windows)]
fn unpack_crx(app: &AppHandle, id: &str, package: &[u8]) -> Result<std::path::PathBuf, String> {
    let payload = crx_payload(package)?;
    let root = store_root(app)?;
    std::fs::create_dir_all(&root)
        .map_err(|_| "The extension could not be stored.".to_owned())?;
    // Drop fallback folders left behind when a previous version could not be replaced.
    if let Ok(entries) = std::fs::read_dir(&root) {
        let prefix = format!("{id}-");
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    let mut folder = root.join(id);
    if folder.exists() && std::fs::remove_dir_all(&folder).is_err() {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis()).unwrap_or_default();
        folder = root.join(format!("{id}-{stamp}"));
    }
    std::fs::create_dir_all(&folder)
        .map_err(|_| "The extension could not be stored.".to_owned())?;
    if let Err(error) = extract_zip(payload, &folder) {
        let _ = std::fs::remove_dir_all(&folder);
        return Err(error);
    }
    Ok(folder)
}

#[cfg(windows)]
fn extract_zip(payload: &[u8], folder: &std::path::Path) -> Result<(), String> {
    use std::io::{Cursor, Read, Write};
    const MAX_BYTES: u64 = 400 * 1024 * 1024;
    const MAX_FILES: usize = 20_000;

    let mut archive = zip::ZipArchive::new(Cursor::new(payload))
        .map_err(|_| "That extension package could not be read.".to_owned())?;
    let mut total = 0u64;
    let mut files = 0usize;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)
            .map_err(|_| "That extension package could not be read.".to_owned())?;
        if entry.is_dir() {
            continue;
        }
        files += 1;
        if files > MAX_FILES || entry.is_symlink() {
            return Err("That extension package contains unsupported files.".into());
        }
        let Some(relative) = entry.enclosed_name() else {
            return Err("That extension package contains an unsafe path.".into());
        };
        let target = folder.join(relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|_| "The extension could not be stored.".to_owned())?;
        }
        let mut file = std::fs::File::create(&target)
            .map_err(|_| "The extension could not be stored.".to_owned())?;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = entry.read(&mut buffer)
                .map_err(|_| "That extension package could not be read.".to_owned())?;
            if read == 0 {
                break;
            }
            total = total.saturating_add(read as u64);
            if total > MAX_BYTES {
                return Err("That extension package expands beyond the size limit.".into());
            }
            file.write_all(&buffer[..read])
                .map_err(|_| "The extension could not be stored.".to_owned())?;
        }
    }
    if !folder.join("manifest.json").is_file() {
        return Err("That package is not a Chrome extension.".into());
    }
    Ok(())
}

#[cfg(windows)]
fn store_installs_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    let root = store_root(app)?;
    std::fs::create_dir_all(&root)
        .map_err(|_| "The extension could not be stored.".to_owned())?;
    Ok(root.join("installs.txt"))
}

/// One `loaded_id<TAB>folder` line per installed store extension.
#[cfg(windows)]
fn read_store_installs(app: &AppHandle) -> Vec<StoreInstall> {
    let Ok(path) = store_installs_path(app) else { return Vec::new(); };
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new(); };
    text.lines()
        .filter_map(|line| {
            let (loaded_id, folder) = line.split_once('\t')?;
            let (loaded_id, folder) = (loaded_id.trim(), folder.trim());
            (!loaded_id.is_empty() && !folder.is_empty())
                .then(|| StoreInstall { loaded_id: loaded_id.to_owned(), folder: folder.to_owned() })
        })
        .collect()
}

#[cfg(windows)]
fn write_store_installs(app: &AppHandle, installs: &[StoreInstall]) -> Result<(), String> {
    let path = store_installs_path(app)?;
    let mut text = String::new();
    for install in installs {
        text.push_str(&install.loaded_id);
        text.push('\t');
        text.push_str(&install.folder);
        text.push('\n');
    }
    std::fs::write(path, text)
        .map_err(|_| "The extension list could not be saved.".to_owned())
}

/// Reads the display name from an unpacked manifest, resolving `__MSG_` entries the
/// same way Chrome does. Used to find a previously loaded copy that predates mapping.
#[cfg(windows)]
fn manifest_name(folder: &std::path::Path) -> Option<String> {
    let manifest = read_manifest(folder)?;
    manifest_field(folder, &manifest, "name")
}

#[cfg(windows)]
fn read_manifest(folder: &std::path::Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(folder.join("manifest.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// A manifest string field with `__MSG_` locale entries resolved the way Chrome does.
#[cfg(windows)]
fn manifest_field(folder: &std::path::Path, manifest: &serde_json::Value, field: &str) -> Option<String> {
    let value = manifest.get(field)?.as_str()?;
    let key = value.strip_prefix("__MSG_").and_then(|rest| rest.strip_suffix("__"));
    let Some(key) = key else { return Some(value.to_owned()); };
    let locale = manifest.get("default_locale").and_then(|value| value.as_str()).unwrap_or("en");
    let messages = std::fs::read_to_string(folder.join("_locales").join(locale).join("messages.json")).ok()?;
    let messages: serde_json::Value = serde_json::from_str(&messages).ok()?;
    let message = messages.get(key)?.get("message")?.as_str()?;
    Some(message.to_owned())
}

/// Per-extension folder and embedded-manifest description from the profile's Secure
/// Preferences. WebView2 records every loaded extension's folder there (store,
/// unpacked, and component paths alike); built-in folders live inside the Edge
/// install and may not be readable, so their manifest description is taken from
/// the copy embedded in the preferences instead.
#[cfg(windows)]
#[derive(Clone, Default)]
struct ProfileDetail {
    folder: Option<std::path::PathBuf>,
    description: String,
    popup: Option<String>,
    options_page: Option<String>,
}

#[cfg(windows)]
fn embedded_pages(manifest: &serde_json::Value) -> (Option<String>, Option<String>) {
    (manifest_popup(manifest), manifest_options_page(manifest))
}

#[cfg(windows)]
fn profile_extension_details(
    app: &AppHandle,
) -> std::collections::HashMap<String, ProfileDetail> {
    let details = std::collections::HashMap::new();
    let Ok(root) = app.path().app_local_data_dir() else { return details; };
    let prefs = root.join("browsing-profile").join("EBWebView").join("Default").join("Secure Preferences");
    let Ok(text) = std::fs::read_to_string(prefs) else { return details; };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else { return details; };
    parse_profile_details(&value)
}

#[cfg(windows)]
fn parse_profile_details(value: &serde_json::Value) -> std::collections::HashMap<String, ProfileDetail> {
    let mut details = std::collections::HashMap::new();
    let Some(settings) = value.get("extensions").and_then(|ext| ext.get("settings")).and_then(|s| s.as_object()) else {
        return details;
    };
    for (id, entry) in settings {
        let folder = entry.get("path").and_then(|path| path.as_str())
            .map(|path| std::path::PathBuf::from(path));
        let embedded = entry.get("manifest");
        let description = embedded.and_then(|m| m.get("description"))
            .and_then(|d| d.as_str()).unwrap_or_default().to_owned();
        let (popup, options_page) = embedded.map(embedded_pages).unwrap_or_default();
        details.insert(id.clone(), ProfileDetail { folder, description, popup, options_page });
    }
    details
}

/// Picks the icon closest to 32px: exact, then the smallest larger, then the largest.
#[cfg(windows)]
fn choose_icon<'a>(candidates: &[(i64, &'a str)]) -> Option<&'a str> {
    if let Some((_, path)) = candidates.iter().find(|(size, _)| *size == 32) {
        return Some(path);
    }
    candidates.iter().filter(|(size, _)| *size > 32).min_by_key(|(size, _)| *size)
        .or_else(|| candidates.iter().max_by_key(|(size, _)| *size))
        .map(|(_, path)| *path)
}

/// Reads the manifest icon nearest 32px as a data URI. Missing or unsafe entries
/// (absolute paths, `..` escapes) simply leave the caller with no icon.
#[cfg(windows)]
fn manifest_icon(folder: &std::path::Path, manifest: &serde_json::Value) -> Option<String> {
    use base64::Engine;
    const MAX_ICON_BYTES: u64 = 1024 * 1024;
    fn collect<'a>(map: &'a serde_json::Map<String, serde_json::Value>, candidates: &mut Vec<(i64, &'a str)>) {
        for (size, path) in map {
            if let Some(path) = path.as_str() {
                candidates.push((size.parse().unwrap_or(0), path));
            }
        }
    }
    let mut candidates: Vec<(i64, &str)> = Vec::new();
    if let Some(icons) = manifest.get("icons").and_then(|v| v.as_object()) {
        collect(icons, &mut candidates);
    }
    if candidates.is_empty() {
        if let Some(action_icon) = manifest.get("action").and_then(|a| a.get("default_icon")) {
            if let Some(icons) = action_icon.as_object() {
                collect(icons, &mut candidates);
            } else if let Some(path) = action_icon.as_str() {
                candidates.push((0, path));
            }
        }
        if let Some(browser_icon) = manifest.get("browser_action").and_then(|a| a.get("default_icon")) {
            if let Some(icons) = browser_icon.as_object() {
                collect(icons, &mut candidates);
            } else if let Some(path) = browser_icon.as_str() {
                candidates.push((0, path));
            }
        }
    }
    let relative = choose_icon(&candidates)?;
    let path = std::path::Path::new(relative);
    if path.is_absolute() {
        return None;
    }
    let target = folder.join(path);
    let (root, target) = (std::fs::canonicalize(folder).ok()?, std::fs::canonicalize(&target).ok()?);
    if !target.starts_with(&root) || std::fs::metadata(&target).map(|m| m.len()).ok()? > MAX_ICON_BYTES {
        return None;
    }
    let mime = match target.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        _ => return None,
    };
    let bytes = std::fs::read(&target).ok()?;
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// Fills in each extension's manifest description and icon. Folders come from the
/// profile preferences, falling back to Drift's own store-install mapping; any
/// extension whose manifest can't be read keeps an empty description and no icon.
#[cfg(windows)]
fn enrich_extension_details(app: &AppHandle, extensions: &mut [ExtensionInfo]) {
    let profile = profile_extension_details(app);
    let store: std::collections::HashMap<String, String> = read_store_installs(app)
        .into_iter().map(|install| (install.loaded_id, install.folder)).collect();
    for extension in extensions {
        let detail = profile.get(&extension.id).cloned().unwrap_or_default();
        let embedded = detail.description.clone();
        extension.popup = detail.popup.clone();
        extension.options_page = detail.options_page.clone();
        let folder = detail.folder.clone()
            .or_else(|| store.get(&extension.id).map(std::path::PathBuf::from));
        let Some(folder) = folder else {
            extension.description = embedded;
            continue;
        };
        let Some(manifest) = read_manifest(&folder) else {
            extension.description = embedded;
            continue;
        };
        extension.description = manifest_field(&folder, &manifest, "description").unwrap_or(embedded);
        extension.icon = manifest_icon(&folder, &manifest);
        extension.popup = manifest_popup(&manifest).or(extension.popup.take());
        extension.options_page = manifest_options_page(&manifest).or(extension.options_page.take());
    }
}

/// Resolves an extension's popup/options page from its manifest, preferring the
/// folder on disk and falling back to the copy embedded in the profile.
#[cfg(windows)]
fn extension_pages(app: &AppHandle, id: &str) -> (Option<String>, Option<String>) {
    let detail = profile_extension_details(app).get(id).cloned().unwrap_or_default();
    let folder = detail.folder.clone().or_else(|| {
        read_store_installs(app).into_iter()
            .find(|install| install.loaded_id == id)
            .map(|install| std::path::PathBuf::from(install.folder))
    });
    if let Some(folder) = folder {
        if let Some(manifest) = read_manifest(&folder) {
            return (
                manifest_popup(&manifest).or(detail.popup),
                manifest_options_page(&manifest).or(detail.options_page),
            );
        }
    }
    (detail.popup, detail.options_page)
}

/// Downloads, unpacks, and loads a store package. A reinstall replaces the previous
/// copy and its WebView2 entry, so the extension list never grows duplicates.
#[cfg(windows)]
async fn install_store_package(app: &AppHandle, id: &str) -> Result<ExtensionInfo, String> {
    let folder = store_root(app)?.join(id);
    let mut installs = read_store_installs(app);
    let mut prior = installs.iter()
        .find(|install| std::path::Path::new(&install.folder) == folder.as_path())
        .map(|install| install.loaded_id.clone());
    // A copy installed before the mapping existed is found by its display name.
    if prior.is_none() && folder.is_dir() {
        if let Some(name) = manifest_name(&folder) {
            if let Ok(list) = list_impl(app).await {
                prior = list.into_iter().find(|extension| extension.name == name).map(|extension| extension.id);
            }
        }
    }
    if let Some(prior) = prior {
        let _ = remove_impl(app, prior).await;
    }
    notify_store_pages(app, id, "downloading");
    let package = download_crx(id).await?;
    let app_blocking = app.clone();
    let id_owned = id.to_owned();
    let folder = tauri::async_runtime::spawn_blocking(move || unpack_crx(&app_blocking, &id_owned, &package))
        .await
        .map_err(|_| "The extension could not be stored.".to_owned())??;
    notify_store_pages(app, id, "adding");
    let info = match add_or_confirm(app, &folder).await {
        Ok(info) => info,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&folder);
            return Err(error);
        }
    };
    installs.retain(|install| std::path::Path::new(&install.folder) != folder.as_path());
    installs.push(StoreInstall { loaded_id: info.id.clone(), folder: folder.to_string_lossy().into_owned() });
    let _ = write_store_installs(app, &installs);
    Ok(info)
}

#[cfg(windows)]
fn bundled_crx_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(resources) = app.path().resource_dir() {
        candidates.push(resources.join("extensions").join("ublock-origin-lite.crx"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("extensions").join("ublock-origin-lite.crx"));
        }
    }
    candidates.push(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("extensions").join("ublock-origin-lite.crx"));
    candidates.into_iter().find(|path| path.is_file())
}

/// Installs the bundled uBlock Origin Lite package into the browsing profile
/// unless a copy is already loaded there (store installs keep the same ID).
#[cfg(windows)]
pub(crate) async fn install_bundled(app: &AppHandle) -> Result<(), String> {
    if let Ok(list) = list_impl(app).await {
        if list.iter().any(|extension| extension.id == BUNDLED_UBLOCK_LITE_ID || extension.name == "uBlock Origin Lite") {
            return Ok(());
        }
    }
    let path = bundled_crx_path(app).ok_or("The bundled extension package is missing.")?;
    let package = std::fs::read(&path).map_err(|_| "The bundled extension package could not be read.".to_owned())?;
    let folder = unpack_crx(app, BUNDLED_UBLOCK_LITE_ID, &package)?;
    let info = add_or_confirm(app, &folder).await?;
    let mut installs = read_store_installs(app);
    installs.retain(|install| std::path::Path::new(&install.folder) != folder.as_path());
    installs.push(StoreInstall { loaded_id: info.id.clone(), folder: folder.to_string_lossy().into_owned() });
    let _ = write_store_installs(app, &installs);
    Ok(())
}

/// Drops a removed store extension's mapping and its unpacked folder.
#[cfg(windows)]
fn forget_store_install(app: &AppHandle, loaded_id: &str) {
    let mut installs = read_store_installs(app);
    let mut removed = Vec::new();
    installs.retain(|install| {
        if install.loaded_id == loaded_id {
            removed.push(install.folder.clone());
            false
        } else {
            true
        }
    });
    let _ = write_store_installs(app, &installs);
    for folder in removed {
        let path = std::path::Path::new(&folder);
        if let (Ok(root), Ok(target)) = (store_root(app), std::fs::canonicalize(path)) {
            if target.starts_with(&root) {
                let _ = std::fs::remove_dir_all(&target);
            }
        }
    }
}

/// A hidden child page that shares the browsing profile. Its only job is to expose
/// the profile-level extension APIs, including when no tabs are open.
#[cfg(windows)]
fn host(app: &AppHandle) -> Result<Webview, String> {
    use tauri::{LogicalPosition, LogicalSize, Position, Size};
    let gate = app.state::<ExtensionHost>();
    let _guard = gate.0.lock().map_err(|_| "Extensions are unavailable.".to_owned())?;
    if let Some(host) = app.get_webview(HOST_LABEL) {
        return Ok(host);
    }
    let data = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("browsing-profile");
    let window = app.get_window("main").ok_or_else(|| "Drift's window was closed.".to_owned())?;
    let blank = url::Url::parse("about:blank").map_err(|e| e.to_string())?;
    let builder = tauri::webview::WebviewBuilder::new(HOST_LABEL, tauri::WebviewUrl::External(blank))
        .data_directory(data)
        .browser_extensions_enabled(true)
        .disable_drag_drop_handler()
        .on_navigation(|url| matches!(url.scheme(), "about" | "http" | "https"));
    let host = window.add_child(
        builder,
        Position::Logical(LogicalPosition::new(0.0, 0.0)),
        Size::Logical(LogicalSize::new(1.0, 1.0)),
    ).map_err(|e| e.to_string())?;
    let _ = host.hide();
    Ok(host)
}

#[cfg(windows)]
pub(crate) async fn with_profile<T: Send + 'static>(
    app: &AppHandle,
    operation: impl FnOnce(
        &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Profile7,
        std::sync::mpsc::Sender<Result<T, String>>,
    ) + Send + 'static,
) -> Result<T, String> {
    with_profile_timeout(app, std::time::Duration::from_secs(8), operation).await
}

#[cfg(windows)]
pub(crate) async fn with_profile_timeout<T: Send + 'static>(
    app: &AppHandle,
    timeout: std::time::Duration,
    operation: impl FnOnce(
        &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Profile7,
        std::sync::mpsc::Sender<Result<T, String>>,
    ) + Send + 'static,
) -> Result<T, String> {
    use std::sync::mpsc;
    use std::time::Duration;
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Profile7, ICoreWebView2_13};
    use windows_core::Interface;

    let host = host(app)?;
    let (tx, rx) = mpsc::channel();
    let callback_tx = tx.clone();
    host.with_webview(move |platform| unsafe {
        let profile = platform.controller().CoreWebView2()
            .and_then(|core| core.cast::<ICoreWebView2_13>())
            .and_then(|core| core.Profile())
            .and_then(|profile| profile.cast::<ICoreWebView2Profile7>());
        match profile {
            Ok(profile) => operation(&profile, callback_tx),
            Err(_) => { let _ = callback_tx.send(Err("Extensions are unavailable in this WebView2 runtime.".into())); }
        }
    }).map_err(|_| "The extension profile is unavailable.".to_owned())?;
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(timeout))
        .await
        .map_err(|_| "The extension request did not finish.".to_owned())?
        .map_err(|_| "The extension request did not finish.".to_owned())?
}

#[cfg(windows)]
async fn choose_folder(app: &AppHandle) -> Result<Option<std::path::PathBuf>, String> {
    use std::sync::mpsc;
    use std::time::Duration;
    use tauri_plugin_dialog::DialogExt;

    let (tx, rx) = mpsc::channel();
    let mut dialog = app.dialog().file().set_title("Choose an unpacked extension folder");
    if let Some(window) = app.get_window("main") {
        dialog = dialog.set_parent(&window);
    }
    dialog.pick_folder(move |selection| { let _ = tx.send(selection); });
    let selection = tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(300)))
        .await
        .map_err(|_| "The folder picker did not finish.".to_owned())?
        .map_err(|_| "The folder picker did not finish.".to_owned())?;
    Ok(selection.and_then(|file| file.into_path().ok()))
}

#[cfg(windows)]
async fn list_impl(app: &AppHandle) -> Result<Vec<ExtensionInfo>, String> {
    use webview2_com::ProfileGetBrowserExtensionsCompletedHandler;

    let mut extensions = with_profile(app, |profile, tx| {
        let callback_tx = tx.clone();
        unsafe {
            let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |error, list| {
                let result = (|| {
                    error.map_err(|_| "Could not read loaded extensions.".to_owned())?;
                    let list = list.ok_or_else(|| "Could not read loaded extensions.".to_owned())?;
                    read_list(&list)
                })();
                let _ = callback_tx.send(result);
                Ok(())
            }));
            if profile.GetBrowserExtensions(&handler).is_err() {
                let _ = tx.send(Err("Could not read loaded extensions.".to_owned()));
            }
        }
    }).await?;
    enrich_extension_details(app, &mut extensions);
    Ok(extensions)
}

#[cfg(windows)]
unsafe fn read_list(
    list: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2BrowserExtensionList,
) -> Result<Vec<ExtensionInfo>, String> {
    let mut count = 0;
    list.Count(&mut count).map_err(|_| "Could not read loaded extensions.".to_owned())?;
    let mut items = Vec::with_capacity(count as usize);
    for index in 0..count {
        let extension: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2BrowserExtension =
            list.GetValueAtIndex(index).map_err(|_| "An extension could not be read.".to_owned())?;
        items.push(extension_info(&extension)?);
    }
    Ok(items)
}

#[cfg(windows)]
unsafe fn extension_info(
    extension: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2BrowserExtension,
) -> Result<ExtensionInfo, String> {
    let mut id = Default::default();
    extension.Id(&mut id).map_err(|_| "An extension could not be read.".to_owned())?;
    let id = webview2_com::take_pwstr(id);
    let mut name = Default::default();
    extension.Name(&mut name).map_err(|_| "An extension could not be read.".to_owned())?;
    let name = webview2_com::take_pwstr(name);
    let mut enabled = Default::default();
    extension.IsEnabled(&mut enabled).map_err(|_| "An extension could not be read.".to_owned())?;
    let built_in = is_builtin_id(&id);
    Ok(ExtensionInfo {
        id,
        name,
        enabled: enabled.as_bool(),
        description: String::new(),
        icon: None,
        built_in,
        popup: None,
        options_page: None,
    })
}

#[cfg(windows)]
async fn add_impl(app: &AppHandle, folder: &std::path::Path) -> Result<ExtensionInfo, String> {
    use webview2_com::ProfileAddBrowserExtensionCompletedHandler;
    use windows_core::HSTRING;

    let folder = valid_folder(folder)?;
    // First loads of large extensions can take well over the usual 8s.
    with_profile_timeout(app, std::time::Duration::from_secs(45), move |profile, tx| {
        let callback_tx = tx.clone();
        let path = HSTRING::from(folder.as_path());
        unsafe {
            let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |error, extension| {
                let result = (|| {
                    error.map_err(|error| format!("The extension could not be loaded ({error})."))?;
                    let extension = extension.ok_or_else(|| "The extension could not be loaded.".to_owned())?;
                    extension_info(&extension)
                })();
                let _ = callback_tx.send(result);
                Ok(())
            }));
            if let Err(error) = profile.AddBrowserExtension(&path, &handler) {
                let _ = tx.send(Err(format!("The extension could not be loaded ({error}).")));
            }
        }
    }).await
}

#[cfg(windows)]
unsafe fn find_extension(
    list: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2BrowserExtensionList,
    id: &str,
) -> Result<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2BrowserExtension, String> {
    let mut count = 0;
    list.Count(&mut count).map_err(|_| "Could not read loaded extensions.".to_owned())?;
    for index in 0..count {
        let extension = list.GetValueAtIndex(index)
            .map_err(|_| "An extension could not be read.".to_owned())?;
        let mut raw = Default::default();
        extension.Id(&mut raw).map_err(|_| "An extension could not be read.".to_owned())?;
        if webview2_com::take_pwstr(raw) == id {
            return Ok(extension);
        }
    }
    Err("That extension is no longer loaded.".into())
}

#[cfg(windows)]
async fn remove_impl(app: &AppHandle, id: String) -> Result<(), String> {
    use webview2_com::{BrowserExtensionRemoveCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler};

    with_profile(app, move |profile, tx| {
        let list_tx = tx.clone();
        unsafe {
            let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |error, list| {
                let result = (|| {
                    error.map_err(|_| "Could not read loaded extensions.".to_owned())?;
                    let list = list.ok_or_else(|| "Could not read loaded extensions.".to_owned())?;
                    let extension = find_extension(&list, &id)?;
                    let remove_tx = list_tx.clone();
                    let handler = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |error| {
                        let _ = remove_tx.send(error.map_err(|_| "The extension could not be removed. Restart Drift and try again.".to_owned()));
                        Ok(())
                    }));
                    extension.Remove(&handler)
                        .map_err(|_| "The extension could not be removed.".to_owned())
                })();
                if result.is_err() {
                    let _ = list_tx.send(result);
                }
                Ok(())
            }));
            if profile.GetBrowserExtensions(&handler).is_err() {
                let _ = tx.send(Err("Could not read loaded extensions.".to_owned()));
            }
        }
    }).await
}

#[cfg(windows)]
async fn set_enabled_impl(app: &AppHandle, id: String, enabled: bool) -> Result<(), String> {
    use webview2_com::{BrowserExtensionEnableCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler};

    with_profile(app, move |profile, tx| {
        let list_tx = tx.clone();
        unsafe {
            let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |error, list| {
                let result = (|| {
                    error.map_err(|_| "Could not read loaded extensions.".to_owned())?;
                    let list = list.ok_or_else(|| "Could not read loaded extensions.".to_owned())?;
                    let extension = find_extension(&list, &id)?;
                    let enable_tx = list_tx.clone();
                    let handler = BrowserExtensionEnableCompletedHandler::create(Box::new(move |error| {
                        let _ = enable_tx.send(error.map_err(|_| "The extension state could not be changed.".to_owned()));
                        Ok(())
                    }));
                    extension.Enable(enabled, &handler)
                        .map_err(|_| "The extension state could not be changed.".to_owned())
                })();
                if result.is_err() {
                    let _ = list_tx.send(result);
                }
                Ok(())
            }));
            if profile.GetBrowserExtensions(&handler).is_err() {
                let _ = tx.send(Err("Could not read loaded extensions.".to_owned()));
            }
        }
    }).await
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn ids_are_bounded_and_printable() {
        assert!(validate_id("abcdefghijklmnop").is_ok());
        assert!(validate_id("").is_err());
        assert!(validate_id(&"a".repeat(513)).is_err());
        assert!(validate_id("bad\nid").is_err());
    }

    #[test]
    fn store_ids_accept_links_and_bare_ids() {
        let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
        assert_eq!(store_id(id).unwrap(), id);
        assert_eq!(store_id(&format!("https://chromewebstore.google.com/detail/ublock-origin-lite/{id}?hl=en")).unwrap(), id);
        assert!(store_id("https://example.com/detail/x/ddkjiahejlhfcafbddmgiahcphecmpfh").is_err());
        assert!(store_id("not-an-id").is_err());
    }

    #[test]
    fn store_bridge_targets_only_extension_ids() {
        let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
        assert_eq!(store_install_target(&url::Url::parse(&format!("drift-ext:{id}")).unwrap()).as_deref(), Some(id));
        assert!(store_install_target(&url::Url::parse("drift-ext:nope").unwrap()).is_none());
        assert!(store_install_target(&url::Url::parse("https://chromewebstore.google.com/").unwrap()).is_none());
    }

    #[test]
    fn manifest_names_resolve_localized_messages() {
        let dir = std::env::temp_dir().join(format!("drift-manifest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("_locales").join("en")).unwrap();
        std::fs::write(dir.join("manifest.json"), r#"{"name":"__MSG_extName__","default_locale":"en"}"#).unwrap();
        std::fs::write(dir.join("_locales/en/messages.json"), r#"{"extName":{"message":"uBlock Origin Lite"}}"#).unwrap();
        assert_eq!(manifest_name(&dir).as_deref(), Some("uBlock Origin Lite"));
        std::fs::write(dir.join("manifest.json"), r#"{"name":"Plain Name"}"#).unwrap();
        assert_eq!(manifest_name(&dir).as_deref(), Some("Plain Name"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn builtins_are_the_component_extensions() {
        assert!(is_builtin_id("dgiklkfkllikcanfonkcabmbdfmgleag"));
        assert!(is_builtin_id("mhjfbmdgcfjbbpaeojofohoefgiehjai"));
        assert!(is_builtin_id("ddkjiahejlhfcafbddmgiahcphecmpfh"));
    }

    #[test]
    fn icons_prefer_32_then_closest_available() {
        assert_eq!(choose_icon(&[(16, "a"), (32, "b"), (128, "c")]), Some("b"));
        assert_eq!(choose_icon(&[(16, "a"), (48, "c"), (128, "d")]), Some("c"));
        assert_eq!(choose_icon(&[(16, "a"), (19, "b")]), Some("b"));
        assert_eq!(choose_icon(&[]), None);
    }

    #[test]
    fn manifest_descriptions_resolve_localized_messages() {
        let dir = std::env::temp_dir().join(format!("drift-manifest-desc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("_locales").join("en")).unwrap();
        std::fs::write(dir.join("manifest.json"), r#"{"name":"X","description":"__MSG_desc__","default_locale":"en"}"#).unwrap();
        std::fs::write(dir.join("_locales").join("en").join("messages.json"), r#"{"desc":{"message":"Blocks trackers."}}"#).unwrap();
        let manifest = read_manifest(&dir).unwrap();
        assert_eq!(manifest_field(&dir, &manifest, "description").as_deref(), Some("Blocks trackers."));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn profile_details_carry_paths_and_embedded_descriptions() {
        let value: serde_json::Value = serde_json::from_str(r#"{"extensions":{"settings":{
            "dgiklkfkllikcanfonkcabmbdfmgleag":{"path":"C:\\Edge\\edge_clipboard","manifest":{"description":"Clipboard access."}},
            "odaboepfgfhfabbkgoiadihlhonipnlh":{"path":"\\\\?\\C:\\Drift\\ext"}
        }}}"#).unwrap();
        let details = parse_profile_details(&value);
        let detail = &details["dgiklkfkllikcanfonkcabmbdfmgleag"];
        assert_eq!(detail.folder.as_deref(), Some(std::path::Path::new("C:\\Edge\\edge_clipboard")));
        assert_eq!(detail.description, "Clipboard access.");
        assert_eq!(details["odaboepfgfhfabbkgoiadihlhonipnlh"].description, "");
        assert!(parse_profile_details(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn manifest_pages_prefer_mv3_then_mv2() {
        let mv3: serde_json::Value = serde_json::from_str(r#"{"action":{"default_popup":"pop.html"},"options_ui":{"page":"opts.html"}}"#).unwrap();
        assert_eq!(manifest_popup(&mv3).as_deref(), Some("pop.html"));
        assert_eq!(manifest_options_page(&mv3).as_deref(), Some("opts.html"));
        let mv2: serde_json::Value = serde_json::from_str(r#"{"browser_action":{"default_popup":"old.html"},"options_page":"old-opts.html"}"#).unwrap();
        assert_eq!(manifest_popup(&mv2).as_deref(), Some("old.html"));
        assert_eq!(manifest_options_page(&mv2).as_deref(), Some("old-opts.html"));
        let both: serde_json::Value = serde_json::from_str(r#"{"action":{"default_popup":"new.html"},"browser_action":{"default_popup":"old.html"},"options_ui":{"page":"new-opts.html"},"options_page":"old-opts.html"}"#).unwrap();
        assert_eq!(manifest_popup(&both).as_deref(), Some("new.html"));
        assert_eq!(manifest_options_page(&both).as_deref(), Some("new-opts.html"));
        assert_eq!(manifest_popup(&serde_json::json!({})), None);
    }

    #[test]
    fn page_paths_reject_escapes_schemes_and_queries() {
        assert_eq!(sanitize_page_path("popup.html").as_deref(), Some("popup.html"));
        assert_eq!(sanitize_page_path("./pages/popup.html").as_deref(), Some("pages/popup.html"));
        assert_eq!(sanitize_page_path("../secret.html"), None);
        assert_eq!(sanitize_page_path("pages/../../secret.html"), None);
        assert_eq!(sanitize_page_path("/popup.html"), None);
        assert_eq!(sanitize_page_path("https://example.com/popup.html"), None);
        assert_eq!(sanitize_page_path("pages\\popup.html"), None);
        assert_eq!(sanitize_page_path("popup.html?x=1"), None);
        assert_eq!(sanitize_page_path(""), None);
    }

    #[test]
    fn extension_page_urls_encode_each_segment() {
        let url = extension_page_url("abcdefghijklmnopabcdefghijklmnop", "pages/my popup.html").unwrap();
        assert_eq!(url.scheme(), "chrome-extension");
        assert_eq!(url.host_str(), Some("abcdefghijklmnopabcdefghijklmnop"));
        assert_eq!(url.path(), "/pages/my%20popup.html");
        assert!(extension_page_url("bad id!", "popup.html").is_none());
    }

    #[test]
    fn extension_page_rects_stay_inside_small_windows() {
        let (x, y, w, h) = extension_page_rect("popup", 300.0, 300.0, 360.0, 500.0);
        assert!(x >= 8.0 && y >= 8.0 && x + w <= 292.0 + 8.0 && w <= 284.0);
        let (x, _, w, _) = extension_page_rect("options", 1160.0, 760.0, 820.0, 600.0);
        assert_eq!(w, 820.0);
        assert!((x - 170.0).abs() < 0.001, "options page centered, got {x}");
        assert!(extension_page_label("popup").is_some());
        assert!(extension_page_label("bogus").is_none());
    }

    #[test]
    fn embedded_manifest_pages_feed_profile_details() {
        let value: serde_json::Value = serde_json::from_str(r#"{"extensions":{"settings":{
            "abcdefghijklmnopabcdefghijklmnop":{"manifest":{"action":{"default_popup":"popup.html"},"options_page":"options.html"}}
        }}}"#).unwrap();
        let details = parse_profile_details(&value);
        let detail = &details["abcdefghijklmnopabcdefghijklmnop"];
        assert_eq!(detail.popup.as_deref(), Some("popup.html"));
        assert_eq!(detail.options_page.as_deref(), Some("options.html"));
    }

    #[test]
    fn crx3_header_wraps_the_zip_payload() {
        let payload = b"PK\x03\x04some zip bytes here";
        let mut package = b"Cr24".to_vec();
        package.extend_from_slice(&3u32.to_le_bytes());
        package.extend_from_slice(&6u32.to_le_bytes());
        package.extend_from_slice(b"header");
        package.extend_from_slice(payload);
        assert_eq!(crx_payload(&package).unwrap(), payload);
        assert!(crx_payload(b"not a crx package at all").is_err());
    }
}
