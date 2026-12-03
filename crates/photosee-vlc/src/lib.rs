pub mod ffi;

use anyhow::{anyhow, Result};
use ffi::{libvlc_instance_t, libvlc_media_player_t, LibVlcApi};
use image::{DynamicImage, RgbaImage};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::ffi::{c_void, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VlcPlaybackState {
    pub available: bool,
    pub is_playing: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub volume: i32,
    pub muted: bool,
    pub rate: f32,
    pub current_path: Option<String>,
    /// Raw libVLC state: 0 Idle, 1 Opening, 2 Buffering, 3 Playing, 4 Paused, 5 Stopped, 6 Ended, 7 Error
    pub state: i32,
    pub ended: bool,
    pub error: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Locate the bundled libVLC directory (packaged resource, dev resource, or system fallback).
pub fn locate_vlc_dir(extra_candidates: &[PathBuf]) -> Option<PathBuf> {
    for c in extra_candidates {
        if c.join("libvlc.dll").exists() {
            return Some(c.clone());
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for rel in ["vlc", "resources/vlc", "../resources/vlc", "../../src-tauri/resources/vlc"] {
                let p = dir.join(rel);
                if p.join("libvlc.dll").exists() {
                    return Some(p);
                }
            }
        }
    }
    for sys in [
        "src-tauri/resources/vlc",
        "C:\\Program Files\\VideoLAN\\VLC",
        "C:\\Program Files (x86)\\VideoLAN\\VLC",
    ] {
        let p = PathBuf::from(sys);
        if p.join("libvlc.dll").exists() {
            return Some(p);
        }
    }
    None
}

struct PlayerInner {
    api: Arc<LibVlcApi>,
    instance: *mut libvlc_instance_t,
    player: *mut libvlc_media_player_t,
    parent_hwnd: isize,
    child_hwnd: isize,
    current_path: Option<String>,
}

unsafe impl Send for PlayerInner {}

impl Drop for PlayerInner {
    fn drop(&mut self) {
        unsafe {
            self.api.libvlc_media_player_stop(self.player);
            self.api.libvlc_media_player_release(self.player);
            self.api.libvlc_release(self.instance);
        }
        if self.child_hwnd != 0 {
            destroy_overlay_hwnd(self.child_hwnd);
        }
    }
}

pub struct VlcController {
    api: Option<Arc<LibVlcApi>>,
    inner: Mutex<Option<PlayerInner>>,
    thumb_lock: Mutex<()>,
}

impl VlcController {
    pub fn new(extra_candidates: &[PathBuf]) -> Self {
        let api = locate_vlc_dir(extra_candidates).and_then(|dir| {
            match LibVlcApi::load(&dir) {
                Ok(a) => {
                    tracing::info!("Loaded libVLC from {}", dir.display());
                    Some(Arc::new(a))
                }
                Err(e) => {
                    tracing::warn!("Failed to load libVLC from {}: {}", dir.display(), e);
                    None
                }
            }
        });
        Self {
            api,
            inner: Mutex::new(None),
            thumb_lock: Mutex::new(()),
        }
    }

    pub fn is_available(&self) -> bool {
        self.api.is_some()
    }

    pub fn vlc_path(&self) -> Option<String> {
        self.api.as_ref().map(|a| a.vlc_dir.to_string_lossy().to_string())
    }

    fn ensure_player(&self, parent_hwnd: isize) -> Result<()> {
        let mut guard = self.inner.lock();
        if guard.is_some() {
            return Ok(());
        }
        let api = self
            .api
            .as_ref()
            .ok_or_else(|| anyhow!("libVLC runtime not loaded"))?
            .clone();

        let args = [
            CString::new("--no-video-title-show")?,
            CString::new("--quiet")?,
            CString::new("--no-osd")?,
            CString::new("--avcodec-hw=any")?,
        ];
        let ptrs: Vec<*const std::ffi::c_char> = args.iter().map(|s| s.as_ptr()).collect();

        let instance = unsafe { api.libvlc_new(ptrs.len() as i32, ptrs.as_ptr()) };
        if instance.is_null() {
            return Err(anyhow!("libvlc_new returned null"));
        }

        let player = unsafe { api.libvlc_media_player_new(instance) };
        if player.is_null() {
            unsafe { api.libvlc_release(instance) };
            return Err(anyhow!("libvlc_media_player_new returned null"));
        }

        let child_hwnd = match create_overlay_hwnd(parent_hwnd) {
            Ok(h) => h,
            Err(e) => {
                unsafe {
                    api.libvlc_media_player_release(player);
                    api.libvlc_release(instance);
                }
                return Err(e);
            }
        };
        unsafe {
            api.libvlc_media_player_set_hwnd(player, child_hwnd as *mut c_void);
            // Let mouse/keyboard fall through to our host window instead of VLC's internal window
            api.libvlc_video_set_mouse_input(player, 0);
            api.libvlc_video_set_key_input(player, 0);
        }

        *guard = Some(PlayerInner {
            api,
            instance,
            player,
            parent_hwnd,
            child_hwnd,
            current_path: None,
        });
        Ok(())
    }

    pub fn play_file(&self, parent_hwnd: isize, path: &str, bounds: PlayerBounds) -> Result<()> {
        self.ensure_player(parent_hwnd)?;
        let mut guard = self.inner.lock();
        let inner = guard.as_mut().ok_or_else(|| anyhow!("VLC player uninitialized"))?;
        inner.parent_hwnd = parent_hwnd;

        let c_path = CString::new(path)?;
        unsafe {
            let media = inner.api.libvlc_media_new_path(inner.instance, c_path.as_ptr());
            if media.is_null() {
                return Err(anyhow!("libvlc_media_new_path failed for {}", path));
            }
            inner.api.libvlc_media_player_set_media(inner.player, media);
            inner.api.libvlc_media_release(media);
            position_overlay_hwnd(inner.parent_hwnd, inner.child_hwnd, bounds, true);
            let rc = inner.api.libvlc_media_player_play(inner.player);
            if rc != 0 {
                return Err(anyhow!("libvlc_media_player_play returned error code {}", rc));
            }
        }
        inner.current_path = Some(path.to_string());
        Ok(())
    }

    pub fn set_bounds(&self, bounds: PlayerBounds, visible: bool) {
        if let Some(ref inner) = *self.inner.lock() {
            position_overlay_hwnd(inner.parent_hwnd, inner.child_hwnd, bounds, visible);
        }
    }

    pub fn hide(&self) {
        if let Some(ref inner) = *self.inner.lock() {
            hide_child_hwnd(inner.child_hwnd);
        }
    }

    pub fn set_pause(&self, paused: bool) {
        if let Some(ref inner) = *self.inner.lock() {
            unsafe {
                let st = inner.api.libvlc_media_player_get_state(inner.player);
                if !paused && (st == 5 || st == 6 || st == 7) {
                    // Stopped / Ended / Error: restart playback from the beginning
                    if inner.current_path.is_some() {
                        inner.api.libvlc_media_player_stop(inner.player);
                        inner.api.libvlc_media_player_play(inner.player);
                    }
                    return;
                }
                inner
                    .api
                    .libvlc_media_player_set_pause(inner.player, if paused { 1 } else { 0 });
            }
        }
    }

    pub fn stop(&self) {
        if let Some(ref mut inner) = *self.inner.lock() {
            unsafe {
                inner.api.libvlc_media_player_stop(inner.player);
            }
            hide_child_hwnd(inner.child_hwnd);
            inner.current_path = None;
        }
    }

    pub fn seek_ms(&self, ms: i64) {
        if let Some(ref inner) = *self.inner.lock() {
            unsafe {
                inner.api.libvlc_media_player_set_time(inner.player, ms.max(0));
            }
        }
    }

    pub fn set_volume(&self, volume: i32) {
        if let Some(ref inner) = *self.inner.lock() {
            unsafe {
                inner
                    .api
                    .libvlc_audio_set_volume(inner.player, volume.clamp(0, 150));
            }
        }
    }

    pub fn set_muted(&self, muted: bool) {
        if let Some(ref inner) = *self.inner.lock() {
            unsafe {
                inner
                    .api
                    .libvlc_audio_set_mute(inner.player, if muted { 1 } else { 0 });
            }
        }
    }

    pub fn set_rate(&self, rate: f32) {
        if let Some(ref inner) = *self.inner.lock() {
            unsafe {
                inner
                    .api
                    .libvlc_media_player_set_rate(inner.player, rate.clamp(0.25, 4.0));
            }
        }
    }

    pub fn get_state(&self) -> VlcPlaybackState {
        let available = self.is_available();
        let guard = self.inner.lock();
        if let Some(ref inner) = *guard {
            unsafe {
                let st = inner.api.libvlc_media_player_get_state(inner.player);
                VlcPlaybackState {
                    state: st,
                    ended: st == 6,
                    error: st == 7,
                    available,
                    is_playing: inner.api.libvlc_media_player_is_playing(inner.player) != 0,
                    position_ms: inner.api.libvlc_media_player_get_time(inner.player).max(0),
                    duration_ms: inner.api.libvlc_media_player_get_length(inner.player).max(0),
                    volume: inner.api.libvlc_audio_get_volume(inner.player).clamp(0, 150),
                    muted: inner.api.libvlc_audio_get_mute(inner.player) > 0,
                    rate: inner.api.libvlc_media_player_get_rate(inner.player),
                    current_path: inner.current_path.clone(),
                }
            }
        } else {
            VlcPlaybackState {
                available,
                is_playing: false,
                position_ms: 0,
                duration_ms: 0,
                volume: 80,
                muted: false,
                rate: 1.0,
                current_path: None,
                state: 0,
                ended: false,
                error: false,
            }
        }
    }

    /// Headless video poster frame extraction via libVLC vmem callbacks (no FFmpeg required).
    pub fn extract_video_frame(&self, path: &Path) -> Result<(DynamicImage, i64)> {
        let _serial = self.thumb_lock.lock();
        let api = self
            .api
            .as_ref()
            .ok_or_else(|| anyhow!("libVLC not available for video thumbnail"))?;

        let args = [
            CString::new("--no-audio")?,
            CString::new("--no-video-title-show")?,
            CString::new("--quiet")?,
            CString::new("--vout=vmem")?,
        ];
        let ptrs: Vec<*const std::ffi::c_char> = args.iter().map(|s| s.as_ptr()).collect();
        let inst = unsafe { api.libvlc_new(ptrs.len() as i32, ptrs.as_ptr()) };
        if inst.is_null() {
            return Err(anyhow!("Failed to create headless libVLC instance"));
        }

        let mp = unsafe { api.libvlc_media_player_new(inst) };
        if mp.is_null() {
            unsafe { api.libvlc_release(inst) };
            return Err(anyhow!("Failed to create headless libVLC player"));
        }

        let c_path = CString::new(path.to_string_lossy().as_ref())?;
        let media = unsafe { api.libvlc_media_new_path(inst, c_path.as_ptr()) };
        if media.is_null() {
            unsafe {
                api.libvlc_media_player_release(mp);
                api.libvlc_release(inst);
            }
            return Err(anyhow!("libvlc_media_new_path failed"));
        }

        let w = 480u32;
        let h = 270u32;
        let mut ctx = Box::new(FrameCaptureCtx {
            buf: vec![0u8; (w * h * 4) as usize],
            captured: AtomicBool::new(false),
            frames_seen: std::sync::atomic::AtomicU32::new(0),
        });
        let ctx_ptr = (&mut *ctx as *mut FrameCaptureCtx) as *mut c_void;

        let chroma = CString::new("RGBA")?;
        unsafe {
            api.libvlc_media_player_set_media(mp, media);
            api.libvlc_media_release(media);
            api.libvlc_video_set_callbacks(mp, vmem_lock, vmem_unlock, vmem_display, ctx_ptr);
            api.libvlc_video_set_format(mp, chroma.as_ptr(), w, h, w * 4);
            api.libvlc_media_player_play(mp);
        }

        let start = Instant::now();
        let mut sought = false;
        let mut duration_ms = 0i64;
        while start.elapsed() < Duration::from_millis(2500) {
            let len = unsafe { api.libvlc_media_player_get_length(mp) };
            if len > 0 {
                duration_ms = len;
                if !sought && len > 2000 {
                    unsafe { api.libvlc_media_player_set_position(mp, 0.1) };
                    sought = true;
                }
            }
            if ctx.captured.load(Ordering::Acquire) && (sought || start.elapsed() > Duration::from_millis(450)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }

        unsafe {
            api.libvlc_media_player_stop(mp);
            api.libvlc_media_player_release(mp);
            api.libvlc_release(inst);
        }

        if !ctx.captured.load(Ordering::Acquire) {
            return Err(anyhow!("Timed out extracting video frame via libVLC"));
        }

        let rgba = RgbaImage::from_raw(w, h, ctx.buf)
            .ok_or_else(|| anyhow!("Invalid RGBA buffer from libVLC"))?;
        Ok((DynamicImage::ImageRgba8(rgba), duration_ms))
    }
}

struct FrameCaptureCtx {
    buf: Vec<u8>,
    captured: AtomicBool,
    frames_seen: std::sync::atomic::AtomicU32,
}

unsafe extern "C" fn vmem_lock(opaque: *mut c_void, planes: *mut *mut c_void) -> *mut c_void {
    let ctx = &mut *(opaque as *mut FrameCaptureCtx);
    *planes = ctx.buf.as_mut_ptr() as *mut c_void;
    std::ptr::null_mut()
}

unsafe extern "C" fn vmem_unlock(
    opaque: *mut c_void,
    _picture: *mut c_void,
    _planes: *const *mut c_void,
) {
    let ctx = &*(opaque as *const FrameCaptureCtx);
    let n = ctx.frames_seen.fetch_add(1, Ordering::Relaxed) + 1;
    if n >= 2 {
        ctx.captured.store(true, Ordering::Release);
    }
}

unsafe extern "C" fn vmem_display(_opaque: *mut c_void, _picture: *mut c_void) {}

#[cfg(windows)]
unsafe extern "system" fn vlc_host_wnd_proc(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    use windows::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, PostQuitMessage, MA_NOACTIVATE, WM_DESTROY, WM_MOUSEACTIVATE,
    };
    match msg {
        // Never steal activation/focus from the WebView (keyboard shortcuts keep working)
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Creates the libVLC host window on a DEDICATED UI thread with its own message pump.
///
/// Why: libVLC's Win32 vout creates its own child window inside our host from its internal
/// event thread. If the host is owned by the Tauri main thread, `libvlc_media_player_stop`
/// (or any call that blocks the main thread while VLC destroys its child window) deadlocks,
/// because VLC waits for the main thread to process WM_PARENTNOTIFY / size messages.
/// A dedicated pumping thread guarantees VLC can always talk to its parent window.
#[cfg(windows)]
fn create_overlay_hwnd(parent_hwnd: isize) -> Result<isize> {
    use windows::core::w;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, GetMessageW, RegisterClassW, TranslateMessage, MSG,
        WNDCLASSW, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE, WS_EX_NOPARENTNOTIFY,
        WS_EX_TOOLWINDOW, WS_POPUP,
    };

    let (tx, rx) = std::sync::mpsc::channel::<std::result::Result<isize, String>>();
    std::thread::Builder::new()
        .name("photosee-vlc-host".into())
        .spawn(move || unsafe {
            let class_name = w!("PhotoSeeVlcOverlayWindow");
            let hinstance = match GetModuleHandleW(None) {
                Ok(h) => h,
                Err(e) => {
                    let _ = tx.send(Err(e.to_string()));
                    return;
                }
            };
            static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);
            if !CLASS_REGISTERED.swap(true, Ordering::SeqCst) {
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(vlc_host_wnd_proc),
                    hInstance: hinstance.into(),
                    lpszClassName: class_name,
                    hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                    ..Default::default()
                };
                RegisterClassW(&wc);
            }
            // Owned WS_POPUP stays above the WebView2 composition surface without stealing focus
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_NOPARENTNOTIFY,
                class_name,
                w!(""),
                WS_POPUP | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                0,
                0,
                1,
                1,
                HWND(parent_hwnd as *mut c_void),
                None,
                hinstance,
                None,
            );
            match hwnd {
                Ok(h) => {
                    let _ = tx.send(Ok(h.0 as isize));
                }
                Err(e) => {
                    let _ = tx.send(Err(e.to_string()));
                    return;
                }
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })?;

    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(h)) => Ok(h),
        Ok(Err(e)) => Err(anyhow!("Failed to create VLC host window: {}", e)),
        Err(_) => Err(anyhow!("Timed out creating VLC host window")),
    }
}

