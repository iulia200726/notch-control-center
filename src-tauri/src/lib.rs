use base64::Engine as _;
use serde::Serialize;
use std::thread;
use std::time::Duration;
use tauri::{Emitter, Manager, PhysicalPosition, PhysicalSize};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MediaPayload {
    title: String,
    artist: String,
    source: String,
    is_playing: bool,
    thumbnail: Option<String>,
}

#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg(target_os = "windows")]
fn raise_above_taskbar(window: &tauri::WebviewWindow) {
    use std::ffi::c_void;

    type HWND = *mut c_void;
    const HWND_TOPMOST: HWND = -1_isize as HWND;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;

    unsafe extern "system" {
        fn SetWindowPos(
            hWnd: HWND,
            hWndInsertAfter: HWND,
            X: i32,
            Y: i32,
            cx: i32,
            cy: i32,
            uFlags: u32,
        ) -> i32;
    }

    if let Ok(raw_hwnd) = window.hwnd() {
        let hwnd = raw_hwnd.0 as HWND;
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn raise_above_taskbar(_window: &tauri::WebviewWindow) {}

#[tauri::command]
fn set_click_through(app: tauri::AppHandle, ignore: bool) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        window
            .set_ignore_cursor_events(ignore)
            .map_err(|e| e.to_string())?;
        if !ignore {
            raise_above_taskbar(&window);
        }
    }
    Ok(())
}

#[tauri::command]
fn resize_notch(app: tauri::AppHandle, height: u32) -> Result<(), String> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };

    let scale = window.scale_factor().unwrap_or(1.0);
    let clamped_logical = height.clamp(286, 950) as f64;
    let target_h = (clamped_logical * scale).round() as u32;

    let current_size = window.outer_size().map_err(|e| e.to_string())?;
    let target_w = current_size.width.max((500.0 * scale).round() as u32);

    let (base_x, screen_bottom) = if let Ok(Some(monitor)) = window.primary_monitor() {
        let pos = monitor.position();
        let size = monitor.size();
        (pos.x, pos.y + size.height as i32)
    } else {
        let cur_pos = window.outer_position().map_err(|e| e.to_string())?;
        (cur_pos.x, cur_pos.y + current_size.height as i32)
    };

    let target_y = screen_bottom - target_h as i32;

    window
        .set_size(PhysicalSize::new(target_w, target_h))
        .map_err(|e| e.to_string())?;
    window
        .set_position(PhysicalPosition::new(base_x, target_y))
        .map_err(|e| e.to_string())?;

    raise_above_taskbar(&window);
    Ok(())
}

#[tauri::command]
fn fetch_ics(url: String) -> Result<String, String> {
    let normalized = if let Some(rest) = url.trim().strip_prefix("webcal://") {
        format!("https://{rest}")
    } else {
        url.trim().to_string()
    };

    if !normalized.starts_with("https://") {
        return Err("URL invalid".into());
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(&normalized)
        .send()
        .map_err(|e| e.to_string())?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }

    resp.text().map_err(|e| e.to_string())
}

#[cfg(target_os = "windows")]
fn read_thumbnail_data_url(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<String> {
    use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};

    let thumb_ref = props.Thumbnail().ok()?;
    let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 5_000_000 {
        return None;
    }

    let len = size as u32;
    let buffer = Buffer::Create(len).ok()?;
    let input = stream.GetInputStreamAt(0).ok()?;
    input
        .ReadAsync(&buffer, len, InputStreamOptions::None)
        .ok()?
        .get()
        .ok()?;

    let reader = DataReader::FromBuffer(&buffer).ok()?;
    let read_len = reader.UnconsumedBufferLength().ok()? as usize;
    if read_len == 0 {
        return None;
    }

    let mut bytes = vec![0_u8; read_len];
    reader.ReadBytes(&mut bytes).ok()?;

    let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(b"RIFF") && bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/jpeg"
    };

    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Some(format!("data:{mime};base64,{b64}"))
}

#[cfg(target_os = "windows")]
fn read_media_session() -> MediaPayload {
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    };

    let fallback = MediaPayload {
        title: "Nothing playing".into(),
        artist: "Play Spotify, Apple Music, or YouTube".into(),
        source: "Media".into(),
        is_playing: false,
        thumbnail: None,
    };

    let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else {
        return fallback;
    };
    let Ok(manager) = op.get() else {
        return fallback;
    };
    let Ok(session) = manager.GetCurrentSession() else {
        return fallback;
    };

    let source = session
        .SourceAppUserModelId()
        .map(|s| s.to_string())
        .unwrap_or_else(|_| "Media".into());

    let is_playing = session
        .GetPlaybackInfo()
        .and_then(|p| p.PlaybackStatus())
        .map(|status| status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        .unwrap_or(false);

    let Ok(props_op) = session.TryGetMediaPropertiesAsync() else {
        return MediaPayload {
            title: "Nothing playing".into(),
            artist: String::new(),
            source,
            is_playing,
            thumbnail: None,
        };
    };
    let Ok(props) = props_op.get() else {
        return MediaPayload {
            title: "Nothing playing".into(),
            artist: String::new(),
            source,
            is_playing,
            thumbnail: None,
        };
    };

    let title = props
        .Title()
        .map(|s| s.to_string())
        .unwrap_or_else(|_| "Nothing playing".into());
    let artist = props.Artist().map(|s| s.to_string()).unwrap_or_default();
    let thumbnail = read_thumbnail_data_url(&props);

    MediaPayload {
        title: if title.is_empty() {
            "Nothing playing".into()
        } else {
            title
        },
        artist,
        source,
        is_playing,
        thumbnail,
    }
}

