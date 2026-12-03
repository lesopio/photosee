use anyhow::Result;
use photosee_core::indexer::Indexer;
use photosee_core::thumbnail::{ThumbnailService, VideoFrameProvider};
use photosee_core::watcher::FolderWatcher;
use photosee_core::Database;
use photosee_plugin::PluginManager;
use photosee_vlc::VlcController;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

struct VlcVideoFrameBridge {
    vlc: Arc<VlcController>,
}

impl VideoFrameProvider for VlcVideoFrameBridge {
    fn extract_frame(&self, path: &Path) -> Result<(image::DynamicImage, i64)> {
        self.vlc.extract_video_frame(path)
    }
}

pub struct AppState {
    pub db: Database,
    pub thumbs: Arc<ThumbnailService>,
    pub indexer: Arc<Indexer>,
    pub watcher: Arc<FolderWatcher>,
    pub vlc: Arc<VlcController>,
    pub plugins: Arc<PluginManager>,
    pub minimize_to_tray: Arc<AtomicBool>,
    pub _data_dir: PathBuf,
}

impl AppState {
    pub fn init(app: &AppHandle) -> Result<Self> {
        let data_dir = app
            .path()
            .app_data_dir()
            .unwrap_or_else(|_| {
                dirs::data_local_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("PhotoSee")
            });
        std::fs::create_dir_all(&data_dir)?;

        let db = Database::open(data_dir.join("photosee.db"))?;

        // Locate bundled libVLC directory
        let mut vlc_candidates = Vec::new();
        if let Ok(res_dir) = app.path().resource_dir() {
            vlc_candidates.push(res_dir.join("vlc"));
            vlc_candidates.push(res_dir.join("resources").join("vlc"));
        }
        vlc_candidates.push(PathBuf::from("src-tauri").join("resources").join("vlc"));
        vlc_candidates.push(PathBuf::from("resources").join("vlc"));

        let vlc = Arc::new(VlcController::new(&vlc_candidates));
        let frame_bridge: Arc<dyn VideoFrameProvider> = Arc::new(VlcVideoFrameBridge {
            vlc: Arc::clone(&vlc),
        });

        let thumbs = Arc::new(ThumbnailService::new(
            data_dir.join("cache").join("thumbs"),
            Some(frame_bridge),
        )?);

        let app_for_progress = app.clone();
        let progress_cb = Arc::new(move |ev: photosee_core::IndexProgressEvent| {
            let _ = app_for_progress.emit("indexing-progress", ev);
        });

        let indexer = Arc::new(Indexer::new(db.clone(), Arc::clone(&thumbs), Some(progress_cb)));

        let app_for_watch = app.clone();
        let watcher = Arc::new(FolderWatcher::new(
            db.clone(),
            Arc::clone(&indexer),
            Some(Arc::new(move || {
                let _ = app_for_watch.emit("library-updated", ());
            })),
        )?);

        // Start watching previously imported folders on a background thread so startup never blocks,
        // and automatically resume any folder whose initial scan was interrupted (last_scanned_at is None).
        let db_for_watch = db.clone();
        let watcher_for_init = Arc::clone(&watcher);
        let indexer_for_resume = Arc::clone(&indexer);
        let app_for_resume = app.clone();
        std::thread::spawn(move || {
            if let Ok(folders) = db_for_watch.list_watched_folders() {
                for f in folders {
                    if f.enabled {
                        let _ = watcher_for_init.watch_folder(f.id, &f.path);
                        if f.last_scanned_at.is_none() {
                            let _ = indexer_for_resume.scan_folder(f.id, &f.path);
                            let _ = app_for_resume.emit("library-updated", ());
                        }
                    }
                }
            }
        });

        let plugins = Arc::new(PluginManager::new(
            db.clone(),
            Arc::clone(&thumbs),
            data_dir.join("plugins"),
        )?);

        let min_to_tray_val = db
            .get_setting("minimize_to_tray")?
            .map(|v| v != "false")
            .unwrap_or(true);

        let state = Self {
            db,
            thumbs,
            indexer,
            watcher,
            vlc,
            plugins,
            minimize_to_tray: Arc::new(AtomicBool::new(min_to_tray_val)),
            _data_dir: data_dir,
        };

        // Background thumbnail pre-warmer thread
        let bg_indexer = Arc::clone(&state.indexer);
        std::thread::spawn(move || loop {
            if !bg_indexer.is_paused() {
                let generated = bg_indexer.generate_pending_thumbnails(200).unwrap_or(0);
                if generated == 0 {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                }
            } else {
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        });

        Ok(state)
    }

    pub fn should_minimize_to_tray(&self) -> bool {
        self.minimize_to_tray.load(Ordering::Relaxed)
    }
}
