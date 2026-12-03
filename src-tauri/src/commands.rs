use crate::state::AppState;
use photosee_core::clipboard::copy_media_to_clipboard;
use photosee_core::editor::apply_image_edits;
use photosee_core::ops::{delete_media_items, DeleteMode};
use photosee_core::{
    Album, CategorySummary, ImageEditParams, LibraryStats, MediaItem, MediaQuery, MetadataUpdate,
    TimelineBucket, WatchedFolder,
};
use photosee_plugin::{ClassificationRunResult, InstalledPluginInfo, MarketplaceCatalogItem};
use photosee_vlc::{PlayerBounds, VlcPlaybackState};
use serde::Serialize;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

fn err_str<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

// ---------------- Folders & Indexing ----------------

#[tauri::command]
pub async fn list_folders(state: State<'_, AppState>) -> Result<Vec<WatchedFolder>, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || db.list_watched_folders().map_err(err_str))
        .await
        .map_err(err_str)?
}

#[tauri::command]
pub async fn import_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<WatchedFolder, String> {
    let db = state.db.clone();
    let folder = tauri::async_runtime::spawn_blocking(move || db.add_watched_folder(&path).map_err(err_str))
        .await
        .map_err(err_str)??;

    let watcher = Arc::clone(&state.watcher);
    let indexer = Arc::clone(&state.indexer);
    let fid = folder.id;
    let fpath = folder.path.clone();
    std::thread::spawn(move || {
        // Watch folder on background thread so large directory trees never freeze the UI
        let _ = watcher.watch_folder(fid, &fpath);
        let _ = indexer.scan_folder(fid, &fpath);
        let _ = app.emit("library-updated", ());
    });

    Ok(folder)
}

#[tauri::command]
pub async fn rescan_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    folder_id: i64,
) -> Result<(), String> {
    let db = state.db.clone();
    let folders = tauri::async_runtime::spawn_blocking(move || db.list_watched_folders().map_err(err_str))
        .await
        .map_err(err_str)??;
    let folder = folders
        .into_iter()
        .find(|f| f.id == folder_id)
        .ok_or_else(|| "Folder not found".to_string())?;

    let indexer = Arc::clone(&state.indexer);
    std::thread::spawn(move || {
        let _ = indexer.scan_folder(folder.id, &folder.path);
        let _ = app.emit("library-updated", ());
    });
    Ok(())
}

#[tauri::command]
pub async fn remove_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    folder_id: i64,
) -> Result<(), String> {
    let db = state.db.clone();
    let watcher = Arc::clone(&state.watcher);
    tauri::async_runtime::spawn_blocking(move || {
        let folders = db.list_watched_folders().map_err(err_str)?;
        if let Some(f) = folders.into_iter().find(|f| f.id == folder_id) {
            watcher.unwatch_folder(&f.path);
        }
        db.remove_watched_folder(folder_id).map_err(err_str)
    })
    .await
    .map_err(err_str)??;
    let _ = app.emit("library-updated", ());
    Ok(())
}

#[tauri::command]
pub fn set_indexing_paused(state: State<'_, AppState>, paused: bool) {
    state.indexer.set_paused(paused);
}

#[tauri::command]
pub fn get_indexing_paused(state: State<'_, AppState>) -> bool {
    state.indexer.is_paused()
}

// ---------------- Library, Timeline & Media ----------------

#[tauri::command]
pub async fn get_library_stats(state: State<'_, AppState>) -> Result<LibraryStats, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || db.get_library_stats().map_err(err_str))
        .await
        .map_err(err_str)?
}

#[tauri::command]
pub async fn get_timeline_buckets(
    state: State<'_, AppState>,
    query: MediaQuery,
) -> Result<Vec<TimelineBucket>, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || db.get_timeline_buckets(&query).map_err(err_str))
        .await
        .map_err(err_str)?
}

#[tauri::command]
pub async fn get_media_slice(
    state: State<'_, AppState>,
    query: MediaQuery,
    offset: i64,
    limit: i64,
) -> Result<Vec<MediaItem>, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        db.get_media_slice(&query, offset, limit).map_err(err_str)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
pub async fn get_media_detail(
    state: State<'_, AppState>,
    media_id: i64,
) -> Result<Option<MediaItem>, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || db.get_media_by_id(media_id).map_err(err_str))
        .await
        .map_err(err_str)?
}

#[tauri::command]
pub async fn update_media_metadata(
    app: AppHandle,
    state: State<'_, AppState>,
    media_id: i64,
    update: MetadataUpdate,
) -> Result<MediaItem, String> {
    let db = state.db.clone();
    let updated = tauri::async_runtime::spawn_blocking(move || {
        db.update_metadata(media_id, &update).map_err(err_str)
    })
    .await
    .map_err(err_str)??;
    let _ = app.emit("library-updated", ());
    Ok(updated)
}

