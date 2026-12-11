//! External app links (mailto:, spotify:, …) and default-browser registration.
//!
//! Page navigations to non-HTTP schemes are cancelled in native code and —
//! only for user-initiated navigations from a real origin — surfaced to
//! Drift's chrome as a prompt. Dangerous schemes are blocked silently.
//! Remembered "always allow" choices are stored per scheme+origin in the
//! app data dir. Nothing here trusts data claimed by the page: the origin
//! is taken from the page's current URL in native code.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Manager, Webview};

const KNOWN_SAFE_PROTOCOLS: &[&str] = &[
    "mailto", "tel", "sms", "facetime", "spotify", "zoommtg", "zoomus", "zoom",
    "steam", "msteams", "slack", "discord", "tg", "whatsapp", "skype", "webcal",
    "bitcoin", "ethereum", "magnet", "ymsgr", "sgnl", "signal",
];

const DANGEROUS_PROTOCOLS: &[&str] = &[
    "file", "ms-msdt", "search-ms", "javascript", "vbscript", "data", "blob",
    "view-source", "chrome", "chrome-extension", "devtools", "res", "ms-appx",
    "ms-appx-web", "jar", "feed", "hcp", "ms-help", "vnc", "about",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RememberedProtocol {
    pub scheme: String,
    pub origin: String,
}

#[derive(Clone, Debug)]
struct PendingExternal {
    scheme: String,
    url: String,
    origin: String,
}

#[derive(Default)]
struct ExternalInner {
    pending: Option<PendingExternal>,
    prompt_times: HashMap<(String, String), Instant>,
}

#[derive(Default)]
pub struct ExternalProtocols(pub Mutex<ExternalInner>);

#[derive(Serialize, Deserialize)]
struct ProtocolsFile {
    allowed: Vec<RememberedProtocol>,
}

fn protocols_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    let dir = app.path().app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("external-protocols");
    std::fs::create_dir_all(&dir).map_err(|_| "Settings folder could not be created.".to_owned())?;
    Ok(dir.join("protocols.json"))
}

fn load_remembered(app: &AppHandle) -> Vec<RememberedProtocol> {
    let Ok(path) = protocols_path(app) else { return Vec::new(); };
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new(); };
    serde_json::from_str::<ProtocolsFile>(&text)
        .map(|f| f.allowed)
        .unwrap_or_default()
}

fn save_remembered(app: &AppHandle, allowed: &[RememberedProtocol]) -> Result<(), String> {
    let path = protocols_path(app)?;
    let text = serde_json::to_string(&ProtocolsFile { allowed: allowed.to_vec() })
        .map_err(|_| "Choices could not be saved.".to_owned())?;
    std::fs::write(path, text).map_err(|_| "Choices could not be saved.".to_owned())
}

pub(crate) fn origin_of(url: &url::Url) -> String {
    url.origin().ascii_serialization()
}

/// Decides whether a navigation to `target` should be cancelled because it
/// opens another app. Returns true when the WebView2 navigation was
/// cancelled (allowed schemes are handed to Windows instead).
pub(crate) fn handle_navigation(
    app: &AppHandle,
    target: &url::Url,
    page_url: Option<&url::Url>,
    user_initiated: bool,
) -> bool {
    let scheme = target.scheme().to_ascii_lowercase();
    if matches!(scheme.as_str(), "http" | "https" | "about" | "blob" | "data") {
        return false;
    }
    if DANGEROUS_PROTOCOLS.contains(&scheme.as_str()) {
        return true;
    }
    if !user_initiated {
        return true;
    }
    let Some(page_url) = page_url else { return true; };
    if !matches!(page_url.scheme(), "http" | "https") {
        return true;
    }
    let origin = origin_of(page_url);
    let target_text = target.to_string();
    if target_text.len() > 4096 || target_text.chars().any(|c| c.is_control()) {
        return true;
    }

    let remembered = load_remembered(app);
    if remembered.iter().any(|r| r.scheme == scheme && r.origin == origin) {
        let _ = open_external(&target_text);
        return true;
    }

    let key = (scheme.clone(), origin.clone());
    let container = app.state::<ExternalProtocols>();
    let mut state = match container.0.lock() {
        Ok(state) => state,
        Err(_) => return true,
    };
    if let Some(last) = state.prompt_times.get(&key) {
        if last.elapsed() < std::time::Duration::from_secs(10) {
            return true;
        }
    }
    state.prompt_times.insert(key, Instant::now());
    state.pending = Some(PendingExternal {
        scheme: scheme.clone(),
        url: target_text.clone(),
        origin: origin.clone(),
    });
    drop(state);

    if let Some(chrome) = app.get_webview("main") {
        let payload = serde_json::json!({
            "scheme": scheme,
            "url": target_text,
            "origin": origin,
            "known": KNOWN_SAFE_PROTOCOLS.contains(&scheme.as_str()),
        }).to_string();
        let _ = chrome.eval(format!(
            "window.dispatchEvent(new CustomEvent('drift-ext-protocol',{{detail:{payload}}}))"
        ));
    }
    true
}

