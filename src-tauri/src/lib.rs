use base64::Engine as _;
use serde::Serialize;
use std::net::UdpSocket;
use std::process::Command;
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

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SystemGlancePayload {
    online: bool,
    local_ip: String,
    battery_pct: Option<u8>,
    charging: bool,
    disk_free_gb: Option<f64>,
    disk_total_gb: Option<f64>,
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
    let clamped_logical = height.clamp(286, 1150) as f64;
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
fn open_target(target: String) -> Result<(), String> {
    let clean = target.trim();
    if clean.is_empty() {
        return Err("Target gol".into());
    }

    #[cfg(target_os = "windows")]
    {
        if clean.eq_ignore_ascii_case("terminal") {
            Command::new("wt.exe")
                .spawn()
                .or_else(|_| Command::new("cmd.exe").args(["/c", "start", "cmd.exe"]).spawn())
                .map_err(|e| e.to_string())?;
            return Ok(());
        }

        if clean.eq_ignore_ascii_case("vscode") {
            Command::new("code")
                .spawn()
                .map_err(|e| e.to_string())?;
            return Ok(());
        }

        if clean.eq_ignore_ascii_case("downloads") {
            let user_profile = std::env::var("USERPROFILE").map_err(|e| e.to_string())?;
            let dl_path = format!("{user_profile}\\Downloads");
            Command::new("explorer.exe")
                .arg(dl_path)
                .spawn()
                .map_err(|e| e.to_string())?;
            return Ok(());
        }

        Command::new("cmd.exe")
            .args(["/c", "start", "", clean])
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = clean;
        Err("Disponibil doar pe Windows".into())
    }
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
fn read_clipboard_text_win32() -> Option<String> {
    use std::ffi::c_void;

    type HWND = *mut c_void;
    type HANDLE = *mut c_void;
    type HGLOBAL = *mut c_void;
    const CF_UNICODETEXT: u32 = 13;

    unsafe extern "system" {
        fn OpenClipboard(hWndNewOwner: HWND) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(uFormat: u32) -> HANDLE;
        fn GlobalLock(hMem: HANDLE) -> *mut c_void;
        fn GlobalUnlock(hMem: HGLOBAL) -> i32;
    }

    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        if handle.is_null() {
            CloseClipboard();
            return None;
        }
        let ptr = GlobalLock(handle) as *const u16;
        if ptr.is_null() {
            CloseClipboard();
            return None;
        }

        let mut len = 0_usize;
        while *ptr.add(len) != 0 {
            len += 1;
            if len > 200_000 {
                break;
            }
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        let text = String::from_utf16_lossy(slice);
        GlobalUnlock(handle);
        CloseClipboard();

        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    }
}

#[cfg(target_os = "windows")]
fn write_clipboard_text_win32(text: &str) -> Result<(), String> {
    use std::ffi::c_void;

    type HWND = *mut c_void;
    type HANDLE = *mut c_void;
    type HGLOBAL = *mut c_void;
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;

    unsafe extern "system" {
        fn OpenClipboard(hWndNewOwner: HWND) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(uFormat: u32, hMem: HANDLE) -> HANDLE;
        fn GlobalAlloc(uFlags: u32, dwBytes: usize) -> HGLOBAL;
        fn GlobalLock(hMem: HANDLE) -> *mut c_void;
        fn GlobalUnlock(hMem: HGLOBAL) -> i32;
        fn GlobalFree(hMem: HGLOBAL) -> HGLOBAL;
    }

    let mut utf16: Vec<u16> = text.encode_utf16().collect();
    utf16.push(0);
    let byte_len = utf16.len() * std::mem::size_of::<u16>();

    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("Cannot open clipboard".into());
        }
        EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if hmem.is_null() {
            CloseClipboard();
            return Err("GlobalAlloc failed".into());
        }
        let dst = GlobalLock(hmem) as *mut u16;
        if dst.is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return Err("GlobalLock failed".into());
        }
        std::ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
        GlobalUnlock(hmem);

        if SetClipboardData(CF_UNICODETEXT, hmem).is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return Err("SetClipboardData failed".into());
        }
        CloseClipboard();
    }
    Ok(())
}

