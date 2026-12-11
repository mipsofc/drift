#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use std::{collections::{HashMap, HashSet}, sync::Mutex};
use tauri::{AppHandle, Manager, LogicalPosition, LogicalSize, Position, Rect, Size, State, Webview, WebviewUrl};
use tauri::webview::{NewWindowResponse, WebviewBuilder};
use url::Url;
mod bookmarks;
mod cookies;
mod downloads;
mod external;
mod extensions;
mod shortcut_metadata;
mod page_tools;
mod glyph;
#[cfg(windows)]
mod favicons;


#[derive(Default)]
struct PageTitle(Mutex<HashMap<String,(Url,String)>>);

#[derive(Default)]
struct CertInner { allow_once: HashSet<String>, pending: HashMap<u32, String> }
#[derive(Default)]
struct CertDecisions(Mutex<CertInner>);
#[derive(Default)]
struct PopupRate(Mutex<Vec<std::time::Instant>>);

#[derive(Default)]
struct ActivePage(Mutex<Option<String>>);

#[derive(Default)]
struct PageGeometry(Mutex<ViewportState>);

#[derive(Default)]
struct ViewportState {
    normal: Option<(Rect, f64, Option<PanelClip>)>,
    fullscreen: bool,
}

fn restore_page(page: &Webview) {
    let geometry = page.state::<PageGeometry>();
    let Ok(mut geometry) = geometry.0.lock() else { return; };
    if !geometry.fullscreen { return; }
    geometry.fullscreen = false;
    let normal = geometry.normal;
    drop(geometry);
    let _ = page.window().set_fullscreen(false);
    if let Some(mate)=companion_page(page.app_handle()){let _=mate.show();}
    if let Some((bounds, radius, clip)) = normal {
        let _ = page.set_bounds(bounds);
        #[cfg(windows)]
        let _ = page_clip(page, radius, clip);
    }
}

/// Tauri's page-load Started event fires near completion, so also listen to
/// WebView2's NavigationStarting/Completed for a loading indicator that
/// covers the whole pending request.
#[cfg(windows)]
fn watch_loading(page: &Webview, tab_id: u32) -> tauri::Result<()> {
    use webview2_com::{NavigationCompletedEventHandler, NavigationStartingEventHandler};
    let app = page.app_handle().clone();
    let label = tab_label(tab_id);
    let view = page.clone();
    page.with_webview(move |platform| unsafe {
        let Ok(core) = platform.controller().CoreWebView2() else { return; };
        let start_app = app.clone();
        let start_label = label.clone();
        let start_view = view.clone();
        let started = NavigationStartingEventHandler::create(Box::new(move |_, args| {
            announce_loading(&start_app, &start_label, true);
            if let Some(args) = args {
                let mut uri = Default::default();
                let mut initiated = windows_core::BOOL::default();
                if args.Uri(&mut uri).is_ok() && args.IsUserInitiated(&mut initiated).is_ok() {
                    let uri_text = webview2_com::take_pwstr(uri);
                    if let Ok(target) = Url::parse(&uri_text) {
                        let before = start_view.url().ok();
                        if external::handle_navigation(&start_app, &target, before.as_ref(), initiated.as_bool()) {
                            let _ = args.SetCancel(true);
                        }
                    }
                }
            }
            Ok(())
        }));
        let _ = core.add_NavigationStarting(&started, &mut 0);
        let completed = NavigationCompletedEventHandler::create(Box::new(move |_, _| {
            announce_loading(&app, &label, false);
            Ok(())
        }));
        let _ = core.add_NavigationCompleted(&completed, &mut 0);
    })
}

/// Reports renderer/process failures to Drift's chrome so the affected tab
/// can show a crash page with Reload. Other tabs and the browser keep running.
#[cfg(windows)]
fn watch_process_failed(page: &Webview, tab_id: u32) -> tauri::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_PROCESS_FAILED_KIND;
    use webview2_com::ProcessFailedEventHandler;
    let app = page.app_handle().clone();
    page.with_webview(move |platform| unsafe {
        let Ok(core) = platform.controller().CoreWebView2() else { return; };
        let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND(0);
            if let Some(args) = args {
                let _ = args.ProcessFailedKind(&mut kind);
            }
            if let Some(chrome) = app.get_webview("main") {
                let payload = serde_json::json!({ "tabId": tab_id, "kind": kind.0 }).to_string();
                let _ = chrome.eval(format!("window.dispatchEvent(new CustomEvent('drift-tab-crashed',{{detail:{payload}}}))"));
            }
            Ok(())
        }));
        let _ = core.add_ProcessFailed(&handler, &mut 0);
    })
}

