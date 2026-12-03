use crate::models::*;
use anyhow::{Context, Result};
use chrono::{TimeZone, Utc};
use r2d2::{Pool, PooledConnection};
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{params, OptionalExtension, ToSql};
use std::collections::HashMap;
use std::path::Path;

const SCHEMA_SQL: &str = include_str!("schema.sql");

#[derive(Clone)]
pub struct Database {
    pool: Pool<SqliteConnectionManager>,
}

pub struct NewMediaRecord {
    pub folder_id: i64,
    pub path: String,
    pub filename: String,
    pub ext: String,
    pub media_type: MediaType,
    pub file_size: i64,
    pub mtime: i64,
    pub taken_at: i64,
    pub width: i32,
    pub height: i32,
    pub duration_ms: i64,
    pub orientation: i32,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub iso: Option<i32>,
    pub aperture: Option<String>,
    pub shutter_speed: Option<String>,
    pub focal_length: Option<String>,
    pub thumb_hash: String,
}

impl Database {
    pub fn open<P: AsRef<Path>>(db_path: P) -> Result<Self> {
        if let Some(parent) = db_path.as_ref().parent() {
            std::fs::create_dir_all(parent)?;
        }
        let manager = SqliteConnectionManager::file(db_path.as_ref()).with_init(|conn| {
            conn.execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA synchronous = NORMAL;
                 PRAGMA cache_size = -64000;
                 PRAGMA mmap_size = 268435456;
                 PRAGMA temp_store = MEMORY;
                 PRAGMA foreign_keys = ON;
                 PRAGMA busy_timeout = 5000;",
            )?;
            Ok(())
        });