#[cfg(windows)]
fn destroy_overlay_hwnd(hwnd: isize) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    unsafe {
        // DestroyWindow must run on the owning thread; WM_CLOSE -> DefWindowProc -> DestroyWindow
        let _ = PostMessageW(HWND(hwnd as *mut c_void), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

#[cfg(windows)]
fn position_overlay_hwnd(parent_hwnd: isize, hwnd: isize, bounds: PlayerBounds, visible: bool) {
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{
        IsIconic, SetWindowPos, HWND_TOP, SWP_ASYNCWINDOWPOS, SWP_HIDEWINDOW, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    };
    unsafe {
        let h = HWND(hwnd as *mut c_void);
        let parent = HWND(parent_hwnd as *mut c_void);
        if visible && bounds.width > 10 && bounds.height > 10 && !IsIconic(parent).as_bool() {
            let mut pt = POINT {
                x: bounds.x,
                y: bounds.y,
            };
            let _ = ClientToScreen(parent, &mut pt);
            let _ = SetWindowPos(
                h,
                HWND_TOP,
                pt.x,
                pt.y,
                bounds.width,
                bounds.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS,
            );
        } else {
            let _ = SetWindowPos(
                h,
                None,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_HIDEWINDOW | SWP_ASYNCWINDOWPOS,
            );
        }
    }
}

#[cfg(windows)]
fn hide_child_hwnd(hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SW_HIDE};
    unsafe {
        let _ = ShowWindowAsync(HWND(hwnd as *mut c_void), SW_HIDE);
    }
}

#[cfg(not(windows))]
fn create_overlay_hwnd(_parent_hwnd: isize) -> Result<isize> {
    Ok(0)
}

#[cfg(not(windows))]
fn destroy_overlay_hwnd(_hwnd: isize) {}

#[cfg(not(windows))]
fn position_overlay_hwnd(_parent_hwnd: isize, _hwnd: isize, _bounds: PlayerBounds, _visible: bool) {}

#[cfg(not(windows))]
fn hide_child_hwnd(_hwnd: isize) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_libvlc_loads_cleanly() {
        let candidate = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("src-tauri")
            .join("resources")
            .join("vlc");
        let ctrl = VlcController::new(&[candidate]);
        assert!(
            ctrl.is_available(),
            "Expected bundled libVLC runtime to load from src-tauri/resources/vlc"
        );
        println!("Loaded bundled libVLC from: {:?}", ctrl.vlc_path());
    }

    /// Real playback smoke test: owner window on this thread, play from a worker thread
    /// (like a Tauri async command), then `stop()` from the window-owning thread — the
    /// exact scenario that used to deadlock. Run with:
    /// `PHOTOSEE_TEST_VIDEO=<path> cargo test -p photosee-vlc -- --ignored --nocapture`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_playback_and_stop_without_deadlock() {
        use windows::core::w;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, PeekMessageW, TranslateMessage,
            MSG, PM_REMOVE, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        };
        let Ok(video) = std::env::var("PHOTOSEE_TEST_VIDEO") else {
            println!("PHOTOSEE_TEST_VIDEO not set, skipping");
            return;
        };
        let candidate = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("src-tauri")
            .join("resources")
            .join("vlc");
        let ctrl = Arc::new(VlcController::new(&[candidate]));
        assert!(ctrl.is_available());

        let owner = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("PhotoSee VLC test owner"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                100,
                100,
                800,
                500,
                None,
                None,
                None,
                None,
            )
            .expect("owner window")
        };
        let owner_isize = owner.0 as isize;
        let pump = |ms: u64| {
            let until = Instant::now() + Duration::from_millis(ms);
            while Instant::now() < until {
                unsafe {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        };

        let c2 = Arc::clone(&ctrl);
        let v2 = video.clone();
        let worker = std::thread::spawn(move || {
            c2.play_file(
                owner_isize,
                &v2,
                PlayerBounds { x: 0, y: 0, width: 640, height: 360 },
            )
        });
        let mut reached_playing = false;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(6) {
            pump(100);
            if worker.is_finished() {
                let st = ctrl.get_state();
                if st.state == 3 && st.position_ms > 300 {
                    reached_playing = true;
                    println!("playing: pos={}ms dur={}ms", st.position_ms, st.duration_ms);
                    break;
                }
            }
        }
        worker.join().unwrap().expect("play_file");
        assert!(reached_playing, "video never reached Playing state: {:?}", ctrl.get_state());

        // Pause / resume / seek
        ctrl.set_pause(true);
        pump(300);
        assert_eq!(ctrl.get_state().state, 4, "expected Paused");
        ctrl.set_pause(false);
        pump(300);
        ctrl.seek_ms(1000);
        pump(300);

        // Stop from the window-owning thread (old deadlock scenario)
        let t = Instant::now();
        ctrl.stop();
        let took = t.elapsed();
        println!("stop() took {:?}", took);
        assert!(took < Duration::from_secs(3), "stop() blocked too long: {:?}", took);

        // Play a second time (navigation to the next video)
        let c3 = Arc::clone(&ctrl);
        let worker = std::thread::spawn(move || {
            c3.play_file(owner_isize, &video, PlayerBounds { x: 0, y: 0, width: 640, height: 360 })
        });
        pump(1500);
        worker.join().unwrap().expect("second play_file");
        let st2 = ctrl.get_state().state;
        assert!(st2 == 3 || st2 == 6, "second playback failed, state={}", st2);
        // Ended -> pressing play must restart from the beginning
        let wait = Instant::now();
        while ctrl.get_state().state != 6 && wait.elapsed() < Duration::from_secs(8) {
            pump(100);
        }
        if ctrl.get_state().state == 6 {
            ctrl.set_pause(false);
            pump(400);
            let st3 = ctrl.get_state().state;
            println!("after replay state={}", st3);
            assert!(matches!(st3, 1 | 2 | 3 | 6), "replay after end failed, state={}", st3);
        }
        ctrl.stop();
        unsafe {
            let _ = DestroyWindow(owner);
        }
    }
}