/// Certificate errors are cancelled and shown as Drift's own warning page
/// (see page_cert_proceed); WebView2's interstitial is never relied on.
#[cfg(windows)]
fn watch_cert_errors(page: &Webview, tab_id: u32) -> tauri::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_ALWAYS_ALLOW,
        COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL,
    };
    use webview2_com::ServerCertificateErrorDetectedEventHandler;
    use windows_core::Interface;
    let app = page.app_handle().clone();
    page.with_webview(move |platform| unsafe {
        let Ok(core) = platform.controller().CoreWebView2() else { return; };
        let handler = ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()); };
            let mut uri = Default::default();
            let _ = args.RequestUri(&mut uri);
            let uri_text = webview2_com::take_pwstr(uri);
            let Ok(url) = Url::parse(&uri_text) else {
                let _ = args.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL);
                return Ok(());
            };
            let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
            let state = app.state::<CertDecisions>();
            let allowed = state.0.lock().map(|mut s| {
                if s.allow_once.remove(&host) {
                    true
                } else {
                    s.pending.insert(tab_id, url.to_string());
                    false
                }
            }).unwrap_or(false);
            if allowed {
                let _ = args.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_ALWAYS_ALLOW);
                return Ok(());
            }
            let _ = args.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL);
            if let Some(chrome) = app.get_webview("main") {
                let payload = serde_json::json!({ "tabId": tab_id, "host": host, "url": url.to_string() }).to_string();
                let _ = chrome.eval(format!("window.dispatchEvent(new CustomEvent('drift-cert-error',{{detail:{payload}}}))"));
            }
            Ok(())
        }));
        let _ = core.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_14>()
            .map(|c| c.add_ServerCertificateErrorDetected(&handler, &mut 0));
    })
}

#[cfg(windows)]
fn watch_fullscreen(page: &Webview) -> tauri::Result<()> {
    use webview2_com::ContainsFullScreenElementChangedEventHandler;
    let view = page.clone();
    page.with_webview(move |platform| unsafe {
        let Ok(core) = platform.controller().CoreWebView2() else { return; };
        let handler = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
            let Some(sender) = sender else { return Ok(()); };
            let mut active = Default::default();
            sender.ContainsFullScreenElement(&mut active)?;
            if !active_page(view.app_handle()).as_ref().is_some_and(|p|p.label()==view.label()){return Ok(());}
            if !active.as_bool() {
                restore_page(&view);
                return Ok(());
            }

            let window = view.window();
            let Ok(Some(monitor)) = window.current_monitor() else { return Ok(()); };
            let geometry = view.state::<PageGeometry>();
            {
                let Ok(mut geometry) = geometry.0.lock() else { return Ok(()); };
                if geometry.fullscreen { return Ok(()); }
                geometry.fullscreen = true;
            }
            let _ = page_clip(&view,0.0,None);
            if let Some(mate)=companion_page(view.app_handle()){let _=mate.hide();}
            let size = *monitor.size();
            if window.set_fullscreen(true).is_err() || view.set_bounds(Rect {
                position: Position::Physical(tauri::PhysicalPosition::new(0, 0)),
                size: Size::Physical(size),
            }).is_err() {
                restore_page(&view);
            }
            Ok(())
        }));
        let _ = core.add_ContainsFullScreenElementChanged(&handler, &mut 0);
    })
}

#[cfg(windows)]
fn watch_shortcuts(page: &Webview, tab_id:u32) -> tauri::Result<()> {
    use webview2_com::{AcceleratorKeyPressedEventHandler, FocusChangedEventHandler, Microsoft::Web::WebView2::Win32::*};

    #[link(name = "user32")]
    unsafe extern "system" { fn GetKeyState(key: i32) -> i16; }

    let app = page.app_handle().clone();
    page.with_webview(move |platform| unsafe {
        let focus_app=app.clone();
        let focus=FocusChangedEventHandler::create(Box::new(move |_, _| {
            let app=focus_app.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(chrome)=app.get_webview("main") {
                    let _=chrome.eval(format!("window.dispatchEvent(new CustomEvent('drift-shortcut',{{detail:'hide-address'}}));window.dispatchEvent(new CustomEvent('drift-page-focus',{{detail:{tab_id}}}));"));
                }
            });
            Ok(())
        }));
        let mut focus_token=0;
        let _=platform.controller().add_GotFocus(&focus,&mut focus_token);
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()); };
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
            args.KeyEventKind(&mut kind)?;
            if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN { return Ok(()); }
            let ctrl = GetKeyState(0x11) < 0;
            let alt = GetKeyState(0x12) < 0;
            let mut key = 0;
            args.VirtualKey(&mut key)?;
            let shift = GetKeyState(0x10) < 0;
            let action = if ctrl && !alt {
                match key {
                    0x46 => "find",
                    0x74 => "reload",
                    0x7A => "fullscreen",
                    0x31 => "tab-1", 0x32 => "tab-2", 0x33 => "tab-3", 0x34 => "tab-4",
                    0x35 => "tab-5", 0x36 => "tab-6", 0x37 => "tab-7", 0x38 => "tab-8",
                    0x39 => "tab-9",
                    _ => return Ok(()),
                }
            } else if ctrl && alt {
                match (key, shift) {
                    (0x54, false) => "new", (0x54, true) => "reopen", (0x4A, false) => "downloads",
                    (0x57, false) => "close",
                    (0x59, true) => "scan-qr",
                    (0xBB|0x6B, _) => "zoom-in", (0xBD|0x6D, false) => "zoom-out", (0x30|0x60, false) => "zoom-reset",
                    (0x09, false) => "next",
                    (0x09, true) => "previous",
                    (0x4C, false) => "address",
                    (0x52, false) => "reload",
                    _ => return Ok(()),
                }
            } else { return Ok(()); };
            args.SetHandled(true)?;
            let mut state = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
            args.PhysicalKeyStatus(&mut state)?;
            if state.WasKeyDown.as_bool() && action != "next" && action != "previous" { return Ok(()); }
            // Dispatch only constant, allowlisted actions to Drift's trusted chrome.
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(chrome) = app.get_webview("main") {
                    if matches!(action,"address"|"downloads"|"scan-qr") { let _ = chrome.set_focus(); }
                    let _ = chrome.eval(format!("window.dispatchEvent(new CustomEvent('drift-shortcut',{{detail:'{action}'}}))"));
                }
            });
            Ok(())
        }));
        let mut token = 0;
        let _ = platform.controller().add_AcceleratorKeyPressed(&handler, &mut token);
    })
}