#[cfg(windows)]
fn open_external(url: &str) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOW;
    use windows::core::{PCWSTR, HSTRING};
    let operation = HSTRING::from("open");
    let target = HSTRING::from(url);
    let result = unsafe {
        ShellExecuteW(None, PCWSTR::from_raw(operation.as_ptr()), PCWSTR::from_raw(target.as_ptr()), None, None, SW_SHOW)
    };
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err("That app could not be opened.".into())
    }
}

#[cfg(not(windows))]
fn open_external(_url: &str) -> Result<(), String> {
    Err("Opening other apps is unavailable on this platform.".into())
}

fn take_pending(app: &AppHandle) -> Result<PendingExternal, String> {
    app.state::<ExternalProtocols>().0.lock()
        .map_err(|_| "That request is no longer available.".to_owned())?
        .pending
        .take()
        .ok_or_else(|| "That request is no longer available.".to_owned())
}

#[tauri::command]
pub async fn ext_proto_list(caller: Webview, app: AppHandle) -> Result<Vec<RememberedProtocol>, String> {
    crate::caller_ok(&caller)?;
    Ok(load_remembered(&app))
}

#[tauri::command]
pub async fn ext_proto_open(caller: Webview, app: AppHandle) -> Result<(), String> {
    crate::caller_ok(&caller)?;
    let pending = take_pending(&app)?;
    open_external(&pending.url)
}

#[tauri::command]
pub async fn ext_proto_remember_open(caller: Webview, app: AppHandle) -> Result<(), String> {
    crate::caller_ok(&caller)?;
    let pending = take_pending(&app)?;
    let mut remembered = load_remembered(&app);
    if !remembered.iter().any(|r| r.scheme == pending.scheme && r.origin == pending.origin) {
        remembered.push(RememberedProtocol { scheme: pending.scheme.clone(), origin: pending.origin.clone() });
        save_remembered(&app, &remembered)?;
    }
    open_external(&pending.url)
}

#[tauri::command]
pub async fn ext_proto_cancel(caller: Webview, app: AppHandle) -> Result<(), String> {
    crate::caller_ok(&caller)?;
    if let Ok(mut state) = app.state::<ExternalProtocols>().0.lock() {
        state.pending = None;
    }
    Ok(())
}

#[tauri::command]
pub async fn ext_proto_forget(caller: Webview, app: AppHandle, scheme: String, origin: String) -> Result<Vec<RememberedProtocol>, String> {
    crate::caller_ok(&caller)?;
    if scheme.len() > 64 || origin.len() > 512 || scheme.chars().any(|c| c.is_control()) || origin.chars().any(|c| c.is_control()) {
        return Err("That choice could not be found.".into());
    }
    let mut remembered = load_remembered(&app);
    remembered.retain(|r| !(r.scheme == scheme && r.origin == origin));
    save_remembered(&app, &remembered)?;
    Ok(remembered)
}

// ------------------------------------------------------- default browser

#[cfg(windows)]
fn registry_set_string(path: &str, name: Option<&str>, value: &str) -> Result<(), String> {
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY_CURRENT_USER, REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS, REG_SZ,
    };
    use windows::core::{PCWSTR, HSTRING};
    unsafe {
        let subkey = HSTRING::from(path);
        let mut key = windows::Win32::System::Registry::HKEY::default();
        let created = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(subkey.as_ptr()),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            REG_SAM_FLAGS(0xF003F),
            None,
            &mut key,
            None,
        );
        if created.0 != 0 {
            return Err("Registration failed.".into());
        }
        let value_name = HSTRING::from(name.unwrap_or(""));
        let data = HSTRING::from(value);
        let bytes = std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2);
        let result = RegSetValueExW(
            key,
            if name.is_some() { PCWSTR::from_raw(value_name.as_ptr()) } else { PCWSTR::null() },
            None,
            REG_SZ,
            Some(bytes),
        );
        let _ = RegCloseKey(key);
        if result.0 != 0 {
            return Err("Registration failed.".into());
        }
        Ok(())
    }
}

