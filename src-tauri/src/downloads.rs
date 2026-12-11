use serde::Serialize;
use std::{collections::VecDeque, sync::{Arc, Mutex}};
use tauri::{State, Webview};

const MAX_RECENT: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    InProgress,
    Completed,
    Interrupted,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadItem {
    id: u64,
    name: String,
    state: Status,
    received_bytes: u64,
    total_bytes: Option<u64>,
}

#[derive(Default)]
struct DownloadLog {
    next_id: u64,
    items: VecDeque<DownloadItem>,
}

#[derive(Default, Clone)]
pub struct Downloads(Arc<Mutex<DownloadLog>>);

impl DownloadLog {
    #[cfg(windows)]
    fn start(&mut self, name: String, received_bytes: u64, total_bytes: Option<u64>) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        if self.items.len() == MAX_RECENT {
            let oldest_finished = self.items.iter().rposition(|item| item.state != Status::InProgress);
            self.items.remove(oldest_finished.unwrap_or(MAX_RECENT - 1));
        }
        self.items.push_front(DownloadItem {
            id, name, state: Status::InProgress, received_bytes, total_bytes,
        });
        id
    }
}

/// Session-only metadata, newest first. Full paths and URLs never leave Rust.
#[tauri::command]
pub fn downloads_list(caller: Webview, downloads: State<'_, Downloads>) -> Result<Vec<DownloadItem>, String> {
    crate::caller_ok(&caller)?;
    let log = downloads.0.lock().map_err(|_| "Downloads list is unavailable.")?;
    Ok(log.items.iter().cloned().collect())
}

#[cfg(windows)]
pub fn watch_downloads(page: &Webview) -> tauri::Result<()> {
    use tauri::Manager;
    use webview2_com::{
        BytesReceivedChangedEventHandler, DownloadStartingEventHandler, StateChangedEventHandler,
        Microsoft::Web::WebView2::Win32::*,
    };
    use windows_core::Interface;

    let downloads = page.state::<Downloads>().inner().clone();
    let app = page.app_handle().clone();
    page.with_webview(move |platform| unsafe {
        let Ok(core) = platform.controller().CoreWebView2() else { return; };
        let Ok(core) = core.cast::<ICoreWebView2_4>() else { return; };
        let starting = DownloadStartingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()); };
            let operation = args.DownloadOperation()?;

            // Save straight to the Downloads folder with a unique name, like a normal
            // browser download. No dialog, and an existing file is never overwritten.
            let mut path = Default::default();
            let _ = args.ResultFilePath(&mut path);
            let name = safe_download_name(&webview2_com::take_pwstr(path));
            if let Some(target) = downloads_dir(&app).as_deref().and_then(|dir| unique_file(dir, &name)) {
                if let Some(target) = target.to_str() {
                    let owned = webview2_com::CoTaskMemPWSTR::from(target);
                    if args.SetResultFilePath(*owned.as_ref().as_pcwstr()).is_ok() {
                        let _ = args.SetHandled(true);
                    }
                }
            }

            let (received, total) = counters(&operation);
            let id = match downloads.0.lock() {
                Ok(mut log) => log.start(name.clone(), received, total),
                Err(_) => return Ok(()),
            };

            let progress_data = downloads.clone();
            let progress = BytesReceivedChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(operation) = sender {
                    let (received, total) = counters(&operation);
                    if let Ok(mut log) = progress_data.0.lock() {
                        if let Some(item) = log.items.iter_mut().find(|item| item.id == id) {
                            item.received_bytes = received;
                            item.total_bytes = total;
                        }
                    }
                }
                Ok(())
            }));
            let completion_data = downloads.clone();
            let state_changed = StateChangedEventHandler::create(Box::new(move |sender, _| {
                let Some(operation) = sender else { return Ok(()); };
                let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                operation.State(&mut state)?;
                let state = match state {
                    COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => Status::Completed,
                    COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => Status::Interrupted,
                    _ => Status::InProgress,
                };
                let (received, total) = counters(&operation);
                let mut path = Default::default();
                let _ = operation.ResultFilePath(&mut path);
                let name = filename(&webview2_com::take_pwstr(path));
                if let Ok(mut log) = completion_data.0.lock() {
                    if let Some(item) = log.items.iter_mut().find(|item| item.id == id) {
                        item.state = state;
                        item.received_bytes = received;
                        item.total_bytes = total;
                        if let Some(name) = name { item.name = name; }
                    }
                }
                Ok(())
            }));
            let _ = operation.add_BytesReceivedChanged(&progress, &mut 0);
            let _ = operation.add_StateChanged(&state_changed, &mut 0);
            Ok(())
        }));
        let _ = core.add_DownloadStarting(&starting, &mut 0);
    })
}