fn caller_ok(caller: &Webview) -> Result<(), String> {
    if caller.label() == "main" { Ok(()) } else { Err("Only Drift's interface can do that.".into()) }
}

fn web_url(url: &Url) -> bool {
    if !matches!(url.scheme(), "https" | "http") || !url.username().is_empty() || url.password().is_some() { return false; }
    let Some(host) = url.host_str().map(|s|s.trim_end_matches('.').to_ascii_lowercase()) else { return false; };
    !matches!(host.as_str(), "tauri.localhost" | "ipc.localhost" | "asset.localhost")
        && !((matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]")) && url.port()==Some(1420))
}

fn destination(input:&str) -> Result<Url,String> {
    let s=input.trim();
    if s.is_empty() || s.len()>8192 {return Err("Enter an address or search terms.".into());}
    if let Ok(url)=Url::parse(s) {
        if web_url(&url){ return Ok(url); }
        if !s.contains(' ') && (s.starts_with("localhost:") || s.split('/').next().unwrap_or_default().contains('.')) && !s.contains("://") {
            if let Ok(guess)=Url::parse(&format!("https://{s}")) {
                if web_url(&guess){return Ok(guess);}
            }
        }
        return Err("Drift opens HTTP and HTTPS pages only.".into());
    }
    if !s.contains(char::is_whitespace) && (s.contains('.') || s=="localhost") {
        if let Ok(guess)=Url::parse(&format!("https://{s}")) {
            if web_url(&guess){return Ok(guess);}
        }
    }
    let mut url=Url::parse("https://www.google.com/search").map_err(|e|e.to_string())?;
    url.query_pairs_mut().append_pair("q",s);
    Ok(url)
}
fn bounds(x:f64,y:f64,width:f64,height:f64)->Result<Rect,String>{
    if [x,y,width,height].iter().any(|x| !x.is_finite() || *x<0.0 || *x>16000.0) || width<1.0 || height<1.0 {
        return Err("Invalid page dimensions.".into());
    }
    Ok(Rect{position:Position::Logical(LogicalPosition::new(x,y)),size:Size::Logical(LogicalSize::new(width,height))})
}
fn err(e:tauri::Error)->String {e.to_string()}



#[derive(Clone, Copy, serde::Deserialize)]
struct PanelClip { x: f64, y: f64, width: f64, height: f64, radius: Option<f64> }

#[cfg(windows)]
fn page_clip(page:&Webview, radius:f64, clip:Option<PanelClip>) -> tauri::Result<()> {
    use std::ffi::c_void;
    type Handle=*mut c_void;
    #[repr(C)]
    struct WinRect { left:i32, top:i32, right:i32, bottom:i32 }
    #[link(name="user32")]
    unsafe extern "system" {
        fn GetClientRect(hwnd:Handle, rect:*mut WinRect)->i32;
        fn SetWindowRgn(hwnd:Handle, region:Handle, redraw:i32)->i32;
    }
    #[link(name="gdi32")]
    unsafe extern "system" {
        fn CreateRectRgn(l:i32,t:i32,r:i32,b:i32)->Handle;
        fn CreateRoundRectRgn(l:i32,t:i32,r:i32,b:i32,w:i32,h:i32)->Handle;
        fn CombineRgn(dest:Handle,a:Handle,b:Handle,mode:i32)->i32;
        fn DeleteObject(obj:Handle)->i32;
    }
    let scale=page.window().scale_factor()?;
    page_tools::set_menu_blur(page, clip.is_some());
    page.with_webview(move |platform| unsafe {
        let mut parent=Default::default();
        if platform.controller().ParentWindow(&mut parent).is_err(){return;}
        let hwnd=parent.0 as Handle;
        if hwnd.is_null(){return;}
        let radius = if radius.is_finite() { radius.clamp(0.0, 24.0) } else { 0.0 };
        if radius == 0.0 && clip.is_none() {
            SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
            return;
        }
        let mut client=WinRect{left:0,top:0,right:0,bottom:0};
        if GetClientRect(hwnd,&mut client)==0{return;}
        let px=|v:f64|(v*scale).round() as i32;
        let diameter = px(2.0 * radius);
        let region = if diameter > 0 {
            CreateRoundRectRgn(0, 0, client.right, client.bottom, diameter, diameter)
        } else {
            CreateRectRgn(0, 0, client.right, client.bottom)
        };
        if region.is_null() { return; }
        if let Some(clip) = clip {
            let (left, top, right, bottom) = (
                px(clip.x), px(clip.y), px(clip.x + clip.width), px(clip.y + clip.height),
            );
            let diameter = px(2.0 * clip.radius.filter(|r| r.is_finite()).unwrap_or(13.5).clamp(0.0, 24.0));
            let hole = CreateRoundRectRgn(left, top, right, bottom, diameter, diameter);
            if hole.is_null() {
                DeleteObject(region);
                return;
            }
            // Subtract the browser overlay from the rounded viewport.
            let result = CombineRgn(region, region, hole, 4);
            DeleteObject(hole);
            if result == 0 {
                DeleteObject(region);
                return;
            }
        }
        // Windows owns the region only when SetWindowRgn succeeds.
        if SetWindowRgn(hwnd, region, 1) == 0 { DeleteObject(region); }
    })
}

fn active_page(app: &AppHandle) -> Option<Webview> {
    let label=app.state::<ActivePage>().0.lock().ok()?.clone()?;
    app.get_webview(&label)
}
fn tab_label(id:u32)->String{format!("untrusted-page-{id}")}
fn conceal(page:&Webview)->Result<(),String>{
    let fullscreen=page.state::<PageGeometry>().0.lock().ok().map(|s|s.fullscreen).unwrap_or(false);
    if fullscreen{
        let _=page.eval("if(document.fullscreenElement) document.exitFullscreen().catch(()=>{})");
        restore_page(page);
    }
    #[cfg(windows)] let _=page_clip(page,0.0,None);
    page.hide().map_err(err)
}
#[derive(Default)]
struct CompanionPage(Mutex<Option<String>>);

#[derive(serde::Deserialize)]
#[serde(rename_all="camelCase")]
struct SplitPage {tab_id:u32,address:String,navigate:bool,#[serde(default)] muted:bool,x:f64,y:f64,width:f64,height:f64,#[serde(default)] viewport_radius:f64,clip:Option<PanelClip>}

fn companion_page(app:&AppHandle)->Option<Webview>{
    let label=app.state::<CompanionPage>().0.lock().ok()?.clone()?;
    app.get_webview(&label)
}

fn announce_loading(app:&AppHandle,label:&str,loading:bool){
    let Some(tab_id)=label.strip_prefix("untrusted-page-").and_then(|s|s.parse::<u32>().ok()) else { return; };
    let Some(chrome)=app.get_webview("main") else { return; };
    let payload=serde_json::json!({"tabId":tab_id,"loading":loading}).to_string();
    let _=chrome.eval(format!("window.dispatchEvent(new CustomEvent('drift-page-loading',{{detail:{payload}}}))"));
}

fn announce_open(app:&AppHandle,url:&Url){
    // Rate-limit script-driven new-window spam: at most 3 tabs per 2 seconds.
    {
        let state = app.state::<PopupRate>();
        let locked = state.0.lock();
        if let Ok(mut times) = locked {
            let now = std::time::Instant::now();
            times.retain(|t| now.duration_since(*t) < std::time::Duration::from_secs(2));
            if times.len() >= 3 { return; }
            times.push(now);
        }
    }
    let app=app.clone();
    let target=url.to_string();
    tauri::async_runtime::spawn(async move {
        let Some(chrome)=app.get_webview("main") else { return; };
        let Ok(payload)=serde_json::to_string(&target) else { return; };
        let _=chrome.eval(format!("window.dispatchEvent(new CustomEvent('drift-open-url',{{detail:{payload}}}))"));
    });
}

async fn create_or_show(app:&AppHandle,id:u32,addr:&str,navigate:bool,muted:bool,b:Rect,viewport_radius:f64,clip:Option<PanelClip>)->Result<(),String>{
    let url=destination(addr)?;
    let label=tab_label(id);
    if let Some(page)=app.get_webview(&label){
        if navigate {
            restore_page(&page);
            if let Ok(mut titles)=app.state::<PageTitle>().0.lock(){titles.remove(&label);}
            page.navigate(url).map_err(err)?;
        }
        let full=app.state::<PageGeometry>().0.lock().ok().is_some_and(|s|s.fullscreen);
        if full && !active_page(app).as_ref().is_some_and(|a|a.label()==page.label()){return page.hide().map_err(err);}
        if !full {page.set_bounds(b).map_err(err)?;#[cfg(windows)] page_clip(&page,viewport_radius,clip).map_err(err)?;}
        return page.show().map_err(err);
    }
    let data=app.path().app_local_data_dir().map_err(err)?.join("browsing-profile");
    let chrome=app.get_window("main").ok_or("Drift's window was closed.")?;
    let new_window_app=app.clone();
    let store_app=app.clone();
    // Only the store page may ask Drift to install an extension.
    let last_host=std::sync::Arc::new(Mutex::new(url.host_str().unwrap_or_default().to_ascii_lowercase()));
    let nav_host=last_host.clone();
    // Mute a restored webview before loading a site that could autoplay.
    let initial_url=if muted {Url::parse("about:blank").expect("valid blank URL")} else {url.clone()};
    let settings=WebviewBuilder::new(label,WebviewUrl::External(initial_url))
        .data_directory(data)
        .browser_extensions_enabled(true)
        .initialization_script(glyph::WEB_INIT)
        .initialization_script(page_tools::VOLUME_INIT)
        .initialization_script(page_tools::CONTEXT_MENU_INIT)
        .initialization_script(extensions::STORE_BRIDGE)
        .disable_drag_drop_handler()
        .on_navigation(move |target| {
            if let Some(id) = extensions::store_install_target(&target) {
                let trusted = nav_host.lock().ok().is_some_and(|host| extensions::store_host(&host));
                if trusted { extensions::install_from_store(store_app.clone(), id); }
                return false;
            }
            if !web_url(target) { return false; }
            if let Ok(mut host) = nav_host.lock() {
                *host = target.host_str().unwrap_or_default().to_ascii_lowercase();
            }
            true
        })
        .on_new_window(move |target,_| {
            if web_url(&target){announce_open(&new_window_app,&target);}
            NewWindowResponse::Deny
        })
        .on_document_title_changed(|page,title| {
            if let (Ok(url), Ok(mut titles))=(page.url(),page.state::<PageTitle>().0.lock()){
                titles.insert(page.label().to_owned(),(url,title.chars().take(256).collect()));
            }
        });
    #[cfg(windows)]
    let settings = settings.on_page_load(|page, load| {
        let loading = matches!(load.event(), tauri::webview::PageLoadEvent::Started);
        announce_loading(page.app_handle(), page.label(), loading);
        if loading {
            return;
        }
        let app = page.app_handle();
        let visible = [active_page(app), companion_page(app)].into_iter().flatten()
            .any(|view| view.label() == page.label());
        let blurred = visible && page.state::<PageGeometry>().0.lock().ok().is_some_and(|geometry| {
            !geometry.fullscreen && geometry.normal.is_some_and(|(_, _, clip)| clip.is_some())
        });
        page_tools::set_menu_blur(&page, blurred);
        page_tools::reapply_volume(&app, &page);
    });
    let page=extensions::with_creation_lock(app,||chrome.add_child(settings,b.position,b.size)).map_err(err)?;
    page_tools::disable_default_context_menus(&page);
    #[cfg(windows)]
    { favicons::watch(&page); watch_loading(&page,id).map_err(err)?; watch_process_failed(&page,id).map_err(err)?; watch_cert_errors(&page,id).map_err(err)?; page_tools::watch_find_counts(&page,id); watch_fullscreen(&page).map_err(err)?; watch_shortcuts(&page,id).map_err(err)?; downloads::watch_downloads(&page).map_err(err)?; page_clip(&page,viewport_radius,clip).map_err(err)?; }
    if muted {
        if let Err(error)=page_tools::set_muted(page.clone(),true).await {
            let _=page.close();
            return Err(error);
        }
        page.navigate(url).map_err(err)?;
    }
    Ok(())
}

#[tauri::command]
async fn page_show(caller:Webview,app:AppHandle,tab_id:u32,address:String,navigate:bool,muted:Option<bool>,x:f64,y:f64,width:f64,height:f64,viewport_radius:Option<f64>,clip:Option<PanelClip>,companion:Option<SplitPage>)->Result<(),String>{
    caller_ok(&caller)?;
    destination(&address)?;
    let b=bounds(x,y,width,height)?;
    let viewport_radius=viewport_radius.unwrap_or_default();
    let label=tab_label(tab_id);
    let mate=companion.as_ref().filter(|p|p.tab_id!=tab_id);
    let mate_bounds=match mate{
        Some(p)=>{destination(&p.address)?;Some(bounds(p.x,p.y,p.width,p.height)?)},
        None=>None,
    };
    let mate_label=mate.map(|p|tab_label(p.tab_id));
    let old_active=active_page(&app);
    let old_mate=companion_page(&app);
    if let Some(prev)=old_active.as_ref(){
        if prev.label()!=label {restore_page(prev);}
    }
    for page in [old_active,old_mate].into_iter().flatten(){
        if page.label()!=label && mate_label.as_deref()!=Some(page.label()){conceal(&page)?;}
    }
    if let Ok(mut geometry)=app.state::<PageGeometry>().0.lock(){geometry.normal=Some((b,viewport_radius,clip));}
    *app.state::<ActivePage>().0.lock().map_err(|_|"Could not activate the page")?=Some(label);
    *app.state::<CompanionPage>().0.lock().map_err(|_|"Could not set the second page")?=mate_label;
    create_or_show(&app,tab_id,&address,navigate,muted.unwrap_or_default(),b,viewport_radius,clip).await?;
    if let (Some(p),Some(b))=(mate,mate_bounds){create_or_show(&app,p.tab_id,&p.address,p.navigate,p.muted,b,p.viewport_radius,p.clip).await?;}
    Ok(())
}

#[tauri::command]
async fn page_hide(caller:Webview,app:AppHandle)->Result<(),String>{
    caller_ok(&caller)?;
    if let Some(page)=active_page(&app){conceal(&page)?;}
    if let Some(page)=companion_page(&app){conceal(&page)?;}
    *app.state::<CompanionPage>().0.lock().map_err(|_|"Could not deactivate split view")?=None;
    *app.state::<ActivePage>().0.lock().map_err(|_|"Could not deactivate the page")?=None;
    Ok(())
}
#[tauri::command]
async fn page_drop(caller:Webview,app:AppHandle,tab_id:u32)->Result<(),String>{
    caller_ok(&caller)?;
    let label=tab_label(tab_id);
    if let Some(page)=app.get_webview(&label){
        if active_page(&app).as_ref().is_some_and(|active|active.label()==label){
            conceal(&page)?;
            *app.state::<ActivePage>().0.lock().map_err(|_|"Could not deactivate the page")?=None;
        }
        if companion_page(&app).as_ref().is_some_and(|p|p.label()==label){*app.state::<CompanionPage>().0.lock().map_err(|_|"Could not deactivate split view")?=None;}
        page.close().map_err(err)?;
    }
    if let Ok(mut titles)=app.state::<PageTitle>().0.lock(){titles.remove(&label);}
    if let Ok(mut volumes)=app.state::<page_tools::TabVolumes>().0.lock(){volumes.remove(&label);}
    #[cfg(windows)]
    app.state::<favicons::PageIcons>().remove(&label);
    Ok(())
}

#[tauri::command]
fn page_rect(caller:Webview,app:AppHandle,x:f64,y:f64,width:f64,height:f64,viewport_radius:Option<f64>,clip:Option<PanelClip>,companion:Option<SplitPage>)->Result<(),String>{
    caller_ok(&caller)?;
    let rect=bounds(x,y,width,height)?;
    let viewport_radius=viewport_radius.unwrap_or_default();
    let geometry=app.state::<PageGeometry>();
    let mut geometry=geometry.0.lock().map_err(|_|"Could not update page geometry")?;
    geometry.normal=Some((rect,viewport_radius,clip));
    let fullscreen=geometry.fullscreen;
    drop(geometry);
    if !fullscreen {
        if let Some(page)=active_page(&app){page.set_bounds(rect).map_err(err)?;
            #[cfg(windows)] page_clip(&page,viewport_radius,clip).map_err(err)?;
        }
        if let (Some(spec),Some(page))=(companion,companion_page(&app)){
            if page.label()==tab_label(spec.tab_id) {
                page.set_bounds(bounds(spec.x,spec.y,spec.width,spec.height)?).map_err(err)?;
                #[cfg(windows)] page_clip(&page,spec.viewport_radius,spec.clip).map_err(err)?;
            }
        }
    }
    Ok(())
}
#[tauri::command]
fn page_back(caller:Webview,app:AppHandle)->Result<(),String>{
    caller_ok(&caller)?;
    if let Some(page)=active_page(&app){page.eval("history.back()").map_err(err)?;}
    Ok(())
}
#[tauri::command]
fn page_forward(caller:Webview,app:AppHandle)->Result<(),String>{
    caller_ok(&caller)?;
    if let Some(page)=active_page(&app){page.eval("history.forward()").map_err(err)?;}
    Ok(())
}
#[tauri::command]
fn page_reload(caller:Webview,app:AppHandle)->Result<(),String>{
    caller_ok(&caller)?;
    if let Some(page)=active_page(&app){page.reload().map_err(err)?;}
    Ok(())
}
#[derive(serde::Serialize)]
struct PageInfo {
    url:String,
    title:String,
    #[cfg(windows)]
    favicon:Option<favicons::Favicon>,
}
#[tauri::command]
fn page_state(caller:Webview,app:AppHandle,title:State<'_,PageTitle>,tab_id:Option<u32>,known_favicon:Option<u32>)->Result<PageInfo,String>{
    caller_ok(&caller)?;
    if std::env::var_os("DRIFT_TEST_IPC").is_some() && active_page(&app).is_none(){
        let _=caller.window().set_title("Drift - IPC ready");
    }
    let page=match tab_id {Some(id)=>app.get_webview(&tab_label(id)),None=>active_page(&app)};
    let url=page.as_ref().and_then(|p|p.url().ok()).filter(web_url).map(|u|u.to_string()).unwrap_or_default();
    #[cfg(windows)]
    let favicon = page.as_ref().and_then(|page| app.state::<favicons::PageIcons>().get(page.label(), &url, known_favicon));
    let title=page.and_then(|p| {
        let titles=title.0.lock().ok()?;
        let (source,title)=titles.get(p.label())?;
        (source.as_str()==url).then(|| title.clone())
    }).unwrap_or_default();
    Ok(PageInfo{url,title,#[cfg(windows)] favicon})
}
#[tauri::command]
async fn shortcut_metadata(caller: Webview, address: String) -> Result<shortcut_metadata::Metadata, String> {
    caller_ok(&caller)?;
    if address.len() > 8192 { return Err("Enter a valid website address.".into()); }
    let url = Url::parse(&address).ok().filter(web_url).ok_or("Enter a valid website address.")?;
    Ok(shortcut_metadata::fetch(url).await)
}

fn suggestion_url(engine: &str, query: &str) -> Option<Url> {
    // The engines' suggestion endpoints are unofficial; each returns a JSON
    // array whose second element lists the suggestions.
    let (base, param) = match engine {
        "duckduckgo" => ("https://duckduckgo.com/ac/?type=list", "q"),
        "bing" => ("https://api.bing.com/osjson.aspx", "query"),
        _ => ("https://suggestqueries.google.com/complete/search?client=firefox", "q"),
    };
    let mut url = Url::parse(base).ok()?;
    url.query_pairs_mut().append_pair(param, query);
    Some(url)
}

fn parse_suggestions(body: &str) -> Vec<String> {
    // Tolerate JSONP wrappers by parsing the outermost array.
    let (Some(start), Some(end)) = (body.find('['), body.rfind(']')) else { return Vec::new(); };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&body[start..=end]) else { return Vec::new(); };
    value.as_array()
        .and_then(|items| items.get(1))
        .and_then(|suggestions| suggestions.as_array())
        .map(|items| items.iter()
            .filter_map(|item| item.as_str())
            .map(|item| item.trim())
            .filter(|item| !item.is_empty())
            .take(10)
            .map(|item| item.chars().take(200).collect())
            .collect())
        .unwrap_or_default()
}

fn suggestions_client() -> Option<&'static reqwest::Client> {
    static CLIENT: std::sync::OnceLock<Option<reqwest::Client>> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(2))
            .referer(false)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36")
            .build()
            .ok()
    }).as_ref()
}

