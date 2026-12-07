use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Webview};

#[cfg(windows)]
mod desktop;

pub const WEB_INIT: &str = include_str!("glyph_web.js");

#[derive(Serialize, Deserialize)]
struct Playback {
    title: String,
    artist: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    album: Option<String>,
    playing: bool,
    previous: bool,
    next: bool,
    volume: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    artwork: Option<String>,
    #[serde(default, rename = "artworkKey", skip_serializing_if = "Option::is_none")]
    artwork_key: Option<String>,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", content = "id", rename_all = "lowercase")]
pub enum Source {
    Web(u32),
    Desktop(String),
}

#[derive(Serialize)]
pub struct NowPlaying {
    source: Source,
    #[serde(flatten)]
    playback: Playback,
}

#[derive(Copy, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Play,
    Pause,
    Previous,
    Next,
    Volume,
}

fn is_player(url: &url::Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("glyph.my")
        && url.port().is_none()
        && (url.path() == "/web" || url.path().starts_with("/web/"))
}

fn player_tab(app: &AppHandle, id: u32) -> Option<Webview> {
    let page = app.get_webview(&super::tab_label(id))?;
    page.url().ok().filter(is_player)?;
    Some(page)
}

async fn web_eval(page: &Webview, expression: String) -> Option<String> {
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    page.eval_with_callback(
        format!("window.__driftGlyph?.({expression}) ?? null"),
        move |value| {
            let _ = send.try_send(value);
        },
    )
    .ok()?;
    tauri::async_runtime::spawn_blocking(move || {
        receive
            .recv_timeout(std::time::Duration::from_millis(750))
            .ok()
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
pub async fn glyph_now_playing(
    caller: Webview,
    app: AppHandle,
    tab_ids: Vec<u32>,
    previous: Option<Source>,
    known_artwork: Option<String>,
) -> Result<Option<NowPlaying>, String> {
    super::caller_ok(&caller)?;
    let mut paused = None;
    for id in tab_ids {
        let Some(page) = player_tab(&app, id) else {
            continue;
        };
        let Some(json) = web_eval(&page, String::new()).await else {
            continue;
        };
        let Ok(playback) = serde_json::from_str::<Playback>(&json) else {
            continue;
        };
        let source = Source::Web(id);
        if playback.playing {
            return Ok(Some(NowPlaying { source, playback }));
        }
        if previous.as_ref() == Some(&source) {
            paused = Some(NowPlaying { source, playback });
        }
    }

    #[cfg(windows)]
    if let Some(desktop) =
        tauri::async_runtime::spawn_blocking(move || desktop::now_playing(previous.as_ref(), known_artwork.as_deref()))
            .await
            .ok()
            .flatten()
    {
        return Ok(Some(desktop));
    }
    #[cfg(not(windows))]
    let _ = known_artwork;
    Ok(paused)
}

#[tauri::command]
pub async fn glyph_control(
    caller: Webview,
    app: AppHandle,
    source: Source,
    action: Action,
    volume: Option<f64>,
) -> Result<(), String> {
    super::caller_ok(&caller)?;
    if matches!(action, Action::Volume) && !volume.is_some_and(|value| (0.0..=1.0).contains(&value))
    {
        return Err("Invalid Glyph volume.".into());
    }
    let applied = match source {
        Source::Web(id) => {
            let page = player_tab(&app, id).ok_or("The Glyph tab is no longer open.")?;
            let arguments = format!(
                "{},{}",
                serde_json::to_string(&action).map_err(|error| error.to_string())?,
                serde_json::to_string(&volume).map_err(|error| error.to_string())?
            );
            web_eval(&page, arguments).await.as_deref() == Some("true")
        }
        #[cfg(windows)]
        Source::Desktop(id) => {
            tauri::async_runtime::spawn_blocking(move || desktop::control(&id, action, volume))
                .await
                .unwrap_or(false)
        }
        #[cfg(not(windows))]
        Source::Desktop(_) => false,
    };
    applied
        .then_some(())
        .ok_or_else(|| "Glyph couldn’t apply that control.".into())
}