#[tauri::command]
pub async fn delete_media(
    app: AppHandle,
    state: State<'_, AppState>,
    media_ids: Vec<i64>,
    mode: String,
) -> Result<usize, String> {
    let del_mode = match mode.as_str() {
        "library" => DeleteMode::LibraryOnly,
        _ => DeleteMode::RecycleBin,
    };
    let db = state.db.clone();
    let thumbs = Arc::clone(&state.thumbs);
    let count = tauri::async_runtime::spawn_blocking(move || {
        delete_media_items(&db, &thumbs, &media_ids, del_mode).map_err(err_str)
    })
    .await
    .map_err(err_str)??;
    let _ = app.emit("library-updated", ());
    Ok(count)
}

#[tauri::command]
pub async fn copy_media_clipboard(
    state: State<'_, AppState>,
    media_ids: Vec<i64>,
) -> Result<(), String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let items = db.get_media_by_ids(&media_ids).map_err(err_str)?;
        copy_media_to_clipboard(&items).map_err(err_str)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
pub async fn apply_image_edit(
    app: AppHandle,
    state: State<'_, AppState>,
    media_id: i64,
    params: ImageEditParams,
) -> Result<MediaItem, String> {
    let db = state.db.clone();
    let thumbs = Arc::clone(&state.thumbs);
    let indexer = Arc::clone(&state.indexer);
    let edited = tauri::async_runtime::spawn_blocking(move || {
        let media = db
            .get_media_by_id(media_id)
            .map_err(err_str)?
            .ok_or_else(|| "Media not found".to_string())?;
        apply_image_edits(&db, &thumbs, &indexer, &media, &params).map_err(err_str)
    })
    .await
    .map_err(err_str)??;
    let _ = app.emit("library-updated", ());
    Ok(edited)
}

#[tauri::command]
pub fn reveal_in_explorer(path: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .args(["/select,", &path])
            .spawn()
            .map_err(err_str)?;
    }
    Ok(())
}

// ---------------- Albums ----------------

#[tauri::command]
pub fn list_albums(state: State<'_, AppState>) -> Result<Vec<Album>, String> {
    state.db.list_albums().map_err(err_str)
}

#[tauri::command]
pub fn create_album(
    state: State<'_, AppState>,
    name: String,
    description: String,
) -> Result<Album, String> {
    state.db.create_album(&name, &description).map_err(err_str)
}

#[tauri::command]
pub fn rename_album(
    state: State<'_, AppState>,
    album_id: i64,
    name: String,
    description: String,
) -> Result<(), String> {
    state
        .db
        .rename_album(album_id, &name, &description)
        .map_err(err_str)
}

#[tauri::command]
pub fn delete_album(state: State<'_, AppState>, album_id: i64) -> Result<(), String> {
    state.db.delete_album(album_id).map_err(err_str)
}

#[tauri::command]
pub fn add_to_album(
    state: State<'_, AppState>,
    album_id: i64,
    media_ids: Vec<i64>,
) -> Result<usize, String> {
    state
        .db
        .add_items_to_album(album_id, &media_ids)
        .map_err(err_str)
}

#[tauri::command]
pub fn remove_from_album(
    state: State<'_, AppState>,
    album_id: i64,
    media_ids: Vec<i64>,
) -> Result<usize, String> {
    state
        .db
        .remove_items_from_album(album_id, &media_ids)
        .map_err(err_str)
}

#[tauri::command]
pub fn get_media_albums(state: State<'_, AppState>, media_id: i64) -> Result<Vec<i64>, String> {
    state.db.get_media_albums(media_id).map_err(err_str)
}

// ---------------- Categories & Plugins ----------------

#[tauri::command]
pub fn list_categories(state: State<'_, AppState>) -> Result<Vec<CategorySummary>, String> {
    state.db.list_categories().map_err(err_str)
}

#[tauri::command]
pub fn list_installed_plugins(
    state: State<'_, AppState>,
) -> Result<Vec<InstalledPluginInfo>, String> {
    state.plugins.list_installed().map_err(err_str)
}

#[tauri::command]
pub fn list_marketplace_catalog(
    state: State<'_, AppState>,
) -> Result<Vec<MarketplaceCatalogItem>, String> {
    state.plugins.list_marketplace_catalog().map_err(err_str)
}

#[tauri::command]
pub fn install_local_plugin(
    state: State<'_, AppState>,
    path: String,
) -> Result<InstalledPluginInfo, String> {
    state
        .plugins
        .install_from_local_path(&path)
        .map_err(err_str)
}

#[tauri::command]
pub fn set_plugin_enabled(
    state: State<'_, AppState>,
    plugin_id: String,
    enabled: bool,
) -> Result<(), String> {
    state
        .plugins
        .set_enabled(&plugin_id, enabled)
        .map_err(err_str)
}