#[tauri::command]
async fn search_suggestions(caller: Webview, engine: String, query: String) -> Result<Vec<String>, String> {
    caller_ok(&caller)?;
    let query = query.trim();
    if query.is_empty() || query.len() > 300 { return Ok(Vec::new()); }
    let url = suggestion_url(&engine, query).ok_or("Suggestions are unavailable.")?;
    let client = suggestions_client().ok_or("Suggestions are unavailable.")?;
    let mut response = client.get(url).send().await
        .map_err(|_| "Suggestions are unavailable.".to_string())?
        .error_for_status()
        .map_err(|_| "Suggestions are unavailable.".to_string())?;
    let mut bytes = Vec::new();
    while bytes.len() < 64 * 1024 {
        match response.chunk().await {
            Ok(Some(chunk)) => bytes.extend_from_slice(&chunk[..chunk.len().min(64 * 1024 - bytes.len())]),
            _ => break,
        }
    }
    Ok(parse_suggestions(&String::from_utf8_lossy(&bytes)))
}

#[tauri::command]
async fn import_bookmarks(caller:Webview,app:AppHandle)->Result<Vec<bookmarks::Bookmark>,String>{
    caller_ok(&caller)?;
    bookmarks::import_bookmarks(app).await
}
#[derive(serde::Serialize)]
struct DriftUpdateInfo {version:String,configured:bool}
#[tauri::command]
fn drift_update_info(caller:Webview,app:AppHandle)->Result<DriftUpdateInfo,String>{
    caller_ok(&caller)?;
    let configured=app.config().plugins.0.get("updater").is_some_and(|cfg|{
        cfg["pubkey"].as_str().is_some_and(|key|!key.trim().is_empty()) &&
            cfg["endpoints"].as_array().is_some_and(|urls|!urls.is_empty() &&
                urls.iter().all(|url|url.as_str().is_some_and(|url|url.starts_with("https://"))))
    });
    Ok(DriftUpdateInfo{version:app.package_info().version.to_string(),configured})
}
#[tauri::command]
async fn page_capture(caller:Webview,app:AppHandle)->Result<tauri::ipc::Response,String>{
    caller_ok(&caller)?;
    #[cfg(windows)]
    {
        let page=active_page(&app).ok_or("Open a website before taking a capture.")?;
        if !page.url().ok().is_some_and(|url|web_url(&url)) { return Err("This page cannot be captured.".into()); }
        return page_tools::capture(page).await.map(tauri::ipc::Response::new);
    }
    #[cfg(not(windows))]
    { let _=app; Err("Page capture is available on Windows.".into()) }
}


