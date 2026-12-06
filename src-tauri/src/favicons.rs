use std::{collections::HashMap, sync::{Mutex, atomic::{AtomicU32, Ordering}}};
use tauri::{Manager, Webview};
use url::Url;

#[derive(Clone, serde::Serialize)]
pub struct Favicon {
    pub revision: u32,
    pub png: Vec<u8>,
}

#[derive(Default)]
pub struct PageIcons(Mutex<HashMap<String, (String, Favicon)>>);

impl PageIcons {
    pub fn get(&self, label: &str, url: &str, known: Option<u32>) -> Option<Favicon> {
        let origin = Url::parse(url).ok()?.origin().ascii_serialization();
        let icons = self.0.lock().ok()?;
        let (stored_origin, icon) = icons.get(label)?;
        (origin == *stored_origin && known != Some(icon.revision)).then(|| icon.clone())
    }

    pub fn remove(&self, label: &str) {
        if let Ok(mut icons) = self.0.lock() {
            icons.remove(label);
        }
    }
}

pub fn watch(page: &Webview) {
    use webview2_com::{
        FaviconChangedEventHandler, GetFaviconCompletedHandler, take_pwstr,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2, ICoreWebView2_15, COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
        },
    };
    use windows::Win32::System::Com::{STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET};
    use windows_core::Interface;

    fn origin(core: &ICoreWebView2) -> Option<String> {
        let mut source = Default::default();
        unsafe { core.Source(&mut source).ok()?; }
        let url = Url::parse(&take_pwstr(source)).ok()?;
        super::web_url(&url).then(|| url.origin().ascii_serialization())
    }

    static REVISION: AtomicU32 = AtomicU32::new(1);
    let app = page.app_handle().clone();
    let label = page.label().to_owned();
    let _ = page.with_webview(move |platform| unsafe {
        let Ok(core) = platform.controller().CoreWebView2() else { return; };
        let Ok(favicons) = core.cast::<ICoreWebView2_15>() else { return; };
        let sequence = std::rc::Rc::new(std::cell::Cell::new(0u32));
        let handler = FaviconChangedEventHandler::create(Box::new(move |sender, _| {
            let Some(sender) = sender else { return Ok(()); };
            let Some(expected_origin) = origin(&sender) else { return Ok(()); };
            let favicons = sender.cast::<ICoreWebView2_15>()?;
            let revision = REVISION.fetch_add(1, Ordering::Relaxed);
            sequence.set(revision);
            let sequence = sequence.clone();
            let app = app.clone();
            let label = label.clone();
            let callback = GetFaviconCompletedHandler::create(Box::new(move |status, stream| {
                if status.is_err() || sequence.get() != revision || origin(&sender).as_ref() != Some(&expected_origin) {
                    return Ok(());
                }
                let Some(stream) = stream else { return Ok(()); };
                let mut info = STATSTG::default();
                stream.Stat(&mut info, STATFLAG_NONAME)?;
                if info.cbSize == 0 || info.cbSize > 32 * 1024 { return Ok(()); }
                stream.Seek(0, STREAM_SEEK_SET, None)?;
                let mut png = vec![0; info.cbSize as usize];
                let mut count = 0;
                stream.Read(png.as_mut_ptr().cast(), png.len() as u32, Some(&mut count)).ok()?;
                if count as usize == png.len() && png.starts_with(b"\x89PNG\r\n\x1a\n") && app.get_webview(&label).is_some() {
                    if let Ok(mut icons) = app.state::<PageIcons>().0.lock() {
                        icons.insert(label, (expected_origin, Favicon { revision, png }));
                    }
                }
                Ok(())
            }));
            favicons.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &callback)
        }));
        let _ = favicons.add_FaviconChanged(&handler, &mut 0);
    });
}