#[tauri::command]
pub fn update_plugin_config(
    state: State<'_, AppState>,
    plugin_id: String,
    config: serde_json::Value,
) -> Result<(), String> {
    state
        .plugins
        .update_config(&plugin_id, &config)
        .map_err(err_str)
}

#[tauri::command]
pub fn uninstall_plugin(state: State<'_, AppState>, plugin_id: String) -> Result<(), String> {
    state.plugins.uninstall(&plugin_id).map_err(err_str)
}

#[tauri::command]
pub async fn run_classifier_plugin(
    app: AppHandle,
    state: State<'_, AppState>,
    plugin_id: String,
    album_id: Option<i64>,
) -> Result<ClassificationRunResult, String> {
    let plugins = Arc::clone(&state.plugins);
    let res = tauri::async_runtime::spawn_blocking(move || {
        plugins.run_classifier(&plugin_id, album_id, None).map_err(err_str)
    })
    .await
    .map_err(err_str)??;
    let _ = app.emit("library-updated", ());
    Ok(res)
}

// ---------------- libVLC Video Player ----------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VlcStatusInfo {
    pub available: bool,
    pub path: Option<String>,
}

#[tauri::command]
pub fn vlc_status(state: State<'_, AppState>) -> VlcStatusInfo {
    VlcStatusInfo {
        available: state.vlc.is_available(),
        path: state.vlc.vlc_path(),
    }
}

// All libVLC commands run OFF the Tauri main thread: libvlc_media_player_stop/set_media
// block until VLC's vout thread finishes, which must never freeze the WebView UI thread.
async fn vlc_blocking<T: Send + 'static>(
    state: &State<'_, AppState>,
    f: impl FnOnce(&photosee_vlc::VlcController) -> T + Send + 'static,
) -> Result<T, String> {
    let vlc = Arc::clone(&state.vlc);
    tauri::async_runtime::spawn_blocking(move || f(&vlc))
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn vlc_play(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    bounds: PlayerBounds,
) -> Result<(), String> {
    let parent_hwnd = get_main_hwnd(&app)?;
    vlc_blocking(&state, move |v| v.play_file(parent_hwnd, &path, bounds).map_err(err_str)).await?
}

#[tauri::command]
pub async fn vlc_set_bounds(
    state: State<'_, AppState>,
    bounds: PlayerBounds,
    visible: bool,
) -> Result<(), String> {
    vlc_blocking(&state, move |v| v.set_bounds(bounds, visible)).await
}

#[tauri::command]
pub async fn vlc_hide(state: State<'_, AppState>) -> Result<(), String> {
    vlc_blocking(&state, |v| v.hide()).await
}

#[tauri::command]
pub async fn vlc_set_pause(state: State<'_, AppState>, paused: bool) -> Result<(), String> {
    vlc_blocking(&state, move |v| v.set_pause(paused)).await
}

#[tauri::command]
pub async fn vlc_stop(state: State<'_, AppState>) -> Result<(), String> {
    vlc_blocking(&state, |v| v.stop()).await
}

#[tauri::command]
pub async fn vlc_seek(state: State<'_, AppState>, position_ms: i64) -> Result<(), String> {
    vlc_blocking(&state, move |v| v.seek_ms(position_ms)).await
}

#[tauri::command]
pub async fn vlc_set_volume(state: State<'_, AppState>, volume: i32) -> Result<(), String> {
    vlc_blocking(&state, move |v| v.set_volume(volume)).await
}

#[tauri::command]
pub async fn vlc_set_muted(state: State<'_, AppState>, muted: bool) -> Result<(), String> {
    vlc_blocking(&state, move |v| v.set_muted(muted)).await
}

#[tauri::command]
pub async fn vlc_set_rate(state: State<'_, AppState>, rate: f32) -> Result<(), String> {
    vlc_blocking(&state, move |v| v.set_rate(rate)).await
}

#[tauri::command]
pub async fn vlc_get_state(state: State<'_, AppState>) -> Result<VlcPlaybackState, String> {
    vlc_blocking(&state, |v| v.get_state()).await
}

#[cfg(windows)]
fn get_main_hwnd(app: &AppHandle) -> Result<isize, String> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;
    let handle = win.window_handle().map_err(err_str)?;
    match handle.as_raw() {
        RawWindowHandle::Win32(h) => Ok(h.hwnd.get()),
        _ => Err("Unsupported window handle".to_string()),
    }
}

#[cfg(not(windows))]
fn get_main_hwnd(_app: &AppHandle) -> Result<isize, String> {
    Ok(0)
}

// ---------------- App Settings ----------------

#[tauri::command]
pub fn get_minimize_to_tray(state: State<'_, AppState>) -> bool {
    state.should_minimize_to_tray()
}

#[tauri::command]
pub fn set_minimize_to_tray(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    state.minimize_to_tray.store(enabled, Ordering::Relaxed);
    state
        .db
        .set_setting("minimize_to_tray", if enabled { "true" } else { "false" })
        .map_err(err_str)
}
