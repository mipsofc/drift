pub const VOLUME_INIT: &str = include_str!("volume_boost_web.js");
pub const CONTEXT_MENU_INIT: &str = include_str!("page_context_menu_web.js");

/// Turns off WebView2's native context menu; Drift draws its own styled
/// menu instead (injected script for pages, App chrome for Drift's UI).
pub fn disable_default_context_menus(page: &tauri::Webview) {
    #[cfg(windows)]
    {
        use windows_core::Interface;
        let _ = page.with_webview(|platform| unsafe {
            let _ = platform.controller().CoreWebView2()
                .and_then(|core| core.Settings())
                .map(|settings| {
                    let _ = settings.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings>()
                        .map(|s| s.SetAreDefaultContextMenusEnabled(false));
                    // Never let Edge offer its own password save prompt.
                    let _ = settings.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings4>()
                        .map(|s| s.SetIsPasswordAutosaveEnabled(false));
                });
        }).map_err(|_| ());
    }
    #[cfg(not(windows))]
    {
        let _ = page;
    }
}

#[cfg(windows)]
pub async fn print(page: tauri::Webview) -> Result<(), String> {
    page.eval("window.print()").map_err(|_| "The page is no longer available.".to_owned())
}

#[cfg(not(windows))]
pub async fn print(_page: tauri::Webview) -> Result<(), String> {
    Err("Printing is unavailable on this platform.".into())
}

/// Per-tab volume percentages (0-600), keyed by tab webview label. Kept in
/// Rust so a fresh document can be re-boosted when it finishes loading,
/// whether Drift's chrome re-applies the level or not.
#[derive(Default)]
pub struct TabVolumes(pub std::sync::Mutex<std::collections::HashMap<String, u32>>);

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeStatus {
    pub percent: u32,
    pub active: bool,
    pub routed: u32,
    pub eligible: u32,
    pub blocked: u32,
    pub pending: u32,
    pub media: u32,
    pub cross_origin_frames: u32,
    pub gain: Option<f64>,
    pub ctx_state: Option<String>,
}

impl VolumeStatus {
    fn stored(percent: u32) -> Self {
        VolumeStatus {
            percent,
            active: percent != 100,
            routed: 0,
            eligible: 0,
            blocked: 0,
            pending: 0,
            media: 0,
            cross_origin_frames: 0,
            gain: None,
            ctx_state: None,
        }
    }
}

fn volume_arg(value: &str) -> String {
    // Only ever a validated integer or the literal "status" from Rust.
    value.to_owned()
}

async fn volume_eval(page: &tauri::Webview, argument: &str) -> Option<VolumeStatus> {
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    page.eval_with_callback(
        format!("window.__driftVolumeBoost?.({}) ?? null", volume_arg(argument)),
        move |value| {
            let _ = send.try_send(value);
        },
    )
    .ok()?;
    let json = tauri::async_runtime::spawn_blocking(move || {
        receive.recv_timeout(std::time::Duration::from_secs(2)).ok()
    })
    .await
    .ok()
    .flatten()?;
    serde_json::from_str::<VolumeStatus>(&json).ok()
}

/// Applies a stored level to a freshly loaded page. A no-op at 100% on a
/// fresh document: the injected script leaves the audio untouched then.
#[cfg(windows)]
pub fn reapply_volume(app: &tauri::AppHandle, page: &tauri::Webview) {
    use tauri::Manager;
    let percent = app.state::<TabVolumes>().0.lock().ok()
        .and_then(|volumes| volumes.get(page.label()).copied());
    if let Some(percent) = percent {
        let _ = page.eval(format!("window.__driftVolumeBoost?.({percent})"));
    }
}