        let pool = Pool::builder().max_size(12).build(manager)?;
        let db = Self { pool };
        db.init_schema()?;
        Ok(db)
    }

    pub fn conn(&self) -> Result<PooledConnection<SqliteConnectionManager>> {
        self.pool.get().context("Failed to acquire DB connection")
    }

    fn init_schema(&self) -> Result<()> {
        let conn = self.conn()?;
        conn.execute_batch(SCHEMA_SQL)?;
        Ok(())
    }

    pub fn format_date_buckets(ts: i64) -> (String, String) {
        let dt = Utc
            .timestamp_opt(ts, 0)
            .single()
            .unwrap_or_else(|| Utc.timestamp_opt(0, 0).unwrap());
        (
            dt.format("%Y-%m-%d").to_string(),
            dt.format("%Y-%m").to_string(),
        )
    }

    // ---------------- Watched Folders ----------------

    pub fn add_watched_folder(&self, path: &str) -> Result<WatchedFolder> {
        let normalized = normalize_path(path);
        let name = Path::new(&normalized)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| normalized.clone());

        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO watched_folders(path, name, enabled) VALUES (?1, ?2, 1)
             ON CONFLICT(path) DO UPDATE SET enabled = 1",
            params![normalized, name],
        )?;
        let id: i64 = conn.query_row(
            "SELECT id FROM watched_folders WHERE path = ?1",
            params![normalized],
            |r| r.get(0),
        )?;
        Ok(WatchedFolder {
            id,
            path: normalized,
            name,
            enabled: true,
            last_scanned_at: None,
            item_count: 0,
        })
    }

    pub fn list_watched_folders(&self) -> Result<Vec<WatchedFolder>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT f.id, f.path, f.name, f.enabled, f.last_scanned_at,
                    (SELECT COUNT(*) FROM media_items m WHERE m.folder_id = f.id) as cnt
             FROM watched_folders f
             ORDER BY f.id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(WatchedFolder {
                id: r.get(0)?,
                path: r.get(1)?,
                name: r.get(2)?,
                enabled: r.get::<_, i32>(3)? != 0,
                last_scanned_at: r.get(4)?,
                item_count: r.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn remove_watched_folder(&self, folder_id: i64) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "DELETE FROM media_fts WHERE rowid IN (SELECT id FROM media_items WHERE folder_id = ?1)",
            params![folder_id],
        )?;
        conn.execute("DELETE FROM watched_folders WHERE id = ?1", params![folder_id])?;
        Ok(())
    }

    pub fn mark_folder_scanned(&self, folder_id: i64) -> Result<()> {
        let conn = self.conn()?;
        let now = Utc::now().timestamp();
        conn.execute(
            "UPDATE watched_folders SET last_scanned_at = ?1 WHERE id = ?2",
            params![now, folder_id],
        )?;
        Ok(())
    }

    pub fn load_folder_file_index(&self, folder_id: i64) -> Result<HashMap<String, (i64, i64, i64)>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT path, id, file_size, mtime FROM media_items WHERE folder_id = ?1",
        )?;
        let mut map = HashMap::new();
        let rows = stmt.query_map(params![folder_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        for r in rows {
            let (p, id, sz, mt) = r?;
            map.insert(p, (id, sz, mt));
        }
        Ok(map)
    }

    pub fn load_ignored_paths(&self) -> Result<std::collections::HashSet<String>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT path FROM ignored_paths")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut set = std::collections::HashSet::new();
        for r in rows {
            set.insert(r?);
        }
        Ok(set)
    }

    // ---------------- Batch Upsert for 200k+ Indexing ----------------

    pub fn upsert_media_batch(&self, records: &[NewMediaRecord]) -> Result<(u64, u64)> {
        if records.is_empty() {
            return Ok((0, 0));
        }
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let now = Utc::now().timestamp();
        let mut inserted = 0u64;
        let mut updated = 0u64;

        {
            let mut upsert_stmt = tx.prepare_cached(
                "INSERT INTO media_items(
                    folder_id, path, filename, ext, media_type, file_size, mtime,
                    taken_at, date_bucket, year_month, width, height, duration_ms,
                    orientation, camera_make, camera_model, iso, aperture,
                    shutter_speed, focal_length, thumb_status, thumb_hash, created_at
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, ?10, ?11, ?12, ?13,
                    ?14, ?15, ?16, ?17, ?18,
                    ?19, ?20, 0, ?21, ?22
                )
                ON CONFLICT(path) DO UPDATE SET
                    file_size = excluded.file_size,
                    mtime = excluded.mtime,
                    taken_at = excluded.taken_at,
                    date_bucket = excluded.date_bucket,
                    year_month = excluded.year_month,
                    width = excluded.width,
                    height = excluded.height,
                    duration_ms = CASE WHEN excluded.duration_ms > 0 THEN excluded.duration_ms ELSE media_items.duration_ms END,
                    orientation = excluded.orientation,
                    camera_make = excluded.camera_make,
                    camera_model = excluded.camera_model,
                    iso = excluded.iso,
                    aperture = excluded.aperture,
                    shutter_speed = excluded.shutter_speed,
                    focal_length = excluded.focal_length,
                    thumb_hash = excluded.thumb_hash,
                    thumb_status = 0",
            )?;

            let mut fts_del = tx.prepare_cached("DELETE FROM media_fts WHERE rowid = ?1")?;
            let mut fts_ins = tx.prepare_cached(
                "INSERT INTO media_fts(rowid, filename, note, camera_model, tags_text) VALUES (?1, ?2, '', ?3, '')",
            )?;
            let mut id_lookup = tx.prepare_cached("SELECT id FROM media_items WHERE path = ?1")?;

            for rec in records {
                let (date_bucket, year_month) = Self::format_date_buckets(rec.taken_at);
                let existed: Option<i64> = id_lookup
                    .query_row(params![rec.path], |r| r.get(0))
                    .optional()?;

                upsert_stmt.execute(params![
                    rec.folder_id,
                    rec.path,
                    rec.filename,
                    rec.ext,
                    rec.media_type.as_str(),
                    rec.file_size,
                    rec.mtime,
                    rec.taken_at,
                    date_bucket,
                    year_month,
                    rec.width,
                    rec.height,
                    rec.duration_ms,
                    rec.orientation,
                    rec.camera_make,
                    rec.camera_model,
                    rec.iso,
                    rec.aperture,
                    rec.shutter_speed,
                    rec.focal_length,
                    rec.thumb_hash,
                    now,
                ])?;

                let media_id = if let Some(eid) = existed {
                    updated += 1;
                    fts_del.execute(params![eid])?;
                    eid
                } else {
                    inserted += 1;
                    tx.last_insert_rowid()
                };

                fts_ins.execute(params![
                    media_id,
                    rec.filename,
                    rec.camera_model.as_deref().unwrap_or("")
                ])?;
            }
        }

        tx.commit()?;
        Ok((inserted, updated))
    }

    pub fn remove_missing_paths(&self, paths: &[String]) -> Result<usize> {
        if paths.is_empty() {
            return Ok(0);
        }
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let mut count = 0;
        {
            let mut fts_del = tx.prepare_cached(
                "DELETE FROM media_fts WHERE rowid = (SELECT id FROM media_items WHERE path = ?1)",
            )?;
            let mut del = tx.prepare_cached("DELETE FROM media_items WHERE path = ?1")?;
            for p in paths {
                fts_del.execute(params![p])?;
                count += del.execute(params![p])?;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    // ---------------- Queries (Timeline Buckets & Slices) ----------------

    fn build_where_clause(query: &MediaQuery) -> (String, Vec<Box<dyn ToSql>>) {
        let mut clauses: Vec<String> = Vec::new();
        let mut binds: Vec<Box<dyn ToSql>> = Vec::new();

        if let Some(ref mt) = query.media_type {
            if !mt.is_empty() && mt != "all" {
                clauses.push("m.media_type = ?".to_string());
                binds.push(Box::new(mt.clone()));
            }
        }
        if query.favorites_only.unwrap_or(false) {
            clauses.push("m.is_favorite = 1".to_string());
        }
        if let Some(album_id) = query.album_id {
            clauses.push(
                "EXISTS (SELECT 1 FROM album_items ai WHERE ai.media_id = m.id AND ai.album_id = ?)"
                    .to_string(),
            );
            binds.push(Box::new(album_id));
        }
        if let Some(folder_id) = query.folder_id {
            clauses.push("m.folder_id = ?".to_string());
            binds.push(Box::new(folder_id));
        }
        if let Some(tag_id) = query.tag_id {
            clauses.push(
                "EXISTS (SELECT 1 FROM media_tags mt WHERE mt.media_id = m.id AND mt.tag_id = ?)"
                    .to_string(),
            );
            binds.push(Box::new(tag_id));
        }
        if let Some(ref tag_name) = query.tag_name {
            if !tag_name.trim().is_empty() {
                clauses.push(
                    "EXISTS (SELECT 1 FROM media_tags mt JOIN tags t ON t.id = mt.tag_id WHERE mt.media_id = m.id AND t.name = ?)"
                        .to_string(),
                );
                binds.push(Box::new(tag_name.trim().to_string()));
            }
        }
        if let Some(min_rating) = query.min_rating {
            if min_rating > 0 {
                clauses.push("m.rating >= ?".to_string());
                binds.push(Box::new(min_rating));
            }
        }
        if let Some(ref search) = query.search {
            let trimmed = search.trim();
            if !trimmed.is_empty() {
                let like = format!("%{}%", trimmed);
                clauses.push(
                    "(m.filename LIKE ? OR m.note LIKE ? OR m.camera_model LIKE ? OR EXISTS (SELECT 1 FROM media_tags mt JOIN tags t ON t.id = mt.tag_id WHERE mt.media_id = m.id AND t.name LIKE ?))"
                        .to_string(),
                );
                binds.push(Box::new(like.clone()));
                binds.push(Box::new(like.clone()));
                binds.push(Box::new(like.clone()));
                binds.push(Box::new(like));
            }
        }

        let where_sql = if clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", clauses.join(" AND "))
        };
        (where_sql, binds)
    }

    pub fn get_timeline_buckets(&self, query: &MediaQuery) -> Result<Vec<TimelineBucket>> {
        let conn = self.conn()?;
        let (where_sql, binds) = Self::build_where_clause(query);
        let dir = if query.sort_asc.unwrap_or(false) {
            "ASC"
        } else {
            "DESC"
        };
        let is_size_sort = query.sort_by.as_deref() == Some("size");

        let sql = if is_size_sort {
            format!(
                "SELECT
                    CASE
                        WHEN m.file_size >= 104857600 THEN '超大文件 (≥100MB)'
                        WHEN m.file_size >= 20971520 THEN '大文件 (20–100MB)'
                        WHEN m.file_size >= 5242880 THEN '中等文件 (5–20MB)'
                        WHEN m.file_size >= 1048576 THEN '常规文件 (1–5MB)'
                        ELSE '轻量文件 (<1MB)'
                    END as bucket_label,
                    CASE
                        WHEN m.file_size >= 104857600 THEN 5
                        WHEN m.file_size >= 20971520 THEN 4
                        WHEN m.file_size >= 5242880 THEN 3
                        WHEN m.file_size >= 1048576 THEN 2
                        ELSE 1
                    END as tier,
                    COUNT(*) as cnt
                 FROM media_items m
                 {}
                 GROUP BY tier, bucket_label
                 ORDER BY tier {}",
                where_sql, dir
            )
        } else {
            format!(
                "SELECT m.date_bucket, m.year_month, COUNT(*) as cnt
                 FROM media_items m
                 {}
                 GROUP BY m.date_bucket, m.year_month
                 ORDER BY m.date_bucket {}",
                where_sql, dir
            )
        };

        let mut stmt = conn.prepare(&sql)?;
        let param_refs: Vec<&dyn ToSql> = binds.iter().map(|b| b.as_ref()).collect();

        let mut buckets = Vec::new();
        let mut running_offset = 0i64;
        if is_size_sort {
            let rows = stmt.query_map(param_refs.as_slice(), |r| {
                let label: String = r.get(0)?;
                let cnt: i64 = r.get(2)?;
                Ok((label, cnt))
            })?;
            for r in rows {
                let (label, count) = r?;
                let short = label.split(' ').next().unwrap_or(&label).to_string();
                buckets.push(TimelineBucket {
                    date: label,
                    year_month: short,
                    count,
                    start_index: running_offset,
                });
                running_offset += count;
            }
        } else {
            let rows = stmt.query_map(param_refs.as_slice(), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?;
            for r in rows {
                let (date, year_month, count) = r?;
                buckets.push(TimelineBucket {
                    date,
                    year_month,
                    count,
                    start_index: running_offset,
                });
                running_offset += count;
            }
        }
        Ok(buckets)
    }

    pub fn get_media_slice(
        &self,
        query: &MediaQuery,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<MediaItem>> {
        let conn = self.conn()?;
        let (where_sql, mut binds) = Self::build_where_clause(query);
        let dir = if query.sort_asc.unwrap_or(false) {
            "ASC"
        } else {
            "DESC"
        };
        let order_sql = if query.sort_by.as_deref() == Some("size") {
            format!("ORDER BY m.file_size {dir}, m.id {dir}")
        } else {
            format!("ORDER BY m.date_bucket {dir}, m.taken_at {dir}, m.id {dir}")
        };
        let sql = format!(
            "SELECT m.id, m.folder_id, m.path, m.filename, m.ext, m.media_type,
                    m.file_size, m.mtime, m.taken_at, m.date_bucket, m.width, m.height,
                    m.duration_ms, m.orientation, m.camera_make, m.camera_model, m.iso,
                    m.aperture, m.shutter_speed, m.focal_length, m.rating, m.is_favorite,
                    m.note, m.thumb_status, m.thumb_hash
             FROM media_items m
             {}
             {}
             LIMIT ? OFFSET ?",
            where_sql, order_sql
        );
        binds.push(Box::new(limit));
        binds.push(Box::new(offset));

        let mut stmt = conn.prepare(&sql)?;
        let param_refs: Vec<&dyn ToSql> = binds.iter().map(|b| b.as_ref()).collect();
        let rows = stmt.query_map(param_refs.as_slice(), row_to_media_item)?;

        let mut items = Vec::new();
        for r in rows {
            items.push(r?);
        }
        Ok(items)
    }

    pub fn get_media_by_id(&self, media_id: i64) -> Result<Option<MediaItem>> {
        let conn = self.conn()?;
        let mut item = conn
            .query_row(
                "SELECT id, folder_id, path, filename, ext, media_type,
                        file_size, mtime, taken_at, date_bucket, width, height,
                        duration_ms, orientation, camera_make, camera_model, iso,
                        aperture, shutter_speed, focal_length, rating, is_favorite,
                        note, thumb_status, thumb_hash
                 FROM media_items WHERE id = ?1",
                params![media_id],
                row_to_media_item,
            )
            .optional()?;

        if let Some(ref mut m) = item {
            m.tags = self.get_media_tags_with_conn(&conn, media_id)?;
        }
        Ok(item)
    }

    pub fn get_media_by_ids(&self, ids: &[i64]) -> Result<Vec<MediaItem>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn()?;
        let placeholders = vec!["?"; ids.len()].join(",");
        let sql = format!(
            "SELECT id, folder_id, path, filename, ext, media_type,
                    file_size, mtime, taken_at, date_bucket, width, height,
                    duration_ms, orientation, camera_make, camera_model, iso,
                    aperture, shutter_speed, focal_length, rating, is_favorite,
                    note, thumb_status, thumb_hash
             FROM media_items WHERE id IN ({})",
            placeholders
        );
        let mut stmt = conn.prepare(&sql)?;
        let params_vec: Vec<&dyn ToSql> = ids.iter().map(|id| id as &dyn ToSql).collect();
        let rows = stmt.query_map(params_vec.as_slice(), row_to_media_item)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    fn get_media_tags_with_conn(
        &self,
        conn: &rusqlite::Connection,
        media_id: i64,
    ) -> Result<Vec<MediaTag>> {
        let mut stmt = conn.prepare(
            "SELECT t.id, t.name, t.category, mt.source, mt.confidence
             FROM media_tags mt
             JOIN tags t ON t.id = mt.tag_id
             WHERE mt.media_id = ?1
             ORDER BY mt.confidence DESC, t.name ASC",
        )?;
        let rows = stmt.query_map(params![media_id], |r| {
            Ok(MediaTag {
                id: r.get(0)?,
                name: r.get(1)?,
                category: r.get(2)?,
                source: r.get(3)?,
                confidence: r.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn list_pending_thumbnails(&self, limit: i64) -> Result<Vec<MediaItem>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, folder_id, path, filename, ext, media_type,
                    file_size, mtime, taken_at, date_bucket, width, height,
                    duration_ms, orientation, camera_make, camera_model, iso,
                    aperture, shutter_speed, focal_length, rating, is_favorite,
                    note, thumb_status, thumb_hash
             FROM media_items
             WHERE thumb_status = 0
             ORDER BY taken_at DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], row_to_media_item)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn update_thumb_status(
        &self,
        media_id: i64,
        status: i32,
        width: Option<i32>,
        height: Option<i32>,
        duration_ms: Option<i64>,
    ) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE media_items SET
                thumb_status = ?1,
                width = COALESCE(?2, width),
                height = COALESCE(?3, height),
                duration_ms = COALESCE(?4, duration_ms)
             WHERE id = ?5",
            params![status, width, height, duration_ms, media_id],
        )?;
        Ok(())
    }

    pub fn update_media_after_edit(
        &self,
        media_id: i64,
        file_size: i64,
        mtime: i64,
        width: i32,
        height: i32,
        thumb_hash: &str,
    ) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE media_items SET
                file_size = ?1, mtime = ?2, width = ?3, height = ?4,
                thumb_hash = ?5, thumb_status = 0
             WHERE id = ?6",
            params![file_size, mtime, width, height, thumb_hash, media_id],
        )?;
        Ok(())
    }

    // ---------------- Metadata & Tags ----------------

    pub fn update_metadata(&self, media_id: i64, update: &MetadataUpdate) -> Result<MediaItem> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;

        if let Some(rating) = update.rating {
            tx.execute(
                "UPDATE media_items SET rating = ?1 WHERE id = ?2",
                params![rating.clamp(0, 5), media_id],
            )?;
        }
        if let Some(fav) = update.is_favorite {
            tx.execute(
                "UPDATE media_items SET is_favorite = ?1 WHERE id = ?2",
                params![if fav { 1 } else { 0 }, media_id],
            )?;
        }
        if let Some(ref note) = update.note {
            tx.execute(
                "UPDATE media_items SET note = ?1 WHERE id = ?2",
                params![note, media_id],
            )?;
        }
        if let Some(taken_at) = update.taken_at {
            let (date_bucket, year_month) = Self::format_date_buckets(taken_at);
            tx.execute(
                "UPDATE media_items SET taken_at = ?1, date_bucket = ?2, year_month = ?3 WHERE id = ?4",
                params![taken_at, date_bucket, year_month, media_id],
            )?;
        }
        if let Some(ref tags) = update.tags {
            tx.execute(
                "DELETE FROM media_tags WHERE media_id = ?1 AND source = 'user'",
                params![media_id],
            )?;
            for raw_tag in tags {
                let tag = raw_tag.trim();
                if tag.is_empty() {
                    continue;
                }
                tx.execute(
                    "INSERT OR IGNORE INTO tags(name, category) VALUES (?1, 'user')",
                    params![tag],
                )?;
                let tag_id: i64 = tx.query_row(
                    "SELECT id FROM tags WHERE name = ?1 AND category = 'user'",
                    params![tag],
                    |r| r.get(0),
                )?;
                tx.execute(
                    "INSERT OR REPLACE INTO media_tags(media_id, tag_id, source, confidence) VALUES (?1, ?2, 'user', 1.0)",
                    params![media_id, tag_id],
                )?;
            }
        }

        // Refresh FTS row
        let (filename, note, camera_model): (String, String, Option<String>) = tx.query_row(
            "SELECT filename, note, camera_model FROM media_items WHERE id = ?1",
            params![media_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let tags_joined: String = {
            let mut stmt = tx.prepare(
                "SELECT t.name FROM media_tags mt JOIN tags t ON t.id = mt.tag_id WHERE mt.media_id = ?1",
            )?;
            let names: Vec<String> = stmt
                .query_map(params![media_id], |r| r.get(0))?
                .filter_map(|r| r.ok())
                .collect();
            names.join(" ")
        };
        tx.execute("DELETE FROM media_fts WHERE rowid = ?1", params![media_id])?;
        tx.execute(
            "INSERT INTO media_fts(rowid, filename, note, camera_model, tags_text) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                media_id,
                filename,
                note,
                camera_model.unwrap_or_default(),
                tags_joined
            ],
        )?;

        tx.commit()?;
        self.get_media_by_id(media_id)?
            .context("Media item not found after update")
    }

    pub fn set_plugin_tags(
        &self,
        media_id: i64,
        plugin_source: &str,
        tags: &[(String, String, f32)], // (name, category, confidence)
    ) -> Result<()> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM media_tags WHERE media_id = ?1 AND source = ?2",
            params![media_id, plugin_source],
        )?;
        for (name, category, confidence) in tags {
            let clean = name.trim();
            if clean.is_empty() {
                continue;
            }
            tx.execute(
                "INSERT OR IGNORE INTO tags(name, category) VALUES (?1, ?2)",
                params![clean, category],
            )?;
            let tag_id: i64 = tx.query_row(
                "SELECT id FROM tags WHERE name = ?1 AND category = ?2",
                params![clean, category],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT OR REPLACE INTO media_tags(media_id, tag_id, source, confidence) VALUES (?1, ?2, ?3, ?4)",
                params![media_id, tag_id, plugin_source, confidence],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_categories(&self) -> Result<Vec<CategorySummary>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT t.id, t.name, t.category,
                    MIN(mt.source) as src,
                    COUNT(DISTINCT mt.media_id) as cnt,
                    (SELECT mt2.media_id FROM media_tags mt2
                     JOIN media_items m2 ON m2.id = mt2.media_id
                     WHERE mt2.tag_id = t.id
                     ORDER BY m2.taken_at DESC LIMIT 1) as cover_id
             FROM tags t
             JOIN media_tags mt ON mt.tag_id = t.id
             GROUP BY t.id, t.name, t.category
             ORDER BY cnt DESC, t.name ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(CategorySummary {
                tag_id: r.get(0)?,
                name: r.get(1)?,
                category: r.get(2)?,
                source: r.get(3)?,
                item_count: r.get(4)?,
                cover_media_id: r.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ---------------- Delete / Remove ----------------

    pub fn delete_media_records(&self, ids: &[i64], add_to_ignored: bool) -> Result<Vec<String>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let now = Utc::now().timestamp();
        let mut paths = Vec::new();

        {
            let mut sel = tx.prepare_cached("SELECT path FROM media_items WHERE id = ?1")?;
            let mut ign = tx.prepare_cached(
                "INSERT OR REPLACE INTO ignored_paths(path, ignored_at) VALUES (?1, ?2)",
            )?;
            let mut fts_del = tx.prepare_cached("DELETE FROM media_fts WHERE rowid = ?1")?;
            let mut del = tx.prepare_cached("DELETE FROM media_items WHERE id = ?1")?;

            for &id in ids {
                if let Some(path) = sel.query_row(params![id], |r| r.get::<_, String>(0)).optional()? {
                    if add_to_ignored {
                        ign.execute(params![path, now])?;
                    }
                    fts_del.execute(params![id])?;
                    del.execute(params![id])?;
                    paths.push(path);
                }
            }
        }
        tx.commit()?;
        Ok(paths)
    }

    // ---------------- Albums ----------------

    pub fn list_albums(&self) -> Result<Vec<Album>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT a.id, a.name, a.description,
                    COALESCE(a.cover_media_id, (
                        SELECT ai.media_id FROM album_items ai
                        JOIN media_items m ON m.id = ai.media_id
                        WHERE ai.album_id = a.id
                        ORDER BY m.taken_at DESC LIMIT 1
                    )) as cover_id,
                    (SELECT COUNT(*) FROM album_items ai WHERE ai.album_id = a.id) as cnt,
                    a.created_at, a.updated_at
             FROM albums a
             ORDER BY a.updated_at DESC, a.id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Album {
                id: r.get(0)?,
                name: r.get(1)?,
                description: r.get(2)?,
                cover_media_id: r.get(3)?,
                item_count: r.get(4)?,
                created_at: r.get(5)?,
                updated_at: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn create_album(&self, name: &str, description: &str) -> Result<Album> {
        let conn = self.conn()?;
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO albums(name, description, created_at, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![name.trim(), description.trim(), now, now],
        )?;
        let id = conn.last_insert_rowid();
        Ok(Album {
            id,
            name: name.trim().to_string(),
            description: description.trim().to_string(),
            cover_media_id: None,
            item_count: 0,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn rename_album(&self, album_id: i64, name: &str, description: &str) -> Result<()> {
        let conn = self.conn()?;
        let now = Utc::now().timestamp();
        conn.execute(
            "UPDATE albums SET name = ?1, description = ?2, updated_at = ?3 WHERE id = ?4",
            params![name.trim(), description.trim(), now, album_id],
        )?;
        Ok(())
    }

    pub fn delete_album(&self, album_id: i64) -> Result<()> {
        let conn = self.conn()?;
        conn.execute("DELETE FROM albums WHERE id = ?1", params![album_id])?;
        Ok(())
    }

    pub fn add_items_to_album(&self, album_id: i64, media_ids: &[i64]) -> Result<usize> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let now = Utc::now().timestamp();
        let mut added = 0;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR IGNORE INTO album_items(album_id, media_id, added_at) VALUES (?1, ?2, ?3)",
            )?;
            for &mid in media_ids {
                added += stmt.execute(params![album_id, mid, now])?;
            }
        }
        tx.execute(
            "UPDATE albums SET updated_at = ?1 WHERE id = ?2",
            params![now, album_id],
        )?;
        tx.commit()?;
        Ok(added)
    }

    pub fn remove_items_from_album(&self, album_id: i64, media_ids: &[i64]) -> Result<usize> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let mut removed = 0;
        {
            let mut stmt = tx.prepare_cached(
                "DELETE FROM album_items WHERE album_id = ?1 AND media_id = ?2",
            )?;
            for &mid in media_ids {
                removed += stmt.execute(params![album_id, mid])?;
            }
        }
        tx.commit()?;
        Ok(removed)
    }

    pub fn get_media_albums(&self, media_id: i64) -> Result<Vec<i64>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT album_id FROM album_items WHERE media_id = ?1")?;
        let rows = stmt.query_map(params![media_id], |r| r.get::<_, i64>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ---------------- Library Stats & Settings ----------------

    pub fn get_library_stats(&self) -> Result<LibraryStats> {
        let conn = self.conn()?;
        let (total_items, image_count, video_count, raw_count, favorite_count, thumbs_ready): (
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = conn.query_row(
            "SELECT
                COUNT(*),
                COALESCE(SUM(CASE WHEN media_type = 'image' THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN media_type = 'video' THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN media_type = 'raw' THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN is_favorite = 1 THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN thumb_status = 1 THEN 1 ELSE 0 END), 0)
             FROM media_items",
            [],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )?;
        let album_count: i64 = conn.query_row("SELECT COUNT(*) FROM albums", [], |r| r.get(0))?;
        let folder_count: i64 =
            conn.query_row("SELECT COUNT(*) FROM watched_folders", [], |r| r.get(0))?;
        Ok(LibraryStats {
            total_items,
            image_count,
            video_count,
            raw_count,
            favorite_count,
            album_count,
            folder_count,
            thumbs_ready,
        })
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn()?;
        Ok(conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO app_settings(key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }

    // ---------------- Plugins Persistence ----------------

    pub fn upsert_installed_plugin(
        &self,
        id: &str,
        manifest_json: &str,
        install_dir: &str,
        enabled: bool,
        config_json: &str,
    ) -> Result<()> {
        let conn = self.conn()?;
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO installed_plugins(id, manifest_json, install_dir, enabled, config_json, installed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
               manifest_json = excluded.manifest_json,
               install_dir = excluded.install_dir",
            params![id, manifest_json, install_dir, if enabled { 1 } else { 0 }, config_json, now],
        )?;
        Ok(())
    }

    pub fn list_installed_plugins_raw(
        &self,
    ) -> Result<Vec<(String, String, String, bool, String, i64, Option<i64>)>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, manifest_json, install_dir, enabled, config_json, installed_at, last_run_at
             FROM installed_plugins ORDER BY installed_at ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get::<_, i32>(3)? != 0,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn set_plugin_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE installed_plugins SET enabled = ?1 WHERE id = ?2",
            params![if enabled { 1 } else { 0 }, id],
        )?;
        Ok(())
    }

    pub fn set_plugin_config(&self, id: &str, config_json: &str) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE installed_plugins SET config_json = ?1 WHERE id = ?2",
            params![config_json, id],
        )?;
        Ok(())
    }

    pub fn mark_plugin_run(&self, id: &str) -> Result<()> {
        let conn = self.conn()?;
        let now = Utc::now().timestamp();
        conn.execute(
            "UPDATE installed_plugins SET last_run_at = ?1 WHERE id = ?2",
            params![now, id],
        )?;
        Ok(())
    }

    pub fn remove_installed_plugin(&self, id: &str) -> Result<Option<String>> {
        let conn = self.conn()?;
        let dir: Option<String> = conn
            .query_row(
                "SELECT install_dir FROM installed_plugins WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        conn.execute("DELETE FROM installed_plugins WHERE id = ?1", params![id])?;
        Ok(dir)
    }
}

fn row_to_media_item(r: &rusqlite::Row<'_>) -> rusqlite::Result<MediaItem> {
    let media_type_str: String = r.get(5)?;
    Ok(MediaItem {
        id: r.get(0)?,
        folder_id: r.get(1)?,
        path: r.get(2)?,
        filename: r.get(3)?,
        ext: r.get(4)?,
        media_type: MediaType::from_str(&media_type_str),
        file_size: r.get(6)?,
        mtime: r.get(7)?,
        taken_at: r.get(8)?,
        date_bucket: r.get(9)?,
        width: r.get(10)?,
        height: r.get(11)?,
        duration_ms: r.get(12)?,
        orientation: r.get(13)?,
        camera_make: r.get(14)?,
        camera_model: r.get(15)?,
        iso: r.get(16)?,
        aperture: r.get(17)?,
        shutter_speed: r.get(18)?,
        focal_length: r.get(19)?,
        rating: r.get(20)?,
        is_favorite: r.get::<_, i32>(21)? != 0,
        note: r.get(22)?,
        thumb_status: r.get(23)?,
        thumb_hash: r.get(24)?,
        tags: Vec::new(),
    })
}

pub fn normalize_path(p: &str) -> String {
    let s = p.trim().replace('/', "\\");
    if s.len() > 3 && s.ends_with('\\') {
        s.trim_end_matches('\\').to_string()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    use tempfile::tempdir;

    #[test]
    fn benchmark_200k_timeline_queries() {
        let dir = tempdir().unwrap();
        let db = Database::open(dir.path().join("bench.db")).unwrap();
        let folder = db.add_watched_folder("G:\\Photos").unwrap();

        let total = 200_000usize;
        let batch_size = 5_000usize;
        let base_ts = 1_700_000_000i64;
        let t0 = Instant::now();

        for batch_start in (0..total).step_by(batch_size) {
            let mut batch = Vec::with_capacity(batch_size);
            for i in batch_start..(batch_start + batch_size).min(total) {
                let ts = base_ts - (i as i64) * 300; // ~2 years span
                batch.push(NewMediaRecord {
                    folder_id: folder.id,
                    path: format!("G:\\Photos\\IMG_{:06}.jpg", i),
                    filename: format!("IMG_{:06}.jpg", i),
                    ext: "jpg".to_string(),
                    media_type: if i % 15 == 0 {
                        MediaType::Video
                    } else if i % 10 == 0 {
                        MediaType::Raw
                    } else {
                        MediaType::Image
                    },
                    file_size: 4_500_000,
                    mtime: ts,
                    taken_at: ts,
                    width: 4000,
                    height: 3000,
                    duration_ms: 0,
                    orientation: 1,
                    camera_make: Some("Sony".to_string()),
                    camera_model: Some("ILCE-7M4".to_string()),
                    iso: Some(200),
                    aperture: Some("f/2.8".to_string()),
                    shutter_speed: Some("1/250s".to_string()),
                    focal_length: Some("50mm".to_string()),
                    thumb_hash: format!("{:016x}", i),
                });
            }
            db.upsert_media_batch(&batch).unwrap();
        }
        let insert_ms = t0.elapsed().as_millis();

        let t1 = Instant::now();
        let buckets = db.get_timeline_buckets(&MediaQuery::default()).unwrap();
        let bucket_ms = t1.elapsed().as_millis();

        let t2 = Instant::now();
        let slice = db.get_media_slice(&MediaQuery::default(), 100_000, 120).unwrap();
        let slice_ms = t2.elapsed().as_millis();

        let stats = db.get_library_stats().unwrap();
        assert_eq!(stats.total_items, 200_000);
        assert!(!buckets.is_empty());
        assert_eq!(slice.len(), 120);
        println!(
            "[200k Benchmark] insert={}ms, buckets={} ({}ms), mid-slice(120)={}ms",
            insert_ms,
            buckets.len(),
            bucket_ms,
            slice_ms
        );
    }
}
