#![allow(non_camel_case_types, dead_code)]

use anyhow::{anyhow, Context, Result};
use libloading::{Library, Symbol};
use std::ffi::{c_char, c_int, c_uint, c_void};
use std::path::{Path, PathBuf};

pub type libvlc_instance_t = c_void;
pub type libvlc_media_t = c_void;
pub type libvlc_media_player_t = c_void;

pub type libvlc_video_lock_cb =
    unsafe extern "C" fn(opaque: *mut c_void, planes: *mut *mut c_void) -> *mut c_void;
pub type libvlc_video_unlock_cb =
    unsafe extern "C" fn(opaque: *mut c_void, picture: *mut c_void, planes: *const *mut c_void);
pub type libvlc_video_display_cb = unsafe extern "C" fn(opaque: *mut c_void, picture: *mut c_void);

pub struct LibVlcApi {
    _core_lib: Option<Library>,
    lib: Library,
    pub vlc_dir: PathBuf,
}

unsafe impl Send for LibVlcApi {}
unsafe impl Sync for LibVlcApi {}

impl LibVlcApi {
    pub fn load(vlc_dir: &Path) -> Result<Self> {
        let core_dll = vlc_dir.join("libvlccore.dll");
        let vlc_dll = vlc_dir.join("libvlc.dll");
        if !vlc_dll.exists() {
            return Err(anyhow!("libvlc.dll not found in {}", vlc_dir.display()));
        }

        let plugins_dir = vlc_dir.join("plugins");
        if plugins_dir.exists() {
            std::env::set_var("VLC_PLUGIN_PATH", &plugins_dir);
        }

        unsafe {
            let core_lib = if core_dll.exists() {
                Some(Library::new(&core_dll).context("Failed to load libvlccore.dll")?)
            } else {
                None
            };
            let lib = Library::new(&vlc_dll).context("Failed to load libvlc.dll")?;
            Ok(Self {
                _core_lib: core_lib,
                lib,
                vlc_dir: vlc_dir.to_path_buf(),
            })
        }
    }

    pub unsafe fn libvlc_new(&self, argc: c_int, argv: *const *const c_char) -> *mut libvlc_instance_t {
        let f: Symbol<unsafe extern "C" fn(c_int, *const *const c_char) -> *mut libvlc_instance_t> =
            self.lib.get(b"libvlc_new\0").expect("libvlc_new missing");
        f(argc, argv)
    }