#[tauri::command]
async fn page_print(caller:Webview,app:AppHandle)->Result<(),String>{
    caller_ok(&caller)?;
    let page=active_page(&app).ok_or("Open a website before printing.")?;
    if !page.url().ok().is_some_and(|url|web_url(&url)) { return Err("This page cannot be printed.".into()); }
    page_tools::print(page).await
}

#[tauri::command]
async fn page_cert_proceed(caller:Webview,app:AppHandle,tab_id:u32)->Result<(),String>{
    caller_ok(&caller)?;
    let url = {
        let state = app.state::<CertDecisions>();
        let mut inner = state.0.lock().map_err(|_| "That warning is no longer available.".to_owned())?;
        let url = inner.pending.remove(&tab_id)
            .ok_or_else(|| "That warning is no longer available.".to_owned())?;
        let host = Url::parse(&url).ok().and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase())).unwrap_or_default();
        if !host.is_empty() {
            inner.allow_once.insert(host);
        }
        url
    };
    let page = app.get_webview(&tab_label(tab_id)).ok_or("The page is no longer available.")?;
    let parsed = Url::parse(&url).map_err(|_| "That address could not be opened.".to_owned())?;
    page.navigate(parsed).map_err(err)
}

#[tauri::command]
async fn page_zoom(caller:Webview,app:AppHandle,change:i8)->Result<u32,String>{
    caller_ok(&caller)?;
    if !(-1..=1).contains(&change) { return Err("Invalid zoom change.".into()); }
    #[cfg(windows)]
    { return page_tools::zoom(active_page(&app).ok_or("Open a website before changing zoom.")?,change).await; }
    #[cfg(not(windows))]
    { let _=app; Err("Page zoom is available on Windows.".into()) }
}