#[cfg(windows)]
fn registry_get_string(path: &str, name: &str) -> Option<String> {
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, REG_SAM_FLAGS, REG_SZ,
    };
    use windows::core::{PCWSTR, HSTRING};
    unsafe {
        let subkey = HSTRING::from(path);
        let mut key = windows::Win32::System::Registry::HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR::from_raw(subkey.as_ptr()), None, REG_SAM_FLAGS(0x20019), &mut key).0 != 0 {
            return None;
        }
        let value_name = HSTRING::from(name);
        let mut buffer = vec![0u8; 1024];
        let mut size = buffer.len() as u32;
        let mut value_type = REG_SZ;
        let query = RegQueryValueExW(
            key,
            PCWSTR::from_raw(value_name.as_ptr()),
            None,
            Some(&mut value_type),
            Some(buffer.as_mut_ptr()),
            Some(&mut size),
        );
        let _ = RegCloseKey(key);
        if query.0 != 0 || size == 0 {
            return None;
        }
        let units: Vec<u16> = buffer[..size as usize].chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .take_while(|u| *u != 0)
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}

#[tauri::command]
pub async fn set_default_browser(caller: Webview, app: AppHandle) -> Result<String, String> {
    crate::caller_ok(&caller)?;
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().map_err(|_| "Drift's location could not be determined.".to_owned())?;
        let exe_text = exe.to_string_lossy().into_owned();
        let quoted = format!("\"{exe_text}\" \"%1\"");
        registry_set_string(r"Software\Clients\StartMenuInternet\Drift", None, &exe_text)?;
        registry_set_string(r"Software\Clients\StartMenuInternet\Drift\DefaultIcon", None, &format!("{exe_text},0"))?;
        registry_set_string(r"Software\Clients\StartMenuInternet\Drift\shell\open\command", None, &quoted)?;
        registry_set_string(r"Software\Drift\Capabilities", Some("ApplicationName"), "Drift")?;
        registry_set_string(r"Software\Drift\Capabilities", Some("ApplicationDescription"), "Drift web browser")?;
        registry_set_string(r"Software\Drift\Capabilities", Some("ApplicationIcon"), &format!("{exe_text},0"))?;
        registry_set_string(r"Software\Drift\Capabilities\UrlAssociations", Some("http"), "Drift")?;
        registry_set_string(r"Software\Drift\Capabilities\UrlAssociations", Some("https"), "Drift")?;
        registry_set_string(r"Software\RegisteredApplications", Some("Drift"), r"Software\Drift\Capabilities")?;
        Ok("Drift is registered. Windows may ask you to confirm in Settings → Apps → Default apps.".into())
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Default browser setup is available in the Windows app.".into())
    }
}

#[tauri::command]
pub async fn is_default_browser(caller: Webview, app: AppHandle) -> Result<bool, String> {
    crate::caller_ok(&caller)?;
    #[cfg(windows)]
    {
        let _ = app;
        Ok(registry_get_string(r"Software\Drift\Capabilities\UrlAssociations", "https").as_deref() == Some("Drift")
            && registry_get_string(r"Software\Drift\Capabilities\UrlAssociations", "http").as_deref() == Some("Drift")
            && registry_get_string(r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice", "ProgId").as_deref() == Some("Drift"))
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Ok(false)
    }
}

#[tauri::command]
pub async fn open_default_apps_settings(caller: Webview, app: AppHandle) -> Result<(), String> {
    crate::caller_ok(&caller)?;
    #[cfg(windows)]
    {
        let _ = app;
        open_external("ms-settings:defaultapps")
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Default apps settings are available in the Windows app.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dangerous_schemes_are_blocked() {
        for scheme in ["file", "ms-msdt", "search-ms", "javascript", "vbscript", "view-source"] {
            assert!(DANGEROUS_PROTOCOLS.contains(&scheme), "{scheme}");
        }
        assert!(KNOWN_SAFE_PROTOCOLS.contains(&"mailto"));
        assert!(KNOWN_SAFE_PROTOCOLS.contains(&"spotify"));
    }

    #[test]
    fn origins_drop_paths_and_queries() {
        let url = url::Url::parse("https://Example.com:8443/login?next=/x").unwrap();
        assert_eq!(origin_of(&url), "https://example.com:8443");
    }
}