/// The user's Downloads folder, creating it if a fresh profile is missing it.
#[cfg(windows)]
fn downloads_dir(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    use tauri::Manager;
    let dir = app.path().download_dir().ok()
        .or_else(|| std::env::var_os("USERPROFILE")
            .map(|home| std::path::PathBuf::from(home).join("Downloads")))?;
    std::fs::create_dir_all(&dir).ok()?;
    dir.is_dir().then_some(dir)
}

/// Picks `name`, then `name (1)`, `name (2)`, and so on, without touching a file.
#[cfg(windows)]
fn unique_file(dir: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
    let name = safe_download_name(name);
    let stem = std::path::Path::new(&name).file_stem()?.to_string_lossy().into_owned();
    let extension = std::path::Path::new(&name).extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    for index in 0..10_000u32 {
        let candidate = if index == 0 {
            dir.join(&name)
        } else {
            dir.join(format!("{stem} ({index}){extension}"))
        };
        if !candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(windows)]
fn safe_download_name(name: &str) -> String {
    let base = filename(name).unwrap_or_default();
    let trimmed = base.trim_end_matches(['.', ' ']);
    let clean: String = if trimmed.is_empty() { "download".to_owned() } else { trimmed.to_owned() };
    let clean: String = clean.chars().take(180).collect();
    let stem = std::path::Path::new(&clean).file_stem()
        .and_then(|stem| stem.to_str()).unwrap_or_default().to_ascii_uppercase();
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL",
        "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
        "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&stem.as_str()) { format!("_{clean}") } else { clean }
}

#[cfg(windows)]
unsafe fn counters(
    operation: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation,
) -> (u64, Option<u64>) {
    let mut received = 0;
    let mut total = -1;
    let _ = operation.BytesReceived(&mut received);
    let known_total = operation.TotalBytesToReceive(&mut total).is_ok() && total >= 0;
    (received.max(0) as u64, known_total.then_some(total as u64))
}

#[cfg(windows)]
fn filename(path: &str) -> Option<String> {
    let name = std::path::Path::new(path).file_name()?.to_str()?;
    let display: String = name.chars()
        .filter(|ch| !ch.is_control() && !matches!(ch, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .take(280)
        .collect();
    (!display.trim().is_empty()).then_some(display)
}

#[cfg(not(windows))]
pub fn watch_downloads(_page: &Webview) -> tauri::Result<()> { Ok(()) }

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn display_name_is_a_basename_and_has_no_bidi_overrides() {
        assert_eq!(filename("C:\\Downloads\\report\u{202e}.txt").as_deref(), Some("report.txt"));
        assert!(filename("").is_none());
    }
    #[test]
    fn bounded_log_favors_active_and_newest_items() {
        let mut log = DownloadLog::default();
        let active_id = log.start("active.txt".into(), 0, None);
        for i in 0..MAX_RECENT {
            log.start(format!("{i}.txt"), 1, Some(1));
            log.items.front_mut().unwrap().state = Status::Completed;
        }
        assert_eq!(log.items.len(), MAX_RECENT);
        assert!(log.items.iter().any(|entry| entry.id == active_id));
        assert_eq!(log.items.front().unwrap().name, format!("{}.txt", MAX_RECENT - 1));
    }
    #[test]
    fn names_avoid_reserved_devices_and_trailing_space() {
        assert_eq!(safe_download_name("CON"), "_CON");
        assert_eq!(safe_download_name("report.txt. "), "report.txt");
        assert_eq!(safe_download_name(""), "download");
    }
    #[test]
    fn repeated_names_get_browser_style_suffixes() {
        let dir = std::env::temp_dir().join(format!("drift-downloads-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("report.txt"), b"x").unwrap();
        assert_eq!(unique_file(&dir, "report.txt").unwrap().file_name().unwrap(), "report (1).txt");
        std::fs::write(dir.join("report (1).txt"), b"x").unwrap();
        assert_eq!(unique_file(&dir, "report.txt").unwrap().file_name().unwrap(), "report (2).txt");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
