use crate::db::{normalize_path, Database, NewMediaRecord};
use crate::models::{IndexProgressEvent, MediaType};
use crate::thumbnail::{compute_thumb_hash, ThumbSize, ThumbnailService};
use anyhow::Result;
use chrono::{NaiveDateTime, TimeZone, Utc};
use jwalk::WalkDir;
use rayon::prelude::*;
use std::collections::HashSet;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

pub type ProgressCallback = Arc<dyn Fn(IndexProgressEvent) + Send + Sync>;

pub struct Indexer {
    db: Database,
    thumbs: Arc<ThumbnailService>,
    paused: Arc<AtomicBool>,
    progress_cb: Option<ProgressCallback>,
}

impl Indexer {
    pub fn new(
        db: Database,
        thumbs: Arc<ThumbnailService>,
        progress_cb: Option<ProgressCallback>,
    ) -> Self {
        Self {
            db,
            thumbs,
            paused: Arc::new(AtomicBool::new(false)),
            progress_cb,
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    fn emit(&self, ev: IndexProgressEvent) {
        if let Some(ref cb) = self.progress_cb {
            cb(ev);
        }
    }

    /// Phase 1: Streaming parallel filesystem walk + header-only EXIF/dimension read + batched SQLite upsert.
    /// Processes in streaming 500-file chunks so even 200k+ folders show live progress & photos within < 1s.
    pub fn scan_folder(&self, folder_id: i64, folder_path: &str) -> Result<(u64, u64, u64)> {
        let existing = self.db.load_folder_file_index(folder_id)?;
        let ignored = self.db.load_ignored_paths()?;

        let mut seen_paths: HashSet<String> = HashSet::with_capacity(existing.len().max(1024));
        let mut chunk_buf: Vec<(PathBuf, String)> = Vec::with_capacity(500);

        let scanned = AtomicU64::new(0);
        let skipped = AtomicU64::new(0);
        let mut total_inserted = 0u64;
        let mut total_updated = 0u64;

        self.emit(IndexProgressEvent {
            phase: "scanning".to_string(),
            folder_path: folder_path.to_string(),
            scanned: 0,
            inserted: 0,
            updated: 0,
            skipped: 0,
            thumbs_done: 0,
            thumbs_total: 0,
        });

        let mut flush_chunk = |chunk: &mut Vec<(PathBuf, String)>| -> Result<()> {
            if chunk.is_empty() {
                return Ok(());
            }
            while self.is_paused() {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }

            let records: Vec<NewMediaRecord> = chunk
                .par_iter()
                .filter_map(|(path, norm)| {
                    scanned.fetch_add(1, Ordering::Relaxed);
                    let meta = std::fs::metadata(path).ok()?;
                    let file_size = meta.len() as i64;
                    let mtime = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0);

                    if let Some(&(_, old_sz, old_mt)) = existing.get(norm) {
                        if old_sz == file_size && old_mt == mtime {
                            skipped.fetch_add(1, Ordering::Relaxed);
                            return None;
                        }
                    }

                    extract_fast_record(folder_id, path, norm, file_size, mtime)
                })
                .collect();

            chunk.clear();

            if !records.is_empty() {
                let (ins, upd) = self.db.upsert_media_batch(&records)?;
                total_inserted += ins;
                total_updated += upd;
            }

            self.emit(IndexProgressEvent {
                phase: "scanning".to_string(),
                folder_path: folder_path.to_string(),
                scanned: scanned.load(Ordering::Relaxed),
                inserted: total_inserted,
                updated: total_updated,
                skipped: skipped.load(Ordering::Relaxed),
                thumbs_done: 0,
                thumbs_total: 0,
            });
            Ok(())
        };

        for entry in WalkDir::new(folder_path)
            .skip_hidden(true)
            .follow_links(false)
            .process_read_dir(|_depth, _path, _state, children| {
                children.retain(|child_res| {
                    let Ok(child) = child_res else { return true };
                    if child.file_type().is_dir() {
                        if let Some(name) = child.file_name().to_str() {
                            if is_ignored_code_dir(name) {
                                return false;
                            }
                        }
                    }
                    true
                });
            })
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let ext = match path.extension().and_then(|e| e.to_str()) {
                Some(e) => e,
                None => continue,
            };
            if MediaType::from_extension(ext).is_none() {
                continue;
            }
            if matches!(ext.to_ascii_lowercase().as_str(), "ts" | "mts") && !is_mpeg_ts_file(&path) {
                continue;
            }
            let norm = normalize_path(&path.to_string_lossy());
            if ignored.contains(&norm) {
                continue;
            }
            seen_paths.insert(norm.clone());
            chunk_buf.push((path, norm));

            if chunk_buf.len() >= 500 {
                flush_chunk(&mut chunk_buf)?;
            }
        }

        flush_chunk(&mut chunk_buf)?;

        // Remove files that no longer exist on disk
        let missing: Vec<String> = existing
            .keys()
            .filter(|p| !seen_paths.contains(*p))
            .cloned()
            .collect();
        if !missing.is_empty() {
            let _ = self.db.remove_missing_paths(&missing);
        }

        self.db.mark_folder_scanned(folder_id)?;
        self.emit(IndexProgressEvent {
            phase: "idle".to_string(),
            folder_path: folder_path.to_string(),
            scanned: scanned.load(Ordering::Relaxed),
            inserted: total_inserted,
            updated: total_updated,
            skipped: skipped.load(Ordering::Relaxed),
            thumbs_done: 0,
            thumbs_total: 0,
        });

        Ok((total_inserted, total_updated, skipped.load(Ordering::Relaxed)))
    }