#[tauri::command]
fn set_clipboard_text(text: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        write_clipboard_text_win32(&text)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = text;
        Ok(())
    }
}

fn detect_local_ip() -> (bool, String) {
    if let Ok(socket) = UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("1.1.1.1:80").is_ok() {
            if let Ok(addr) = socket.local_addr() {
                return (true, addr.ip().to_string());
            }
        }
    }
    (false, "Offline".into())
}

#[cfg(target_os = "windows")]
fn read_power_and_disk() -> (Option<u8>, bool, Option<f64>, Option<f64>) {
    #[repr(C)]
    struct SYSTEM_POWER_STATUS {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    unsafe extern "system" {
        fn GetSystemPowerStatus(lpSystemPowerStatus: *mut SYSTEM_POWER_STATUS) -> i32;
        fn GetDiskFreeSpaceExW(
            lpDirectoryName: *const u16,
            lpFreeBytesAvailableToCaller: *mut u64,
            lpTotalNumberOfBytes: *mut u64,
            lpTotalNumberOfFreeBytes: *mut u64,
        ) -> i32;
    }

    let mut power = SYSTEM_POWER_STATUS {
        ac_line_status: 0,
        battery_flag: 0,
        battery_life_percent: 255,
        system_status_flag: 0,
        battery_life_time: 0,
        battery_full_life_time: 0,
    };

    let (battery_pct, charging) = unsafe {
        if GetSystemPowerStatus(&mut power) != 0 {
            let pct = if power.battery_life_percent <= 100 {
                Some(power.battery_life_percent)
            } else {
                None
            };
            let is_charging = power.ac_line_status == 1 || (power.battery_flag & 8) != 0;
            (pct, is_charging)
        } else {
            (None, false)
        }
    };

    let path: Vec<u16> = "C:\\\0".encode_utf16().collect();
    let mut free_bytes = 0_u64;
    let mut total_bytes = 0_u64;
    let mut total_free = 0_u64;

    let (disk_free_gb, disk_total_gb) = unsafe {
        if GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut free_bytes,
            &mut total_bytes,
            &mut total_free,
        ) != 0
            && total_bytes > 0
        {
            let gb = 1024.0 * 1024.0 * 1024.0;
            (
                Some((free_bytes as f64 / gb * 10.0).round() / 10.0),
                Some((total_bytes as f64 / gb * 10.0).round() / 10.0),
            )
        } else {
            (None, None)
        }
    };

    (battery_pct, charging, disk_free_gb, disk_total_gb)
}

#[cfg(not(target_os = "windows"))]
fn read_power_and_disk() -> (Option<u8>, bool, Option<f64>, Option<f64>) {
    (None, false, None, None)
}

#[tauri::command]
fn get_system_glance() -> SystemGlancePayload {
    let (online, local_ip) = detect_local_ip();
    let (battery_pct, charging, disk_free_gb, disk_total_gb) = read_power_and_disk();
    SystemGlancePayload {
        online,
        local_ip,
        battery_pct,
        charging,
        disk_free_gb,
        disk_total_gb,
    }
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

            #[cfg(target_os = "windows")]
            {
                let clip_handle = app.handle().clone();
                thread::spawn(move || {
                    let mut last_text = String::new();
                    loop {
                        if let Some(text) = read_clipboard_text_win32() {
                            if text != last_text {
                                last_text = text.clone();
                                let _ = clip_handle.emit("clipboard-update", text);
                            }
                        }
                        thread::sleep(Duration::from_millis(800));
                    }
                });
            }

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
            open_target,
            fetch_ics,
            set_clipboard_text,
            get_system_glance,
            media_action
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}