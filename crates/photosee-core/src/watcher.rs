use crate::db::{normalize_path, Database};
use crate::indexer::Indexer;
use crate::models::MediaType;
use anyhow::Result;
use notify::RecursiveMode;
use notify_debouncer_mini::{new_debouncer, DebounceEventResult, Debouncer};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

pub type LibraryChangedCallback = Arc<dyn Fn() + Send + Sync>;

pub struct FolderWatcher {
    debouncer: Mutex<Debouncer<notify::RecommendedWatcher>>,
    watched: Arc<Mutex<HashMap<PathBuf, i64>>>,
}

impl FolderWatcher {
    pub fn new(
        db: Database,
        indexer: Arc<Indexer>,
        on_change: Option<LibraryChangedCallback>,
    ) -> Result<Self> {
        let watched: Arc<Mutex<HashMap<PathBuf, i64>>> = Arc::new(Mutex::new(HashMap::new()));
        let watched_clone = Arc::clone(&watched);

        let debouncer = new_debouncer(
            Duration::from_millis(800),
            move |res: DebounceEventResult| {
                let Ok(events) = res else { return };
                let roots = watched_clone.lock().clone();
                let mut changed = false;
                let mut missing_paths = Vec::new();

                for ev in events {
                    let path = ev.path;
                    let ext_ok = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .and_then(MediaType::from_extension)
                        .is_some();
                    if !ext_ok {
                        continue;
                    }

                    if path.exists() && path.is_file() {
                        if let Some((&folder_id, _)) = roots
                            .iter()
                            .find(|(root, _)| path.starts_with(root))
                            .map(|(_, id)| (id, ()))
                        {
                            if indexer.index_single_file(folder_id, &path).unwrap_or(false) {
                                changed = true;
                            }
                        }
                    } else {
                        missing_paths.push(normalize_path(&path.to_string_lossy()));
                    }
                }

                if !missing_paths.is_empty() {
                    if db.remove_missing_paths(&missing_paths).unwrap_or(0) > 0 {
                        changed = true;
                    }
                }

                if changed {
                    if let Some(ref cb) = on_change {
                        cb();
                    }
                }
            },
        )?;

        Ok(Self {
            debouncer: Mutex::new(debouncer),
            watched,
        })
    }

    pub fn watch_folder(&self, folder_id: i64, path: &str) -> Result<()> {
        let pb = PathBuf::from(path);
        if !pb.exists() {
            return Ok(());
        }
        self.watched.lock().insert(pb.clone(), folder_id);
        self.debouncer
            .lock()
            .watcher()
            .watch(&pb, RecursiveMode::Recursive)?;
        Ok(())
    }

    pub fn unwatch_folder(&self, path: &str) {
        let pb = PathBuf::from(path);
        self.watched.lock().remove(&pb);
        let _ = self.debouncer.lock().watcher().unwatch(&pb);
    }
}