#[tauri::command]
async fn page_set_muted(caller:Webview,app:AppHandle,tab_id:u32,muted:bool)->Result<(),String>{
    caller_ok(&caller)?;
    if let Some(page)=app.get_webview(&tab_label(tab_id)){
        page_tools::set_muted(page,muted).await?;
    }
    Ok(())
}

fn main(){
    let builder = tauri::Builder::default();
    #[cfg(windows)]
    let builder = builder.manage(favicons::PageIcons::default());
    builder.manage(PageTitle::default()).manage(PageGeometry::default()).manage(ActivePage::default()).manage(CompanionPage::default()).manage(downloads::Downloads::default()).manage(extensions::ExtensionHost::default()).manage(extensions::ExtensionPages::default()).manage(page_tools::TabVolumes::default()).manage(cookies::PendingCookieImport::default()).manage(external::ExternalProtocols::default()).manage(CertDecisions::default()).manage(PopupRate::default()).plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            for arg in &argv {
                if let Ok(url) = Url::parse(arg) {
                    if web_url(&url) {
                        if let Some(chrome) = app.get_webview("main") {
                            let payload = serde_json::to_string(&url.to_string()).unwrap_or_else(|_| "\"https://example.com\"".into());
                            let _ = chrome.eval(format!("window.dispatchEvent(new CustomEvent('drift-open-url',{{detail:{payload}}}))"));
                        }
                        break;
                    }
                }
            }
        })).plugin(tauri_plugin_dialog::init()).plugin(tauri_plugin_updater::Builder::new().build())
        .on_window_event(|window,event|{
            if window.label()=="main" { extensions::handle_window_event(window.app_handle(),window,event); }
        })
        .setup(|app|{
            // Drift draws its own styled context menus everywhere.
            if let Some(main)=app.get_webview("main"){page_tools::disable_default_context_menus(&main);}
            // A fresh launch with a URL argument (e.g. as default browser)
            // opens it once the chrome has mounted.
            for arg in std::env::args().skip(1) {
                if let Ok(url) = Url::parse(&arg) {
                    if web_url(&url) {
                        let app2 = app.handle().clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            std::thread::sleep(std::time::Duration::from_millis(1200));
                            if let Some(chrome) = app2.get_webview("main") {
                                let payload = serde_json::to_string(&url.to_string()).unwrap_or_else(|_| "\"https://example.com\"".into());
                                let _ = chrome.eval(format!("window.dispatchEvent(new CustomEvent('drift-open-url',{{detail:{payload}}}))"));
                            }
                        });
                        break;
                    }
                }
            }
            // Built-in uBlock Origin Lite: install the bundled package once the
            // browsing profile exists, unless it is already loaded there.
            #[cfg(windows)]
            {
                let app=app.handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    tauri::async_runtime::block_on(async move {
                        let _=extensions::install_bundled(&app).await;
                    });
                });
            }
            // Test hook (like DRIFT_TEST_IPC): load an unpacked extension folder at
            // startup so automated tests need no native folder picker.
            #[cfg(windows)]
            if let Ok(folder)=std::env::var("DRIFT_TEST_EXTENSION") {
                let app=app.handle().clone();
                let path=std::path::PathBuf::from(folder);
                tauri::async_runtime::spawn_blocking(move || {
                    // Let Drift finish creating its own webviews first.
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    tauri::async_runtime::block_on(async move {
                        for _ in 0..40 {
                            if extensions::install_folder(&app,&path).await.is_ok() { break; }
                            std::thread::sleep(std::time::Duration::from_millis(250));
                        }
                    });
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![page_show,page_hide,page_drop,page_rect,page_back,page_forward,page_reload,page_state,shortcut_metadata,search_suggestions,page_capture,page_zoom,page_set_muted,page_print,page_tools::page_set_volume,page_tools::page_volume_state,import_bookmarks,drift_update_info,downloads::downloads_list,glyph::glyph_now_playing,glyph::glyph_control,extensions::extensions_list,extensions::extensions_install,extensions::extensions_install_webstore,extensions::extensions_remove,extensions::extensions_set_enabled,extensions::extensions_open_page,extensions::extensions_close_page,cookies::cookie_import_file,cookies::cookie_import_paste,cookies::cookie_import_confirm,cookies::cookie_import_cancel,cookies::cookie_backup,page_tools::page_find,page_tools::page_is_playing,external::ext_proto_list,external::ext_proto_forget,external::ext_proto_open,external::ext_proto_remember_open,external::ext_proto_cancel,external::set_default_browser,external::is_default_browser,external::open_default_apps_settings,page_cert_proceed,page_tools::page_set_zoom])
        .run(tauri::generate_context!()).expect("Drift could not start");
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn allowed_sites_and_search(){
        assert_eq!(destination("example.org").unwrap().host_str(),Some("example.org"));
        assert_eq!(destination("cats & dogs").unwrap().query_pairs().next().unwrap().1,"cats & dogs");
        assert_eq!(destination("cats & dogs").unwrap().host_str(),Some("www.google.com"));
    }
    #[test] fn suggestion_parsing(){
        assert_eq!(parse_suggestions(r#"["git",["github","git actions"]]"#),vec!["github","git actions"]);
        assert_eq!(parse_suggestions(r#"cb(["git",["git status"]])"#),vec!["git status"]);
        assert!(parse_suggestions("not json").is_empty());
        let google=suggestion_url("google","git hub").unwrap();
        assert_eq!(google.host_str(),Some("suggestqueries.google.com"));
        assert_eq!(google.query_pairs().find(|(k,_)|k=="q").map(|(_,v)|v.into_owned()),Some("git hub".into()));
        assert_eq!(suggestion_url("bing","x").unwrap().host_str(),Some("api.bing.com"));
        assert_eq!(suggestion_url("duckduckgo","x").unwrap().host_str(),Some("duckduckgo.com"));
        assert_eq!(suggestion_url("unknown","x").unwrap().host_str(),Some("suggestqueries.google.com"));
    }
    #[test] fn blocked_pages(){
        for u in ["file:///C:/Windows/system.ini","javascript:alert(1)","http://tauri.localhost","https://ipc.localhost","https://asset.localhost","http://127.0.0.1:1420","https://user:pass@example.com","https://ipc.localhost."] {
            assert!(destination(u).is_err(),"{u}");
        }
    }
}