    /// Index a single file incrementally (used by FS watcher and post-edit save-as-copy).
    pub fn index_single_file(&self, folder_id: i64, path: &Path) -> Result<bool> {
        let norm = normalize_path(&path.to_string_lossy());
        let ignored = self.db.load_ignored_paths()?;
        if ignored.contains(&norm) {
            return Ok(false);
        }
        let meta = std::fs::metadata(path)?;
        let file_size = meta.len() as i64;
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        if let Some(rec) = extract_fast_record(folder_id, path, &norm, file_size, mtime) {
            self.db.upsert_media_batch(&[rec])?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Phase 2: Background thumbnail generation for pending items (newest first).
    /// Runs gently so interactive viewport thumbnails and UI stay 100% responsive,
    /// and reports global library progress (ready / total) instead of per-batch 200.
    pub fn generate_pending_thumbnails(&self, batch_limit: i64) -> Result<u64> {
        let pending = self.db.list_pending_thumbnails(batch_limit)?;
        if pending.is_empty() {
            return Ok(0);
        }
        let stats = self.db.get_library_stats().ok();
        let base_done = stats.as_ref().map(|s| s.thumbs_ready as u64).unwrap_or(0);
        let global_total = stats
            .as_ref()
            .map(|s| s.total_items as u64)
            .unwrap_or(pending.len() as u64);
        let batch_len = pending.len() as u64;
        let done = AtomicU64::new(0);

        // Process images in parallel (fast) and videos one-by-one without starving CPU
        let (images, videos): (Vec<_>, Vec<_>) = pending
            .into_iter()
            .partition(|item| item.media_type != MediaType::Video);

        images.par_iter().for_each(|item| {
            while self.is_paused() {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            self.generate_one_thumb(item, &done, base_done, global_total, batch_len);
        });

        for item in &videos {
            while self.is_paused() {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            self.generate_one_thumb(item, &done, base_done, global_total, batch_len);
        }

        let finished_count = base_done + done.load(Ordering::Relaxed);
        if finished_count >= global_total {
            self.emit(IndexProgressEvent {
                phase: "idle".to_string(),
                folder_path: String::new(),
                scanned: 0,
                inserted: 0,
                updated: 0,
                skipped: 0,
                thumbs_done: global_total,
                thumbs_total: global_total,
            });
        }

        Ok(done.load(Ordering::Relaxed))
    }

    fn generate_one_thumb(
        &self,
        item: &crate::models::MediaItem,
        done: &AtomicU64,
        base_done: u64,
        global_total: u64,
        batch_len: u64,
    ) {
        match self.thumbs.get_or_generate(item, ThumbSize::Small) {
            Ok((_, dims)) => {
                let (w, h, dur) = match dims {
                    Some((w, h, d)) => (
                        if item.width == 0 { Some(w) } else { None },
                        if item.height == 0 { Some(h) } else { None },
                        if d > 0 { Some(d) } else { None },
                    ),
                    None => (None, None, None),
                };
                let _ = self.db.update_thumb_status(item.id, 1, w, h, dur);
            }
            Err(_) => {
                let _ = self.db.update_thumb_status(item.id, 2, None, None, None);
            }
        }
        let d = done.fetch_add(1, Ordering::Relaxed) + 1;
        if d % 25 == 0 || d == batch_len {
            self.emit(IndexProgressEvent {
                phase: "thumbnails".to_string(),
                folder_path: String::new(),
                scanned: 0,
                inserted: 0,
                updated: 0,
                skipped: 0,
                thumbs_done: (base_done + d).min(global_total),
                thumbs_total: global_total,
            });
        }
    }
}

pub fn extract_fast_record(
    folder_id: i64,
    path: &Path,
    norm_path: &str,
    file_size: i64,
    mtime: i64,
) -> Option<NewMediaRecord> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let media_type = MediaType::from_extension(&ext)?;
    let filename = path.file_name()?.to_string_lossy().to_string();

    let (mut width, mut height) = (0i32, 0i32);
    if media_type != MediaType::Video {
        if let Ok(sz) = imagesize::size(path) {
            width = sz.width as i32;
            height = sz.height as i32;
        }
    }

    let mut taken_at = mtime;
    let mut orientation = 1i32;
    let mut camera_make = None;
    let mut camera_model = None;
    let mut iso = None;
    let mut aperture = None;
    let mut shutter_speed = None;
    let mut focal_length = None;

    if media_type != MediaType::Video {
        if let Ok(file) = File::open(path) {
            let mut reader = BufReader::new(file);
            if let Ok(exif) = exif::Reader::new().read_from_container(&mut reader) {
                if let Some(f) = exif
                    .get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)
                    .or_else(|| exif.get_field(exif::Tag::DateTime, exif::In::PRIMARY))
                {
                    let raw = f.display_value().to_string();
                    if let Some(ts) = parse_exif_datetime(&raw) {
                        taken_at = ts;
                    }
                }
                if let Some(f) = exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY) {
                    if let Some(v) = f.value.get_uint(0) {
                        orientation = v as i32;
                    }
                }
                if let Some(f) = exif.get_field(exif::Tag::Make, exif::In::PRIMARY) {
                    camera_make = Some(clean_exif_str(&f.display_value().to_string()));
                }
                if let Some(f) = exif.get_field(exif::Tag::Model, exif::In::PRIMARY) {
                    camera_model = Some(clean_exif_str(&f.display_value().to_string()));
                }
                if let Some(f) = exif.get_field(exif::Tag::PhotographicSensitivity, exif::In::PRIMARY) {
                    if let Some(v) = f.value.get_uint(0) {
                        iso = Some(v as i32);
                    }
                }
                if let Some(f) = exif.get_field(exif::Tag::FNumber, exif::In::PRIMARY) {
                    aperture = Some(format!("f/{}", clean_exif_str(&f.display_value().to_string())));
                }
                if let Some(f) = exif.get_field(exif::Tag::ExposureTime, exif::In::PRIMARY) {
                    shutter_speed = Some(format!("{}s", clean_exif_str(&f.display_value().to_string())));
                }
                if let Some(f) = exif.get_field(exif::Tag::FocalLength, exif::In::PRIMARY) {
                    focal_length = Some(format!("{}mm", clean_exif_str(&f.display_value().to_string())));
                }
            }
        }
    }

    // Swap stored dimensions for 90/270 EXIF orientations so grid aspect ratio is immediately right
    if matches!(orientation, 5 | 6 | 7 | 8) && width > 0 && height > 0 {
        std::mem::swap(&mut width, &mut height);
    }

    let thumb_hash = compute_thumb_hash(norm_path, file_size, mtime);

    Some(NewMediaRecord {
        folder_id,
        path: norm_path.to_string(),
        filename,
        ext,
        media_type,
        file_size,
        mtime,
        taken_at,
        width,
        height,
        duration_ms: 0,
        orientation,
        camera_make,
        camera_model,
        iso,
        aperture,
        shutter_speed,
        focal_length,
        thumb_hash,
    })
}

fn is_ignored_code_dir(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "node_modules"
            | "__pycache__"
            | "site-packages"
            | ".git"
            | ".svn"
            | "venv"
            | ".venv"
            | "bower_components"
            | "Pods"
    )
}

/// Distinguishes real MPEG-TS / M2TS video streams from TypeScript `.ts`/`.mts` source code.
/// Real MPEG-TS packets start with sync byte 0x47 every 188 bytes (or offset +4 every 192 bytes for M2TS).
pub fn is_mpeg_ts_file(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut buf = [0u8; 392];
    let Ok(n) = f.read(&mut buf) else {
        return false;
    };
    if n >= 377 && buf[0] == 0x47 && buf[188] == 0x47 && buf[376] == 0x47 {
        return true;
    }
    if n >= 389 && buf[4] == 0x47 && buf[196] == 0x47 && buf[388] == 0x47 {
        return true;
    }
    false
}

fn clean_exif_str(s: &str) -> String {
    s.trim().trim_matches('"').trim().to_string()
}

fn parse_exif_datetime(s: &str) -> Option<i64> {
    let cleaned = s.trim().trim_matches('"');
    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y:%m:%d %H:%M:%S"] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(cleaned, fmt) {
            return Some(Utc.from_utc_datetime(&ndt).timestamp());
        }
    }
    None
}
