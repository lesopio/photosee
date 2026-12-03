PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS watched_folders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    path TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    last_scanned_at INTEGER
);

CREATE TABLE IF NOT EXISTS ignored_paths (
    path TEXT PRIMARY KEY,
    ignored_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS media_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    folder_id INTEGER NOT NULL,
    path TEXT NOT NULL UNIQUE,
    filename TEXT NOT NULL,
    ext TEXT NOT NULL,
    media_type TEXT NOT NULL,
    file_size INTEGER NOT NULL DEFAULT 0,
    mtime INTEGER NOT NULL DEFAULT 0,
    taken_at INTEGER NOT NULL DEFAULT 0,
    date_bucket TEXT NOT NULL DEFAULT '1970-01-01',
    year_month TEXT NOT NULL DEFAULT '1970-01',
    width INTEGER NOT NULL DEFAULT 0,
    height INTEGER NOT NULL DEFAULT 0,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    orientation INTEGER NOT NULL DEFAULT 1,
    camera_make TEXT,
    camera_model TEXT,
    iso INTEGER,
    aperture TEXT,
    shutter_speed TEXT,
    focal_length TEXT,
    rating INTEGER NOT NULL DEFAULT 0,
    is_favorite INTEGER NOT NULL DEFAULT 0,
    note TEXT NOT NULL DEFAULT '',
    thumb_status INTEGER NOT NULL DEFAULT 0,
    thumb_hash TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY (folder_id) REFERENCES watched_folders(id) ON DELETE CASCADE
);

-- High-performance composite indexes for 200k+ timeline queries
CREATE INDEX IF NOT EXISTS idx_media_timeline_desc ON media_items(taken_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_media_timeline_asc ON media_items(taken_at ASC, id ASC);
CREATE INDEX IF NOT EXISTS idx_media_date_bucket ON media_items(date_bucket DESC, taken_at DESC);
CREATE INDEX IF NOT EXISTS idx_media_type_time ON media_items(media_type, taken_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_media_fav_time ON media_items(is_favorite, taken_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_media_folder_time ON media_items(folder_id, taken_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_media_thumb_status ON media_items(thumb_status, taken_at DESC);
CREATE INDEX IF NOT EXISTS idx_media_rating_time ON media_items(rating, taken_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_media_size_desc ON media_items(file_size DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_media_size_asc ON media_items(file_size ASC, id ASC);

CREATE TABLE IF NOT EXISTS albums (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    cover_media_id INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS album_items (
    album_id INTEGER NOT NULL,
    media_id INTEGER NOT NULL,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (album_id, media_id),
    FOREIGN KEY (album_id) REFERENCES albums(id) ON DELETE CASCADE,
    FOREIGN KEY (media_id) REFERENCES media_items(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_album_items_media ON album_items(media_id);

CREATE TABLE IF NOT EXISTS tags (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    category TEXT NOT NULL DEFAULT 'general',
    UNIQUE(name, category)
);

CREATE TABLE IF NOT EXISTS media_tags (
    media_id INTEGER NOT NULL,
    tag_id INTEGER NOT NULL,
    source TEXT NOT NULL DEFAULT 'user',
    confidence REAL NOT NULL DEFAULT 1.0,
    PRIMARY KEY (media_id, tag_id, source),
    FOREIGN KEY (media_id) REFERENCES media_items(id) ON DELETE CASCADE,
    FOREIGN KEY (tag_id) REFERENCES tags(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_media_tags_tag ON media_tags(tag_id, media_id);

CREATE TABLE IF NOT EXISTS installed_plugins (
    id TEXT PRIMARY KEY,
    manifest_json TEXT NOT NULL,
    install_dir TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    config_json TEXT NOT NULL DEFAULT '{}',
    installed_at INTEGER NOT NULL,
    last_run_at INTEGER
);

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- FTS5 virtual table for instant offline full-text search (keyed by rowid = media_items.id for O(log N) updates)
CREATE VIRTUAL TABLE IF NOT EXISTS media_fts USING fts5(
    filename,
    note,
    camera_model,
    tags_text,
    tokenize = 'unicode61'
);