#[tauri::command]
pub async fn page_set_volume(
    caller: tauri::Webview,
    app: tauri::AppHandle,
    tab_id: u32,
    volume: u32,
) -> Result<VolumeStatus, String> {
    use tauri::Manager;
    crate::caller_ok(&caller)?;
    if volume > 600 {
        return Err("Volume must be between 0% and 600%.".into());
    }
    let label = super::tab_label(tab_id);
    {
        use tauri::Manager;
        let volumes = app.state::<TabVolumes>();
        let mut volumes = volumes.0.lock().map_err(|_| "Could not save this tab's volume.")?;
        volumes.insert(label.clone(), volume);
    }
    if let Some(page) = app.get_webview(&label) {
        if let Some(status) = volume_eval(&page, &volume.to_string()).await {
            return Ok(status);
        }
    }
    Ok(VolumeStatus::stored(volume))
}

#[tauri::command]
pub async fn page_volume_state(
    caller: tauri::Webview,
    app: tauri::AppHandle,
    tab_id: u32,
) -> Result<VolumeStatus, String> {
    crate::caller_ok(&caller)?;
    use tauri::Manager;
    let label = super::tab_label(tab_id);
    let percent = app.state::<TabVolumes>().0.lock().ok()
        .and_then(|volumes| volumes.get(&label).copied())
        .unwrap_or(100);
    if let Some(page) = app.get_webview(&label) {
        if let Some(status) = volume_eval(&page, "\"status\"").await {
            return Ok(status);
        }
    }
    Ok(VolumeStatus::stored(percent))
}

#[cfg(windows)]
pub fn watch_find_counts(page: &tauri::Webview, tab_id: u32) {
    use tauri::Manager;
    use webview2_com::{FindActiveMatchIndexChangedEventHandler, FindMatchCountChangedEventHandler};
    use windows_core::Interface;
    let app = page.app_handle().clone();
    let _ = page.with_webview(move |platform| unsafe {
        let Ok(core) = platform.controller().CoreWebView2() else { return; };
        let Ok(find) = core.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_28>().and_then(|c| c.Find()) else { return; };
        let notify = {
            let app = app.clone();
            move |sender: Option<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Find>| {
                let Some(sender) = sender else { return; };
                let (mut current, mut total) = (0i32, 0i32);
                let _ = sender.ActiveMatchIndex(&mut current);
                let _ = sender.MatchCount(&mut total);
                if let Some(chrome) = app.get_webview("main") {
                    let payload = serde_json::json!({
                        "tabId": tab_id,
                        "current": if total > 0 { current + 1 } else { 0 },
                        "total": total.max(0),
                    }).to_string();
                    let _ = chrome.eval(format!("window.dispatchEvent(new CustomEvent('drift-page-find',{{detail:{payload}}}))"));
                }
            }
        };
        let notify_count = {
            let notify = notify.clone();
            FindMatchCountChangedEventHandler::create(Box::new(move |sender, _| { notify(sender); Ok(()) }))
        };
        let _ = find.add_MatchCountChanged(&notify_count, &mut 0);
        let notify_index = FindActiveMatchIndexChangedEventHandler::create(Box::new(move |sender, _| { notify(sender); Ok(()) }));
        let _ = find.add_ActiveMatchIndexChanged(&notify_index, &mut 0);
    });
}

#[tauri::command]
pub async fn page_find(caller: tauri::Webview, app: tauri::AppHandle, tab_id: u32, text: String, action: String) -> Result<(), String> {
    use tauri::Manager;
    crate::caller_ok(&caller)?;
    if !matches!(action.as_str(), "start" | "next" | "previous" | "stop") {
        return Err("Invalid find action.".into());
    }
    if text.chars().count() > 512 {
        return Err("That find text is too long.".into());
    }
    #[cfg(windows)]
    {
        let page = app.get_webview(&super::tab_label(tab_id))
            .ok_or_else(|| "The page is no longer available.".to_owned())?;
        use std::{sync::mpsc, time::Duration};
        let (tx, rx) = mpsc::channel();
        page.with_webview(move |platform| {
            let result = unsafe {
                use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Environment15, ICoreWebView2_28, ICoreWebView2_2};
                use windows_core::{HSTRING, Interface};
                let work = || -> windows_core::Result<()> {
                    let core = platform.controller().CoreWebView2()?;
                    let find = core.cast::<ICoreWebView2_28>()?.Find()?;
                    match action.as_str() {
                        "stop" => find.Stop(),
                        "next" => find.FindNext(),
                        "previous" => find.FindPrevious(),
                        _ => {
                            if text.trim().is_empty() {
                                return find.Stop();
                            }
                            let environment = core.cast::<ICoreWebView2_2>()?.Environment()?;
                            let options = environment.cast::<ICoreWebView2Environment15>()?.CreateFindOptions()?;
                            options.SetFindTerm(&HSTRING::from(text.as_str()))?;
                            options.SetIsCaseSensitive(false)?;
                            options.SetShouldHighlightAllMatches(true)?;
                            let handler = webview2_com::FindStartCompletedHandler::create(Box::new(move |_| Ok(())));
                            find.Start(&options, &handler)
                        }
                    }
                };
                work()
            }.map_err(|_| "Find is unavailable on this page.".to_owned());
            let _ = tx.send(result);
        }).map_err(|_| "The page is no longer available.".to_owned())?;
        return tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(2)))
            .await
            .map_err(|_| "Find did not finish.".to_owned())?
            .map_err(|_| "Find did not finish.".to_owned())?;
    }
    #[cfg(not(windows))]
    {
        let _ = (app, tab_id, text, action);
        Err("Find in page is available in the Windows app.".into())
    }
}

