use crate::db::Database;
use crate::thumbnail::ThumbnailService;
use anyhow::Result;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteMode {
    /// Move original files to Windows Recycle Bin and remove from DB.
    RecycleBin,
    /// Keep files on disk, remove from DB, and ignore them during future scans.
    LibraryOnly,
}

pub fn delete_media_items(
    db: &Database,
    thumbs: &ThumbnailService,
    ids: &[i64],
    mode: DeleteMode,
) -> Result<usize> {
    let items = db.get_media_by_ids(ids)?;
    if items.is_empty() {
        return Ok(0);
    }

    if mode == DeleteMode::RecycleBin {
        let existing_paths: Vec<&str> = items
            .iter()
            .map(|m| m.path.as_str())
            .filter(|p| Path::new(p).exists())
            .collect();
        if !existing_paths.is_empty() {
            trash::delete_all(&existing_paths)?;
        }
    }

    for item in &items {
        thumbs.invalidate_thumbs(&item.thumb_hash);
    }

    let removed = db.delete_media_records(ids, mode == DeleteMode::LibraryOnly)?;
    Ok(removed.len())
}