    pub unsafe fn libvlc_release(&self, inst: *mut libvlc_instance_t) {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_instance_t)> =
            self.lib.get(b"libvlc_release\0").expect("libvlc_release missing");
        f(inst)
    }

    pub unsafe fn libvlc_media_new_path(
        &self,
        inst: *mut libvlc_instance_t,
        path: *const c_char,
    ) -> *mut libvlc_media_t {
        let f: Symbol<
            unsafe extern "C" fn(*mut libvlc_instance_t, *const c_char) -> *mut libvlc_media_t,
        > = self
            .lib
            .get(b"libvlc_media_new_path\0")
            .expect("libvlc_media_new_path missing");
        f(inst, path)
    }

    pub unsafe fn libvlc_media_release(&self, media: *mut libvlc_media_t) {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_t)> = self
            .lib
            .get(b"libvlc_media_release\0")
            .expect("libvlc_media_release missing");
        f(media)
    }

    pub unsafe fn libvlc_media_player_new(
        &self,
        inst: *mut libvlc_instance_t,
    ) -> *mut libvlc_media_player_t {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_instance_t) -> *mut libvlc_media_player_t> =
            self.lib
                .get(b"libvlc_media_player_new\0")
                .expect("libvlc_media_player_new missing");
        f(inst)
    }

    pub unsafe fn libvlc_media_player_set_media(
        &self,
        mp: *mut libvlc_media_player_t,
        media: *mut libvlc_media_t,
    ) {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t, *mut libvlc_media_t)> =
            self.lib
                .get(b"libvlc_media_player_set_media\0")
                .expect("libvlc_media_player_set_media missing");
        f(mp, media)
    }

    pub unsafe fn libvlc_media_player_release(&self, mp: *mut libvlc_media_player_t) {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t)> = self
            .lib
            .get(b"libvlc_media_player_release\0")
            .expect("libvlc_media_player_release missing");
        f(mp)
    }

    pub unsafe fn libvlc_media_player_set_hwnd(
        &self,
        mp: *mut libvlc_media_player_t,
        drawable: *mut c_void,
    ) {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t, *mut c_void)> = self
            .lib
            .get(b"libvlc_media_player_set_hwnd\0")
            .expect("libvlc_media_player_set_hwnd missing");
        f(mp, drawable)
    }

    pub unsafe fn libvlc_media_player_play(&self, mp: *mut libvlc_media_player_t) -> c_int {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t) -> c_int> = self
            .lib
            .get(b"libvlc_media_player_play\0")
            .expect("libvlc_media_player_play missing");
        f(mp)
    }

    pub unsafe fn libvlc_media_player_set_pause(
        &self,
        mp: *mut libvlc_media_player_t,
        do_pause: c_int,
    ) {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t, c_int)> = self
            .lib
            .get(b"libvlc_media_player_set_pause\0")
            .expect("libvlc_media_player_set_pause missing");
        f(mp, do_pause)
    }

    pub unsafe fn libvlc_media_player_stop(&self, mp: *mut libvlc_media_player_t) {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t)> = self
            .lib
            .get(b"libvlc_media_player_stop\0")
            .expect("libvlc_media_player_stop missing");
        f(mp)
    }

    pub unsafe fn libvlc_media_player_is_playing(&self, mp: *mut libvlc_media_player_t) -> c_int {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t) -> c_int> = self
            .lib
            .get(b"libvlc_media_player_is_playing\0")
            .expect("libvlc_media_player_is_playing missing");
        f(mp)
    }

    pub unsafe fn libvlc_media_player_get_time(&self, mp: *mut libvlc_media_player_t) -> i64 {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t) -> i64> = self
            .lib
            .get(b"libvlc_media_player_get_time\0")
            .expect("libvlc_media_player_get_time missing");
        f(mp)
    }

    pub unsafe fn libvlc_media_player_set_time(&self, mp: *mut libvlc_media_player_t, time: i64) {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t, i64)> = self
            .lib
            .get(b"libvlc_media_player_set_time\0")
            .expect("libvlc_media_player_set_time missing");
        f(mp, time)
    }

    pub unsafe fn libvlc_media_player_get_length(&self, mp: *mut libvlc_media_player_t) -> i64 {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t) -> i64> = self
            .lib
            .get(b"libvlc_media_player_get_length\0")
            .expect("libvlc_media_player_get_length missing");
        f(mp)
    }

    pub unsafe fn libvlc_media_player_set_position(
        &self,
        mp: *mut libvlc_media_player_t,
        pos: f32,
    ) {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t, f32)> = self
            .lib
            .get(b"libvlc_media_player_set_position\0")
            .expect("libvlc_media_player_set_position missing");
        f(mp, pos)
    }

    pub unsafe fn libvlc_audio_get_volume(&self, mp: *mut libvlc_media_player_t) -> c_int {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t) -> c_int> = self
            .lib
            .get(b"libvlc_audio_get_volume\0")
            .expect("libvlc_audio_get_volume missing");
        f(mp)
    }

    pub unsafe fn libvlc_audio_set_volume(
        &self,
        mp: *mut libvlc_media_player_t,
        volume: c_int,
    ) -> c_int {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t, c_int) -> c_int> = self
            .lib
            .get(b"libvlc_audio_set_volume\0")
            .expect("libvlc_audio_set_volume missing");
        f(mp, volume)
    }

    pub unsafe fn libvlc_audio_get_mute(&self, mp: *mut libvlc_media_player_t) -> c_int {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t) -> c_int> = self
            .lib
            .get(b"libvlc_audio_get_mute\0")
            .expect("libvlc_audio_get_mute missing");
        f(mp)
    }

    pub unsafe fn libvlc_audio_set_mute(&self, mp: *mut libvlc_media_player_t, status: c_int) {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t, c_int)> = self
            .lib
            .get(b"libvlc_audio_set_mute\0")
            .expect("libvlc_audio_set_mute missing");
        f(mp, status)
    }

    pub unsafe fn libvlc_media_player_set_rate(
        &self,
        mp: *mut libvlc_media_player_t,
        rate: f32,
    ) -> c_int {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t, f32) -> c_int> = self
            .lib
            .get(b"libvlc_media_player_set_rate\0")
            .expect("libvlc_media_player_set_rate missing");
        f(mp, rate)
    }

    pub unsafe fn libvlc_media_player_get_rate(&self, mp: *mut libvlc_media_player_t) -> f32 {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t) -> f32> = self
            .lib
            .get(b"libvlc_media_player_get_rate\0")
            .expect("libvlc_media_player_get_rate missing");
        f(mp)
    }

    /// 0 NothingSpecial, 1 Opening, 2 Buffering, 3 Playing, 4 Paused, 5 Stopped, 6 Ended, 7 Error
    pub unsafe fn libvlc_media_player_get_state(&self, mp: *mut libvlc_media_player_t) -> c_int {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t) -> c_int> = self
            .lib
            .get(b"libvlc_media_player_get_state\0")
            .expect("libvlc_media_player_get_state missing");
        f(mp)
    }

    pub unsafe fn libvlc_video_set_mouse_input(&self, mp: *mut libvlc_media_player_t, on: c_uint) {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t, c_uint)> = self
            .lib
            .get(b"libvlc_video_set_mouse_input\0")
            .expect("libvlc_video_set_mouse_input missing");
        f(mp, on)
    }

    pub unsafe fn libvlc_video_set_key_input(&self, mp: *mut libvlc_media_player_t, on: c_uint) {
        let f: Symbol<unsafe extern "C" fn(*mut libvlc_media_player_t, c_uint)> = self
            .lib
            .get(b"libvlc_video_set_key_input\0")
            .expect("libvlc_video_set_key_input missing");
        f(mp, on)
    }

    pub unsafe fn libvlc_video_set_callbacks(
        &self,
        mp: *mut libvlc_media_player_t,
        lock: libvlc_video_lock_cb,
        unlock: libvlc_video_unlock_cb,
        display: libvlc_video_display_cb,
        opaque: *mut c_void,
    ) {
        let f: Symbol<
            unsafe extern "C" fn(
                *mut libvlc_media_player_t,
                libvlc_video_lock_cb,
                libvlc_video_unlock_cb,
                libvlc_video_display_cb,
                *mut c_void,
            ),
        > = self
            .lib
            .get(b"libvlc_video_set_callbacks\0")
            .expect("libvlc_video_set_callbacks missing");
        f(mp, lock, unlock, display, opaque)
    }

    pub unsafe fn libvlc_video_set_format(
        &self,
        mp: *mut libvlc_media_player_t,
        chroma: *const c_char,
        width: c_uint,
        height: c_uint,
        pitch: c_uint,
    ) {
        let f: Symbol<
            unsafe extern "C" fn(
                *mut libvlc_media_player_t,
                *const c_char,
                c_uint,
                c_uint,
                c_uint,
            ),
        > = self
            .lib
            .get(b"libvlc_video_set_format\0")
            .expect("libvlc_video_set_format missing");
        f(mp, chroma, width, height, pitch)
    }
}
