use super::{Action, NowPlaying, Playback, Source};
use std::hash::{DefaultHasher, Hash, Hasher};
use windows::{
    core::{Interface, PWSTR},
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as MediaProperties,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::DataReader,
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{
            eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2,
            IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
        },
        System::{
            Com::{CoCreateInstance, CLSCTX_ALL},
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION,
            },
            WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
        },
    },
};

struct Apartment;

impl Apartment {
    fn enter() -> Option<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED).ok()? };
        Some(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

fn glyph_id(id: &str) -> bool {
    id.eq_ignore_ascii_case("com.glyphmusic.glyph")
        || id.eq_ignore_ascii_case("glyph")
        || id
            .rsplit(['\\', '/'])
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case("glyph.exe"))
}

fn sessions() -> Option<impl Iterator<Item = (String, Session)>> {
    let sessions = Manager::RequestAsync()
        .ok()?
        .join()
        .ok()?
        .GetSessions()
        .ok()?;
    Some(sessions.into_iter().filter_map(|session| {
        let id = session.SourceAppUserModelId().ok()?.to_string_lossy();
        glyph_id(&id).then_some((id, session))
    }))
}

fn glyph_process(pid: u32, id: &str) -> bool {
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(handle);
        if result.is_err() {
            return false;
        }
        let path = String::from_utf16_lossy(&path[..length as usize]);
        if id.contains(['\\', '/']) {
            path.eq_ignore_ascii_case(id)
        } else {
            glyph_id(&path)
        }
    }
}

fn volumes(id: &str) -> Option<Vec<ISimpleAudioVolume>> {
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let endpoint = devices.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        let manager: IAudioSessionManager2 = endpoint.Activate(CLSCTX_ALL, None).ok()?;
        let sessions = manager.GetSessionEnumerator().ok()?;
        Some(
            (0..sessions.GetCount().ok()?)
                .filter_map(|index| {
                    let session = sessions.GetSession(index).ok()?;
                    let pid = session
                        .cast::<IAudioSessionControl2>()
                        .ok()?
                        .GetProcessId()
                        .ok()?;
                    if !glyph_process(pid, id) {
                        return None;
                    }
                    session.cast::<ISimpleAudioVolume>().ok()
                })
                .collect(),
        )
    }
}

fn read_artwork(metadata: &MediaProperties) -> Option<Vec<u8>> {
    let stream = metadata.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if !(1..=1024 * 1024).contains(&size) {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    if reader.LoadAsync(size as u32).ok()?.join().ok()? != size as u32 {
        return None;
    }
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}

fn artwork_update(bytes: &[u8], known_key: Option<&str>) -> (Option<String>, Option<String>) {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    let key = format!("{:016x}", hasher.finish());
    if known_key == Some(key.as_str()) {
        return (Some(key), None);
    }
    match crate::shortcut_metadata::image_data(bytes) {
        Some(image) => (Some(key), Some(image)),
        None => (None, None),
    }
}

pub(super) fn now_playing(previous: Option<&Source>, known_artwork: Option<&str>) -> Option<NowPlaying> {
    let _apartment = Apartment::enter()?;
    let mut paused = None;
    for (id, session) in sessions()? {
        let source = Source::Desktop(id.clone());
        let Some(info) = session.GetPlaybackInfo().ok() else {
            continue;
        };
        let status = info.PlaybackStatus().ok();
        let playing = status == Some(Status::Playing);
        if !playing && !(status == Some(Status::Paused) && previous == Some(&source)) {
            continue;
        }
        let Some(metadata) = session
            .TryGetMediaPropertiesAsync()
            .ok()
            .and_then(|op| op.join().ok())
        else {
            continue;
        };
        let title = metadata.Title().ok()?.to_string_lossy();
        if title.is_empty() {
            continue;
        }
        let controls = info.Controls().ok()?;
        let title: String = title.chars().take(256).collect();
        let artist: String = metadata
            .Artist()
            .map(|artist| artist.to_string_lossy().chars().take(256).collect())
            .unwrap_or_default();
        let album = metadata
            .AlbumTitle()
            .ok()
            .map(|album| album.to_string_lossy().chars().take(256).collect::<String>())
            .filter(|album| !album.is_empty());
        // Glyph can update the media title before updating the thumbnail.
        let known_key = known_artwork.filter(|_| previous == Some(&source));
        let (artwork_key, artwork) = read_artwork(&metadata)
            .map(|bytes| artwork_update(&bytes, known_key))
            .unwrap_or_default();
        let playback = Playback {
            title,
            artist,
            album,
            playing,
            previous: controls.IsPreviousEnabled().unwrap_or(false),
            next: controls.IsNextEnabled().unwrap_or(false),
            volume: volumes(&id).and_then(|volumes| {
                volumes
                    .iter()
                    .find_map(|v| unsafe { v.GetMasterVolume().ok().map(f64::from) })
            }),
            artwork,
            artwork_key,
        };
        let result = NowPlaying { source, playback };
        if playing {
            return Some(result);
        }
        paused = Some(result);
    }
    paused
}

#[cfg(test)]
mod tests {
    use super::artwork_update;

    #[test]
    fn artwork_updates_with_changed_contents_and_skips_repeats() {
        let old = b"\xff\xd8\xffold cover";
        let new = b"\xff\xd8\xffnew cover";
        let (old_key, old_image) = artwork_update(old, None);
        assert!(old_image.is_some());
        assert_eq!(artwork_update(old, old_key.as_deref()), (old_key.clone(), None));

        let (new_key, new_image) = artwork_update(new, old_key.as_deref());
        assert_ne!(new_key, old_key);
        assert!(new_image.is_some());
        assert_eq!(artwork_update(b"not an image", new_key.as_deref()), (None, None));
    }
}

pub(super) fn control(id: &str, action: Action, volume: Option<f64>) -> bool {
    let Some(_apartment) = Apartment::enter() else {
        return false;
    };
    let Some((_, session)) =
        sessions().and_then(|mut sessions| sessions.find(|(candidate, _)| candidate == id))
    else {
        return false;
    };
    let operation = match action {
        Action::Play => session.TryPlayAsync(),
        Action::Pause => session.TryPauseAsync(),
        Action::Previous => session.TrySkipPreviousAsync(),
        Action::Next => session.TrySkipNextAsync(),
        Action::Volume => {
            let Some(volume) = volume else { return false };
            let mut applied = false;
            for control in volumes(id).unwrap_or_default() {
                applied |= unsafe {
                    control
                        .SetMasterVolume(volume as f32, std::ptr::null())
                        .is_ok()
                };
            }
            return applied;
        }
    };
    operation
        .ok()
        .and_then(|operation| operation.join().ok())
        .unwrap_or(false)
}
