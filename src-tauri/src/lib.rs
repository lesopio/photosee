mod commands;
mod state;

use photosee_core::raw::{decode_with_wic, extract_raw_embedded_jpeg};
use photosee_core::thumbnail::ThumbSize;
use photosee_core::MediaType;
use state::AppState;
use std::io::Cursor;
use std::path::Path;
use tauri::http::{header, Response, StatusCode};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.show();
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
        }))
        .register_asynchronous_uri_scheme_protocol("thumb", |ctx, req, responder| {
            let app = ctx.app_handle().clone();
            let uri = req.uri().to_string();
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(handle_thumb_protocol(&app, uri));
            });
        })
        .register_asynchronous_uri_scheme_protocol("media", |ctx, req, responder| {
            let app = ctx.app_handle().clone();
            let uri = req.uri().to_string();
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(handle_media_protocol(&app, uri));
            });
        })
        .setup(|app| {
            let app_state = AppState::init(app.handle())?;
            app.manage(app_state);

            // Explicitly apply crisp 128x128 window & taskbar icon
            if let Some(w) = app.get_webview_window("main") {
                if let Ok(win_icon) = tauri::image::Image::from_bytes(include_bytes!("../icons/128x128.png")) {
                    let _ = w.set_icon(win_icon);
                }
            }

            // System Tray setup
            let show_item = MenuItem::with_id(app, "show", "打开 PhotoSee", true, None::<&str>)?;
            let hide_item = MenuItem::with_id(app, "hide", "隐藏到托盘", true, None::<&str>)?;
            let pause_item = MenuItem::with_id(app, "toggle_pause", "暂停/恢复索引", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出 PhotoSee", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &hide_item, &pause_item, &quit_item])?;

            let tray_icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;

            TrayIconBuilder::with_id("photosee-tray")
                .icon(tray_icon)
                .tooltip("PhotoSee 相册")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                    "hide" => {
                        if let Some(state) = app.try_state::<AppState>() {
                            state.vlc.stop();
                        }
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.hide();
                        }
                    }
                    "toggle_pause" => {
                        if let Some(state) = app.try_state::<AppState>() {
                            let cur = state.indexer.is_paused();
                            state.indexer.set_paused(!cur);
                        }
                    }
                    "quit" => {
                        if let Some(state) = app.try_state::<AppState>() {
                            state.vlc.stop();
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                let app = window.app_handle();
                if let Some(state) = app.try_state::<AppState>() {
                    if state.should_minimize_to_tray() {
                        api.prevent_close();
                        state.vlc.stop();
                        let _ = window.hide();
                    } else {
                        state.vlc.stop();
                    }
                }
            }
            WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                let _ = window.emit("window-geometry-changed", ());
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_folders,
            commands::import_folder,
            commands::rescan_folder,
            commands::remove_folder,
            commands::set_indexing_paused,
            commands::get_indexing_paused,
            commands::get_library_stats,
            commands::get_timeline_buckets,
            commands::get_media_slice,
            commands::get_media_detail,
            commands::update_media_metadata,
            commands::delete_media,
            commands::copy_media_clipboard,
            commands::apply_image_edit,
            commands::reveal_in_explorer,
            commands::list_albums,
            commands::create_album,
            commands::rename_album,
            commands::delete_album,
            commands::add_to_album,
            commands::remove_from_album,
            commands::get_media_albums,
            commands::list_categories,
            commands::list_installed_plugins,
            commands::list_marketplace_catalog,
            commands::install_local_plugin,
            commands::set_plugin_enabled,
            commands::update_plugin_config,
            commands::uninstall_plugin,
            commands::run_classifier_plugin,
            commands::vlc_status,
            commands::vlc_play,
            commands::vlc_set_bounds,
            commands::vlc_hide,
            commands::vlc_set_pause,
            commands::vlc_stop,
            commands::vlc_seek,
            commands::vlc_set_volume,
            commands::vlc_set_muted,
            commands::vlc_set_rate,
            commands::vlc_get_state,
            commands::get_minimize_to_tray,
            commands::set_minimize_to_tray,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PhotoSee");
}

fn parse_id_and_query(uri: &str) -> (Option<i64>, Option<String>) {
    // Handles both `thumb://localhost/123?size=sm` and `http://thumb.localhost/123?size=sm`
    let without_scheme = uri
        .split("://")
        .nth(1)
        .unwrap_or(uri);
    let path_and_q = without_scheme
        .split_once('/')
        .map(|(_, rest)| rest)
        .unwrap_or(without_scheme);
    let (id_part, query_part) = match path_and_q.split_once('?') {
        Some((p, q)) => (p, Some(q.to_string())),
        None => (path_and_q, None),
    };
    let id = id_part.trim_matches('/').parse::<i64>().ok();
    (id, query_part)
}

fn handle_thumb_protocol(app: &tauri::AppHandle, uri: String) -> Response<Vec<u8>> {
    let Some(state) = app.try_state::<AppState>() else {
        return error_response(StatusCode::SERVICE_UNAVAILABLE);
    };
    let (Some(media_id), query_part) = parse_id_and_query(&uri) else {
        return error_response(StatusCode::BAD_REQUEST);
    };

    let size = query_part
        .as_deref()
        .and_then(|q| {
            q.split('&')
                .find_map(|kv| kv.strip_prefix("size="))
                .map(ThumbSize::from_str)
        })
        .unwrap_or(ThumbSize::Small);

    let Ok(Some(item)) = state.db.get_media_by_id(media_id) else {
        return error_response(StatusCode::NOT_FOUND);
    };

    match state.thumbs.get_or_generate(&item, size) {
        Ok((bytes, dims)) => {
            if let Some((w, h, dur)) = dims {
                let _ = state.db.update_thumb_status(
                    item.id,
                    1,
                    if item.width == 0 { Some(w) } else { None },
                    if item.height == 0 { Some(h) } else { None },
                    if dur > 0 { Some(dur) } else { None },
                );
            }
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "image/webp")
                .header(header::CACHE_CONTROL, "public, max-age=86400")
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .body(bytes)
                .unwrap()
        }
        Err(_) => error_response(StatusCode::NOT_FOUND),
    }
}

fn handle_media_protocol(app: &tauri::AppHandle, uri: String) -> Response<Vec<u8>> {
    let Some(state) = app.try_state::<AppState>() else {
        return error_response(StatusCode::SERVICE_UNAVAILABLE);
    };
    let (Some(media_id), _) = parse_id_and_query(&uri) else {
        return error_response(StatusCode::BAD_REQUEST);
    };
    let Ok(Some(item)) = state.db.get_media_by_id(media_id) else {
        return error_response(StatusCode::NOT_FOUND);
    };

    let path = Path::new(&item.path);
    if !path.exists() {
        return error_response(StatusCode::NOT_FOUND);
    }

    // For RAW or HEIC/AVIF, serve embedded JPEG or WIC-decoded JPEG for instant browser rendering
    if item.media_type == MediaType::Raw {
        if let Ok(jpeg) = extract_raw_embedded_jpeg(path) {
            return ok_media_response("image/jpeg", jpeg);
        }
        if let Ok(img) = decode_with_wic(path) {
            let mut out = Vec::new();
            if img
                .to_rgb8()
                .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Jpeg)
                .is_ok()
            {
                return ok_media_response("image/jpeg", out);
            }
        }
    }

    let ext = item.ext.to_ascii_lowercase();
    if matches!(ext.as_str(), "heic" | "heif" | "avif" | "tif" | "tiff") {
        if let Ok(img) = decode_with_wic(path) {
            let mut out = Vec::new();
            if img
                .to_rgb8()
                .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Jpeg)
                .is_ok()
            {
                return ok_media_response("image/jpeg", out);
            }
        }
    }

    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        _ => "application/octet-stream",
    };

    match std::fs::read(path) {
        Ok(bytes) => ok_media_response(mime, bytes),
        Err(_) => error_response(StatusCode::NOT_FOUND),
    }
}

fn ok_media_response(mime: &str, bytes: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "public, max-age=3600")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(bytes)
        .unwrap()
}

fn error_response(status: StatusCode) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(Vec::new())
        .unwrap()
}