#[tauri::command]
pub async fn page_is_playing(caller: tauri::Webview, app: tauri::AppHandle, tab_id: u32) -> Result<bool, String> {
    use tauri::Manager;
    crate::caller_ok(&caller)?;
    let Some(page) = app.get_webview(&super::tab_label(tab_id)) else { return Ok(false); };
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let sent = page.eval_with_callback(
        "[...document.querySelectorAll('audio,video')].some(m=>!m.paused&&!m.ended&&!m.muted&&m.volume>0)".to_owned(),
        move |value| { let _ = tx.try_send(value); },
    );
    if sent.is_err() {
        return Ok(false);
    }
    let value = tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(2)).ok())
        .await
        .ok()
        .flatten();
    Ok(matches!(value.as_deref(), Some("true")))
}

#[tauri::command]
pub async fn page_set_zoom(caller: tauri::Webview, app: tauri::AppHandle, tab_id: u32, percent: u32) -> Result<(), String> {
    use tauri::Manager;
    crate::caller_ok(&caller)?;
    if !(25..=500).contains(&percent) {
        return Err("Zoom must be between 25% and 500%.".into());
    }
    let Some(page) = app.get_webview(&super::tab_label(tab_id)) else { return Ok(()); };
    #[cfg(windows)]
    {
        use std::{sync::mpsc, time::Duration};
        let (tx, rx) = mpsc::channel();
        page.with_webview(move |platform| {
            let result = unsafe { platform.controller().SetZoomFactor(f64::from(percent) / 100.0) }
                .map_err(|_| "Could not change page zoom.".to_owned());
            let _ = tx.send(result);
        }).map_err(|_| "The page is no longer available.".to_owned())?;
        return tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(2)))
            .await
            .map_err(|_| "Could not change page zoom.")?
            .map_err(|_| "Could not change page zoom.")?;
    }
    #[cfg(not(windows))]
    {
        let _ = page;
        Err("Page zoom is available on Windows.".into())
    }
}

#[cfg(windows)]
pub fn set_menu_blur(page: &tauri::Webview, enabled: bool) {
    let _ = page.eval(format!("{}({enabled})", include_str!("page_menu_blur.js")));
}

