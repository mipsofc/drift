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