#[cfg(not(target_os = "windows"))]
fn read_media_session() -> MediaPayload {
    MediaPayload {
        title: "Nothing playing".into(),
        artist: "Windows SMTC only".into(),
        source: "Media".into(),
        is_playing: false,
        thumbnail: None,
    }
}

#[tauri::command]
fn media_action(action: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager;

        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .map_err(|e| e.to_string())?
            .get()
            .map_err(|e| e.to_string())?;
        let session = manager
            .GetCurrentSession()
            .map_err(|e| e.to_string())?;

        match action.as_str() {
            "play_pause" => {
                session
                    .TryTogglePlayPauseAsync()
                    .map_err(|e| e.to_string())?
                    .get()
                    .map_err(|e| e.to_string())?;
            }
            "next" => {
                session
                    .TrySkipNextAsync()
                    .map_err(|e| e.to_string())?
                    .get()
                    .map_err(|e| e.to_string())?;
            }
            "prev" => {
                session
                    .TrySkipPreviousAsync()
                    .map_err(|e| e.to_string())?
                    .get()
                    .map_err(|e| e.to_string())?;
            }
            _ => return Err("Unknown media action".into()),
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn cursor_pos() -> Option<(i32, i32)> {
    #[repr(C)]
    struct POINT {
        x: i32,
        y: i32,
    }
    unsafe extern "system" {
        fn GetCursorPos(lpPoint: *mut POINT) -> i32;
    }
    let mut pt = POINT { x: 0, y: 0 };
    let ok = unsafe { GetCursorPos(&mut pt) };
    if ok != 0 { Some((pt.x, pt.y)) } else { None }
}

#[cfg(not(target_os = "windows"))]
fn cursor_pos() -> Option<(i32, i32)> {
    None
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let mut zone_x = 0_i32;
            let mut zone_w = 340_i32;
            let mut screen_bottom = 1080_i32;

            if let Some(window) = app.get_webview_window("main") {
                if let Ok(Some(monitor)) = window.primary_monitor() {
                    let pos = monitor.position();
                    let size = monitor.size();
                    let win_size = window.outer_size().unwrap_or_default();

                    let x = pos.x;
                    let y = pos.y + size.height as i32 - win_size.height as i32;
                    let _ = window.set_position(PhysicalPosition::new(x, y));

                    zone_x = pos.x;
                    zone_w = (size.width as i32 / 5).max(260);
                    screen_bottom = pos.y + size.height as i32;
                }
                raise_above_taskbar(&window);
                let _ = window.set_ignore_cursor_events(true);
            }

            let media_handle = app.handle().clone();
            thread::spawn(move || {
                let mut last_key = String::new();
                loop {
                    let payload = read_media_session();
                    let thumb_len = payload.thumbnail.as_ref().map(|s| s.len()).unwrap_or(0);
                    let key = format!(
                        "{}|{}|{}|{}|{}",
                        payload.title, payload.artist, payload.source, payload.is_playing, thumb_len
                    );
                    if key != last_key {
                        last_key = key;
                        let _ = media_handle.emit("media-update", payload);
                    }
                    thread::sleep(Duration::from_millis(800));
                }
            });

            let hover_handle = app.handle().clone();
            thread::spawn(move || {
                let mut was_in_trigger = false;
                let mut tick = 0_u8;
                loop {
                    thread::sleep(Duration::from_millis(60));
                    tick = tick.wrapping_add(1);

                    if let Some((cx, cy)) = cursor_pos() {
                        let in_trigger = cx >= zone_x
                            && cx <= zone_x + zone_w
                            && cy >= screen_bottom - 64
                            && cy <= screen_bottom;

                        if in_trigger != was_in_trigger {
                            was_in_trigger = in_trigger;
                            let _ = hover_handle.emit("taskbar-hover", in_trigger);
                        }
                    }

                    if tick % 50 == 0 {
                        if let Some(window) = hover_handle.get_webview_window("main") {
                            raise_above_taskbar(&window);
                        }
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            greet,
            set_click_through,
            resize_notch,
            media_action,
            fetch_ics
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}