#[cfg(windows)]
pub async fn capture(page: tauri::Webview) -> Result<Vec<u8>, String> {
    use std::{sync::mpsc, time::Duration};
    use webview2_com::{CapturePreviewCompletedHandler, Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG};
    use windows::Win32::{System::Com::{STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET}, UI::Shell::SHCreateMemStream};

    let size = page.size().map_err(|_| "The page is not ready to capture.")?;
    if size.width == 0 || size.height == 0 || u64::from(size.width) * u64::from(size.height) > 18_000_000 {
        return Err("Resize the window to capture this page.".into());
    }
    // Never capture the menu backdrop blur into the snapshot.
    set_menu_blur(&page, false);
    let (tx, rx) = mpsc::channel();
    page.with_webview(move |platform| unsafe {
        let callback_tx = tx.clone();
        let start = || -> windows_core::Result<()> {
            let core = platform.controller().CoreWebView2()?;
            let stream = SHCreateMemStream(None).ok_or_else(|| windows_core::Error::from_hresult(windows_core::HRESULT(0x8007000eu32 as i32)))?;
            let reader = stream.clone();
            let callback = CapturePreviewCompletedHandler::create(Box::new(move |status| {
                let read = || -> Result<Vec<u8>, String> {
                    status.map_err(|_| "Could not capture this page. Try again once it has loaded.")?;
                    let mut info = STATSTG::default();
                    reader.Stat(&mut info, STATFLAG_NONAME).map_err(|_| "Could not read the capture.")?;
                    if info.cbSize == 0 || info.cbSize > 32 * 1024 * 1024 {
                        return Err("The capture was empty or too large.".into());
                    }
                    reader.Seek(0, STREAM_SEEK_SET, None).map_err(|_| "Could not read the capture.")?;
                    let mut bytes = vec![0; info.cbSize as usize];
                    let mut count = 0;
                    reader.Read(bytes.as_mut_ptr().cast(), bytes.len() as u32, Some(&mut count)).ok().map_err(|_| "Could not read the capture.")?;
                    if count as usize != bytes.len() { return Err("The capture was incomplete.".into()); }
                    Ok(bytes)
                };
                let _ = callback_tx.send(read());
                Ok(())
            }));
            core.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &callback)
        };
        if start().is_err() { let _ = tx.send(Err("Could not start the page capture.".into())); }
    }).map_err(|_| "The page is no longer available.")?;
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(6))
        .map_err(|_| "The capture did not finish. Try again.")?)
        .await.map_err(|_| "The capture did not finish.")?
}

#[cfg(windows)]
pub async fn zoom(page: tauri::Webview, change:i8) -> Result<u32,String> {
    use std::{sync::mpsc, time::Duration};
    const LEVELS: [u32; 13] = [50, 67, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400];
    let (tx,rx)=mpsc::channel();
    page.with_webview(move |platform| unsafe {
        let controller=platform.controller();
        let mut factor=1.0;
        let result=controller.ZoomFactor(&mut factor).and_then(|_| {
            let current=(factor*100.0f64).round() as u32;
            let next=match change {
                -1=>LEVELS.iter().rev().copied().find(|n|*n<current).unwrap_or(LEVELS[0]),
                1=>LEVELS.iter().copied().find(|n|*n>current).unwrap_or(LEVELS[LEVELS.len()-1]),
                _=>100
            };
            controller.SetZoomFactor(f64::from(next)/100.0)?;
            Ok(next)
        }).map_err(|_| "Could not change page zoom.".to_owned());
        let _=tx.send(result);
    }).map_err(|_| "The page is no longer available.")?;
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(2))
        .map_err(|_| "Could not change page zoom.")?)
        .await.map_err(|_| "Could not change page zoom.")?
}
pub async fn set_muted(page: tauri::Webview, muted: bool) -> Result<(), String> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        use std::{sync::mpsc, time::Duration};
        let (tx, rx) = mpsc::channel();
        page.with_webview(move |platform| {
            #[cfg(windows)]
            let result = {
                use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
                use windows_core::Interface;
                unsafe {
                    platform.controller().CoreWebView2()
                        .and_then(|core| core.cast::<ICoreWebView2_8>())
                        .and_then(|audio| audio.SetIsMuted(muted))
                }.map_err(|_| "Could not change this tab's audio.")
            };
            #[cfg(target_os = "linux")]
            let result = {
                use webkit2gtk::prelude::WebViewExt;
                platform.inner().set_is_muted(muted);
                Ok(())
            };
            let _ = tx.send(result);
        }).map_err(|_| "The page is no longer available.")?;
        tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(2)))
            .await.map_err(|_| "Could not change this tab's audio.")?
            .map_err(|_| "Could not change this tab's audio.")?
            .map_err(str::to_owned)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (page, muted);
        Err("Tab muting is unavailable on this platform.".into())
    }
}
